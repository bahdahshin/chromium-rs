// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/message_channel.{h,cc}`.
//!
//! [`MessageChannel`] keeps a server stream open to receive messages. When the
//! stream fails softly, or the server is silent for too long, it reconnects
//! with the backoff policy of `FtlServicesContext`. The stream itself is made
//! by the [`MessageChannelStrategy`] that the channel is given.
//!
//! The C++ timers are tasks of the [`TaskQueue`] that the channel is given:
//! `base::OneShotTimer` is [`ReconnectTimer`] and `base::DelayTimer` is
//! [`InactivityTimer`]. Stopping a timer cancels its task.
//!
//! The strategy must not run the callbacks it is given from inside
//! `create_channel()`. The C++ strategies post them, and the channel borrows its
//! strategy while `create_channel()` runs.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use net_base_s3::backoff_entry::BackoffEntry;
use remoting_base_s1::http_status::{Code, HttpStatus};
use remoting_host_s11::signaling::ftl_services_context::get_backoff_policy;
use remoting_host_s12::message_channel_strategy::MessageChannelStrategy;
use remoting_protocol_s3::scoped_protobuf_http_request::ScopedProtobufHttpRequest;
use remoting_signaling_4::signaling_tracker::SignalingTracker;

/// `MessageChannel::DoneCallback`: runs with the status that closed the stream.
pub type DoneCallback = Box<dyn FnOnce(&HttpStatus)>;

/// `MessageChannel::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// The stream is not active.
    Stopped,
    /// `start_receiving_messages()` was called, and no message has arrived yet.
    Starting,
    /// The stream has started. This includes the time when a connection is
    /// being made again.
    Started,
}

/// `base::OneShotTimer`: runs one task after a delay. Starting it again
/// replaces the task that waits.
struct ReconnectTimer {
    queue: TaskQueue,
    pending: Option<TaskId>,
}

impl ReconnectTimer {
    /// `Start()`: replaces any task that waits.
    fn start(&mut self, delay: TimeDelta, task: impl FnOnce() + 'static) {
        self.stop();
        self.pending = Some(self.queue.post_delayed(delay, task));
    }

    /// `Stop()`.
    fn stop(&mut self) {
        if let Some(id) = self.pending.take() {
            self.queue.cancel(id);
        }
    }
}

/// `base::DelayTimer`: runs `task` once `delay` has passed since the last
/// `reset()`. It is cancelled when it is dropped.
struct InactivityTimer {
    queue: TaskQueue,
    delay: TimeDelta,
    task: Rc<dyn Fn()>,
    pending: Option<TaskId>,
}

impl InactivityTimer {
    /// `Reset()`: starts the delay again.
    fn reset(&mut self) {
        if let Some(id) = self.pending.take() {
            self.queue.cancel(id);
        }
        let task = self.task.clone();
        self.pending = Some(self.queue.post_delayed(self.delay, move || task()));
    }
}

impl Drop for InactivityTimer {
    fn drop(&mut self) {
        if let Some(id) = self.pending.take() {
            self.queue.cancel(id);
        }
    }
}

/// The state that the channel and the callbacks of its stream share.
struct Shared {
    strategy: RefCell<Box<dyn MessageChannelStrategy>>,
    queue: TaskQueue,
    inner: RefCell<Inner>,
}

/// The mutable state of the channel. No borrow of it is held while a callback
/// runs, so the callbacks can use it again.
struct Inner {
    receive_messages_stream: Option<Box<ScopedProtobufHttpRequest>>,
    stream_ready_callbacks: VecDeque<Box<dyn FnOnce()>>,
    stream_closed_callbacks: VecDeque<DoneCallback>,
    state: State,
    reconnect_retry_backoff: BackoffEntry<'static>,
    reconnect_retry_timer: ReconnectTimer,
    stream_inactivity_timer: Option<InactivityTimer>,
    signaling_tracker: Option<Rc<RefCell<dyn SignalingTracker>>>,
}

/// `MessageChannel`: opens and keeps the server stream that receives messages.
pub struct MessageChannel {
    shared: Rc<Shared>,
}

impl MessageChannel {
    /// The constructor. `signaling_tracker` may be `None`, as in the C++.
    pub fn new(
        strategy: Box<dyn MessageChannelStrategy>,
        signaling_tracker: Option<Rc<RefCell<dyn SignalingTracker>>>,
        queue: TaskQueue,
    ) -> Self {
        let shared = Rc::new(Shared {
            strategy: RefCell::new(strategy),
            inner: RefCell::new(Inner {
                receive_messages_stream: None,
                stream_ready_callbacks: VecDeque::new(),
                stream_closed_callbacks: VecDeque::new(),
                state: State::Stopped,
                reconnect_retry_backoff: BackoffEntry::with_shared_clock(
                    get_backoff_policy(),
                    Rc::new(queue.clone()),
                ),
                reconnect_retry_timer: ReconnectTimer {
                    queue: queue.clone(),
                    pending: None,
                },
                stream_inactivity_timer: None,
                signaling_tracker,
            }),
            queue,
        });
        let weak = Rc::downgrade(&shared);
        shared
            .strategy
            .borrow_mut()
            .set_on_channel_active(Box::new(move || {
                if let Some(shared) = weak.upgrade() {
                    on_channel_active(&shared);
                }
            }));
        Self { shared }
    }

    /// `StartReceivingMessages()`: `on_ready` runs when the stream starts, and
    /// `on_closed` when it closes. If the stream is already open, `on_ready`
    /// runs at once.
    pub fn start_receiving_messages(&self, on_ready: Box<dyn FnOnce()>, on_closed: DoneCallback) {
        let state = {
            let mut inner = self.shared.inner.borrow_mut();
            inner.stream_closed_callbacks.push_back(on_closed);
            inner.state
        };
        if state == State::Started {
            on_ready();
            return;
        }
        self.shared
            .inner
            .borrow_mut()
            .stream_ready_callbacks
            .push_back(on_ready);
        if state == State::Starting {
            return;
        }
        self.shared.inner.borrow_mut().state = State::Starting;
        retry_start_receiving_messages_with_backoff(&self.shared);
    }

    /// `StopReceivingMessages()`: closes the stream. The callbacks of the
    /// stopped stream do not run.
    pub fn stop_receiving_messages(&self) {
        if self.shared.inner.borrow().state == State::Stopped {
            return;
        }
        // The callbacks are dropped outside the borrow, since dropping a
        // callback can run other code.
        let (ready, closed) = {
            let mut inner = self.shared.inner.borrow_mut();
            (
                std::mem::take(&mut inner.stream_ready_callbacks),
                std::mem::take(&mut inner.stream_closed_callbacks),
            )
        };
        drop(ready);
        drop(closed);
        stop_receiving_messages_internal(&self.shared);
    }

    /// `IsReceivingMessages()`: true while the stream object exists.
    pub fn is_receiving_messages(&self) -> bool {
        self.shared.inner.borrow().receive_messages_stream.is_some()
    }

    /// `GetReconnectRetryBackoffEntryForTesting()`: runs `check` with the
    /// backoff entry of the reconnects.
    pub fn with_reconnect_retry_backoff_for_testing<R>(
        &self,
        check: impl FnOnce(&BackoffEntry<'static>) -> R,
    ) -> R {
        check(&self.shared.inner.borrow().reconnect_retry_backoff)
    }
}

/// `RetryStartReceivingMessagesWithBackoff()`.
fn retry_start_receiving_messages_with_backoff(shared: &Rc<Shared>) {
    let delay = shared
        .inner
        .borrow()
        .reconnect_retry_backoff
        .get_time_until_release();
    let weak = Rc::downgrade(shared);
    let retry = move || {
        if let Some(shared) = weak.upgrade() {
            retry_start_receiving_messages(&shared);
        }
    };
    shared
        .inner
        .borrow_mut()
        .reconnect_retry_timer
        .start(delay, retry);
}

/// `RetryStartReceivingMessages()`.
fn retry_start_receiving_messages(shared: &Rc<Shared>) {
    stop_receiving_messages_internal(shared);
    start_receiving_messages_internal(shared);
}

/// `StartReceivingMessagesInternal()`: makes the stream through the strategy.
fn start_receiving_messages_internal(shared: &Rc<Shared>) {
    {
        let mut inner = shared.inner.borrow_mut();
        debug_assert_eq!(inner.state, State::Stopped);
        inner.state = State::Starting;
    }
    let weak_ready = Rc::downgrade(shared);
    let on_ready: Box<dyn FnOnce()> = Box::new(move || {
        if let Some(shared) = weak_ready.upgrade() {
            on_receive_messages_stream_ready(&shared);
        }
    });
    let weak_closed = Rc::downgrade(shared);
    let on_closed: DoneCallback = Box::new(move |status: &HttpStatus| {
        if let Some(shared) = weak_closed.upgrade() {
            on_receive_messages_stream_closed(&shared, status);
        }
    });
    let stream = shared
        .strategy
        .borrow_mut()
        .create_channel(on_ready, on_closed);
    shared.inner.borrow_mut().receive_messages_stream = Some(stream);
}

/// `StopReceivingMessagesInternal()`.
fn stop_receiving_messages_internal(shared: &Rc<Shared>) {
    let (stream, inactivity_timer) = {
        let mut inner = shared.inner.borrow_mut();
        debug_assert_ne!(inner.state, State::Stopped);
        inner.state = State::Stopped;
        inner.reconnect_retry_timer.stop();
        (
            inner.receive_messages_stream.take(),
            inner.stream_inactivity_timer.take(),
        )
    };
    // The stream and the timer are dropped outside the borrow.
    drop(stream);
    drop(inactivity_timer);
}

/// `OnReceiveMessagesStreamReady()`.
fn on_receive_messages_stream_ready(shared: &Rc<Shared>) {
    let tracker = {
        let mut inner = shared.inner.borrow_mut();
        debug_assert_eq!(inner.state, State::Starting);
        inner.state = State::Started;
        inner.signaling_tracker.clone()
    };
    if let Some(tracker) = tracker {
        tracker.borrow_mut().on_signaling_active();
    }
    run_stream_ready_callbacks(shared);
    begin_stream_timers(shared);
}

/// `OnReceiveMessagesStreamClosed()`.
fn on_receive_messages_stream_closed(shared: &Rc<Shared>, status: &HttpStatus) {
    if shared.inner.borrow().state == State::Stopped {
        // The caller closed the stream earlier.
        return;
    }
    if status.ok() {
        // The server closed the stream. This is not an error, so the stream
        // restarts without backoff.
        shared.inner.borrow_mut().reconnect_retry_backoff.reset();
        retry_start_receiving_messages(shared);
        return;
    }

    shared
        .inner
        .borrow_mut()
        .reconnect_retry_backoff
        .inform_of_request(false);
    let error_code = status.error_code();
    if error_code == Code::ABORTED
        || error_code == Code::UNAVAILABLE
        || error_code == Code::NETWORK_ERROR
    {
        // These are soft connection errors that are retried. Other errors are
        // not.
        retry_start_receiving_messages_with_backoff(shared);
        return;
    }

    let ready = std::mem::take(&mut shared.inner.borrow_mut().stream_ready_callbacks);
    drop(ready);
    stop_receiving_messages_internal(shared);
    run_stream_closed_callbacks(shared, status);
}

/// `RunStreamReadyCallbacks()`. The callbacks are taken out first, so that
/// `start_receiving_messages()` can be called from one of them.
fn run_stream_ready_callbacks(shared: &Rc<Shared>) {
    let callbacks = std::mem::take(&mut shared.inner.borrow_mut().stream_ready_callbacks);
    for callback in callbacks {
        callback();
    }
}

/// `RunStreamClosedCallbacks()`, which is reentrant in the same way.
fn run_stream_closed_callbacks(shared: &Rc<Shared>, status: &HttpStatus) {
    let callbacks = std::mem::take(&mut shared.inner.borrow_mut().stream_closed_callbacks);
    for callback in callbacks {
        callback(status);
    }
}

/// `BeginStreamTimers()`: resets the backoff, and starts the inactivity timer
/// with the timeout of the strategy.
fn begin_stream_timers(shared: &Rc<Shared>) {
    shared.inner.borrow_mut().reconnect_retry_backoff.reset();
    let delay = shared.strategy.borrow().get_inactivity_timeout();
    let weak = Rc::downgrade(shared);
    let task: Rc<dyn Fn()> = Rc::new(move || {
        if let Some(shared) = weak.upgrade() {
            on_inactivity_timeout(&shared);
        }
    });
    let mut timer = InactivityTimer {
        queue: shared.queue.clone(),
        delay,
        task,
        pending: None,
    };
    timer.reset();
    shared.inner.borrow_mut().stream_inactivity_timer = Some(timer);
}

/// `OnInactivityTimeout()`: the server has been silent for too long.
fn on_inactivity_timeout(shared: &Rc<Shared>) {
    eprintln!("Timed out waiting for message from server.");
    shared
        .inner
        .borrow_mut()
        .reconnect_retry_backoff
        .inform_of_request(false);
    retry_start_receiving_messages_with_backoff(shared);
}

/// `OnChannelActive()`: the stream is alive, so the inactivity timer restarts.
fn on_channel_active(shared: &Rc<Shared>) {
    let tracker = {
        let mut inner = shared.inner.borrow_mut();
        if let Some(timer) = inner.stream_inactivity_timer.as_mut() {
            timer.reset();
        }
        inner.signaling_tracker.clone()
    };
    if let Some(tracker) = tracker {
        tracker.borrow_mut().on_signaling_active();
    }
}
