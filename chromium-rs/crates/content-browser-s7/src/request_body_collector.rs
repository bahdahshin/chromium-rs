// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/devtools/request_body_collector.{h,cc}`.
//!
//! `RequestBodyCollector::collect` turns the elements of a request body into
//! byte vectors. Bytes elements are copied at once. Each data pipe element is
//! read through its `DataPipeGetter` by one `BodyReader`, and the completion
//! callback runs once every reader has finished.
//!
//! The C++ `mojo::DataPipeDrainer` is woken by a handle watcher when data
//! arrives. Mojo in this crate has no watchers, so a reader that finds the
//! pipe empty and still open posts a poll with [`POLL_INTERVAL`] on the
//! [`TaskQueue`] it was given, and reads again when the poll runs.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{self, DataPipeConsumer, DataPipeError};
use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::mojo::public::mojom::base::byte_size::ByteSize;
use chromium_mojom::services::network::public::mojom::data_pipe_getter::DataPipeGetter;
use services_network_s1::data_element::{DataElementBytes, DataElementDataPipe, DataElementTag};
use services_network_s1::resource_request_body::ResourceRequestBody;

/// `RequestBodyCollector::BodyEntry`: the bytes of one element, or the reason
/// that they could not be read.
pub type BodyEntry = Result<Vec<u8>, String>;

/// `RequestBodyCollector::CompletionCallback`.
pub type CompletionCallback = Box<dyn FnOnce(Vec<BodyEntry>)>;

/// The capacity of the pipe that a reader creates. It is the capacity that
/// `CreateDataPipe(nullptr)` uses in mojo: `kDefaultCapacity = 64 * 1024` in
/// `mojo/core/core_ipcz.cc`.
const PIPE_CAPACITY: usize = 64 * 1024;

/// How long a reader waits before it reads an empty pipe again. This replaces
/// the handle watcher of the C++ drainer. The value is chosen here; the C++
/// code has no such constant.
const POLL_INTERVAL: TimeDelta = TimeDelta::from_millis(1);

/// The error of an element that could not be read from its `DataPipeGetter`.
const ERROR_READING_BLOB: &str = "Error reading blob";

/// The error of an element that is neither bytes nor a readable data pipe.
const ERROR_UNSUPPORTED_ENTRY: &str = "Unsupported entry";

/// The error of a data pipe that ended before the size that the getter gave.
const ERROR_UNEXPECTED_END: &str = "Unexpected end of data";

/// `RequestBodyCollector`: the handle that keeps the readers alive.
///
/// Dropping it without the readers having finished cancels the collection:
/// the readers are released, and the callback is never run.
pub struct RequestBodyCollector {
    _state: Rc<RefCell<CollectorState>>,
}

/// The state that the readers report to.
struct CollectorState {
    bodies: Vec<BodyEntry>,
    /// The readers that have not finished, by element index. Each reader fills
    /// the entry of its own index, so the index is its id.
    readers: BTreeMap<usize, Rc<BodyReader>>,
    callback: Option<CompletionCallback>,
}

/// `RequestBodyCollector::BodyReader`: reads one data pipe element.
struct BodyReader {
    index: usize,
    collector: Weak<RefCell<CollectorState>>,
    queue: TaskQueue,
    inner: RefCell<ReaderInner>,
}

/// The state of one reader.
#[derive(Default)]
struct ReaderInner {
    /// The getter. The disconnect handler is set on it, so it must stay alive
    /// until the reader finishes.
    data_pipe_getter: Option<Remote<dyn DataPipeGetter>>,
    /// The size that the getter reported, in bytes.
    expected_size: usize,
    /// The bytes read so far. Not reserved in advance from the reported size,
    /// since that size comes from outside.
    bytes: Vec<u8>,
    consumer: Option<DataPipeConsumer>,
    /// The poll that is waiting to run, if any.
    poll: Option<TaskId>,
    finished: bool,
}

impl RequestBodyCollector {
    /// `RequestBodyCollector::Collect`.
    ///
    /// When every element is bytes or can be read without waiting for a
    /// getter, the callback runs right away, and `None` is returned. Otherwise
    /// the callback is deferred, and the returned collector must be kept until
    /// it runs.
    ///
    /// `queue` runs the pipe calls and the polls of the readers.
    pub fn collect(
        request_body: &ResourceRequestBody,
        callback: CompletionCallback,
        queue: &TaskQueue,
    ) -> Option<Self> {
        let elements = request_body.elements();
        let state = Rc::new(RefCell::new(CollectorState {
            bodies: vec![Ok(Vec::new()); elements.len()],
            readers: BTreeMap::new(),
            callback: None,
        }));

        for (index, element) in elements.iter().enumerate() {
            let entry = match element.r#type() {
                Some(DataElementTag::Bytes) => element
                    .get::<DataElementBytes>()
                    .map(|bytes| Ok(bytes.bytes().to_vec()))
                    .unwrap_or_else(|| Err(ERROR_UNSUPPORTED_ENTRY.to_string())),
                Some(DataElementTag::DataPipe) => {
                    let pending = element
                        .get::<DataElementDataPipe>()
                        .and_then(|pipe| pipe.clone_data_pipe_getter(queue));
                    match pending {
                        Some(pending) => {
                            BodyReader::start(&state, index, pending, queue);
                            continue;
                        }
                        None => Err(ERROR_UNSUPPORTED_ENTRY.to_string()),
                    }
                }
                Some(DataElementTag::File | DataElementTag::ChunkedDataPipe) | None => {
                    Err(ERROR_UNSUPPORTED_ENTRY.to_string())
                }
            };
            if let Some(body) = state.borrow_mut().bodies.get_mut(index) {
                *body = entry;
            }
        }

        if state.borrow().readers.is_empty() {
            let bodies = std::mem::take(&mut state.borrow_mut().bodies);
            callback(bodies);
            return None;
        }

        state.borrow_mut().callback = Some(callback);
        Some(Self { _state: state })
    }
}

impl CollectorState {
    /// `RequestBodyCollector::OnReaderComplete`. Stores the entry, and runs the
    /// callback when it was the last reader.
    fn on_reader_complete(state: &Rc<RefCell<Self>>, index: usize, entry: BodyEntry) {
        let (removed, done) = {
            let mut guard = state.borrow_mut();
            let reader = match guard.readers.remove(&index) {
                Some(reader) => reader,
                None => panic!("OnReaderComplete for a reader that is not pending"),
            };
            if let Some(body) = guard.bodies.get_mut(index) {
                *body = entry;
            }
            let done = if guard.readers.is_empty() {
                guard
                    .callback
                    .take()
                    .map(|callback| (callback, guard.bodies.clone()))
            } else {
                None
            };
            (reader, done)
        };
        // The reader is released outside the borrow, since its drop releases
        // the getter.
        drop(removed);
        if let Some((callback, bodies)) = done {
            callback(bodies);
        }
    }
}

impl BodyReader {
    /// Creates a reader for the getter, records it in the collector, and
    /// starts the read. Nothing completes during this call: the getter is
    /// called through the queue.
    fn start(
        state: &Rc<RefCell<CollectorState>>,
        index: usize,
        pending: PendingRemote<dyn DataPipeGetter>,
        queue: &TaskQueue,
    ) {
        let reader = Rc::new(BodyReader {
            index,
            collector: Rc::downgrade(state),
            queue: queue.clone(),
            inner: RefCell::new(ReaderInner::default()),
        });
        state.borrow_mut().readers.insert(index, Rc::clone(&reader));
        reader.start_read(pending);
    }

    /// Sets the disconnect handler, creates the pipe, and calls `Read`.
    fn start_read(self: &Rc<Self>, pending: PendingRemote<dyn DataPipeGetter>) {
        let getter = pending.bind();
        let weak = Rc::downgrade(self);
        getter.set_disconnect_handler(move || {
            if let Some(reader) = weak.upgrade() {
                reader.on_failure();
            }
        });
        let (producer, consumer) = bindings::data_pipe(PIPE_CAPACITY);
        let weak = Rc::downgrade(self);
        getter.call(move |getter| {
            getter.read(
                producer,
                Box::new(move |result| {
                    if let Some(reader) = weak.upgrade() {
                        reader.on_read_started(result);
                    }
                }),
            );
        });
        let mut inner = self.inner.borrow_mut();
        inner.data_pipe_getter = Some(getter);
        inner.consumer = Some(consumer);
    }

    /// `OnReadStarted`: the getter reported the size, or failed.
    fn on_read_started(self: &Rc<Self>, result: Result<ByteSize, i32>) {
        let size = match result {
            Ok(size) => size.size,
            Err(_) => {
                self.on_failure();
                return;
            }
        };
        match usize::try_from(size) {
            Ok(expected) => self.inner.borrow_mut().expected_size = expected,
            Err(_) => {
                self.on_failure();
                return;
            }
        }
        self.drain();
    }

    /// `OnFailure`: the getter disconnected, or failed to start.
    fn on_failure(self: &Rc<Self>) {
        self.finish(Err(ERROR_READING_BLOB.to_string()));
    }

    /// `OnDataComplete`, or the end of a drain that ran out of data.
    fn on_data_complete(self: &Rc<Self>) {
        let entry = {
            let mut inner = self.inner.borrow_mut();
            if inner.expected_size == inner.bytes.len() {
                Ok(std::mem::take(&mut inner.bytes))
            } else {
                Err(ERROR_UNEXPECTED_END.to_string())
            }
        };
        self.finish(entry);
    }

    /// Reads the pipe until it is empty, or until the producer closed it.
    fn drain(self: &Rc<Self>) {
        loop {
            let read = match self.inner.borrow().consumer.as_ref() {
                Some(consumer) => consumer.read(PIPE_CAPACITY),
                None => return,
            };
            match read {
                Ok(chunk) => self.on_data_available(&chunk),
                Err(DataPipeError::ShouldWait) => {
                    self.schedule_poll();
                    return;
                }
                Err(DataPipeError::Closed) => {
                    self.on_data_complete();
                    return;
                }
            }
        }
    }

    /// `OnDataAvailable`.
    ///
    /// # Panics
    ///
    /// Panics if the getter sent data although it reported a size of zero, as
    /// the `CHECK_NE` of the C++ does.
    fn on_data_available(&self, data: &[u8]) {
        let mut inner = self.inner.borrow_mut();
        assert!(
            inner.expected_size != 0,
            "data arrived for an element of size zero"
        );
        inner.bytes.extend_from_slice(data);
    }

    /// Posts the next read of the pipe.
    fn schedule_poll(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let id = self.queue.post_delayed(POLL_INTERVAL, move || {
            if let Some(reader) = weak.upgrade() {
                reader.inner.borrow_mut().poll = None;
                reader.drain();
            }
        });
        self.inner.borrow_mut().poll = Some(id);
    }

    /// Ends the reader with `entry`, and reports it to the collector. Does
    /// nothing if the reader already finished.
    fn finish(self: &Rc<Self>, entry: BodyEntry) {
        let (poll, consumer) = {
            let mut inner = self.inner.borrow_mut();
            if inner.finished {
                return;
            }
            inner.finished = true;
            (inner.poll.take(), inner.consumer.take())
        };
        if let Some(id) = poll {
            self.queue.cancel(id);
        }
        // The consumer is released before the collector runs the callback.
        drop(consumer);
        if let Some(state) = self.collector.upgrade() {
            CollectorState::on_reader_complete(&state, self.index, entry);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::cell::Cell;

    use chromium_base::task::RunLoop;
    use chromium_mojom::bindings::{DataPipeProducer, PendingReceiver, Receiver};
    use chromium_mojom::services::network::public::mojom::data_pipe_getter::DataPipeGetter;
    use std::path::PathBuf;

    const BYTES: &[u8] = b"don't panic!";

    /// The settings that a getter and its clones share.
    #[derive(Default)]
    struct GetterFlags {
        pipe_closed_early: Cell<bool>,
        start_error: Cell<i32>,
    }

    /// `network::TestDataPipeGetter`: writes `data` to the pipe in one read and
    /// closes it. It reports one byte more than `data` when `pipe_closed_early`
    /// is set, and `start_error` instead of a size when it is not zero. Clones
    /// serve the same data with the same settings, as in C++.
    struct FakeDataPipeGetter {
        data: Rc<Vec<u8>>,
        flags: Rc<GetterFlags>,
        /// The receivers of the clones. They close when this getter is dropped.
        clones: Rc<RefCell<Vec<Receiver<dyn DataPipeGetter>>>>,
    }

    impl DataPipeGetter for FakeDataPipeGetter {
        fn read(&self, pipe: DataPipeProducer, callback: Box<dyn FnOnce(Result<ByteSize, i32>)>) {
            let start_error = self.flags.start_error.get();
            if start_error != 0 {
                callback(Err(start_error));
                return;
            }
            let mut advertised = self.data.len() as u64;
            if self.flags.pipe_closed_early.get() {
                advertised += 1;
            }
            callback(Ok(ByteSize { size: advertised }));
            // The data fits in the pipe, so one write is enough. Dropping the
            // producer closes the pipe, as the C++ getter does after its write.
            let written = pipe.write_all_or_none(&self.data);
            assert_eq!(written, Ok(true));
        }

        fn clone(&self, receiver: PendingReceiver<dyn DataPipeGetter>) {
            let target: Rc<dyn DataPipeGetter> = Rc::new(FakeDataPipeGetter {
                data: Rc::clone(&self.data),
                flags: Rc::clone(&self.flags),
                clones: Rc::new(RefCell::new(Vec::new())),
            });
            let receiver = receiver.bind(target);
            self.clones.borrow_mut().push(receiver);
        }
    }

    /// A getter for a test, and the receiver that binds it. Dropping the
    /// guard closes the receiver, as destroying the C++ getter does.
    struct FakeGetter {
        flags: Rc<GetterFlags>,
        _receiver: Receiver<dyn DataPipeGetter>,
    }

    impl FakeGetter {
        fn set_pipe_closed_early(&self, closed_early: bool) {
            self.flags.pipe_closed_early.set(closed_early);
        }

        fn set_start_error(&self, error: i32) {
            self.flags.start_error.set(error);
        }
    }

    /// Appends a data pipe element that reads `data`.
    fn add_pipe_getter_with_data(
        body: &mut ResourceRequestBody,
        queue: &TaskQueue,
        data: &[u8],
    ) -> FakeGetter {
        let (remote, receiver) = bindings::pipe::<dyn DataPipeGetter>(queue);
        let flags = Rc::new(GetterFlags::default());
        let fake = Rc::new(FakeDataPipeGetter {
            data: Rc::new(data.to_vec()),
            flags: Rc::clone(&flags),
            clones: Rc::new(RefCell::new(Vec::new())),
        });
        let target: Rc<dyn DataPipeGetter> = fake;
        let receiver = receiver.bind(target);
        body.append_data_pipe(remote);
        FakeGetter {
            flags,
            _receiver: receiver,
        }
    }

    /// The test fixture: a queue, and the run loop that waits for the callback.
    struct Harness {
        queue: TaskQueue,
        run_loop: RunLoop,
        result: Rc<RefCell<Option<Vec<BodyEntry>>>>,
    }

    impl Harness {
        fn new() -> Self {
            Self {
                queue: TaskQueue::default(),
                run_loop: RunLoop::default(),
                result: Rc::new(RefCell::new(None)),
            }
        }

        /// `MakeCallback()`: stores the entries and quits the run loop.
        fn make_callback(&self) -> CompletionCallback {
            let result = Rc::clone(&self.result);
            let quit = self.run_loop.quit_closure();
            Box::new(move |entries| {
                *result.borrow_mut() = Some(entries);
                quit();
            })
        }

        /// `WaitCompletion()`.
        fn wait_completion(&self) {
            assert!(self.run_loop.run(&self.queue), "the callback did not run");
        }

        fn result(&self) -> Vec<BodyEntry> {
            self.result.borrow().clone().expect("the callback ran")
        }
    }

    fn ok(bytes: &[u8]) -> BodyEntry {
        Ok(bytes.to_vec())
    }

    fn err(text: &str) -> BodyEntry {
        Err(text.to_string())
    }

    #[test]
    fn empty() {
        let harness = Harness::new();
        let body = ResourceRequestBody::default();
        let collector =
            RequestBodyCollector::collect(&body, harness.make_callback(), &harness.queue);
        assert!(collector.is_none());
        // The callback runs right away for an empty body, with no entries.
        assert_eq!(harness.result(), Vec::<BodyEntry>::new());
    }

    #[test]
    fn only_bytes() {
        let harness = Harness::new();
        let body = ResourceRequestBody::create_from_copy_of_bytes(BYTES);
        let collector =
            RequestBodyCollector::collect(&body, harness.make_callback(), &harness.queue);
        assert!(collector.is_none());
        assert_eq!(harness.result(), vec![ok(BYTES)]);
    }

    #[test]
    fn unsupported_type() {
        let harness = Harness::new();
        let mut body = ResourceRequestBody::default();
        body.append_file_range(
            PathBuf::from("/etc/passwd"),
            0,
            42,
            chromium_base::time::Time::from_time_t(0),
        );
        let collector =
            RequestBodyCollector::collect(&body, harness.make_callback(), &harness.queue);
        assert!(collector.is_none());
        assert_eq!(harness.result(), vec![err("Unsupported entry")]);
    }

    #[test]
    fn pipe() {
        let harness = Harness::new();
        let mut body = ResourceRequestBody::default();
        let _pipe_getter = add_pipe_getter_with_data(&mut body, &harness.queue, BYTES);

        let collector =
            RequestBodyCollector::collect(&body, harness.make_callback(), &harness.queue);

        assert!(collector.is_some());
        harness.wait_completion();
        assert_eq!(harness.result(), vec![ok(BYTES)]);
    }

    #[test]
    fn pipe_insufficient_data() {
        let harness = Harness::new();
        let mut body = ResourceRequestBody::default();
        let pipe_getter = add_pipe_getter_with_data(&mut body, &harness.queue, BYTES);

        pipe_getter.set_pipe_closed_early(true);

        let collector =
            RequestBodyCollector::collect(&body, harness.make_callback(), &harness.queue);

        assert!(collector.is_some());
        harness.wait_completion();
        assert_eq!(harness.result(), vec![err("Unexpected end of data")]);
    }

    #[test]
    fn pipe_error() {
        let harness = Harness::new();
        let mut body = ResourceRequestBody::default();
        let pipe_getter = add_pipe_getter_with_data(&mut body, &harness.queue, BYTES);

        pipe_getter.set_start_error(13);

        let collector =
            RequestBodyCollector::collect(&body, harness.make_callback(), &harness.queue);

        assert!(collector.is_some());
        harness.wait_completion();
        assert_eq!(harness.result(), vec![err("Error reading blob")]);
    }

    #[test]
    fn pipe_disconnect() {
        let harness = Harness::new();
        let mut body = ResourceRequestBody::default();

        let (remote, receiver) = bindings::pipe::<dyn DataPipeGetter>(&harness.queue);
        body.append_data_pipe(remote);

        let collector =
            RequestBodyCollector::collect(&body, harness.make_callback(), &harness.queue);
        assert!(collector.is_some());

        drop(receiver);

        harness.wait_completion();
        assert_eq!(harness.result(), vec![err("Error reading blob")]);
    }

    #[test]
    fn early_termination() {
        let harness = Harness::new();
        let mut body = ResourceRequestBody::default();

        let (remote, _receiver) = bindings::pipe::<dyn DataPipeGetter>(&harness.queue);
        body.append_data_pipe(remote);

        let callback: CompletionCallback = Box::new(|_| panic!("Should not be called"));
        let collector = RequestBodyCollector::collect(&body, callback, &harness.queue);
        drop(collector);

        assert_eq!(harness.result.borrow().as_ref(), None);
        // Nothing is left to run: the reader was released with the collector.
        harness.queue.run_until_idle();
        assert_eq!(harness.result.borrow().as_ref(), None);
    }

    #[test]
    fn all_together_now() {
        const DELIMITER: &[u8] = b"-------------------";

        let harness = Harness::new();
        let mut body = ResourceRequestBody::default();
        body.append_copy_of_bytes(BYTES);

        let _pipe1 = add_pipe_getter_with_data(&mut body, &harness.queue, b"Pipe bytes 1");
        body.append_copy_of_bytes(DELIMITER);
        let _pipe2 = add_pipe_getter_with_data(&mut body, &harness.queue, b"Pipe bytes 2");
        body.append_copy_of_bytes(DELIMITER);
        let pipe3 = add_pipe_getter_with_data(&mut body, &harness.queue, b"");
        pipe3.set_pipe_closed_early(true);
        body.append_copy_of_bytes(DELIMITER);
        let pipe4 = add_pipe_getter_with_data(&mut body, &harness.queue, b"");
        body.append_copy_of_bytes(DELIMITER);

        let collector =
            RequestBodyCollector::collect(&body, harness.make_callback(), &harness.queue);
        assert!(collector.is_some());
        drop(pipe4);

        harness.wait_completion();
        assert_eq!(
            harness.result(),
            vec![
                ok(BYTES),
                ok(b"Pipe bytes 1"),
                ok(DELIMITER),
                ok(b"Pipe bytes 2"),
                ok(DELIMITER),
                err("Unexpected end of data"),
                ok(DELIMITER),
                err("Error reading blob"),
                ok(DELIMITER),
            ]
        );
    }
}
