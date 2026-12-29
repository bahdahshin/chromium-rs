// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_response_body_drainer.{h,cc}`.
//!
//! A drainer reads the rest of a response body, so that the connection can be
//! reused. It gives up after a timeout, or when the body is too big.
//!
//! The stream, the timer and the session are traits here: [`HttpStream`],
//! [`OneShotTimer`] and [`ResponseDrainerOwner`]. The read buffer of the C++
//! code is not kept, because the drainer never reads the bytes. The read asks
//! for the number of bytes it wants.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};

use chromium_base::time::TimeDelta;
use net_base_s2::net_error_list::{
    ERR_CONNECTION_CLOSED, ERR_IO_PENDING, ERR_RESPONSE_BODY_TOO_BIG_TO_DRAIN, ERR_TIMED_OUT, OK,
};

/// `HttpStream`: the part of the response stream that the drainer uses.
pub trait HttpStream {
    /// `ReadResponseBody(buf, buf_len, callback)`. Returns the number of bytes
    /// read, a negative error, or `ERR_IO_PENDING`. For `ERR_IO_PENDING`, the
    /// stream calls `callback` with the result later, and never calls it
    /// during this call.
    fn read_response_body(&mut self, buf_len: usize, callback: Box<dyn FnOnce(i32)>) -> i32;

    /// `IsResponseBodyComplete()`.
    fn is_response_body_complete(&self) -> bool;

    /// `CanReuseConnection()`.
    fn can_reuse_connection(&self) -> bool;

    /// `Close(not_reusable)`. The C++ name of the flag is `not_reusable`,
    /// which is true when the connection must not be kept alive.
    fn close(&mut self, not_reusable: bool);
}

/// A timer that runs a task once, after a delay, unless it is stopped.
pub trait OneShotTimer {
    /// `Start(FROM_HERE, delay, task)`. Starting again replaces the task.
    fn start(&mut self, delay: TimeDelta, task: Box<dyn FnOnce()>);

    /// `Stop()`.
    fn stop(&mut self);
}

/// The session that owns the drainers: `HttpNetworkSession::RemoveResponseDrainer`.
pub trait ResponseDrainerOwner {
    /// Removes the drainer with `drainer_id`. The owner drops the drainer, which
    /// is not used again by the drainer after this call.
    fn remove_response_drainer(&self, drainer_id: u64);
}

/// `HttpResponseBodyDrainer::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    DrainResponseBody,
    DrainResponseBodyComplete,
    None,
}

/// The state of a drainer, shared with the callbacks it gives to the stream
/// and the timer.
struct DrainerState {
    id: u64,
    stream: Box<dyn HttpStream>,
    next_state: State,
    total_read: i32,
    timer: Box<dyn OneShotTimer>,
    session: Option<Rc<dyn ResponseDrainerOwner>>,
}

type Shared = Rc<RefCell<DrainerState>>;

/// `HttpResponseBodyDrainer`. A handle: clones refer to the same drainer.
#[derive(Clone)]
pub struct HttpResponseBodyDrainer {
    inner: Shared,
}

/// The ids of the drainers, unique in the process.
static NEXT_DRAINER_ID: AtomicU64 = AtomicU64::new(1);

impl HttpResponseBodyDrainer {
    /// `kDrainBodyBufferSize`.
    pub const DRAIN_BODY_BUFFER_SIZE: i32 = 16384;

    /// `kTimeoutInSeconds`.
    pub const TIMEOUT_IN_SECONDS: i64 = 5;

    /// `HttpResponseBodyDrainer(HttpStream*)`. The drainer owns the stream.
    pub fn new(stream: Box<dyn HttpStream>, timer: Box<dyn OneShotTimer>) -> Self {
        let id = NEXT_DRAINER_ID.fetch_add(1, Ordering::Relaxed);
        Self {
            inner: Rc::new(RefCell::new(DrainerState {
                id,
                stream,
                next_state: State::None,
                total_read: 0,
                timer,
                session: None,
            })),
        }
    }

    /// The id that [`ResponseDrainerOwner::remove_response_drainer`] receives.
    pub fn id(&self) -> u64 {
        self.inner.borrow().id
    }

    /// `Start(session)`: reads the body. The drainer finishes now, or when the
    /// reads complete, or when the timeout fires.
    pub fn start(&self, session: Rc<dyn ResponseDrainerOwner>) {
        let inner = Rc::clone(&self.inner);
        {
            let mut state = inner.borrow_mut();
            state.session = Some(session);
            state.next_state = State::DrainResponseBody;
        }
        let rv = do_loop(&inner, OK);
        if rv == ERR_IO_PENDING {
            let weak = Rc::downgrade(&inner);
            let task: Box<dyn FnOnce()> = Box::new(move || {
                if let Some(inner) = weak.upgrade() {
                    on_timer_fired(&inner);
                }
            });
            let delay = TimeDelta::from_secs(Self::TIMEOUT_IN_SECONDS);
            inner.borrow_mut().timer.start(delay, task);
            return;
        }
        finish(&inner, rv);
    }
}

/// `DoLoop()`: runs the states until one is pending, or there is no next state.
fn do_loop(inner: &Shared, result: i32) -> i32 {
    let mut rv = result;
    loop {
        let state = {
            let mut s = inner.borrow_mut();
            let state = s.next_state;
            s.next_state = State::None;
            state
        };
        match state {
            State::DrainResponseBody => {
                debug_assert_eq!(OK, rv);
                rv = do_drain_response_body(inner);
            }
            State::DrainResponseBodyComplete => {
                rv = do_drain_response_body_complete(inner, rv);
            }
            // NOTREACHED in the C++: nothing is done.
            State::None => {}
        }
        let next = inner.borrow().next_state;
        if rv != ERR_IO_PENDING && next != State::None {
            continue;
        }
        break;
    }
    rv
}

/// `DoDrainResponseBody()`: reads the rest of the buffer.
fn do_drain_response_body(inner: &Shared) -> i32 {
    let weak: Weak<RefCell<DrainerState>> = Rc::downgrade(inner);
    let callback: Box<dyn FnOnce(i32)> = Box::new(move |result| {
        if let Some(inner) = weak.upgrade() {
            // `OnIOComplete`.
            on_io_complete(&inner, result);
        }
    });
    let mut s = inner.borrow_mut();
    s.next_state = State::DrainResponseBodyComplete;
    let wanted = usize::try_from(buffer_left(s.total_read)).unwrap_or(0);
    s.stream.read_response_body(wanted, callback)
}

/// `kDrainBodyBufferSize - total_read_`: the bytes that are still wanted.
fn buffer_left(total_read: i32) -> i32 {
    HttpResponseBodyDrainer::DRAIN_BODY_BUFFER_SIZE - total_read
}

/// `DoDrainResponseBodyComplete()`: handles the result of a read.
fn do_drain_response_body_complete(inner: &Shared, result: i32) -> i32 {
    debug_assert_ne!(ERR_IO_PENDING, result);
    if result < 0 {
        return result;
    }
    let mut s = inner.borrow_mut();
    s.total_read = s.total_read.saturating_add(result);
    if s.stream.is_response_body_complete() {
        return OK;
    }
    debug_assert!(s.total_read <= HttpResponseBodyDrainer::DRAIN_BODY_BUFFER_SIZE);
    if s.total_read >= HttpResponseBodyDrainer::DRAIN_BODY_BUFFER_SIZE {
        return ERR_RESPONSE_BODY_TOO_BIG_TO_DRAIN;
    }
    if result == 0 {
        return ERR_CONNECTION_CLOSED;
    }
    s.next_state = State::DrainResponseBody;
    OK
}

/// `OnIOComplete()`: continues after a read. The drainer finishes when the
/// result is not pending.
fn on_io_complete(inner: &Shared, result: i32) {
    let rv = do_loop(inner, result);
    if rv != ERR_IO_PENDING {
        inner.borrow_mut().timer.stop();
        finish(inner, rv);
    }
}

/// `OnTimerFired()`: the timeout gives up on the body.
fn on_timer_fired(inner: &Shared) {
    finish(inner, ERR_TIMED_OUT);
}

/// `Finish()`: closes the stream, and tells the session to drop the drainer.
fn finish(inner: &Shared, result: i32) {
    debug_assert_ne!(ERR_IO_PENDING, result);
    let (id, session) = {
        let mut s = inner.borrow_mut();
        if result < 0 || !s.stream.can_reuse_connection() {
            // No keep-alive.
            s.stream.close(true);
        } else {
            debug_assert_eq!(OK, result);
            s.stream.close(false);
        }
        (s.id, s.session.clone())
    };
    // The session may drop the drainer, so the borrow ends first.
    if let Some(session) = session {
        session.remove_response_drainer(id);
    }
}
