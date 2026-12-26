// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/input_stream_impl.{h,cc}`.
//!
//! The C++ stream runs its reads on a sequence, and a `Read()` on another
//! thread waits for the sequence to finish them. This port has one thread. The
//! sequence is a [`TaskQueue`], and a blocking call runs that queue until its
//! result is ready (a nested run loop). The `SimpleWatcher` callback is
//! [`InputStreamImpl::notify_readable`]: the owner of the data pipe calls it
//! when data arrives.
//!
//! A `Read()` that would block with no task left to run, so that no data can
//! ever arrive, returns `Io`. C++ would block forever.

use std::cell::RefCell;
use std::rc::Rc;

use chrome_services_s1::sharing::nearby::platform::{ByteArray, Exception};
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::DataPipeConsumer;
use chromium_mojom::bindings::DataPipeError;
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_connections_types::Medium;

/// The outcome of one `Read()`: the result, and whether `Close()` ended it.
#[derive(Debug)]
struct ReadOutcome {
    /// The bytes, or `Io`.
    result: Result<ByteArray, Exception>,
    /// True when `Close()` interrupted the read.
    closed: bool,
}

/// Where a finished `Read()` leaves its outcome, for the caller to take.
type ReadDone = Rc<RefCell<Option<ReadOutcome>>>;

/// `InputStreamImpl::pending_read_*`: the read that waits for data.
struct PendingRead {
    /// `pending_read_buffer_`: grows as data arrives. It is never allocated to
    /// the requested size up front.
    buffer: ByteArray,
    /// The number of bytes that the read wants.
    size: usize,
    /// `pending_read_result_` and `pending_read_closed_`.
    done: ReadDone,
}

/// The state that the C++ stream keeps on its sequence and under `lock_`.
struct InputState {
    /// `receive_stream_`: `None` once closed.
    receive_stream: Option<DataPipeConsumer>,
    /// The read that is waiting, if any.
    pending_read: Option<PendingRead>,
    /// `is_closed_`.
    is_closed: bool,
    /// `reads_in_flight_`.
    reads_in_flight: usize,
    /// `on_read_pending_for_testing_`.
    on_read_pending_for_testing: Option<Box<dyn FnOnce()>>,
}

/// `nearby::chrome::InputStreamImpl`.
pub struct InputStreamImpl {
    /// `medium_`.
    medium: Medium,
    /// `task_runner_`: the sequence, as a task queue.
    task_queue: TaskQueue,
    /// The UMA histograms that this file records to.
    histograms: Histograms,
    /// The state, shared with the tasks that run on the queue.
    state: Rc<RefCell<InputState>>,
}

/// Runs the queue until `done` holds, or until it has no task left.
pub(super) fn run_until(task_queue: &TaskQueue, done: impl Fn() -> bool) {
    while !done() && task_queue.pending_count() > 0 {
        task_queue.run_until_idle();
    }
}

/// `LogReadResult(medium, success)`.
fn log_read_result(histograms: &Histograms, medium: Medium, success: bool) {
    let name = match medium {
        Medium::kBluetooth => "Nearby.Connections.Bluetooth.Socket.Read.Result",
        Medium::kWifiLan => "Nearby.Connections.WifiLan.Socket.Read.Result",
        _ => return,
    };
    histograms.record(name, i64::from(success));
}

/// `IsClosed()`: whether `Close()` has been called.
fn is_closed(state: &Rc<RefCell<InputState>>) -> bool {
    state.borrow().is_closed
}

/// Makes the outcome of the read, and wakes it: `FinishPendingRead`.
fn finish_read(pending: PendingRead, result: Result<ByteArray, Exception>, closed: bool) {
    *pending.done.borrow_mut() = Some(ReadOutcome { result, closed });
}

/// `StartRead(size, read_waitable_event, result, closed_during_read)`.
fn start_read(
    state: &Rc<RefCell<InputState>>,
    task_queue: &TaskQueue,
    size: usize,
    done: &ReadDone,
) {
    let already_closed = state.borrow().receive_stream.is_none() || is_closed(state);
    if already_closed {
        *done.borrow_mut() = Some(ReadOutcome {
            result: Err(Exception::Io),
            closed: true,
        });
        return;
    }
    // Wake any earlier Read() before the active read state is replaced.
    let previous = state.borrow_mut().pending_read.take();
    if let Some(previous) = previous {
        finish_read(previous, Err(Exception::Io), false);
    }
    state.borrow_mut().pending_read = Some(PendingRead {
        buffer: ByteArray::new(),
        size,
        done: done.clone(),
    });
    // ArmOrNotify(): look now, in case data is already there.
    let (state_for_task, queue_for_task) = (state.clone(), task_queue.clone());
    task_queue.post(move || receive_more(&state_for_task, &queue_for_task));
    let hook = state.borrow_mut().on_read_pending_for_testing.take();
    if let Some(hook) = hook {
        hook();
    }
}

/// `ReceiveMore(result, state)`: reads what the pipe has for the pending read.
fn receive_more(state: &Rc<RefCell<InputState>>, task_queue: &TaskQueue) {
    let mut st = state.borrow_mut();
    let st = &mut *st;
    let Some(pending) = st.pending_read.as_mut() else {
        return;
    };
    let Some(pipe) = st.receive_stream.as_ref() else {
        return;
    };
    // The C++ checks for a closed peer before it reads, so data that is still in
    // the pipe is not returned.
    if pipe.peer_closed() {
        if let Some(pending) = st.pending_read.take() {
            finish_read(pending, Err(Exception::Io), false);
        }
        return;
    }
    let wanted = pending.size.saturating_sub(pending.buffer.len());
    match pipe.read(wanted) {
        Ok(bytes) => {
            pending.buffer.extend_from_slice(&bytes);
        }
        // SHOULD_WAIT: the watcher calls us again when data arrives.
        Err(DataPipeError::ShouldWait) => return,
        // FAILED_PRECONDITION: the other end is closed.
        Err(DataPipeError::Closed) => {
            if let Some(pending) = st.pending_read.take() {
                finish_read(pending, Err(Exception::Io), false);
            }
            return;
        }
    }
    if pending.buffer.len() < pending.size {
        // Still short: arm again, as the watcher does after a partial read.
        let (state_for_task, queue_for_task) = (state.clone(), task_queue.clone());
        task_queue.post(move || receive_more(&state_for_task, &queue_for_task));
        return;
    }
    if let Some(pending) = st.pending_read.take() {
        let buffer = pending.buffer.clone();
        finish_read(pending, Ok(buffer), false);
    }
}

/// `DoClose(task_run_waitable_event)`: drops the pipe and ends any read.
fn do_close(state: &Rc<RefCell<InputState>>) {
    let mut st = state.borrow_mut();
    if st.receive_stream.take().is_some() {
        // A read may wait for data that will never come, so end it here. It
        // returns `Io`, with `closed` set.
        if let Some(pending) = st.pending_read.take() {
            finish_read(pending, Err(Exception::Io), true);
        }
    }
}

impl InputStreamImpl {
    /// `InputStreamImpl(medium, task_runner, receive_stream)`.
    pub fn new(
        medium: Medium,
        task_queue: TaskQueue,
        receive_stream: DataPipeConsumer,
        histograms: Histograms,
    ) -> Self {
        Self {
            medium,
            task_queue,
            histograms,
            state: Rc::new(RefCell::new(InputState {
                receive_stream: Some(receive_stream),
                pending_read: None,
                is_closed: false,
                reads_in_flight: 0,
                on_read_pending_for_testing: None,
            })),
        }
    }

    /// The `SimpleWatcher` callback: the data pipe has become readable.
    pub fn notify_readable(&self) {
        let (state, queue) = (self.state.clone(), self.task_queue.clone());
        self.task_queue.post(move || receive_more(&state, &queue));
    }

    /// `Read(size)`. Blocks until `size` bytes are read, or the read fails. The
    /// result is `Io` when `size` is not in `(0, u32::MAX]`, and when the stream
    /// is closed.
    pub fn read(&self, size: i64) -> Result<ByteArray, Exception> {
        {
            let mut st = self.state.borrow_mut();
            if st.is_closed {
                return Err(Exception::Io);
            }
            st.reads_in_flight += 1;
        }
        let _in_flight = InFlightRead {
            state: self.state.clone(),
        };
        let invalid_size = size <= 0 || size > i64::from(u32::MAX);
        if invalid_size {
            // Only a bad size is logged here. A null pipe after Close() is normal.
            log_read_result(&self.histograms, self.medium, false);
            return Err(Exception::Io);
        }
        let size = usize::try_from(size).unwrap_or(0);
        let done: ReadDone = Rc::new(RefCell::new(None));
        let (state, queue, done_for_task) =
            (self.state.clone(), self.task_queue.clone(), done.clone());
        self.task_queue
            .post(move || start_read(&state, &queue, size, &done_for_task));
        run_until(&self.task_queue, || done.borrow().is_some());
        let outcome = done.borrow_mut().take();
        // Nothing finished the read, so C++ would block forever here.
        let Some(outcome) = outcome else {
            return Err(Exception::Io);
        };
        // Skip the log when Close() interrupted the read: that is normal teardown.
        if outcome.closed {
            return Err(Exception::Io);
        }
        log_read_result(&self.histograms, self.medium, outcome.result.is_ok());
        outcome.result
    }

    /// `Close()`. Drops the pipe and ends the pending read.
    pub fn close(&self) -> Exception {
        self.state.borrow_mut().is_closed = true;
        let finished = Rc::new(std::cell::Cell::new(false));
        let (state, finished_for_task) = (self.state.clone(), finished.clone());
        self.task_queue.post(move || {
            do_close(&state);
            finished_for_task.set(true);
        });
        run_until(&self.task_queue, || finished.get());
        Exception::Success
    }

    /// `WaitForInFlightReads()`. Must be called after `close()`. Runs the queue
    /// until no read is in flight.
    pub fn wait_for_in_flight_reads(&self) {
        {
            let st = self.state.borrow();
            assert!(st.is_closed, "WaitForInFlightReads needs a closed stream");
        }
        let state = self.state.clone();
        run_until(&self.task_queue, || state.borrow().reads_in_flight == 0);
    }

    /// `SetOnReadPendingForTesting(callback)`: `callback` runs once, when the
    /// next read starts waiting.
    pub fn set_on_read_pending_for_testing(&self, callback: Box<dyn FnOnce()>) {
        self.state.borrow_mut().on_read_pending_for_testing = Some(callback);
    }

    /// `reads_in_flight_`, for the drop check.
    pub(crate) fn reads_in_flight(&self) -> usize {
        self.state.borrow().reads_in_flight
    }
}

/// `ScopedInFlightRead`: ends the in-flight count when it is dropped.
struct InFlightRead {
    state: Rc<RefCell<InputState>>,
}

impl Drop for InFlightRead {
    fn drop(&mut self) {
        let mut st = self.state.borrow_mut();
        assert!(st.reads_in_flight > 0, "no read is in flight");
        st.reads_in_flight -= 1;
    }
}

impl Drop for InputStreamImpl {
    fn drop(&mut self) {
        self.close();
        assert_eq!(self.reads_in_flight(), 0, "a read is still in flight");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use chromium_mojom::bindings::{data_pipe, DataPipeProducer};

    /// A stream over a pipe of `capacity` bytes. The producer is kept by the test.
    fn stream(capacity: usize) -> (DataPipeProducer, InputStreamImpl) {
        let (producer, consumer) = data_pipe(capacity);
        let stream = InputStreamImpl::new(
            Medium::kBluetooth,
            TaskQueue::default(),
            consumer,
            Histograms::default(),
        );
        (producer, stream)
    }

    #[test]
    fn read() {
        let (producer, stream) = stream(64 * 1024);
        let message = b"ReceivedMessage";
        assert_eq!(producer.write(message), Ok(message.len()));
        assert_eq!(stream.read(message.len() as i64), Ok(message.to_vec()));
        assert_eq!(stream.close(), Exception::Success);
    }

    #[test]
    fn multiple_chunks() {
        // The whole 1 MB fits in the pipe, so no writer thread is needed.
        let size = 1024 * 1024;
        let (producer, stream) = stream(size);
        let message = vec![b'A'; size];
        assert_eq!(producer.write(&message), Ok(size));
        assert_eq!(stream.read(size as i64), Ok(message));
        assert_eq!(stream.close(), Exception::Success);
    }

    #[test]
    fn reset_handle() {
        // The other end of the pipe goes away before the read.
        let (producer, stream) = stream(64);
        assert_eq!(producer.write(b"ReceivedMessage"), Ok(15));
        drop(producer);
        // C++ ReceiveMore() returns Io when the peer has closed, before it reads
        // the data that is still in the pipe.
        assert_eq!(stream.read(15), Err(Exception::Io));
        assert_eq!(stream.close(), Exception::Success);
    }

    #[test]
    fn close_before_read() {
        let (_producer, stream) = stream(64);
        assert_eq!(stream.close(), Exception::Success);
        assert_eq!(stream.read(1), Err(Exception::Io));
    }

    #[test]
    fn read_with_no_data_and_no_other_task_returns_io() {
        // The C++ CloseWhileReading closes from a second thread while a read
        // waits. Here nothing can arrive, so the read ends with Io at once.
        let (_producer, stream) = stream(64);
        assert_eq!(stream.read(1), Err(Exception::Io));
        assert_eq!(stream.close(), Exception::Success);
    }

    #[test]
    fn sizes_outside_the_range_fail_without_reading() {
        let (producer, stream) = stream(64);
        assert_eq!(producer.write(b"abc"), Ok(3));
        assert_eq!(stream.read(0), Err(Exception::Io));
        assert_eq!(stream.read(-1), Err(Exception::Io));
        assert_eq!(stream.read(i64::from(u32::MAX) + 1), Err(Exception::Io));
        assert_eq!(stream.close(), Exception::Success);
    }
}
