// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/service_worker/service_worker_synthetic_response_data_pipe_connector.{h,cc}`.
//!
//! The C++ class reads a source data pipe with `mojo::DataPipeDrainer` and
//! writes the bytes to the producer of a destination pipe. It keeps what does
//! not fit in an internal buffer, and waits for the producer to be writable
//! with a `mojo::SimpleWatcher`.
//!
//! No crate has the drainer or the watcher, so they are taken as small traits:
//!
//! - [`PipeConsumer`] is the source pipe. The host calls
//!   [`ServiceWorkerSyntheticResponseDataPipeConnector::on_readable`] when the
//!   pipe is readable or its peer has closed. That call is what the drainer
//!   does when it is notified.
//! - [`PipeProducer`] is the destination pipe.
//! - [`PipeWatcher`] is the `SimpleWatcher` of the producer, armed with
//!   `ArmOrNotify`. When the producer becomes writable or its peer closes, the
//!   host calls [`ServiceWorkerSyntheticResponseDataPipeConnector::on_write_available`].
//!   The watcher must not call that back synchronously: the host posts the call.
//!
//! The C++ class is used on one sequence, and so is this one. Its
//! `DCHECK_CALLED_ON_VALID_SEQUENCE` is not repeated, since `Rc`-based types
//! are not `Send`. `on_finished` runs as a task of the [`TaskQueue`] that the
//! connector was created with, as `SequencedTaskRunner::PostTask` does.
//!
//! The C++ `base::WeakPtr` of the watcher callback is not needed: the host
//! holds the connector, and the watcher only calls the host.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{DataPipeConsumer, DataPipeError, DataPipeProducer};

/// The error of a pipe call that is not `MOJO_RESULT_OK`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PipeError {
    /// `MOJO_RESULT_SHOULD_WAIT`: the pipe is empty (read) or full (write).
    ShouldWait,
    /// `MOJO_RESULT_FAILED_PRECONDITION`: the other end of the pipe is closed.
    Closed,
}

impl From<DataPipeError> for PipeError {
    fn from(error: DataPipeError) -> Self {
        match error {
            DataPipeError::ShouldWait => PipeError::ShouldWait,
            DataPipeError::Closed => PipeError::Closed,
        }
    }
}

/// The reading end of the source pipe, as the drainer uses it.
pub trait PipeConsumer {
    /// Reads at most `max` bytes. `Err(ShouldWait)` when nothing is readable,
    /// and `Err(Closed)` when the producer is closed and everything is read.
    fn read(&self, max: usize) -> Result<Vec<u8>, PipeError>;
}

/// The writing end of the destination pipe.
pub trait PipeProducer {
    /// Writes as much of `data` as fits, and returns how much that is.
    /// `Err(ShouldWait)` when nothing fits, `Err(Closed)` when the consumer
    /// is closed.
    fn write(&self, data: &[u8]) -> Result<usize, PipeError>;
}

/// The `mojo::SimpleWatcher` of the producer, in manual arming mode.
pub trait PipeWatcher {
    /// `ArmOrNotify()`: notifies the host when the producer is writable or its
    /// peer is closed. The host must do so later, not from inside this call.
    fn arm_or_notify(&self);
}

impl PipeConsumer for DataPipeConsumer {
    fn read(&self, max: usize) -> Result<Vec<u8>, PipeError> {
        DataPipeConsumer::read(self, max).map_err(PipeError::from)
    }
}

impl PipeProducer for DataPipeProducer {
    fn write(&self, data: &[u8]) -> Result<usize, PipeError> {
        DataPipeProducer::write(self, data).map_err(PipeError::from)
    }
}

/// How many bytes the drainer reads from the source pipe at a time.
const DRAIN_CHUNK_BYTES: usize = 64 * 1024;

/// The state that changes while the connector runs.
#[derive(Default)]
struct State {
    producer: Option<Rc<dyn PipeProducer>>,
    watcher: Option<Rc<dyn PipeWatcher>>,
    on_complete: Option<Box<dyn FnOnce()>>,
    /// Data that did not fit in the producer yet.
    internal_buffer: Vec<u8>,
    /// How much of `internal_buffer` is already written.
    write_position: usize,
    data_complete: bool,
}

/// `ServiceWorkerSyntheticResponseDataPipeConnector`.
pub struct ServiceWorkerSyntheticResponseDataPipeConnector {
    source: Box<dyn PipeConsumer>,
    queue: TaskQueue,
    /// Set once the drainer has reported the end of the source.
    drain_complete: Cell<bool>,
    state: RefCell<State>,
}

impl ServiceWorkerSyntheticResponseDataPipeConnector {
    /// The C++ constructor, which creates the drainer on `consumer_handle`.
    /// `queue` is the sequence on which `on_finished` runs.
    pub fn new(consumer: Box<dyn PipeConsumer>, queue: TaskQueue) -> Self {
        Self {
            source: consumer,
            queue,
            drain_complete: Cell::new(false),
            state: RefCell::new(State::default()),
        }
    }

    /// `Transfer()`: starts writing the buffered data into `producer`. Runs
    /// `on_finished` after all the data is written, or after a write failure.
    ///
    /// `watcher` is the `SimpleWatcher` of `producer`. It is armed here.
    ///
    /// # Panics
    ///
    /// When data was already transferred (`CHECK_EQ(write_position_, 0)`).
    pub fn transfer(
        &self,
        producer: Box<dyn PipeProducer>,
        watcher: Box<dyn PipeWatcher>,
        on_finished: Box<dyn FnOnce()>,
    ) {
        let watcher: Rc<dyn PipeWatcher> = Rc::from(watcher);
        {
            let mut state = self.state.borrow_mut();
            assert_eq!(state.write_position, 0);
            state.producer = Some(Rc::from(producer));
            state.on_complete = Some(on_finished);
            state.watcher = Some(Rc::clone(&watcher));
        }
        watcher.arm_or_notify();
    }

    /// The drainer's notification: reads everything that is readable in the
    /// source pipe. Calls `on_data_available` for each chunk, and
    /// `on_data_complete` once, when the source is closed and empty.
    pub fn on_readable(&self) {
        if self.drain_complete.get() {
            return;
        }
        loop {
            match self.source.read(DRAIN_CHUNK_BYTES) {
                Ok(data) => self.on_data_available(&data),
                Err(PipeError::ShouldWait) => return,
                Err(PipeError::Closed) => {
                    self.drain_complete.set(true);
                    self.on_data_complete();
                    return;
                }
            }
        }
    }

    /// `OnDataAvailable()`.
    fn on_data_available(&self, data: &[u8]) {
        let (producer, watcher) = {
            let state = self.state.borrow();
            assert!(!state.data_complete);
            match &state.producer {
                None => return,
                Some(producer) => (Rc::clone(producer), state.watcher.clone()),
            }
        };
        if !self.state.borrow().internal_buffer.is_empty() {
            self.state
                .borrow_mut()
                .internal_buffer
                .extend_from_slice(data);
            return;
        }
        assert_eq!(self.state.borrow().write_position, 0);
        let mut data = data;
        loop {
            match producer.write(data) {
                Err(PipeError::ShouldWait) => {
                    if let Some(watcher) = &watcher {
                        watcher.arm_or_notify();
                    }
                    self.state
                        .borrow_mut()
                        .internal_buffer
                        .extend_from_slice(data);
                    return;
                }
                Err(PipeError::Closed) => {
                    self.finish();
                    return;
                }
                Ok(written) => {
                    assert!(written > 0);
                    data = &data[written..];
                }
            }
            if data.is_empty() {
                return;
            }
        }
    }

    /// `OnDataComplete()`.
    fn on_data_complete(&self) {
        let finish_now = {
            let mut state = self.state.borrow_mut();
            assert!(!state.data_complete);
            if state.producer.is_none() {
                return;
            }
            state.data_complete = true;
            state.internal_buffer.is_empty()
        };
        if finish_now {
            self.finish();
        }
    }

    /// `OnWriteAvailable()`: the host's notification of the watcher. `ok` is
    /// false for a result other than `MOJO_RESULT_OK`, which is a closed peer.
    pub fn on_write_available(&self, ok: bool) {
        if !ok {
            self.finish();
            return;
        }
        let (producer, watcher) = {
            let state = self.state.borrow();
            assert!(state.write_position <= state.internal_buffer.len());
            assert!(!state.internal_buffer.is_empty() || !state.data_complete);
            match &state.producer {
                // The producer was released by `finish`: nothing is left to
                // write, and the call does nothing.
                None => return,
                Some(producer) => (Rc::clone(producer), state.watcher.clone()),
            }
        };
        loop {
            // The pending bytes are copied, so that no borrow is held while
            // the caller's producer runs.
            let pending = {
                let state = self.state.borrow();
                state.internal_buffer[state.write_position..].to_vec()
            };
            if pending.is_empty() {
                break;
            }
            match producer.write(&pending) {
                Err(PipeError::ShouldWait) => {
                    if let Some(watcher) = &watcher {
                        watcher.arm_or_notify();
                    }
                    return;
                }
                Err(PipeError::Closed) => {
                    self.finish();
                    return;
                }
                Ok(written) => {
                    self.state.borrow_mut().write_position += written;
                }
            }
        }
        let data_complete = {
            let mut state = self.state.borrow_mut();
            state.internal_buffer.clear();
            state.write_position = 0;
            state.data_complete
        };
        if data_complete {
            self.finish();
        }
    }

    /// `Finish()`: releases the producer and the watcher, then posts
    /// `on_finished`.
    fn finish(&self) {
        let (producer, watcher, on_complete) = {
            let mut state = self.state.borrow_mut();
            (
                state.producer.take(),
                state.watcher.take(),
                state.on_complete.take(),
            )
        };
        // The producer is released first, as in C++. Dropping it closes the
        // pipe. Nothing is borrowed here, since a drop may call back.
        drop(producer);
        drop(watcher);
        if let Some(on_complete) = on_complete {
            self.queue.post(on_complete);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;

    type Connector = ServiceWorkerSyntheticResponseDataPipeConnector;

    /// The default capacity of `mojo::CreateDataPipe(nullptr, ...)`: 64 KiB,
    /// as `kDefaultCapacity` in `MojoCreateDataPipeIpcz`
    /// (`mojo/core/core_ipcz.cc`, in the source tree).
    const DEFAULT_CAPACITY: usize = 64 * 1024;
    /// How often the loops of the tests run before they are considered stuck.
    const MAX_SPINS: usize = 10_000;

    /// A bounded byte queue with the behaviour of a mojo data pipe: writes
    /// fail with `ShouldWait` when full, and reads fail with `ShouldWait` when
    /// empty. Each end knows whether the other end is still open.
    struct TestPipe {
        capacity: usize,
        data: RefCell<VecDeque<u8>>,
        producer_open: Cell<bool>,
        consumer_open: Cell<bool>,
    }

    impl TestPipe {
        fn new(capacity: usize) -> Rc<Self> {
            Rc::new(Self {
                capacity,
                data: RefCell::new(VecDeque::new()),
                producer_open: Cell::new(true),
                consumer_open: Cell::new(true),
            })
        }

        /// `MOJO_HANDLE_SIGNAL_WRITABLE`.
        fn writable(&self) -> bool {
            self.consumer_open.get() && self.data.borrow().len() < self.capacity
        }

        /// `MOJO_HANDLE_SIGNAL_PEER_CLOSED` for the producer side.
        fn peer_closed(&self) -> bool {
            !self.consumer_open.get()
        }
    }

    struct Producer(Rc<TestPipe>);

    impl Drop for Producer {
        fn drop(&mut self) {
            self.0.producer_open.set(false);
        }
    }

    impl PipeProducer for Producer {
        fn write(&self, data: &[u8]) -> Result<usize, PipeError> {
            let pipe = &self.0;
            if !pipe.consumer_open.get() {
                return Err(PipeError::Closed);
            }
            let mut queue = pipe.data.borrow_mut();
            let free = pipe.capacity - queue.len();
            if free == 0 && !data.is_empty() {
                return Err(PipeError::ShouldWait);
            }
            let written = data.len().min(free);
            queue.extend(&data[..written]);
            Ok(written)
        }
    }

    struct Consumer(Rc<TestPipe>);

    impl Drop for Consumer {
        fn drop(&mut self) {
            self.0.consumer_open.set(false);
        }
    }

    impl PipeConsumer for Consumer {
        fn read(&self, max: usize) -> Result<Vec<u8>, PipeError> {
            let pipe = &self.0;
            let mut queue = pipe.data.borrow_mut();
            if queue.is_empty() {
                return Err(if pipe.producer_open.get() {
                    PipeError::ShouldWait
                } else {
                    PipeError::Closed
                });
            }
            let len = max.min(queue.len());
            Ok(queue.drain(..len).collect())
        }
    }

    /// The `SimpleWatcher` of the destination pipe. It records that it is armed,
    /// and the harness notifies the connector when the pipe is ready.
    struct Watcher(Rc<Cell<bool>>);

    impl Drop for Watcher {
        /// A destroyed `SimpleWatcher` cancels its notification.
        fn drop(&mut self) {
            self.0.set(false);
        }
    }

    impl PipeWatcher for Watcher {
        fn arm_or_notify(&self) {
            self.0.set(true);
        }
    }

    /// The test's message loop, the connector and its two pipes.
    struct Harness {
        queue: TaskQueue,
        source: Rc<TestPipe>,
        dest: Rc<TestPipe>,
        armed: Rc<Cell<bool>>,
        finished: Rc<Cell<bool>>,
        /// The connector, in a cell so that a task can destroy it.
        connector: Rc<RefCell<Option<Connector>>>,
    }

    impl Harness {
        /// Creates the connector on a source pipe, and transfers to a
        /// destination pipe. Returns the writer of the source and the reader of
        /// the destination.
        fn new(source_capacity: usize, dest_capacity: usize) -> (Self, Producer, Consumer) {
            Self::new_with(source_capacity, dest_capacity, false)
        }

        /// Like `new`. With `destroy_on_finish`, `on_finished` destroys the
        /// connector, as the C++ test does.
        fn new_with(
            source_capacity: usize,
            dest_capacity: usize,
            destroy_on_finish: bool,
        ) -> (Self, Producer, Consumer) {
            let queue = TaskQueue::default();
            let source = TestPipe::new(source_capacity);
            let dest = TestPipe::new(dest_capacity);
            let armed = Rc::new(Cell::new(false));
            let finished = Rc::new(Cell::new(false));
            let connector = Connector::new(Box::new(Consumer(Rc::clone(&source))), queue.clone());
            let harness = Self {
                queue,
                source: Rc::clone(&source),
                dest: Rc::clone(&dest),
                armed: Rc::clone(&armed),
                finished: Rc::clone(&finished),
                connector: Rc::new(RefCell::new(Some(connector))),
            };
            let holder = Rc::clone(&harness.connector);
            let on_finished: Box<dyn FnOnce()> = Box::new(move || {
                if destroy_on_finish {
                    let taken = holder.borrow_mut().take();
                    drop(taken);
                }
                finished.set(true);
            });
            {
                let connector = harness.connector.borrow();
                connector.as_ref().expect("connector").transfer(
                    Box::new(Producer(Rc::clone(&dest))),
                    Box::new(Watcher(Rc::clone(&armed))),
                    on_finished,
                );
            }
            (harness, Producer(source), Consumer(dest))
        }

        /// Runs the message loop until nothing more happens: the drainer reads,
        /// the watcher is notified, and the posted tasks run. Nothing is held
        /// while the connector is called, since the tasks may destroy it.
        fn pump(&self) {
            for _ in 0..MAX_SPINS {
                let had_tasks = self.queue.pending_count() > 0;
                let source_before = (
                    self.source.data.borrow().len(),
                    self.source.producer_open.get(),
                );
                {
                    let connector = self.connector.borrow();
                    if let Some(connector) = connector.as_ref() {
                        connector.on_readable();
                    }
                }
                let mut notified = false;
                if self.armed.get() && (self.dest.writable() || self.dest.peer_closed()) {
                    self.armed.set(false);
                    notified = true;
                    let connector = self.connector.borrow();
                    if let Some(connector) = connector.as_ref() {
                        connector.on_write_available(!self.dest.peer_closed());
                    }
                }
                self.queue.run_until_idle();
                let source_after = (
                    self.source.data.borrow().len(),
                    self.source.producer_open.get(),
                );
                if !had_tasks && !notified && source_before == source_after {
                    return;
                }
            }
            panic!("the message loop did not settle");
        }

        /// `base::RunLoop::Run()` until `on_finished` ran.
        fn run_until_finished(&self) {
            for _ in 0..MAX_SPINS {
                if self.finished.get() {
                    return;
                }
                self.pump();
            }
            panic!("on_finished did not run");
        }
    }

    /// `ReadDataPipe()`: reads until the producer is closed, running the
    /// message loop before each read, as the test waits for the pipe.
    fn read_data_pipe(harness: &Harness, consumer: &Consumer) -> Vec<u8> {
        let mut out = Vec::new();
        for _ in 0..MAX_SPINS {
            harness.pump();
            match consumer.read(usize::MAX) {
                Ok(data) => out.extend(data),
                Err(PipeError::ShouldWait) => {}
                Err(PipeError::Closed) => return out,
            }
        }
        panic!("the destination pipe did not close");
    }

    /// Writes all of `data`, as `mojo::BlockingCopyFromString` does, for a pipe
    /// with room for it.
    fn write_all(producer: &Producer, data: &[u8]) {
        assert_eq!(producer.write(data), Ok(data.len()));
    }

    #[test]
    fn basic() {
        let (harness, source_producer, dest_consumer) =
            Harness::new(DEFAULT_CAPACITY, DEFAULT_CAPACITY);
        let data = b"hello world";
        write_all(&source_producer, data);
        drop(source_producer);

        assert_eq!(read_data_pipe(&harness, &dest_consumer), data);
        harness.run_until_finished();
    }

    #[test]
    fn incremental_read() {
        let data = b"0123456789abcdefghij";
        let capacity = 5;
        let (harness, source_producer, dest_consumer) = Harness::new(DEFAULT_CAPACITY, capacity);
        write_all(&source_producer, data);
        drop(source_producer);

        // Reads what is available, as `BeginReadData` does, until all is read.
        let mut read_data = Vec::new();
        for _ in 0..MAX_SPINS {
            if read_data.len() >= data.len() {
                break;
            }
            harness.pump();
            match dest_consumer.read(usize::MAX) {
                Ok(chunk) => {
                    assert!(chunk.len() <= capacity);
                    read_data.extend(chunk);
                }
                Err(PipeError::ShouldWait) => {}
                Err(PipeError::Closed) => panic!("the destination pipe closed early"),
            }
        }

        assert_eq!(read_data, data);
        harness.run_until_finished();
    }

    #[test]
    fn peer_closed() {
        let (harness, source_producer, dest_consumer) =
            Harness::new(DEFAULT_CAPACITY, DEFAULT_CAPACITY);
        // Close the destination consumer to simulate peer closure.
        drop(dest_consumer);

        // Writing data should now trigger Finish().
        write_all(&source_producer, b"data");
        drop(source_producer);

        harness.run_until_finished();
    }

    #[test]
    fn data_complete_delayed() {
        let data = b"0123456789";
        let capacity = 5;
        let (harness, source_producer, dest_consumer) = Harness::new(DEFAULT_CAPACITY, capacity);

        // Send data that exceeds capacity.
        write_all(&source_producer, data);
        // Dropping the source producer makes the drainer report the end.
        drop(source_producer);

        assert_eq!(read_data_pipe(&harness, &dest_consumer), data);
        harness.run_until_finished();
    }

    #[test]
    fn buffer_appending() {
        let data1 = b"abcde";
        let data2 = b"fghij";
        let capacity = 5;
        let (harness, source_producer, dest_consumer) = Harness::new(DEFAULT_CAPACITY, capacity);

        // Write the first chunk. It fills the destination pipe.
        write_all(&source_producer, data1);
        // The drainer reads it and tries to write it to the destination.
        harness.pump();

        // The destination is full, so the second chunk is appended to the
        // internal buffer.
        write_all(&source_producer, data2);
        drop(source_producer);

        let mut expected = data1.to_vec();
        expected.extend_from_slice(data2);
        assert_eq!(read_data_pipe(&harness, &dest_consumer), expected);
        harness.run_until_finished();
    }

    #[test]
    fn buffer_appending_multiple_chunks() {
        let data1 = b"abcde";
        let data2 = b"fghij";
        let data3 = b"klmno";
        let capacity = 5;
        let (harness, source_producer, dest_consumer) = Harness::new(DEFAULT_CAPACITY, capacity);

        // Write the first chunk. It fills the destination pipe.
        write_all(&source_producer, data1);
        harness.pump();

        // The second chunk is appended to the internal buffer.
        write_all(&source_producer, data2);
        harness.pump();

        // The internal buffer is not empty, so the third chunk is appended too.
        write_all(&source_producer, data3);
        drop(source_producer);

        let mut expected = data1.to_vec();
        expected.extend_from_slice(data2);
        expected.extend_from_slice(data3);
        assert_eq!(read_data_pipe(&harness, &dest_consumer), expected);
        harness.run_until_finished();
    }

    #[test]
    fn destroy_connector_in_on_finished_on_write_error() {
        let (harness, source_producer, dest_consumer) =
            Harness::new_with(DEFAULT_CAPACITY, DEFAULT_CAPACITY, true);
        write_all(&source_producer, b"data");
        // The destination is closed before the data is written.
        drop(dest_consumer);

        harness.run_until_finished();
        assert!(harness.connector.borrow().is_none());
    }
}
