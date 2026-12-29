// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/shared_dictionary/shared_dictionary_data_pipe_writer.{h,cc}`.
//!
//! `SharedDictionaryDataPipeWriter` copies the body of a response into a
//! `SharedDictionaryWriter`, and into a new data pipe that is returned to the
//! caller. The data flows `consumer --> this --> producer`, and each chunk is
//! also appended to the writer.
//!
//! The mojo parts are traits here, since this crate has no data pipe that can
//! be read in two phases: [`DataPipeConsumerEnd`] and [`DataPipeProducerEnd`]
//! are the two ends, [`DataPipeFactory`] creates the new pipe, and each end
//! creates its watchers, which are [`SimpleWatcher`]s of `services-network-s4`.
//! The watcher callbacks are `Rc<dyn Fn(MojoResult)>`. The owner of the
//! watchers runs them, never from within a call that made them ready.
//!
//! The C++ `base::OnceCallback` `finish_callback` is a `Box<dyn FnOnce(bool)>`.
//! The writer is an `Rc<RefCell<dyn SharedDictionaryWriter>>`, since the caller
//! keeps a reference to it too, as in the C++.
//!
//! Where the C++ has `NOTREACHED()` for a result that the pipe cannot give
//! (`BeginReadData` returning `MOJO_RESULT_SHOULD_WAIT` after the watcher said
//! that the pipe is readable), this port arms the watcher again and waits.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use services_network_s4::data_pipe_to_source_stream::{
    DataPipeConsumerHandle, MojoResult, SimpleWatcher,
};
use services_network_s4::shared_dictionary_writer::SharedDictionaryWriter;
use services_network_s7::loading_params::{
    get_data_pipe_default_allocation_size, DataPipeAllocationSize,
};

/// `GetDataPipeBufferSize()`: the capacity of the new data pipe.
fn get_data_pipe_buffer_size() -> u32 {
    get_data_pipe_default_allocation_size(DataPipeAllocationSize::LargerSizeIfPossible)
}

/// The consumer end of a data pipe: the two-phase reads of
/// [`DataPipeConsumerHandle`], and a watcher on the readable and peer-closed
/// signals.
pub trait DataPipeConsumerEnd: DataPipeConsumerHandle {
    /// A `SimpleWatcher` with `ArmingPolicy::MANUAL` on the readable and
    /// peer-closed signals. It starts disarmed.
    fn watch_readable_or_peer_closed(
        &self,
        on_ready: Rc<dyn Fn(MojoResult)>,
    ) -> Box<dyn SimpleWatcher>;
}

/// The producer end of a data pipe.
pub trait DataPipeProducerEnd {
    /// `WriteData(buffer, MOJO_WRITE_DATA_FLAG_NONE)`. Returns how many bytes
    /// were written. Otherwise `ShouldWait` if the pipe is full, or
    /// `FailedPrecondition` if the consumer is gone.
    fn write_data(&mut self, buffer: &[u8]) -> Result<usize, MojoResult>;

    /// A `SimpleWatcher` with `ArmingPolicy::MANUAL` on the writable signal.
    fn watch_writable(&self, on_ready: Rc<dyn Fn(MojoResult)>) -> Box<dyn SimpleWatcher>;

    /// A `SimpleWatcher` with `ArmingPolicy::MANUAL` on the peer-closed signal.
    fn watch_peer_closed(&self, on_ready: Rc<dyn Fn(MojoResult)>) -> Box<dyn SimpleWatcher>;
}

/// `mojo::CreateDataPipe` with one byte per element.
pub trait DataPipeFactory {
    /// Creates a pipe with the given capacity in bytes, and returns its two
    /// ends. `None` if the pipe cannot be created.
    fn create_data_pipe(
        &self,
        capacity_num_bytes: u32,
    ) -> Option<(Box<dyn DataPipeProducerEnd>, Box<dyn DataPipeConsumerEnd>)>;
}

/// What is left to do once the writer is finished, as taken out of the state
/// by `MaybeFinish`. It runs after the state is no longer borrowed, since the
/// callback and the writer can run code of their own.
struct Completion {
    writer: Option<Rc<RefCell<dyn SharedDictionaryWriter>>>,
    /// Whether `Finish()` is called on the writer. It is not for an abort.
    finish_writer: bool,
    callback: Box<dyn FnOnce(bool)>,
    success: bool,
}

impl Completion {
    fn run(self) {
        if let Some(writer) = self.writer {
            if self.finish_writer {
                writer.borrow_mut().Finish();
            }
        }
        (self.callback)(self.success);
    }
}

/// The state of the writer. The watcher callbacks hold a `Weak` to it, so
/// dropping the writer drops the watchers, and the callbacks do nothing.
struct State {
    consumer: Option<Box<dyn DataPipeConsumerEnd>>,
    producer: Option<Box<dyn DataPipeProducerEnd>>,
    writer: Option<Rc<RefCell<dyn SharedDictionaryWriter>>>,
    consumer_watcher: Box<dyn SimpleWatcher>,
    producer_writable_watcher: Box<dyn SimpleWatcher>,
    producer_closed_watcher: Box<dyn SimpleWatcher>,
    completion_result: Option<bool>,
    data_pipe_operation_result: Option<bool>,
    finish_callback: Option<Box<dyn FnOnce(bool)>>,
}

/// Binds a watcher callback to the state, so that the handler runs with the
/// state borrowed, and the completion runs after the borrow ends.
fn bind(
    weak: &Weak<RefCell<State>>,
    handler: fn(&mut State) -> Option<Completion>,
) -> Rc<dyn Fn(MojoResult)> {
    let weak = weak.clone();
    Rc::new(move |_result| {
        if let Some(state) = weak.upgrade() {
            let completion = handler(&mut state.borrow_mut());
            if let Some(completion) = completion {
                completion.run();
            }
        }
    })
}

impl State {
    /// `ContinueReadWrite`: moves the data from the consumer to the producer,
    /// and to the writer.
    fn continue_read_write(&mut self) -> Option<Completion> {
        let (Some(consumer), Some(producer)) = (self.consumer.as_mut(), self.producer.as_mut())
        else {
            return None;
        };
        let buffer = match consumer.begin_read_data() {
            Ok(buffer) => buffer,
            Err(MojoResult::FailedPrecondition) => {
                // Successfully read the whole data.
                return self.finish_data_pipe_operation(true);
            }
            Err(_) => {
                // Nothing to read yet, although the watcher said readable.
                self.consumer_watcher.arm_or_notify();
                return None;
            }
        };
        let written = match producer.write_data(buffer) {
            Ok(written) => written.min(buffer.len()),
            Err(MojoResult::ShouldWait) => {
                consumer.end_read_data(0);
                self.producer_writable_watcher.arm_or_notify();
                return None;
            }
            Err(_) => {
                // The data pipe consumer is aborted.
                return self.finish_data_pipe_operation(false);
            }
        };
        if let (Some(writer), Some(chunk)) = (self.writer.as_ref(), buffer.get(..written)) {
            writer.borrow_mut().Append(chunk);
        }
        consumer.end_read_data(written);
        self.consumer_watcher.arm_or_notify();
        None
    }

    /// `OnPeerClosed`: the data pipe consumer is aborted.
    fn on_peer_closed(&mut self) -> Option<Completion> {
        self.finish_data_pipe_operation(false)
    }

    /// `FinishDataPipeOperation`: stops the watchers, drops both ends of the
    /// pipes, and then checks whether the writer can finish.
    fn finish_data_pipe_operation(&mut self, success: bool) -> Option<Completion> {
        debug_assert!(self.data_pipe_operation_result.is_none());
        self.data_pipe_operation_result = Some(success);
        self.consumer_watcher.cancel();
        self.producer_writable_watcher.cancel();
        self.producer_closed_watcher.cancel();
        let consumer = self.consumer.take();
        let producer = self.producer.take();
        drop(consumer);
        drop(producer);
        self.maybe_finish()
    }

    /// `MaybeFinish`. The callback is called once the data pipe operation and
    /// `OnComplete` have both happened, or as soon as either of them failed.
    fn maybe_finish(&mut self) -> Option<Completion> {
        if self.writer.is_none() || self.finish_callback.is_none() {
            return None;
        }
        let aborted = !self.data_pipe_operation_result.unwrap_or(true)
            || !self.completion_result.unwrap_or(true);
        if !aborted
            && (self.data_pipe_operation_result.is_none() || self.completion_result.is_none())
        {
            return None;
        }
        let callback = self.finish_callback.take()?;
        Some(Completion {
            writer: self.writer.take(),
            finish_writer: !aborted,
            callback,
            success: !aborted,
        })
    }
}

/// `network::SharedDictionaryDataPipeWriter`.
pub struct SharedDictionaryDataPipeWriter {
    state: Rc<RefCell<State>>,
}

impl SharedDictionaryDataPipeWriter {
    /// `Create`. Creates a new data pipe. The consumer that `body` held is
    /// read by the writer, and `body` becomes the consumer of the new pipe.
    /// Returns `None` if the new pipe cannot be created. Then `body` is not
    /// changed, and `finish_callback` is dropped without being called.
    pub fn create(
        factory: &dyn DataPipeFactory,
        body: &mut Box<dyn DataPipeConsumerEnd>,
        writer: Rc<RefCell<dyn SharedDictionaryWriter>>,
        finish_callback: Box<dyn FnOnce(bool)>,
    ) -> Option<Self> {
        let (producer, consumer) = factory.create_data_pipe(get_data_pipe_buffer_size())?;
        let input = std::mem::replace(body, consumer);
        let state = Rc::new_cyclic(|weak: &Weak<RefCell<State>>| {
            let consumer_watcher =
                input.watch_readable_or_peer_closed(bind(weak, State::continue_read_write));
            let producer_writable_watcher =
                producer.watch_writable(bind(weak, State::continue_read_write));
            let producer_closed_watcher =
                producer.watch_peer_closed(bind(weak, State::on_peer_closed));
            RefCell::new(State {
                consumer: Some(input),
                producer: Some(producer),
                writer: Some(writer),
                consumer_watcher,
                producer_writable_watcher,
                producer_closed_watcher,
                completion_result: None,
                data_pipe_operation_result: None,
                finish_callback: Some(finish_callback),
            })
        });
        {
            let mut state_ref = state.borrow_mut();
            state_ref.consumer_watcher.arm_or_notify();
            state_ref.producer_closed_watcher.arm_or_notify();
        }
        Some(Self { state })
    }

    /// `OnComplete`: the upstream says whether the whole body was read.
    pub fn on_complete(&self, success: bool) {
        let completion = {
            let mut state = self.state.borrow_mut();
            debug_assert!(state.completion_result.is_none());
            state.completion_result = Some(success);
            state.maybe_finish()
        };
        if let Some(completion) = completion {
            completion.run();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::collections::VecDeque;

    // A fake data pipe. It keeps what the writer relies on: a capacity, partial
    // writes, two-phase reads that consume nothing until `end_read_data`,
    // peer-closed signals, and watchers that run from `run_until_idle`, not from
    // within the call that made them ready. A watcher that is cancelled after
    // its callback was posted does not run the callback, as in mojo.

    /// A callback that a watcher has posted, with the watcher it belongs to.
    type PostedTask = (Weak<RefCell<Watcher>>, Rc<dyn Fn(MojoResult)>);

    /// The callbacks that the watchers have posted.
    #[derive(Default)]
    struct Tasks(RefCell<VecDeque<PostedTask>>);

    impl Tasks {
        /// `RunUntilIdle`: runs the posted callbacks until none is left.
        fn run_until_idle(&self) {
            loop {
                let next = self.0.borrow_mut().pop_front();
                let Some((weak, callback)) = next else { break };
                let Some(watcher) = weak.upgrade() else {
                    continue;
                };
                let fire = std::mem::replace(&mut watcher.borrow_mut().pending, false);
                if fire {
                    callback(MojoResult::Ok);
                }
            }
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Signal {
        ReadableOrPeerClosed,
        Writable,
        PeerClosed,
    }

    struct Watcher {
        signal: Signal,
        callback: Rc<dyn Fn(MojoResult)>,
        armed: bool,
        pending: bool,
    }

    struct Pipe {
        data: VecDeque<u8>,
        capacity: usize,
        producer_open: bool,
        consumer_open: bool,
        watchers: Vec<Weak<RefCell<Watcher>>>,
        tasks: Rc<Tasks>,
    }

    impl Pipe {
        fn is_ready(&self, signal: Signal) -> bool {
            match signal {
                Signal::ReadableOrPeerClosed => !self.data.is_empty() || !self.producer_open,
                Signal::Writable => self.data.len() < self.capacity || !self.consumer_open,
                Signal::PeerClosed => !self.consumer_open,
            }
        }
    }

    /// Posts each armed watcher of the pipe that is ready now, and disarms it.
    fn notify(pipe: &RefCell<Pipe>) {
        let mut posted = Vec::new();
        let tasks = {
            let mut pipe_ref = pipe.borrow_mut();
            pipe_ref.watchers.retain(|weak| weak.strong_count() > 0);
            for weak in &pipe_ref.watchers {
                let Some(watcher) = weak.upgrade() else {
                    continue;
                };
                let mut watcher_ref = watcher.borrow_mut();
                if watcher_ref.armed && pipe_ref.is_ready(watcher_ref.signal) {
                    watcher_ref.armed = false;
                    watcher_ref.pending = true;
                    posted.push((Rc::downgrade(&watcher), watcher_ref.callback.clone()));
                }
            }
            pipe_ref.tasks.clone()
        };
        for task in posted {
            tasks.0.borrow_mut().push_back(task);
        }
    }

    struct PipeWatcher {
        pipe: Rc<RefCell<Pipe>>,
        watcher: Rc<RefCell<Watcher>>,
    }

    impl SimpleWatcher for PipeWatcher {
        fn arm_or_notify(&mut self) {
            let signal = {
                let mut watcher = self.watcher.borrow_mut();
                watcher.armed = true;
                watcher.signal
            };
            let (ready, tasks) = {
                let pipe = self.pipe.borrow();
                (pipe.is_ready(signal), pipe.tasks.clone())
            };
            if ready {
                let callback = {
                    let mut watcher = self.watcher.borrow_mut();
                    watcher.armed = false;
                    watcher.pending = true;
                    watcher.callback.clone()
                };
                tasks
                    .0
                    .borrow_mut()
                    .push_back((Rc::downgrade(&self.watcher), callback));
            }
        }

        fn cancel(&mut self) {
            let mut watcher = self.watcher.borrow_mut();
            watcher.armed = false;
            watcher.pending = false;
        }
    }

    fn watch(
        pipe: &Rc<RefCell<Pipe>>,
        signal: Signal,
        on_ready: Rc<dyn Fn(MojoResult)>,
    ) -> Box<dyn SimpleWatcher> {
        let watcher = Rc::new(RefCell::new(Watcher {
            signal,
            callback: on_ready,
            armed: false,
            pending: false,
        }));
        pipe.borrow_mut().watchers.push(Rc::downgrade(&watcher));
        Box::new(PipeWatcher {
            pipe: pipe.clone(),
            watcher,
        })
    }

    struct FakeProducer {
        pipe: Rc<RefCell<Pipe>>,
    }

    impl Drop for FakeProducer {
        fn drop(&mut self) {
            self.pipe.borrow_mut().producer_open = false;
            notify(&self.pipe);
        }
    }

    impl DataPipeProducerEnd for FakeProducer {
        fn write_data(&mut self, buffer: &[u8]) -> Result<usize, MojoResult> {
            let written = {
                let mut pipe = self.pipe.borrow_mut();
                if !pipe.consumer_open {
                    return Err(MojoResult::FailedPrecondition);
                }
                let free = pipe.capacity.saturating_sub(pipe.data.len());
                if free == 0 && !buffer.is_empty() {
                    return Err(MojoResult::ShouldWait);
                }
                let n = buffer.len().min(free);
                pipe.data.extend(buffer.iter().take(n));
                n
            };
            notify(&self.pipe);
            Ok(written)
        }

        fn watch_writable(&self, on_ready: Rc<dyn Fn(MojoResult)>) -> Box<dyn SimpleWatcher> {
            watch(&self.pipe, Signal::Writable, on_ready)
        }

        fn watch_peer_closed(&self, on_ready: Rc<dyn Fn(MojoResult)>) -> Box<dyn SimpleWatcher> {
            watch(&self.pipe, Signal::PeerClosed, on_ready)
        }
    }

    struct FakeConsumer {
        pipe: Rc<RefCell<Pipe>>,
        /// The bytes of the last `begin_read_data`.
        current: Vec<u8>,
    }

    impl Drop for FakeConsumer {
        fn drop(&mut self) {
            self.pipe.borrow_mut().consumer_open = false;
            notify(&self.pipe);
        }
    }

    impl DataPipeConsumerHandle for FakeConsumer {
        fn begin_read_data(&mut self) -> Result<&[u8], MojoResult> {
            {
                let pipe = self.pipe.borrow();
                if pipe.data.is_empty() {
                    return Err(if pipe.producer_open {
                        MojoResult::ShouldWait
                    } else {
                        MojoResult::FailedPrecondition
                    });
                }
                self.current = pipe.data.iter().copied().collect();
            }
            Ok(&self.current)
        }

        fn end_read_data(&mut self, num_bytes_consumed: usize) {
            {
                let mut pipe = self.pipe.borrow_mut();
                let n = num_bytes_consumed.min(pipe.data.len());
                pipe.data.drain(..n);
            }
            notify(&self.pipe);
        }
    }

    impl DataPipeConsumerEnd for FakeConsumer {
        fn watch_readable_or_peer_closed(
            &self,
            on_ready: Rc<dyn Fn(MojoResult)>,
        ) -> Box<dyn SimpleWatcher> {
            watch(&self.pipe, Signal::ReadableOrPeerClosed, on_ready)
        }
    }

    struct FakeFactory {
        tasks: Rc<Tasks>,
    }

    impl DataPipeFactory for FakeFactory {
        fn create_data_pipe(
            &self,
            capacity_num_bytes: u32,
        ) -> Option<(Box<dyn DataPipeProducerEnd>, Box<dyn DataPipeConsumerEnd>)> {
            let pipe = Rc::new(RefCell::new(Pipe {
                data: VecDeque::new(),
                capacity: capacity_num_bytes as usize,
                producer_open: true,
                consumer_open: true,
                watchers: Vec::new(),
                tasks: self.tasks.clone(),
            }));
            Some((
                Box::new(FakeProducer { pipe: pipe.clone() }),
                Box::new(FakeConsumer {
                    pipe,
                    current: Vec::new(),
                }),
            ))
        }
    }

    /// `DummySharedDictionaryWriter`.
    #[derive(Default)]
    struct DummyWriter {
        data: Vec<String>,
        finished: bool,
    }

    impl SharedDictionaryWriter for DummyWriter {
        fn Append(&mut self, data: &[u8]) {
            self.data
                .push(String::from_utf8(data.to_vec()).expect("test data is UTF-8"));
        }

        fn Finish(&mut self) {
            self.finished = true;
        }
    }

    const TEST_DATA: &str = "hello world";
    const TEST_DATA1: &str = "hello ";
    const TEST_DATA2: &str = "world";

    /// The fixture of `SharedDictionaryDataPipeWriterTest`.
    struct Fixture {
        tasks: Rc<Tasks>,
        factory: FakeFactory,
        finish_result: Rc<Cell<Option<bool>>>,
        dummy_writer: Rc<RefCell<DummyWriter>>,
        /// `producer_handle_`: the input of the writer.
        producer: Option<Box<dyn DataPipeProducerEnd>>,
        /// `consumer_handle_`: the input before `create_writer`, the output after.
        consumer: Option<Box<dyn DataPipeConsumerEnd>>,
        writer: Option<SharedDictionaryDataPipeWriter>,
    }

    impl Fixture {
        fn new() -> Self {
            let tasks = Rc::new(Tasks::default());
            let factory = FakeFactory {
                tasks: tasks.clone(),
            };
            let (producer, consumer) = factory
                .create_data_pipe(get_data_pipe_buffer_size())
                .expect("the fake pipe can be created");
            Self {
                tasks,
                factory,
                finish_result: Rc::new(Cell::new(None)),
                dummy_writer: Rc::new(RefCell::new(DummyWriter::default())),
                producer: Some(producer),
                consumer: Some(consumer),
                writer: None,
            }
        }

        fn create_writer(&mut self) {
            let finish_result = self.finish_result.clone();
            let writer: Rc<RefCell<dyn SharedDictionaryWriter>> = self.dummy_writer.clone();
            let mut body = self.consumer.take().expect("the consumer is there");
            self.writer = SharedDictionaryDataPipeWriter::create(
                &self.factory,
                &mut body,
                writer,
                Box::new(move |result| finish_result.set(Some(result))),
            );
            self.consumer = Some(body);
        }

        /// `BlockingCopyFromString`: writes all of `data`, or returns false.
        fn copy_to_input(&mut self, data: &str) -> bool {
            match self.producer.as_mut() {
                Some(producer) => producer.write_data(data.as_bytes()) == Ok(data.len()),
                None => false,
            }
        }

        /// `GetDataInComsumerHandle`: the bytes of the output pipe, which are
        /// consumed only if `consume` is set.
        fn data_in_consumer(&mut self, consume: bool) -> String {
            let Some(consumer) = self.consumer.as_mut() else {
                return String::new();
            };
            let (len, output) = match consumer.begin_read_data() {
                Ok(buffer) => (buffer.len(), buffer.to_vec()),
                Err(_) => return String::new(),
            };
            consumer.end_read_data(if consume { len } else { 0 });
            String::from_utf8(output).expect("test data is UTF-8")
        }

        fn on_complete(&self, success: bool) {
            self.writer
                .as_ref()
                .expect("the writer is created")
                .on_complete(success);
        }

        fn run_until_idle(&self) {
            self.tasks.run_until_idle();
        }

        fn finish_result(&self) -> Option<bool> {
            self.finish_result.get()
        }

        fn written(&self) -> String {
            self.dummy_writer.borrow().data.concat()
        }

        fn writer_finished(&self) -> bool {
            self.dummy_writer.borrow().finished
        }
    }

    #[test]
    fn empty_input() {
        let mut f = Fixture::new();
        f.create_writer();
        // End of input data.
        f.producer = None;
        // Success signal from upstream.
        f.on_complete(true);
        f.run_until_idle();
        // Finish callback must be called with true.
        assert_eq!(f.finish_result(), Some(true));
        // No data must be written.
        assert!(f.dummy_writer.borrow().data.is_empty());
        // The writer must be finished.
        assert!(f.writer_finished());
        // Check the data in the output data pipe.
        assert_eq!("", f.data_in_consumer(false));
    }

    #[test]
    fn one_data_input() {
        let mut f = Fixture::new();
        f.create_writer();
        // Write the input data.
        assert!(f.copy_to_input(TEST_DATA));
        // End of input data.
        f.producer = None;
        // Success signal from upstream.
        f.on_complete(true);
        f.run_until_idle();
        // Finish callback must be called with true.
        assert_eq!(f.finish_result(), Some(true));
        // The data must be written.
        assert_eq!(TEST_DATA, f.written());
        // The writer must be finished.
        assert!(f.writer_finished());
        // Check the data in the output data pipe.
        assert_eq!(TEST_DATA, f.data_in_consumer(false));
    }

    #[test]
    fn delayed_on_complete() {
        let mut f = Fixture::new();
        f.create_writer();
        // Write the input data.
        assert!(f.copy_to_input(TEST_DATA));
        // End of input data.
        f.producer = None;
        f.run_until_idle();
        // The data must be written.
        assert_eq!(TEST_DATA, f.written());
        // The writer must not be finished.
        assert!(!f.writer_finished());
        // Success signal from upstream.
        f.on_complete(true);
        // Finish callback must be called with true.
        assert_eq!(f.finish_result(), Some(true));
        // The writer must be finished.
        assert!(f.writer_finished());
        // Check the data in the output data pipe.
        assert_eq!(TEST_DATA, f.data_in_consumer(false));
    }

    #[test]
    fn on_complete_and_end_of_input() {
        let mut f = Fixture::new();
        f.create_writer();
        // Success signal from upstream.
        f.on_complete(true);
        f.run_until_idle();
        // The writer must not be finished.
        assert!(!f.writer_finished());
        // Write the input data.
        assert!(f.copy_to_input(TEST_DATA));
        // End of input data.
        f.producer = None;
        f.run_until_idle();
        // The data must be written.
        assert_eq!(TEST_DATA, f.written());
        // The writer must be finished.
        assert!(f.writer_finished());
        // Finish callback must be called with true.
        assert_eq!(f.finish_result(), Some(true));
        // Check the data in the output data pipe.
        assert_eq!(TEST_DATA, f.data_in_consumer(false));
    }

    #[test]
    fn end_of_input_and_on_complete_failure() {
        let mut f = Fixture::new();
        f.create_writer();
        // Write the input data.
        assert!(f.copy_to_input(TEST_DATA));
        // End of input data.
        f.producer = None;
        f.run_until_idle();
        // The data must be written.
        assert_eq!(TEST_DATA, f.written());
        // The writer must not be finished.
        assert!(!f.writer_finished());
        // Failure from upstream.
        f.on_complete(false);
        // Finish callback must be called with false.
        assert_eq!(f.finish_result(), Some(false));
        // The writer must not be finished.
        assert!(!f.writer_finished());
        // Check the data in the output data pipe.
        assert_eq!(TEST_DATA, f.data_in_consumer(false));
    }

    #[test]
    fn on_complete_failure_and_end_of_input() {
        let mut f = Fixture::new();
        f.create_writer();
        // Write the input data.
        assert!(f.copy_to_input(TEST_DATA));
        f.run_until_idle();
        // The data must be written.
        assert_eq!(TEST_DATA, f.written());
        // The writer must not be finished.
        assert!(!f.writer_finished());
        // Failure from upstream.
        f.on_complete(false);
        // Finish callback must be called with false.
        assert_eq!(f.finish_result(), Some(false));
        // The writer must not be finished.
        assert!(!f.writer_finished());
        // Check the data in the output data pipe.
        assert_eq!(TEST_DATA, f.data_in_consumer(false));
        // End of input data.
        f.producer = None;
        f.run_until_idle();
        // The writer must not be finished.
        assert!(!f.writer_finished());
    }

    #[test]
    fn two_data_input_one_time_read() {
        let mut f = Fixture::new();
        f.create_writer();
        // Write the first input data.
        assert!(f.copy_to_input(TEST_DATA1));
        // Write the second input data.
        assert!(f.copy_to_input(TEST_DATA2));
        // End of input data.
        f.producer = None;
        // Success signal from upstream.
        f.on_complete(true);
        f.run_until_idle();
        // Finish callback must be called with true.
        assert_eq!(f.finish_result(), Some(true));
        // The data must be written.
        assert_eq!(format!("{TEST_DATA1}{TEST_DATA2}"), f.written());
        // The writer must be finished.
        assert!(f.writer_finished());
        // Check the data in the output data pipe.
        assert_eq!(
            format!("{TEST_DATA1}{TEST_DATA2}"),
            f.data_in_consumer(false)
        );
    }

    #[test]
    fn two_data_input_two_time_read() {
        let mut f = Fixture::new();
        f.create_writer();
        // Write the first input data.
        assert!(f.copy_to_input(TEST_DATA1));
        f.run_until_idle();
        // The first data must be written.
        assert_eq!(TEST_DATA1, f.written());
        // The writer has not finished.
        assert!(!f.writer_finished());
        // Check the data in the output data pipe.
        assert_eq!(TEST_DATA1, f.data_in_consumer(false));
        // Write the second input data.
        assert!(f.copy_to_input(TEST_DATA2));
        // End of input data.
        f.producer = None;
        // Success signal from upstream.
        f.on_complete(true);
        f.run_until_idle();
        // Finish callback must be called with true.
        assert_eq!(f.finish_result(), Some(true));
        // The data must be written.
        assert_eq!(format!("{TEST_DATA1}{TEST_DATA2}"), f.written());
        // The writer must be finished.
        assert!(f.writer_finished());
        // Check the data in the output data pipe.
        assert_eq!(
            format!("{TEST_DATA1}{TEST_DATA2}"),
            f.data_in_consumer(false)
        );
    }

    #[test]
    fn data_before_creating_data_pipe_writer() {
        let mut f = Fixture::new();
        // Write the data before creating a SharedDictionaryDataPipeWriter.
        assert!(f.copy_to_input(TEST_DATA));
        f.create_writer();
        // End of input data.
        f.producer = None;
        // Success signal from upstream.
        f.on_complete(true);
        f.run_until_idle();
        // Finish callback must be called with true.
        assert_eq!(f.finish_result(), Some(true));
        // The data must be written.
        assert_eq!(TEST_DATA, f.written());
        // The writer must be finished.
        assert!(f.writer_finished());
        // Check the data in the output data pipe.
        assert_eq!(TEST_DATA, f.data_in_consumer(false));
    }

    #[test]
    fn peer_closed() {
        let mut f = Fixture::new();
        f.create_writer();
        // Resetting `consumer_handle_` will be treated as aborted.
        f.consumer = None;
        f.run_until_idle();
        // Finish callback must be called with false.
        assert_eq!(f.finish_result(), Some(false));
        // The data must not be written.
        assert!(f.dummy_writer.borrow().data.is_empty());
        // The writer has not finished.
        assert!(!f.writer_finished());
    }

    #[test]
    fn read_and_peer_closed() {
        let mut f = Fixture::new();
        f.create_writer();
        // Write the input data.
        assert!(f.copy_to_input(TEST_DATA));
        // Resetting `consumer_handle_` will be treated as aborted.
        f.consumer = None;
        f.run_until_idle();
        // Finish callback must be called with false.
        assert_eq!(f.finish_result(), Some(false));
        // The data must not be written.
        assert!(f.dummy_writer.borrow().data.is_empty());
        // The writer has not finished.
        assert!(!f.writer_finished());
    }

    #[test]
    fn peer_closed_and_on_complete_failure() {
        let mut f = Fixture::new();
        f.create_writer();
        // Resetting `consumer_handle_` will be treated as aborted.
        f.consumer = None;
        f.run_until_idle();
        // Finish callback must be called with false.
        assert_eq!(f.finish_result(), Some(false));
        // The data must not be written.
        assert!(f.dummy_writer.borrow().data.is_empty());
        // The writer has not finished.
        assert!(!f.writer_finished());
        // Failure from upstream.
        f.on_complete(false);
        f.run_until_idle();
        // The writer has not finished.
        assert!(!f.writer_finished());
    }

    #[test]
    fn peer_closed_and_on_complete() {
        let mut f = Fixture::new();
        f.create_writer();
        // Resetting `consumer_handle_` will be treated as aborted.
        f.consumer = None;
        f.run_until_idle();
        // Finish callback must be called with false.
        assert_eq!(f.finish_result(), Some(false));
        // The data must not be written.
        assert!(f.dummy_writer.borrow().data.is_empty());
        // The writer has not finished.
        assert!(!f.writer_finished());
        // Success signal from upstream.
        f.on_complete(true);
        f.run_until_idle();
        // The writer has not finished.
        assert!(!f.writer_finished());
    }

    #[test]
    fn data_after_failed_on_complete_is_copied_but_not_appended() {
        let mut f = Fixture::new();
        f.create_writer();
        // The input data is not read yet when the upstream reports failure.
        assert!(f.copy_to_input(TEST_DATA));
        f.on_complete(false);
        // Finish callback must be called with false, at once.
        assert_eq!(f.finish_result(), Some(false));
        f.run_until_idle();
        // The writer was released, so no data is appended to it.
        assert!(f.dummy_writer.borrow().data.is_empty());
        assert!(!f.writer_finished());
        // The data still reaches the output data pipe.
        assert_eq!(TEST_DATA, f.data_in_consumer(false));
    }

    #[test]
    fn write_data_wait() {
        let mut f = Fixture::new();
        f.create_writer();
        let big = "x".repeat(get_data_pipe_buffer_size() as usize / 2);
        // Write the first big input data.
        assert!(f.copy_to_input(&big));
        // Write the second big input data.
        assert!(f.copy_to_input(&big));
        f.run_until_idle();
        // The first and the second data must be written.
        assert_eq!(format!("{big}{big}"), f.written());
        // The writer has not finished.
        assert!(!f.writer_finished());
        // Write the third big input data.
        assert!(f.copy_to_input(&big));
        f.run_until_idle();
        // The writer cannot write the new data to the full output pipe.
        assert_eq!(format!("{big}{big}"), f.written());
        assert!(!f.writer_finished());
        // Check the data in the output data pipe, and consume it.
        assert_eq!(format!("{big}{big}"), f.data_in_consumer(true));
        f.run_until_idle();
        // The third data must be written.
        assert_eq!(format!("{big}{big}{big}"), f.written());
        // The writer has not finished.
        assert!(!f.writer_finished());
        // End of input data.
        f.producer = None;
        // Success signal from upstream.
        f.on_complete(true);
        f.run_until_idle();
        // Finish callback must be called with true.
        assert_eq!(f.finish_result(), Some(true));
        // The writer must be finished.
        assert!(f.writer_finished());
    }
}
