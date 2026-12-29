// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `source_stream_to_data_pipe.rs`, ported from
//! `source_stream_to_data_pipe_unittest.cc`.
//!
//! The C++ tests use `net::MockSourceStream` (`net/filter/mock_source_stream`),
//! which is in no slice. Its read, asynchronous completion and checks are
//! ported here as [`MockSourceStream`], with the methods the tests call. The
//! C++ `TaskEnvironment` is replaced by [`Fixture::run_until_idle`], which runs
//! the writable callback of the watcher when the pipe is writable.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use net_base_s2::net_error_list::{ERR_ABORTED, ERR_FAILED, ERR_IO_PENDING, ERR_UNEXPECTED, OK};
use net_base_s4::io_buffer::IOBuffer;
use net_http_s1::source_stream_type::SourceStreamType;
use net_url_request_s3::source_stream::SourceStream;
use services_network_s4::data_pipe_to_source_stream::{MojoResult, SimpleWatcher};

use crate::net_adapters_tests::{new_pipe, read_data, FakeConsumer, SharedPipe};
use crate::source_stream_to_data_pipe::SourceStreamToDataPipe;

/// `net::MockSourceStream::Mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Sync,
    Async,
}

/// A read that the mock gives, queued by `add_read_result`.
#[derive(Clone, Debug)]
struct QueuedResult {
    data: Vec<u8>,
    error: i32,
    mode: Mode,
}

/// `net::MockSourceStream`.
struct MockSourceStream {
    results: VecDeque<QueuedResult>,
    read_one_byte_at_a_time: bool,
    always_report_has_more_bytes: bool,
    awaiting_completion: bool,
    dest_buffer: Option<Rc<dyn IOBuffer>>,
    dest_buffer_size: usize,
    callback: Option<Box<dyn FnOnce(i32)>>,
    expect_all_input_consumed: bool,
}

impl MockSourceStream {
    fn new() -> Self {
        Self {
            results: VecDeque::new(),
            read_one_byte_at_a_time: false,
            always_report_has_more_bytes: true,
            awaiting_completion: false,
            dest_buffer: None,
            dest_buffer_size: 0,
            callback: None,
            expect_all_input_consumed: true,
        }
    }

    fn set_read_one_byte_at_a_time(&mut self, value: bool) {
        self.read_one_byte_at_a_time = value;
    }

    fn set_always_report_has_more_bytes(&mut self, value: bool) {
        self.always_report_has_more_bytes = value;
    }

    fn set_expect_all_input_consumed(&mut self, value: bool) {
        self.expect_all_input_consumed = value;
    }

    fn awaiting_completion(&self) -> bool {
        self.awaiting_completion
    }

    /// `AddReadResult(data, error, mode)`.
    fn add_read_result(&mut self, data: &[u8], error: i32, mode: Mode) {
        if error == OK {
            // The read result is at most the 32k read buffer of FilterSourceStream.
            assert!(data.len() <= 32 * 1024);
        } else {
            assert!(data.is_empty(), "an error has no data");
        }
        if !data.is_empty() && self.read_one_byte_at_a_time {
            for byte in data {
                self.results.push_back(QueuedResult {
                    data: vec![*byte],
                    error: OK,
                    mode,
                });
            }
            return;
        }
        self.results.push_back(QueuedResult {
            data: data.to_vec(),
            error,
            mode,
        });
    }

    /// `Read(dest_buffer, buffer_size, callback)`.
    fn read(
        &mut self,
        dest_buffer: Rc<dyn IOBuffer>,
        buffer_size: i32,
        callback: Box<dyn FnOnce(i32)>,
    ) -> i32 {
        assert!(!self.awaiting_completion);
        let Some(front) = self.results.front().cloned() else {
            return ERR_UNEXPECTED;
        };
        assert!(buffer_size >= i32::try_from(front.data.len()).unwrap_or(i32::MAX));
        if front.mode == Mode::Async {
            self.awaiting_completion = true;
            self.dest_buffer = Some(dest_buffer);
            self.dest_buffer_size = usize::try_from(buffer_size).unwrap_or(0);
            self.callback = Some(callback);
            return ERR_IO_PENDING;
        }
        self.results.pop_front();
        assert!(dest_buffer.fill(&front.data), "the buffer holds the data");
        if front.error == OK {
            i32::try_from(front.data.len()).unwrap_or(i32::MAX)
        } else {
            front.error
        }
    }

    fn may_have_more_bytes(&self) -> bool {
        if self.always_report_has_more_bytes {
            return true;
        }
        !self.results.is_empty()
    }
}

impl Drop for MockSourceStream {
    fn drop(&mut self) {
        debug_assert!(!self.awaiting_completion);
        if self.expect_all_input_consumed {
            assert!(self.results.is_empty(), "all input was consumed");
        }
    }
}

/// `MockSourceStream::CompleteNextRead()`. The callback runs after the borrow
/// of the mock ends, since it may read the mock again.
fn complete_next_read(mock: &Rc<RefCell<MockSourceStream>>) {
    let (callback, result) = {
        let mut mock = mock.borrow_mut();
        assert!(mock.awaiting_completion);
        mock.awaiting_completion = false;
        let Some(read) = mock.results.pop_front() else {
            panic!("CHECK failed: a read is awaiting completion");
        };
        assert_eq!(Mode::Async, read.mode);
        assert!(mock.dest_buffer_size >= read.data.len());
        if let Some(dest) = mock.dest_buffer.take() {
            assert!(dest.fill(&read.data), "the buffer holds the data");
        }
        let result = if read.error == OK {
            i32::try_from(read.data.len()).unwrap_or(i32::MAX)
        } else {
            read.error
        };
        (mock.callback.take(), result)
    };
    let Some(callback) = callback else {
        panic!("CHECK failed: the read has a callback");
    };
    callback(result);
}

/// The mock, as the `SourceStream` that the adapter owns. The fixture keeps
/// another handle to it.
struct SharedMockSource(Rc<RefCell<MockSourceStream>>);

impl SourceStream for SharedMockSource {
    fn stream_type(&self) -> SourceStreamType {
        SourceStreamType::None
    }

    fn read(
        &mut self,
        dest_buffer: Rc<dyn IOBuffer>,
        buffer_size: i32,
        callback: Box<dyn FnOnce(i32)>,
    ) -> i32 {
        self.0.borrow_mut().read(dest_buffer, buffer_size, callback)
    }

    fn description(&self) -> String {
        String::new()
    }

    fn may_have_more_bytes(&self) -> bool {
        self.0.borrow().may_have_more_bytes()
    }
}

/// A completion callback of a source stream.
type Callback = Box<dyn FnOnce(i32)>;

/// `DummyPendingSourceStream`: every read is pending, and the callback is kept
/// for the test to take.
struct DummyPendingSource {
    callback: Rc<RefCell<Option<Callback>>>,
}

impl SourceStream for DummyPendingSource {
    fn stream_type(&self) -> SourceStreamType {
        SourceStreamType::None
    }

    fn read(
        &mut self,
        _dest_buffer: Rc<dyn IOBuffer>,
        _buffer_size: i32,
        callback: Box<dyn FnOnce(i32)>,
    ) -> i32 {
        *self.callback.borrow_mut() = Some(callback);
        ERR_IO_PENDING
    }

    fn description(&self) -> String {
        String::new()
    }

    fn may_have_more_bytes(&self) -> bool {
        true
    }
}

/// The `mojo::SimpleWatcher` of the tests. The fixture runs its callback when
/// the watcher is armed and the pipe is writable.
struct FakeWatcher {
    armed: Rc<Cell<bool>>,
}

impl SimpleWatcher for FakeWatcher {
    fn arm_or_notify(&mut self) {
        self.armed.set(true);
    }

    fn cancel(&mut self) {
        self.armed.set(false);
    }
}

/// The parameters of `SourceStreamToDataPipeTestParam`.
#[derive(Clone, Copy, Debug)]
struct Param {
    pipe_capacity: usize,
    mode: Mode,
    one_byte_at_a_time: bool,
}

const BIG_PIPE_CAPACITY: usize = 4096;
const SMALL_PIPE_CAPACITY: usize = 1;

/// The six parameter sets of `INSTANTIATE_TEST_SUITE_P`.
const PARAMS: [Param; 6] = [
    Param {
        pipe_capacity: BIG_PIPE_CAPACITY,
        mode: Mode::Sync,
        one_byte_at_a_time: false,
    },
    Param {
        pipe_capacity: BIG_PIPE_CAPACITY,
        mode: Mode::Async,
        one_byte_at_a_time: false,
    },
    Param {
        pipe_capacity: BIG_PIPE_CAPACITY,
        mode: Mode::Sync,
        one_byte_at_a_time: true,
    },
    Param {
        pipe_capacity: SMALL_PIPE_CAPACITY,
        mode: Mode::Sync,
        one_byte_at_a_time: true,
    },
    Param {
        pipe_capacity: BIG_PIPE_CAPACITY,
        mode: Mode::Async,
        one_byte_at_a_time: true,
    },
    Param {
        pipe_capacity: SMALL_PIPE_CAPACITY,
        mode: Mode::Async,
        one_byte_at_a_time: true,
    },
];

/// `SourceStreamToDataPipeTest`.
struct Fixture {
    mode: Mode,
    source: Rc<RefCell<MockSourceStream>>,
    pipe: SharedPipe,
    consumer: Option<FakeConsumer>,
    adapter: Option<SourceStreamToDataPipe>,
    armed: Rc<Cell<bool>>,
    callback_result: Rc<Cell<Option<i32>>>,
}

impl Fixture {
    /// `Init()`.
    fn new(param: Param) -> Self {
        let mut mock = MockSourceStream::new();
        mock.set_read_one_byte_at_a_time(param.one_byte_at_a_time);
        let source = Rc::new(RefCell::new(mock));
        let (pipe, producer, consumer) = new_pipe(param.pipe_capacity);
        let armed = Rc::new(Cell::new(false));
        let adapter = SourceStreamToDataPipe::new(
            Box::new(SharedMockSource(source.clone())),
            Box::new(producer),
            Box::new(FakeWatcher {
                armed: armed.clone(),
            }),
            FeatureList::default(),
        );
        Self {
            mode: param.mode,
            source,
            pipe,
            consumer: Some(consumer),
            adapter: Some(adapter),
            armed,
            callback_result: Rc::new(Cell::new(None)),
        }
    }

    fn adapter(&self) -> &SourceStreamToDataPipe {
        let Some(adapter) = self.adapter.as_ref() else {
            panic!("the adapter was destroyed");
        };
        adapter
    }

    fn add_read_result(&self, data: &[u8], error: i32) {
        self.source
            .borrow_mut()
            .add_read_result(data, error, self.mode);
    }

    /// `callback()`: records the result in `callback_result`.
    fn callback(&self) -> Box<dyn FnOnce(i32)> {
        let result = self.callback_result.clone();
        Box::new(move |value| result.set(Some(value)))
    }

    fn start(&self) {
        self.adapter().start(self.callback());
    }

    /// `CompleteReadsIfAsync()`.
    fn complete_reads_if_async(&self) {
        if self.mode == Mode::Async {
            while self.source.borrow().awaiting_completion() {
                complete_next_read(&self.source);
            }
        }
    }

    /// `RunUntilIdle()`: runs the writable callback of the watcher while it is
    /// armed and the pipe is writable, or its consumer is gone.
    fn run_until_idle(&self) {
        loop {
            if !self.armed.get() {
                break;
            }
            let writable = {
                let pipe = self.pipe.borrow();
                !pipe.consumer_open || pipe.data.len() < pipe.capacity
            };
            if !writable {
                break;
            }
            self.armed.set(false);
            let result = if self.pipe.borrow().consumer_open {
                MojoResult::Ok
            } else {
                MojoResult::FailedPrecondition
            };
            let Some(adapter) = self.adapter.as_ref() else {
                break;
            };
            adapter.on_data_pipe_writable(result);
        }
    }

    /// `ReadPipe(output)`: reads until an error or until the producer end is
    /// closed. Returns the value passed to the completion callback.
    fn read_pipe(&mut self, output: &mut Vec<u8>) -> i32 {
        loop {
            let read = match self.consumer.as_mut() {
                Some(consumer) => read_data(consumer, 16),
                None => Err(MojoResult::FailedPrecondition),
            };
            match read {
                Ok(bytes) => output.extend_from_slice(&bytes),
                Err(MojoResult::ShouldWait) => {
                    self.run_until_idle();
                    self.complete_reads_if_async();
                }
                Err(_) => break,
            }
        }
        let Some(result) = self.callback_result.get() else {
            panic!("the completion callback ran");
        };
        result
    }
}

#[test]
fn empty_stream() {
    for param in PARAMS {
        let mut fx = Fixture::new(param);
        fx.add_read_result(&[], OK);
        fx.start();

        let mut output = Vec::new();
        assert_eq!(OK, fx.read_pipe(&mut output));
        assert!(output.is_empty());
    }
}

#[test]
fn simple() {
    let message = b"Hello, world!";
    for param in PARAMS {
        let mut fx = Fixture::new(param);
        fx.add_read_result(message, OK);
        fx.add_read_result(&[], OK);
        fx.start();

        let mut output = Vec::new();
        assert_eq!(OK, fx.read_pipe(&mut output));
        assert_eq!(message.as_slice(), output.as_slice());
    }
}

#[test]
fn error() {
    let message = b"Hello, world!";
    for param in PARAMS {
        let mut fx = Fixture::new(param);
        fx.add_read_result(message, OK);
        fx.add_read_result(&[], ERR_FAILED);
        fx.start();

        let mut output = Vec::new();
        assert_eq!(ERR_FAILED, fx.read_pipe(&mut output));
        assert_eq!(message.as_slice(), output.as_slice());
    }
}

#[test]
fn consumer_closed() {
    for param in PARAMS {
        let mut fx = Fixture::new(param);
        fx.source.borrow_mut().set_expect_all_input_consumed(false);
        let message = vec![b'a'; param.pipe_capacity];
        fx.add_read_result(&message, OK);
        fx.start();

        // Closing the consumer end aborts the copy.
        fx.consumer = None;
        fx.complete_reads_if_async();
        fx.run_until_idle();

        assert_eq!(Some(ERR_ABORTED), fx.callback_result.get());
        // The adapter is dropped before `message` goes out of scope.
        fx.adapter = None;
    }
}

#[test]
fn may_have_more_bytes() {
    let message = b"Hello, world!";
    for param in PARAMS {
        let mut fx = Fixture::new(param);
        // Once the stream reports that it has no more bytes, the adapter stops
        // without reading again.
        fx.source
            .borrow_mut()
            .set_always_report_has_more_bytes(false);
        fx.add_read_result(message, OK);
        fx.start();

        let mut output = Vec::new();
        assert_eq!(OK, fx.read_pipe(&mut output));
        assert_eq!(message.as_slice(), output.as_slice());
    }
}

#[test]
fn completion_callback_after_destructed() {
    let slot: Rc<RefCell<Option<Callback>>> = Rc::new(RefCell::new(None));
    let (_pipe, producer, consumer) = new_pipe(1);
    let armed = Rc::new(Cell::new(false));
    let adapter = SourceStreamToDataPipe::new(
        Box::new(DummyPendingSource {
            callback: slot.clone(),
        }),
        Box::new(producer),
        Box::new(FakeWatcher {
            armed: armed.clone(),
        }),
        FeatureList::default(),
    );
    let called = Rc::new(Cell::new(false));
    let called_in_callback = called.clone();
    adapter.start(Box::new(move |_result| called_in_callback.set(true)));
    let Some(callback) = slot.borrow_mut().take() else {
        panic!("the read is pending, so the callback was kept");
    };

    // Destroy the adapter, then run the callback. It must not reach into the
    // destroyed adapter.
    drop(adapter);
    drop(consumer);
    callback(ERR_FAILED);
    assert!(!called.get());
}
