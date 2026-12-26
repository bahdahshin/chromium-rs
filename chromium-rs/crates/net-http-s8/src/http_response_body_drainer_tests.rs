// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_response_body_drainer_unittest.cc`.
//!
//! The C++ tests post the reads of the mock stream and wait with a run loop.
//! Here the test runs the pending read with [`MockState::run_pending_read`],
//! and fires the timer by hand.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use net_base_s2::net_error_list::{ERR_IO_PENDING, ERR_UNEXPECTED};

use crate::http_response_body_drainer::{
    HttpResponseBodyDrainer, HttpStream, OneShotTimer, ResponseDrainerOwner,
};

const MAGIC_CHUNK_SIZE: usize = 1024;

const _: () = assert!(
    (HttpResponseBodyDrainer::DRAIN_BODY_BUFFER_SIZE as usize).is_multiple_of(MAGIC_CHUNK_SIZE),
    "chunk size needs to divide evenly into buffer size"
);

/// A read that waits for the test: its buffer length and its callback.
type PendingRead = (usize, Box<dyn FnOnce(i32)>);

/// The task of the timer.
type TimerTask = Box<dyn FnOnce()>;

/// The state of the mock stream, shared with the test.
#[derive(Default)]
struct MockState {
    num_chunks: i32,
    is_sync: bool,
    is_last_chunk_zero_size: bool,
    stall_reads_forever: bool,
    is_complete: bool,
    can_reuse_connection: bool,
    /// The read that is waiting for the test to complete it.
    pending_read: Option<PendingRead>,
    /// `result_waiter_`: the `not_reusable` of the close, once it happened.
    closed: Option<bool>,
}

impl MockState {
    fn new() -> Self {
        Self {
            can_reuse_connection: true,
            ..Self::default()
        }
    }

    /// `ReadResponseBodyImpl()`.
    fn read_impl(&mut self, buf_len: usize) -> i32 {
        let result = if self.is_last_chunk_zero_size && self.num_chunks == 1 {
            0
        } else {
            i32::try_from(buf_len.min(MAGIC_CHUNK_SIZE)).unwrap_or(0)
        };
        self.num_chunks -= 1;
        if self.num_chunks == 0 {
            self.is_complete = true;
        }
        result
    }

    /// `CompleteRead()`: completes the pending read with its result. The
    /// callback runs after the borrow of the state ends, so that it can use
    /// the stream. Returns false if no read was pending.
    fn run_pending_read(state: &Rc<RefCell<MockState>>) -> bool {
        let pending = state.borrow_mut().pending_read.take();
        let Some((buf_len, callback)) = pending else {
            return false;
        };
        let result = state.borrow_mut().read_impl(buf_len);
        callback(result);
        true
    }
}

/// The mock stream. The C++ `MockHttpStream`.
struct MockHttpStream {
    state: Rc<RefCell<MockState>>,
}

impl HttpStream for MockHttpStream {
    fn read_response_body(&mut self, buf_len: usize, callback: Box<dyn FnOnce(i32)>) -> i32 {
        let mut state = self.state.borrow_mut();
        if state.stall_reads_forever {
            return ERR_IO_PENDING;
        }
        if state.is_complete {
            return ERR_UNEXPECTED;
        }
        if !state.is_sync {
            state.pending_read = Some((buf_len, callback));
            return ERR_IO_PENDING;
        }
        state.read_impl(buf_len)
    }

    fn is_response_body_complete(&self) -> bool {
        self.state.borrow().is_complete
    }

    fn can_reuse_connection(&self) -> bool {
        self.state.borrow().can_reuse_connection
    }

    fn close(&mut self, not_reusable: bool) {
        let mut state = self.state.borrow_mut();
        assert!(state.closed.is_none(), "closed twice");
        state.closed = Some(not_reusable);
    }
}

/// The timer of the tests. The test fires it with [`FakeTimer::fire`].
#[derive(Clone, Default)]
struct FakeTimer {
    started_with: Rc<Cell<Option<TimeDelta>>>,
    task: Rc<RefCell<Option<TimerTask>>>,
}

impl OneShotTimer for FakeTimer {
    fn start(&mut self, delay: TimeDelta, task: Box<dyn FnOnce()>) {
        self.started_with.set(Some(delay));
        *self.task.borrow_mut() = Some(task);
    }

    fn stop(&mut self) {
        *self.task.borrow_mut() = None;
    }
}

impl FakeTimer {
    /// Runs the task if the timer is running. Returns false if it is not.
    fn fire(&self) -> bool {
        let task = self.task.borrow_mut().take();
        match task {
            Some(task) => {
                task();
                true
            }
            None => false,
        }
    }
}

/// The session of the tests. It owns the drainers, as `HttpNetworkSession` does.
#[derive(Default)]
struct FakeSession {
    drainers: RefCell<HashMap<u64, HttpResponseBodyDrainer>>,
}

impl ResponseDrainerOwner for FakeSession {
    fn remove_response_drainer(&self, drainer_id: u64) {
        let drainer = self.drainers.borrow_mut().remove(&drainer_id);
        drop(drainer);
    }
}

impl FakeSession {
    /// `StartResponseDrainer()`.
    fn start_response_drainer(self: &Rc<Self>, drainer: HttpResponseBodyDrainer) {
        let id = drainer.id();
        self.drainers.borrow_mut().insert(id, drainer);
        let handle = self.drainers.borrow().get(&id).cloned();
        if let Some(handle) = handle {
            let owner: Rc<dyn ResponseDrainerOwner> =
                Rc::clone(self) as Rc<dyn ResponseDrainerOwner>;
            handle.start(owner);
        }
    }
}

struct Test {
    state: Rc<RefCell<MockState>>,
    timer: FakeTimer,
    session: Rc<FakeSession>,
    drainer: HttpResponseBodyDrainer,
}

impl Test {
    fn new() -> Self {
        let state = Rc::new(RefCell::new(MockState::new()));
        let timer = FakeTimer::default();
        let stream = MockHttpStream {
            state: Rc::clone(&state),
        };
        let drainer = HttpResponseBodyDrainer::new(Box::new(stream), Box::new(timer.clone()));
        Self {
            state,
            timer,
            session: Rc::new(FakeSession::default()),
            drainer,
        }
    }

    /// `StartResponseDrainer()` with the drainer of the test.
    fn start(&self) {
        self.session.start_response_drainer(self.drainer.clone());
    }

    /// `WaitForResult()`: runs the pending reads, and fires the timer when no
    /// read can run. Returns the `not_reusable` of the close.
    fn wait_for_result(&self) -> bool {
        loop {
            if let Some(not_reusable) = self.state.borrow().closed {
                return not_reusable;
            }
            if MockState::run_pending_read(&self.state) {
                continue;
            }
            if self.timer.fire() {
                continue;
            }
            panic!("the drainer did not finish");
        }
    }

    fn set_num_chunks(&self, num_chunks: i32) {
        self.state.borrow_mut().num_chunks = num_chunks;
    }

    fn set_sync(&self) {
        self.state.borrow_mut().is_sync = true;
    }

    fn set_is_last_chunk_zero_size(&self) {
        self.state.borrow_mut().is_last_chunk_zero_size = true;
    }

    fn set_stall_reads_forever(&self) {
        self.state.borrow_mut().stall_reads_forever = true;
    }

    fn set_can_reuse_connection(&self, can_reuse_connection: bool) {
        self.state.borrow_mut().can_reuse_connection = can_reuse_connection;
    }
}

/// `DrainBodySyncSingleOK`.
#[test]
fn drain_body_sync_single_ok() {
    let t = Test::new();
    t.set_num_chunks(1);
    t.set_sync();
    t.start();
    assert!(!t.wait_for_result());
}

/// `DrainBodySyncOK`.
#[test]
fn drain_body_sync_ok() {
    let t = Test::new();
    t.set_num_chunks(3);
    t.set_sync();
    t.start();
    assert!(!t.wait_for_result());
}

/// `DrainBodyAsyncOK`.
#[test]
fn drain_body_async_ok() {
    let t = Test::new();
    t.set_num_chunks(3);
    t.start();
    assert!(!t.wait_for_result());
}

/// `DrainBodyAsyncEmptyChunk`.
#[test]
fn drain_body_async_empty_chunk() {
    let t = Test::new();
    t.set_num_chunks(4);
    t.set_is_last_chunk_zero_size();
    t.start();
    assert!(!t.wait_for_result());
}

/// `DrainBodySyncEmptyChunk`.
#[test]
fn drain_body_sync_empty_chunk() {
    let t = Test::new();
    t.set_num_chunks(4);
    t.set_sync();
    t.set_is_last_chunk_zero_size();
    t.start();
    assert!(!t.wait_for_result());
}

/// `DrainBodySizeEqualsDrainBuffer`.
#[test]
fn drain_body_size_equals_drain_buffer() {
    let t = Test::new();
    t.set_num_chunks(HttpResponseBodyDrainer::DRAIN_BODY_BUFFER_SIZE / MAGIC_CHUNK_SIZE as i32);
    t.start();
    assert!(!t.wait_for_result());
}

/// `DrainBodyTimeOut`: the reads stall, and the timer finishes the drainer.
#[test]
fn drain_body_time_out() {
    let t = Test::new();
    t.set_num_chunks(2);
    t.set_stall_reads_forever();
    t.start();
    assert_eq!(
        Some(TimeDelta::from_secs(
            HttpResponseBodyDrainer::TIMEOUT_IN_SECONDS
        )),
        t.timer.started_with.get()
    );
    assert!(t.wait_for_result());
}

/// `CancelledBySession`: nothing finishes the drainer, and it is not closed.
#[test]
fn cancelled_by_session() {
    let t = Test::new();
    t.set_num_chunks(2);
    t.set_stall_reads_forever();
    t.start();
    assert!(t.state.borrow().closed.is_none());
}

/// `DrainBodyTooLarge`: one chunk more than the buffer holds.
#[test]
fn drain_body_too_large() {
    let t = Test::new();
    let too_many_chunks =
        HttpResponseBodyDrainer::DRAIN_BODY_BUFFER_SIZE / MAGIC_CHUNK_SIZE as i32 + 1;
    t.set_num_chunks(too_many_chunks);
    t.start();
    assert!(t.wait_for_result());
}

/// `DrainBodyCantReuse`: the connection is closed even though the body is read.
#[test]
fn drain_body_cant_reuse() {
    let t = Test::new();
    t.set_num_chunks(1);
    t.set_can_reuse_connection(false);
    t.start();
    assert!(t.wait_for_result());
}
