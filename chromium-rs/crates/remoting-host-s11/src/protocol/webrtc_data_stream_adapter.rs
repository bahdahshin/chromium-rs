// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/webrtc_data_stream_adapter.h` and `.cc`.
//!
//! The WebRTC library is not in any crate, so the part of
//! `webrtc::DataChannelInterface` that the adapter uses is declared here as
//! [`DataChannelInterface`], with its observer and its data buffer. The C++
//! posts tasks to the current sequence. Here the caller passes the
//! `TaskQueue` that those tasks run on.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use remoting_base_s2::protocol::message_pipe::{MessageLite, MessagePipe, MessagePipeEventHandler};
use remoting_base_s4::compound_buffer::CompoundBuffer;

/// `webrtc::DataChannelInterface::DataState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataState {
    Connecting,
    Open,
    Closing,
    Closed,
}

/// `webrtc::DataBuffer`: the bytes of one message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataBuffer {
    pub data: Vec<u8>,
    pub binary: bool,
}

/// `webrtc::DataChannelObserver`.
pub trait DataChannelObserver {
    fn on_state_change(&self);
    fn on_message(&self, buffer: &DataBuffer);
    fn on_buffered_amount_change(&self, previous_amount: u64);
    fn is_ok_to_call_on_the_network_thread(&self) -> bool;
}

/// The parts of `webrtc::DataChannelInterface` that the adapter uses. The
/// channel calls its observers synchronously, in the middle of `send()` and
/// `close()`, so the adapter does not hold a borrow of its own state across a
/// call to the channel.
pub trait DataChannelInterface {
    /// `label()`: the name of the channel.
    fn label(&self) -> String;
    /// `state()`.
    fn state(&self) -> DataState;
    /// `RegisterObserver()`. The channel does not keep the observer alive.
    fn register_observer(&self, observer: Weak<dyn DataChannelObserver>);
    /// `UnregisterObserver()`.
    fn unregister_observer(&self);
    /// `Close()`.
    fn close(&self);
    /// `buffered_amount()`: the number of bytes that are queued in the channel.
    fn buffered_amount(&self) -> u64;
    /// `Send()`. Returns false if the message could not be sent.
    fn send(&self, buffer: DataBuffer) -> bool;
}

/// The state of the adapter that the callbacks share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConnectionState {
    Connecting,
    Open,
    Closed,
}

/// A message that waits to be sent, with the callback that runs after it has
/// been sent. `PendingMessage` in C++.
struct PendingMessage {
    buffer: DataBuffer,
    done_callback: Box<dyn FnOnce()>,
}

struct State {
    task_queue: TaskQueue,
    channel: Rc<dyn DataChannelInterface>,
    // `event_handler_` in C++. It is `None` until `start()` is called. The
    // pipe does not keep the handler alive.
    event_handler: Option<Weak<dyn MessagePipeEventHandler<CompoundBuffer>>>,
    state: ConnectionState,
    // Queue for unhandled incoming messages.
    pending_incoming_messages: VecDeque<Box<CompoundBuffer>>,
    // The data and done callbacks for queued but not yet sent messages.
    pending_outgoing_messages: VecDeque<PendingMessage>,
    // `pending_open_callback_` in C++, which is "invoke the open event". It is
    // kept as a flag, since the callback only needs the adapter's weak pointer.
    pending_open_callback: bool,
}

/// The observer that the channel calls. It holds a `Weak` to the state, as the
/// C++ observer is the adapter, which may be destroyed first.
struct ChannelObserver {
    state: Weak<RefCell<State>>,
}

impl DataChannelObserver for ChannelObserver {
    fn on_state_change(&self) {
        if let Some(state) = self.state.upgrade() {
            on_state_change(&state);
        }
    }

    fn on_message(&self, buffer: &DataBuffer) {
        if let Some(state) = self.state.upgrade() {
            let mut compound = Box::new(CompoundBuffer::new());
            compound.append_copy_of(&buffer.data);
            compound.lock();
            state
                .borrow_mut()
                .pending_incoming_messages
                .push_back(compound);
            handle_incoming_messages(&state);
        }
    }

    fn on_buffered_amount_change(&self, _previous_amount: u64) {
        // WebRTC doesn't support sending from observer callbacks, so post a task
        // to let the stack unwind.
        if let Some(state) = self.state.upgrade() {
            let weak = Rc::downgrade(&state);
            post_task(&state, move || {
                if let Some(state) = weak.upgrade() {
                    send_messages_if_ready(&state);
                }
            });
        }
    }

    fn is_ok_to_call_on_the_network_thread(&self) -> bool {
        true
    }
}

/// Sends and receives messages over a WebRTC data channel.
pub struct WebrtcDataStreamAdapter {
    state: Rc<RefCell<State>>,
    // Kept alive here: the channel holds only a `Weak` to it.
    _observer: Rc<ChannelObserver>,
}

impl WebrtcDataStreamAdapter {
    /// `channel` is the data channel. The adapter's posted tasks run on
    /// `task_queue`.
    pub fn new(channel: Rc<dyn DataChannelInterface>, task_queue: TaskQueue) -> Self {
        let state = Rc::new(RefCell::new(State {
            task_queue,
            channel: channel.clone(),
            event_handler: None,
            state: ConnectionState::Connecting,
            pending_incoming_messages: VecDeque::new(),
            pending_outgoing_messages: VecDeque::new(),
            pending_open_callback: false,
        }));
        let observer = Rc::new(ChannelObserver {
            state: Rc::downgrade(&state),
        });
        let observer_dyn: Rc<dyn DataChannelObserver> = observer.clone();
        channel.register_observer(Rc::downgrade(&observer_dyn));
        let adapter = Self {
            state,
            _observer: observer,
        };
        if channel.state() != DataState::Connecting {
            on_state_change(&adapter.state);
        }
        adapter
    }

    /// The label of the data channel.
    pub fn name(&self) -> String {
        let channel = self.state.borrow().channel.clone();
        channel.label()
    }
}

impl Drop for WebrtcDataStreamAdapter {
    fn drop(&mut self) {
        let channel = self.state.borrow().channel.clone();
        channel.unregister_observer();
        channel.close();
        // Destroy the channel asynchronously, as it may be on the stack.
        let task_queue = self.state.borrow().task_queue.clone();
        let _ = task_queue.post(move || drop(channel));
    }
}

impl MessagePipe<CompoundBuffer> for WebrtcDataStreamAdapter {
    fn start(&mut self, event_handler: Weak<dyn MessagePipeEventHandler<CompoundBuffer>>) {
        let closed = {
            let mut state = self.state.borrow_mut();
            debug_assert!(state.event_handler.is_none());
            state.event_handler = Some(event_handler);
            state.state == ConnectionState::Closed
        };

        if closed {
            // If the channel closed before start(), notify the handler so it can
            // clean up, and skip delivering open or incoming-message events on a
            // closed pipe.
            post_invoke_closed(&self.state);
            return;
        }

        let post_open = {
            let mut state = self.state.borrow_mut();
            std::mem::replace(&mut state.pending_open_callback, false)
        };
        if post_open {
            post_invoke_open(&self.state);
        }
        handle_incoming_messages(&self.state);
    }

    fn send(&mut self, message: &dyn MessageLite, done: Box<dyn FnOnce()>) {
        let mut data = Vec::new();
        message.serialize_to(&mut data);
        self.state
            .borrow_mut()
            .pending_outgoing_messages
            .push_back(PendingMessage {
                buffer: DataBuffer { data, binary: true },
                done_callback: done,
            });
        send_messages_if_ready(&self.state);
    }
}

/// Posts `task` to the queue of the adapter.
fn post_task(state: &Rc<RefCell<State>>, task: impl FnOnce() + 'static) {
    let queue = state.borrow().task_queue.clone();
    let _ = queue.post(task);
}

fn event_handler(
    state: &Rc<RefCell<State>>,
) -> Option<Rc<dyn MessagePipeEventHandler<CompoundBuffer>>> {
    state
        .borrow()
        .event_handler
        .as_ref()
        .and_then(Weak::upgrade)
}

fn post_invoke_open(state: &Rc<RefCell<State>>) {
    let weak = Rc::downgrade(state);
    post_task(state, move || {
        if let Some(state) = weak.upgrade() {
            invoke_open_event(&state);
        }
    });
}

fn post_invoke_closed(state: &Rc<RefCell<State>>) {
    let weak = Rc::downgrade(state);
    post_task(state, move || {
        if let Some(state) = weak.upgrade() {
            invoke_closed_event(&state);
        }
    });
}

fn invoke_open_event(state: &Rc<RefCell<State>>) {
    if let Some(handler) = event_handler(state) {
        handler.on_message_pipe_open();
    }
}

fn invoke_closed_event(state: &Rc<RefCell<State>>) {
    if let Some(handler) = event_handler(state) {
        handler.on_message_pipe_closed();
    }
}

fn invoke_message_event(state: &Rc<RefCell<State>>, buffer: Box<CompoundBuffer>) {
    if let Some(handler) = event_handler(state) {
        handler.on_message_received(buffer);
    }
}

/// Handles a change of the channel state.
fn on_state_change(state: &Rc<RefCell<State>>) {
    let channel = state.borrow().channel.clone();
    match channel.state() {
        DataState::Open => {
            let post_now = {
                let mut inner = state.borrow_mut();
                debug_assert!(inner.state == ConnectionState::Connecting);
                inner.state = ConnectionState::Open;
                // There appears to be a race between start() and the open event
                // (crbug.com/1454494). The open event is posted now if a handler
                // is set, and otherwise when start() is called.
                if inner.event_handler.is_some() {
                    inner.pending_open_callback = false;
                    true
                } else {
                    inner.pending_open_callback = true;
                    false
                }
            };
            if post_now {
                post_invoke_open(state);
            }
            handle_incoming_messages(state);
        }
        DataState::Closing | DataState::Closed => {
            let notify = {
                let mut inner = state.borrow_mut();
                if inner.state == ConnectionState::Closed {
                    false
                } else {
                    inner.state = ConnectionState::Closed;
                    inner.pending_open_callback = false;
                    inner.event_handler.is_some()
                }
            };
            if notify {
                post_invoke_closed(state);
            }
        }
        DataState::Connecting => {}
    }
}

/// Delivers the incoming messages while the pipe is open and has a handler.
fn handle_incoming_messages(state: &Rc<RefCell<State>>) {
    loop {
        let buffer = {
            let mut inner = state.borrow_mut();
            if inner.state != ConnectionState::Open || inner.event_handler.is_none() {
                return;
            }
            match inner.pending_incoming_messages.pop_front() {
                Some(buffer) => buffer,
                None => return,
            }
        };
        let weak = Rc::downgrade(state);
        post_task(state, move || {
            if let Some(state) = weak.upgrade() {
                invoke_message_event(&state, buffer);
            }
        });
    }
}

/// Sends the queued messages while the channel is open and its buffer is empty.
fn send_messages_if_ready(state: &Rc<RefCell<State>>) {
    // Send messages to the data channel until it has to add one to its own
    // queue. This keeps the lower-level buffers full, while the done callbacks
    // run as close to the send as possible.
    loop {
        // The channel is called without a borrow of `state`, since the channel
        // may call back into the observer.
        let channel = {
            let inner = state.borrow();
            if inner.state != ConnectionState::Open {
                return;
            }
            inner.channel.clone()
        };
        if channel.buffered_amount() != 0 {
            return;
        }
        let queued = state.borrow_mut().pending_outgoing_messages.pop_front();
        let Some(message) = queued else {
            return;
        };
        let PendingMessage {
            buffer,
            done_callback,
        } = message;
        if !channel.send(buffer) {
            // The C++ logs an error here.
            channel.close();
            return;
        }
        // The callback runs asynchronously, to avoid nested calls to send().
        post_task(state, done_callback);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// A channel that records what is sent, and that the test drives.
    struct FakeChannel {
        state: Cell<DataState>,
        buffered: Cell<u64>,
        sent: RefCell<Vec<DataBuffer>>,
        observer: RefCell<Option<Weak<dyn DataChannelObserver>>>,
    }

    impl FakeChannel {
        fn new(state: DataState) -> Rc<Self> {
            Rc::new(Self {
                state: Cell::new(state),
                buffered: Cell::new(0),
                sent: RefCell::new(Vec::new()),
                observer: RefCell::new(None),
            })
        }

        fn observer(&self) -> Option<Rc<dyn DataChannelObserver>> {
            self.observer.borrow().as_ref().and_then(Weak::upgrade)
        }
    }

    impl DataChannelInterface for FakeChannel {
        fn label(&self) -> String {
            "fake".to_string()
        }
        fn state(&self) -> DataState {
            self.state.get()
        }
        fn register_observer(&self, observer: Weak<dyn DataChannelObserver>) {
            *self.observer.borrow_mut() = Some(observer);
        }
        fn unregister_observer(&self) {
            *self.observer.borrow_mut() = None;
        }
        fn close(&self) {
            self.state.set(DataState::Closed);
            if let Some(observer) = self.observer() {
                observer.on_state_change();
            }
        }
        fn buffered_amount(&self) -> u64 {
            self.buffered.get()
        }
        fn send(&self, buffer: DataBuffer) -> bool {
            self.sent.borrow_mut().push(buffer);
            true
        }
    }

    struct Message(Vec<u8>);

    impl MessageLite for Message {
        fn serialize_to(&self, out: &mut Vec<u8>) {
            out.extend_from_slice(&self.0);
        }
    }

    #[derive(Default)]
    struct Handler {
        events: RefCell<Vec<&'static str>>,
    }

    impl MessagePipeEventHandler<CompoundBuffer> for Handler {
        fn on_message_pipe_open(&self) {
            self.events.borrow_mut().push("open");
        }
        fn on_message_received(&self, _message: Box<CompoundBuffer>) {
            self.events.borrow_mut().push("message");
        }
        fn on_message_pipe_closed(&self) {
            self.events.borrow_mut().push("closed");
        }
    }

    fn start(adapter: &mut WebrtcDataStreamAdapter, handler: &Rc<Handler>) {
        let handler_dyn: Rc<dyn MessagePipeEventHandler<CompoundBuffer>> = handler.clone();
        adapter.start(Rc::downgrade(&handler_dyn));
        // The handler must outlive the adapter in these tests.
        std::mem::forget(handler_dyn);
    }

    #[test]
    fn open_event_is_posted_when_started() {
        let queue = TaskQueue::default();
        let channel = FakeChannel::new(DataState::Open);
        let mut adapter = WebrtcDataStreamAdapter::new(channel.clone(), queue.clone());
        let handler = Rc::new(Handler::default());
        start(&mut adapter, &handler);
        queue.run_until_idle();
        assert_eq!(*handler.events.borrow(), ["open"]);
    }

    #[test]
    fn closed_before_start_posts_closed_event() {
        let queue = TaskQueue::default();
        let channel = FakeChannel::new(DataState::Closed);
        let mut adapter = WebrtcDataStreamAdapter::new(channel.clone(), queue.clone());
        let handler = Rc::new(Handler::default());
        start(&mut adapter, &handler);
        queue.run_until_idle();
        assert_eq!(*handler.events.borrow(), ["closed"]);
    }

    #[test]
    fn send_writes_the_serialized_message_and_runs_done() {
        let queue = TaskQueue::default();
        let channel = FakeChannel::new(DataState::Open);
        let mut adapter = WebrtcDataStreamAdapter::new(channel.clone(), queue.clone());
        let handler = Rc::new(Handler::default());
        start(&mut adapter, &handler);
        let done = Rc::new(Cell::new(false));
        let done_for_callback = done.clone();
        adapter.send(
            &Message(vec![1, 2, 3]),
            Box::new(move || done_for_callback.set(true)),
        );
        assert_eq!(
            *channel.sent.borrow(),
            [DataBuffer {
                data: vec![1, 2, 3],
                binary: true
            }]
        );
        assert!(!done.get());
        queue.run_until_idle();
        assert!(done.get());
    }
}
