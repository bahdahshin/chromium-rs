// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/output_stream_impl.{h,cc}`.
//!
//! The threading model is the same as in
//! [`input_stream_impl`](super::input_stream_impl): the sequence is a
//! [`TaskQueue`], a blocking `Write()` runs the queue until its result is ready,
//! and [`OutputStreamImpl::notify_writable`] is the `SimpleWatcher` callback.
//!
//! A `Write()` that would block with no task left to run returns `Io`. C++
//! would block forever.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chrome_services_s1::sharing::nearby::platform::{ByteArray, Exception};
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{DataPipeError, DataPipeProducer};
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_connections_types::Medium;

use super::input_stream_impl::run_until;

/// `OutputStreamImpl::pending_write_*`: the write that waits for room.
struct PendingWrite {
    /// `pending_write_buffer_`.
    buffer: ByteArray,
    /// `pending_write_buffer_pos_`.
    pos: usize,
    /// `pending_write_success_` and `pending_write_closed_`, as one outcome.
    done: Rc<RefCell<Option<WriteOutcome>>>,
}

/// The outcome of one `Write()`: whether it succeeded, and whether `Close()`
/// ended it.
#[derive(Debug, Clone, Copy)]
struct WriteOutcome {
    success: bool,
    closed: bool,
}

/// The state that the C++ stream keeps on its sequence and under `lock_`.
struct OutputState {
    /// `send_stream_`: `None` once closed.
    send_stream: Option<DataPipeProducer>,
    /// The write that is waiting, if any.
    pending_write: Option<PendingWrite>,
    /// `is_closed_`.
    is_closed: bool,
    /// `writes_in_flight_`.
    writes_in_flight: usize,
    /// `on_write_pending_for_testing_`.
    on_write_pending_for_testing: Option<Box<dyn FnOnce()>>,
}

/// `nearby::chrome::OutputStreamImpl`.
pub struct OutputStreamImpl {
    /// `medium_`.
    medium: Medium,
    /// `task_runner_`: the sequence, as a task queue.
    task_queue: TaskQueue,
    /// The UMA histograms that this file records to.
    histograms: Histograms,
    /// The state, shared with the tasks that run on the queue.
    state: Rc<RefCell<OutputState>>,
}

/// `LogWriteResult(medium, success)`.
fn log_write_result(histograms: &Histograms, medium: Medium, success: bool) {
    let name = match medium {
        Medium::kBluetooth => "Nearby.Connections.Bluetooth.Socket.Write.Result",
        Medium::kWifiLan => "Nearby.Connections.WifiLan.Socket.Write.Result",
        _ => return,
    };
    histograms.record(name, i64::from(success));
}

/// `IsClosed()`: whether `Close()` has been called.
fn is_closed(state: &Rc<RefCell<OutputState>>) -> bool {
    state.borrow().is_closed
}

/// `FinishPendingWrite(success, closed)`.
fn finish_write(pending: PendingWrite, success: bool, closed: bool) {
    *pending.done.borrow_mut() = Some(WriteOutcome { success, closed });
}

/// `StartWrite(data, write_waitable_event, write_success, closed_during_write)`.
fn start_write(
    state: &Rc<RefCell<OutputState>>,
    task_queue: &TaskQueue,
    data: ByteArray,
    done: &Rc<RefCell<Option<WriteOutcome>>>,
) {
    let already_closed = state.borrow().send_stream.is_none() || is_closed(state);
    if already_closed {
        *done.borrow_mut() = Some(WriteOutcome {
            success: false,
            closed: true,
        });
        return;
    }
    let previous = state.borrow_mut().pending_write.take();
    if let Some(previous) = previous {
        finish_write(previous, false, false);
    }
    let empty = data.is_empty();
    state.borrow_mut().pending_write = Some(PendingWrite {
        buffer: data,
        pos: 0,
        done: done.clone(),
    });
    if empty {
        let pending = state.borrow_mut().pending_write.take();
        if let Some(pending) = pending {
            finish_write(pending, true, false);
        }
        return;
    }
    // ArmOrNotify(): try now, in case there is room already.
    let (state_for_task, queue_for_task) = (state.clone(), task_queue.clone());
    task_queue.post(move || send_more(&state_for_task, &queue_for_task));
    let hook = state.borrow_mut().on_write_pending_for_testing.take();
    if let Some(hook) = hook {
        hook();
    }
}

/// `SendMore(result, state)`: writes what the pipe has room for.
fn send_more(state: &Rc<RefCell<OutputState>>, task_queue: &TaskQueue) {
    let mut st = state.borrow_mut();
    let st = &mut *st;
    let Some(pending) = st.pending_write.as_mut() else {
        return;
    };
    let Some(pipe) = st.send_stream.as_ref() else {
        return;
    };
    if pipe.peer_closed() {
        if let Some(pending) = st.pending_write.take() {
            finish_write(pending, false, false);
        }
        return;
    }
    let remaining = pending.buffer.get(pending.pos..).unwrap_or(&[]);
    match pipe.write(remaining) {
        Ok(written) => {
            pending.pos += written;
        }
        // SHOULD_WAIT: the watcher calls us again when there is room.
        Err(DataPipeError::ShouldWait) => return,
        // FAILED_PRECONDITION: the other end is closed.
        Err(DataPipeError::Closed) => {
            if let Some(pending) = st.pending_write.take() {
                finish_write(pending, false, false);
            }
            return;
        }
    }
    if pending.pos < pending.buffer.len() {
        // Still bytes to send: arm again, as the watcher does after a partial write.
        let (state_for_task, queue_for_task) = (state.clone(), task_queue.clone());
        task_queue.post(move || send_more(&state_for_task, &queue_for_task));
        return;
    }
    if let Some(pending) = st.pending_write.take() {
        finish_write(pending, true, false);
    }
}

/// `DoClose(task_run_waitable_event)`: drops the pipe and ends any write.
fn do_close(state: &Rc<RefCell<OutputState>>) {
    let mut st = state.borrow_mut();
    if st.send_stream.take().is_some() {
        if let Some(pending) = st.pending_write.take() {
            finish_write(pending, false, true);
        }
    }
}

impl OutputStreamImpl {
    /// `OutputStreamImpl(medium, task_runner, send_stream)`.
    pub fn new(
        medium: Medium,
        task_queue: TaskQueue,
        send_stream: DataPipeProducer,
        histograms: Histograms,
    ) -> Self {
        Self {
            medium,
            task_queue,
            histograms,
            state: Rc::new(RefCell::new(OutputState {
                send_stream: Some(send_stream),
                pending_write: None,
                is_closed: false,
                writes_in_flight: 0,
                on_write_pending_for_testing: None,
            })),
        }
    }

    /// The `SimpleWatcher` callback: the data pipe has room.
    pub fn notify_writable(&self) {
        let (state, queue) = (self.state.clone(), self.task_queue.clone());
        self.task_queue.post(move || send_more(&state, &queue));
    }

    /// `Write(data)`. Blocks until all of `data` is written, or the write fails.
    pub fn write(&self, data: &ByteArray) -> Exception {
        {
            let mut st = self.state.borrow_mut();
            if st.is_closed {
                return Exception::Io;
            }
            st.writes_in_flight += 1;
        }
        let _in_flight = InFlightWrite {
            state: self.state.clone(),
        };
        let done: Rc<RefCell<Option<WriteOutcome>>> = Rc::new(RefCell::new(None));
        let (state, queue, done_for_task, data) = (
            self.state.clone(),
            self.task_queue.clone(),
            done.clone(),
            data.clone(),
        );
        self.task_queue
            .post(move || start_write(&state, &queue, data, &done_for_task));
        run_until(&self.task_queue, || done.borrow().is_some());
        let outcome = done.borrow_mut().take();
        // Nothing finished the write, so C++ would block forever here.
        let Some(outcome) = outcome else {
            return Exception::Io;
        };
        if outcome.closed {
            return Exception::Io;
        }
        let result = if outcome.success {
            Exception::Success
        } else {
            Exception::Io
        };
        log_write_result(&self.histograms, self.medium, result == Exception::Success);
        result
    }

    /// `Flush()`: the writes are already in the pipe, so this does nothing.
    pub fn flush(&self) -> Exception {
        Exception::Success
    }

    /// `Close()`. Drops the pipe and ends the pending write.
    pub fn close(&self) -> Exception {
        self.state.borrow_mut().is_closed = true;
        let finished = Rc::new(Cell::new(false));
        let (state, finished_for_task) = (self.state.clone(), finished.clone());
        self.task_queue.post(move || {
            do_close(&state);
            finished_for_task.set(true);
        });
        run_until(&self.task_queue, || finished.get());
        Exception::Success
    }

    /// `WaitForInFlightWrites()`. Must be called after `close()`.
    pub fn wait_for_in_flight_writes(&self) {
        {
            let st = self.state.borrow();
            assert!(st.is_closed, "WaitForInFlightWrites needs a closed stream");
        }
        let state = self.state.clone();
        run_until(&self.task_queue, || state.borrow().writes_in_flight == 0);
    }

    /// `SetOnWritePendingForTesting(callback)`: `callback` runs once, when the
    /// next write starts waiting.
    pub fn set_on_write_pending_for_testing(&self, callback: Box<dyn FnOnce()>) {
        self.state.borrow_mut().on_write_pending_for_testing = Some(callback);
    }

    /// `writes_in_flight_`, for the drop check.
    pub(crate) fn writes_in_flight(&self) -> usize {
        self.state.borrow().writes_in_flight
    }
}

/// `ScopedInFlightWrite`: ends the in-flight count when it is dropped.
struct InFlightWrite {
    state: Rc<RefCell<OutputState>>,
}

impl Drop for InFlightWrite {
    fn drop(&mut self) {
        let mut st = self.state.borrow_mut();
        assert!(st.writes_in_flight > 0, "no write is in flight");
        st.writes_in_flight -= 1;
    }
}

impl Drop for OutputStreamImpl {
    fn drop(&mut self) {
        self.close();
        assert_eq!(self.writes_in_flight(), 0, "a write is still in flight");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use chromium_mojom::bindings::{data_pipe, DataPipeConsumer};

    /// A stream over a pipe of `capacity` bytes. The consumer is kept by the test.
    fn stream(capacity: usize) -> (DataPipeConsumer, OutputStreamImpl) {
        let (producer, consumer) = data_pipe(capacity);
        let stream = OutputStreamImpl::new(
            Medium::kBluetooth,
            TaskQueue::default(),
            producer,
            Histograms::default(),
        );
        (consumer, stream)
    }

    #[test]
    fn write() {
        let (consumer, stream) = stream(64 * 1024);
        let message = b"SentMessage".to_vec();
        assert_eq!(stream.write(&message), Exception::Success);
        assert_eq!(consumer.read(message.len()), Ok(message));
        assert_eq!(stream.flush(), Exception::Success);
        assert_eq!(stream.close(), Exception::Success);
    }

    #[test]
    fn multiple_chunks() {
        // The whole 1 MB fits in the pipe, so no reader thread is needed.
        let size = 1024 * 1024;
        let (consumer, stream) = stream(size);
        let message = vec![b'A'; size];
        assert_eq!(stream.write(&message), Exception::Success);
        assert_eq!(consumer.read(size), Ok(message));
        assert_eq!(stream.close(), Exception::Success);
    }

    #[test]
    fn close_before_write() {
        let (_consumer, stream) = stream(64);
        assert_eq!(stream.close(), Exception::Success);
        assert_eq!(stream.write(&b"x".to_vec()), Exception::Io);
    }

    #[test]
    fn reset_handle() {
        // The other end of the pipe goes away before the write.
        let (consumer, stream) = stream(64);
        drop(consumer);
        assert_eq!(stream.write(&b"SentMessage".to_vec()), Exception::Io);
    }

    #[test]
    fn write_empty_byte_array() {
        let (_consumer, stream) = stream(64);
        assert_eq!(stream.write(&Vec::new()), Exception::Success);
        assert_eq!(stream.close(), Exception::Success);
    }

    #[test]
    fn write_into_a_full_pipe_with_no_other_task_returns_io() {
        // With the pipe full and no reader, C++ would block until the reader
        // makes room. Here nothing can make room, so the write ends with Io.
        let (_consumer, stream) = stream(4);
        assert_eq!(stream.write(&b"abcdefgh".to_vec()), Exception::Io);
        assert_eq!(stream.close(), Exception::Success);
    }
}
