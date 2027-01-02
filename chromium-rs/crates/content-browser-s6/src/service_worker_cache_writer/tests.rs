// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `service_worker_cache_writer`, ported from
//! service_worker_cache_writer_unittest.cc. The reader, writer and data pipe are
//! fakes that complete their operations when the test says so, as the C++ mocks
//! of service_worker_test_utils do.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as MojoHeaders;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use crypto_s1::reference::ReferencePrimitives;
use net_base_s2::net_error_list::{ERR_FAILED, ERR_IO_PENDING, OK};
use net_base_s4::io_buffer::{IOBuffer, VectorIOBuffer};
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;

use super::{
    ChecksumUpdateTiming, DataPipeConsumer, OnWriteCompleteCallback, PipeRead, PrepareReadCallback,
    ReadHeadCallback, ResourceReader, ResourceWriter, ServiceWorkerCacheWriter, WriteObserver,
};

/// The deps that the header parser needs, for the tests. No time is parsed.
struct TestDeps;

impl ResponseHeadersDeps for TestDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<chromium_base::time::Time> {
        None
    }
    fn time_from_string(&self, _text: &[u8]) -> Option<chromium_base::time::Time> {
        None
    }
    fn parse_content_type(
        &self,
        _value: &[u8],
        mime_type: &mut Vec<u8>,
        charset: &mut Vec<u8>,
        had_charset: &mut bool,
    ) {
        mime_type.clear();
        charset.clear();
        *had_charset = false;
    }
    fn cache_control_immutable_enabled(&self) -> bool {
        false
    }
    fn record_enumeration(
        &self,
        _histogram: &str,
        _sample: HttpStatusCode,
        _boundary: HttpStatusCode,
    ) {
    }
}

/// The bytes of a data pipe, shared by the fake reader and its consumer.
#[derive(Default)]
struct PipeState {
    data: VecDeque<u8>,
    closed: bool,
    armed: bool,
    on_ready: Option<Rc<dyn Fn()>>,
}

type Pipe = Rc<RefCell<PipeState>>;

/// Runs the watcher, if it is armed. It is armed once per wait.
fn notify_pipe(pipe: &Pipe) {
    let callback = {
        let mut state = pipe.borrow_mut();
        if state.armed {
            state.armed = false;
            state.on_ready.clone()
        } else {
            None
        }
    };
    if let Some(callback) = callback {
        callback();
    }
}

/// The consumer of a fake data pipe.
struct MockPipe(Pipe);

impl DataPipeConsumer for MockPipe {
    fn read(&mut self, buf: &mut [u8]) -> PipeRead {
        let mut state = self.0.borrow_mut();
        if state.data.is_empty() {
            return if state.closed {
                PipeRead::Closed
            } else {
                PipeRead::ShouldWait
            };
        }
        let count = buf.len().min(state.data.len());
        for slot in buf.iter_mut().take(count) {
            if let Some(byte) = state.data.pop_front() {
                *slot = byte;
            }
        }
        PipeRead::Data(count)
    }

    fn watch(&mut self, on_ready: Rc<dyn Fn()>) {
        self.0.borrow_mut().on_ready = Some(on_ready);
    }

    fn arm_or_notify(&mut self) {
        let callback = {
            let mut state = self.0.borrow_mut();
            if state.data.is_empty() && !state.closed {
                state.armed = true;
                None
            } else {
                state.on_ready.clone()
            }
        };
        if let Some(callback) = callback {
            callback();
        }
    }
}

/// A head with the given length, as the mock reader returns it.
fn read_head(length: usize) -> Box<URLResponseHead> {
    Box::new(URLResponseHead {
        content_length: length as i64,
        headers: Some(MojoHeaders {
            headers: b"HTTP/1.0 200 OK\0\0".to_vec(),
        }),
        ..Default::default()
    })
}

enum ExpectedRead {
    Head { length: usize, result: i32 },
    Data { data: Vec<u8>, length: usize },
}

struct ReaderState {
    expected: VecDeque<ExpectedRead>,
    pending_head: Option<ReadHeadCallback>,
    body: Option<Pipe>,
    connected: bool,
    disconnect_handler: Option<Box<dyn FnOnce()>>,
    queue: TaskQueue,
}

/// `MockServiceWorkerResourceReader`. Clones share the same state.
#[derive(Clone)]
struct MockReader(Rc<RefCell<ReaderState>>);

impl MockReader {
    fn new(queue: &TaskQueue) -> Self {
        Self(Rc::new(RefCell::new(ReaderState {
            expected: VecDeque::new(),
            pending_head: None,
            body: None,
            connected: true,
            disconnect_handler: None,
            queue: queue.clone(),
        })))
    }

    fn expect_read_response_head_ok(&self, length: usize) {
        self.0.borrow_mut().expected.push_back(ExpectedRead::Head {
            length,
            result: length as i32,
        });
    }

    fn expect_read_data_ok(&self, data: &str) {
        self.0.borrow_mut().expected.push_back(ExpectedRead::Data {
            data: data.as_bytes().to_vec(),
            length: data.len(),
        });
    }

    fn all_expected_reads_done(&self) -> bool {
        self.0.borrow().expected.is_empty()
    }

    /// `CompletePendingRead`: completes the first expected read, and runs the
    /// tasks that the completion made due.
    fn complete_pending_read(&self) {
        let next = self
            .0
            .borrow_mut()
            .expected
            .pop_front()
            .expect("a read is expected");
        match next {
            ExpectedRead::Head { length, result } => {
                let callback = self
                    .0
                    .borrow_mut()
                    .pending_head
                    .take()
                    .expect("a head read is pending");
                callback(result, Some(read_head(length)));
            }
            ExpectedRead::Data { data, length } => {
                let body = self.0.borrow().body.clone().expect("the body pipe exists");
                if length == 0 {
                    body.borrow_mut().closed = true;
                } else {
                    body.borrow_mut().data.extend(data.iter().take(length));
                }
                notify_pipe(&body);
            }
        }
        let queue = self.0.borrow().queue.clone();
        queue.run_until_idle();
    }

    /// The mock is destroyed: its pending read is dropped, and the disconnection
    /// handler runs as a task.
    fn disconnect(&self) {
        let (pending, handler, queue) = {
            let mut state = self.0.borrow_mut();
            state.connected = false;
            (
                state.pending_head.take(),
                state.disconnect_handler.take(),
                state.queue.clone(),
            )
        };
        drop(pending);
        if let Some(handler) = handler {
            let _ = queue.post(handler);
        }
    }
}

impl ResourceReader for MockReader {
    fn is_connected(&self) -> bool {
        self.0.borrow().connected
    }

    fn set_disconnect_handler(&self, handler: Box<dyn FnOnce()>) {
        self.0.borrow_mut().disconnect_handler = Some(handler);
    }

    fn read_response_head(&self, done: Box<dyn FnOnce(i32, Option<Box<URLResponseHead>>)>) {
        self.0.borrow_mut().pending_head = Some(done);
    }

    fn prepare_read_data(&self, done: PrepareReadCallback) {
        let pipe: Pipe = Rc::new(RefCell::new(PipeState::default()));
        {
            let mut state = self.0.borrow_mut();
            assert!(state.body.is_none(), "the body pipe is made once");
            state.body = Some(Rc::clone(&pipe));
        }
        done(Some(Box::new(MockPipe(pipe))));
    }

    fn read_data(&self) {}
}

enum ExpectedWrite {
    Head { length: usize, result: i32 },
    Data { length: usize, result: i32 },
}

struct WriterState {
    expected: VecDeque<ExpectedWrite>,
    pending: Option<Box<dyn FnOnce(i32)>>,
    connected: bool,
    disconnect_handler: Option<Box<dyn FnOnce()>>,
    queue: TaskQueue,
}

/// `MockServiceWorkerResourceWriter`. Clones share the same state.
#[derive(Clone)]
struct MockWriter(Rc<RefCell<WriterState>>);

impl MockWriter {
    fn new(queue: &TaskQueue) -> Self {
        Self(Rc::new(RefCell::new(WriterState {
            expected: VecDeque::new(),
            pending: None,
            connected: true,
            disconnect_handler: None,
            queue: queue.clone(),
        })))
    }

    fn expect_write_response_head_ok(&self, length: usize) {
        self.expect_write_response_head(length, length as i32);
    }

    fn expect_write_response_head(&self, length: usize, result: i32) {
        assert_ne!(result, ERR_IO_PENDING);
        self.0
            .borrow_mut()
            .expected
            .push_back(ExpectedWrite::Head { length, result });
    }

    fn expect_write_data_ok(&self, length: usize) {
        self.expect_write_data(length, length as i32);
    }

    fn expect_write_data(&self, length: usize, result: i32) {
        assert_ne!(result, ERR_IO_PENDING);
        self.0
            .borrow_mut()
            .expected
            .push_back(ExpectedWrite::Data { length, result });
    }

    fn all_expected_writes_done(&self) -> bool {
        self.0.borrow().expected.is_empty()
    }

    /// `CompletePendingWrite`: completes the first expected write, and runs the
    /// tasks that the completion made due.
    fn complete_pending_write(&self) {
        let result = match self
            .0
            .borrow_mut()
            .expected
            .pop_front()
            .expect("a write is expected")
        {
            ExpectedWrite::Head { result, .. } | ExpectedWrite::Data { result, .. } => result,
        };
        let done = self
            .0
            .borrow_mut()
            .pending
            .take()
            .expect("a write is pending");
        done(result);
        let queue = self.0.borrow().queue.clone();
        queue.run_until_idle();
    }

    fn disconnect(&self) {
        let (pending, handler, queue) = {
            let mut state = self.0.borrow_mut();
            state.connected = false;
            (
                state.pending.take(),
                state.disconnect_handler.take(),
                state.queue.clone(),
            )
        };
        drop(pending);
        if let Some(handler) = handler {
            let _ = queue.post(handler);
        }
    }
}

impl ResourceWriter for MockWriter {
    fn is_connected(&self) -> bool {
        self.0.borrow().connected
    }

    fn set_disconnect_handler(&self, handler: Box<dyn FnOnce()>) {
        self.0.borrow_mut().disconnect_handler = Some(handler);
    }

    fn write_response_head(&self, head: Box<URLResponseHead>, done: Box<dyn FnOnce(i32)>) {
        let (is_head, length, result) = match self.0.borrow().expected.front() {
            Some(ExpectedWrite::Head { length, result }) => (true, *length, *result),
            Some(ExpectedWrite::Data { length, result }) => (false, *length, *result),
            None => panic!("a write is expected"),
        };
        assert!(is_head, "a head was written where data was expected");
        if result > 0 {
            assert_eq!(length as i64, head.content_length);
        }
        self.0.borrow_mut().pending = Some(done);
    }

    fn write_data(&self, data: Vec<u8>, done: Box<dyn FnOnce(i32)>) {
        let (is_head, length, result) = match self.0.borrow().expected.front() {
            Some(ExpectedWrite::Head { length, result }) => (true, *length, *result),
            Some(ExpectedWrite::Data { length, result }) => (false, *length, *result),
            None => panic!("a write is expected"),
        };
        assert!(!is_head, "data was written where a head was expected");
        if result > 0 {
            assert_eq!(length, data.len());
        }
        self.0.borrow_mut().pending = Some(done);
    }
}

/// `MockServiceWorkerCacheWriterObserver`.
#[derive(Default)]
struct ObserverState {
    response_content_length: Option<i64>,
    response_headers: Option<Vec<u8>>,
    data_length: usize,
    data_set: bool,
    callback: Option<Box<dyn FnOnce(i32)>>,
    result: i32,
}

#[derive(Clone, Default)]
struct MockObserver(Rc<RefCell<ObserverState>>);

impl MockObserver {
    fn new() -> Self {
        let observer = Self::default();
        observer.0.borrow_mut().result = OK;
        observer
    }

    fn set_result(&self, result: i32) {
        self.0.borrow_mut().result = result;
    }

    /// Calls the callback that `will_write_data` was given, with `error`.
    fn complete(&self, error: i32) {
        let callback = self.0.borrow_mut().callback.take();
        if let Some(callback) = callback {
            callback(error);
        }
    }

    fn response_seen(&self) -> bool {
        self.0.borrow().response_content_length.is_some()
    }

    fn response_headers(&self) -> Option<Vec<u8>> {
        self.0.borrow().response_headers.clone()
    }

    fn response_content_length(&self) -> Option<i64> {
        self.0.borrow().response_content_length
    }

    fn data_length(&self) -> usize {
        self.0.borrow().data_length
    }

    fn data_seen(&self) -> bool {
        self.0.borrow().data_set
    }
}

impl WriteObserver for MockObserver {
    fn will_write_response_head(&self, response_head: &URLResponseHead) -> i32 {
        let mut state = self.0.borrow_mut();
        state.response_content_length = Some(response_head.content_length);
        state.response_headers = response_head.headers.as_ref().map(|h| h.headers.clone());
        OK
    }

    fn will_write_data(
        &self,
        _data: Rc<dyn IOBuffer>,
        length: usize,
        callback: Box<dyn FnOnce(i32)>,
    ) -> i32 {
        let mut state = self.0.borrow_mut();
        state.data_set = true;
        state.data_length = length;
        state.callback = Some(callback);
        state.result
    }
}

/// How a test makes its cache writer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Usage {
    Copy,
    WriteBack,
    Comparison,
}

/// The head that the tests write. It is 18 bytes, as the C++ array is.
fn written_head(length: usize) -> Box<URLResponseHead> {
    Box::new(URLResponseHead {
        content_length: length as i64,
        headers: Some(MojoHeaders {
            headers: b"HTTP/1.1 200 OK\0\0\0".to_vec(),
        }),
        ..Default::default()
    })
}

/// `ServiceWorkerCacheWriterTest`, with the fixture's members.
struct Fixture {
    queue: TaskQueue,
    readers: VecDeque<MockReader>,
    writers: VecDeque<MockWriter>,
    cache_writer: Option<Box<ServiceWorkerCacheWriter>>,
    write_complete: Rc<Cell<bool>>,
    last_error: Rc<Cell<i32>>,
    /// The mocks of the disconnection tests, which are not in the lists above.
    writer_: Option<MockWriter>,
    copy_reader_: Option<MockReader>,
    compare_reader_: Option<MockReader>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            queue: TaskQueue::default(),
            readers: VecDeque::new(),
            writers: VecDeque::new(),
            cache_writer: None,
            write_complete: Rc::new(Cell::new(false)),
            last_error: Rc::new(Cell::new(OK)),
            writer_: None,
            copy_reader_: None,
            compare_reader_: None,
        }
    }

    fn expect_reader(&mut self) -> MockReader {
        let reader = MockReader::new(&self.queue);
        self.readers.push_back(reader.clone());
        reader
    }

    fn expect_writer(&mut self) -> MockWriter {
        let writer = MockWriter::new(&self.queue);
        self.writers.push_back(writer.clone());
        writer
    }

    fn create_reader(&mut self) -> Box<dyn ResourceReader> {
        let reader = self.readers.pop_front().expect("a reader is expected");
        Box::new(reader)
    }

    fn create_writer(&mut self) -> Box<dyn ResourceWriter> {
        let writer = self.writers.pop_front().expect("a writer is expected");
        Box::new(writer)
    }

    /// Must be called after `expect_reader` and `expect_writer`.
    fn initialize(&mut self, usage: Usage, pause_when_not_identical: bool) {
        self.initialize_with_timing(
            usage,
            pause_when_not_identical,
            ChecksumUpdateTiming::CacheMismatch,
        );
    }

    fn initialize_with_timing(
        &mut self,
        usage: Usage,
        pause_when_not_identical: bool,
        timing: ChecksumUpdateTiming,
    ) {
        let queue = self.queue.clone();
        let cache_writer = match usage {
            Usage::Copy => {
                let copy_reader = self.create_reader();
                let writer = self.create_writer();
                ServiceWorkerCacheWriter::create_for_copy(
                    copy_reader,
                    writer,
                    0,
                    None,
                    &ReferencePrimitives,
                    queue,
                )
            }
            Usage::WriteBack => {
                let writer = self.create_writer();
                ServiceWorkerCacheWriter::create_for_write_back(
                    writer,
                    0,
                    &ReferencePrimitives,
                    queue,
                )
            }
            Usage::Comparison => {
                let compare_reader = self.create_reader();
                let copy_reader = self.create_reader();
                let writer = self.create_writer();
                ServiceWorkerCacheWriter::create_for_comparison(
                    compare_reader,
                    copy_reader,
                    writer,
                    0,
                    pause_when_not_identical,
                    timing,
                    &ReferencePrimitives,
                    queue,
                )
            }
        };
        self.cache_writer = Some(cache_writer);
    }

    fn cache(&self) -> &ServiceWorkerCacheWriter {
        self.cache_writer
            .as_deref()
            .expect("the cache writer exists")
    }

    fn write_callback(&self) -> OnWriteCompleteCallback {
        let complete = Rc::clone(&self.write_complete);
        let error = Rc::clone(&self.last_error);
        Box::new(move |result| {
            complete.set(true);
            error.set(result);
        })
    }

    fn write_complete(&self) -> bool {
        self.write_complete.get()
    }

    fn set_write_complete(&self, value: bool) {
        self.write_complete.set(value);
    }

    fn last_error(&self) -> i32 {
        self.last_error.get()
    }

    /// `WriteHeaders`: returns the result, or `ERR_IO_PENDING` if it waits.
    fn write_headers(&mut self, length: usize) -> i32 {
        let head = written_head(length);
        self.write_complete.set(false);
        let callback = self.write_callback();
        self.cache().maybe_write_headers(head, callback);
        if self.write_complete.get() {
            self.last_error.get()
        } else {
            ERR_IO_PENDING
        }
    }

    /// `WriteData`: returns the result, or `ERR_IO_PENDING` if it waits.
    fn write_data(&mut self, data: &str) -> i32 {
        let buffer: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::new(data.as_bytes().to_vec()));
        self.write_complete.set(false);
        let callback = self.write_callback();
        self.cache().maybe_write_data(buffer, data.len(), callback);
        if self.write_complete.get() {
            self.last_error.get()
        } else {
            ERR_IO_PENDING
        }
    }

    /// `InitializeForWriteBack`: the writer is not in the lists.
    fn initialize_for_write_back(&mut self) {
        let writer = MockWriter::new(&self.queue);
        self.writer_ = Some(writer.clone());
        let queue = self.queue.clone();
        self.cache_writer = Some(ServiceWorkerCacheWriter::create_for_write_back(
            Box::new(writer),
            0,
            &ReferencePrimitives,
            queue,
        ));
    }

    /// `InitializeForCopy`.
    fn initialize_for_copy(&mut self) {
        let writer = MockWriter::new(&self.queue);
        let copy_reader = MockReader::new(&self.queue);
        self.writer_ = Some(writer.clone());
        self.copy_reader_ = Some(copy_reader.clone());
        let queue = self.queue.clone();
        self.cache_writer = Some(ServiceWorkerCacheWriter::create_for_copy(
            Box::new(copy_reader),
            Box::new(writer),
            0,
            None,
            &ReferencePrimitives,
            queue,
        ));
    }

    /// `InitializeForComparison`.
    fn initialize_for_comparison(&mut self, pause_when_not_identical: bool) {
        let writer = MockWriter::new(&self.queue);
        let copy_reader = MockReader::new(&self.queue);
        let compare_reader = MockReader::new(&self.queue);
        self.writer_ = Some(writer.clone());
        self.copy_reader_ = Some(copy_reader.clone());
        self.compare_reader_ = Some(compare_reader.clone());
        let queue = self.queue.clone();
        self.cache_writer = Some(ServiceWorkerCacheWriter::create_for_comparison(
            Box::new(compare_reader),
            Box::new(copy_reader),
            Box::new(writer),
            0,
            pause_when_not_identical,
            ChecksumUpdateTiming::CacheMismatch,
            &ReferencePrimitives,
            queue,
        ));
    }

    /// `SimulateDisconnection`: destroys the mocks, then flushes the remotes.
    fn simulate_disconnection(&mut self) {
        if let Some(writer) = self.writer_.take() {
            writer.disconnect();
        }
        if let Some(reader) = self.copy_reader_.take() {
            reader.disconnect();
        }
        if let Some(reader) = self.compare_reader_.take() {
            reader.disconnect();
        }
        self.cache().flush_remotes_for_testing();
    }

    fn writer_mock(&self) -> &MockWriter {
        self.writer_.as_ref().expect("the writer mock exists")
    }

    fn copy_mock(&self) -> &MockReader {
        self.copy_reader_
            .as_ref()
            .expect("the copy reader mock exists")
    }

    fn compare_mock(&self) -> &MockReader {
        self.compare_reader_
            .as_ref()
            .expect("the compare reader mock exists")
    }
}

const PENDING: i32 = ERR_IO_PENDING;

// Passthrough tests: there is no existing reader, so the incoming data is
// written back to the cache directly.

#[test]
fn passthrough_headers_async() {
    let size: usize = 16;
    let mut f = Fixture::new();
    let writer = f.expect_writer();
    writer.expect_write_response_head_ok(size);
    f.initialize(Usage::WriteBack, false);
    assert_eq!(f.write_headers(size), PENDING);
    assert!(!f.write_complete());
    writer.complete_pending_write();
    assert!(f.write_complete());
    assert_eq!(f.last_error(), OK);
    assert!(writer.all_expected_writes_done());
    assert_eq!(f.cache().bytes_written(), 0);
}

#[test]
fn passthrough_data_async() {
    let data1 = "abcdef";
    let data2 = "ghijklmno";
    let response_size = data1.len() + data2.len();
    let mut f = Fixture::new();
    let writer = f.expect_writer();
    writer.expect_write_response_head_ok(response_size);
    writer.expect_write_data_ok(data1.len());
    writer.expect_write_data_ok(data2.len());
    f.initialize(Usage::WriteBack, false);
    assert_eq!(f.write_headers(response_size), PENDING);
    writer.complete_pending_write();
    assert_eq!(f.write_data(data1), PENDING);
    writer.complete_pending_write();
    assert!(f.write_complete());
    f.set_write_complete(false);
    assert_eq!(f.write_data(data2), PENDING);
    writer.complete_pending_write();
    assert!(f.write_complete());
    // SHA256 hash for "abcdefghijklmno".
    assert_eq!(
        f.cache().get_sha256_checksum(),
        "41C7760C50EFDE99BF574ED8FFFC7A6DD3405D546D3DA929B214C8945ACF8A97"
    );
    assert_eq!(f.last_error(), OK);
    assert!(writer.all_expected_writes_done());
}

#[test]
fn passthrough_headers_fail_async() {
    let size: usize = 16;
    let mut f = Fixture::new();
    let writer = f.expect_writer();
    writer.expect_write_response_head(size, ERR_FAILED);
    f.initialize(Usage::WriteBack, false);
    assert_eq!(f.write_headers(size), PENDING);
    assert!(!f.write_complete());
    writer.complete_pending_write();
    assert!(f.write_complete());
    assert_eq!(f.last_error(), ERR_FAILED);
    assert!(writer.all_expected_writes_done());
    assert_eq!(f.cache().bytes_written(), 0);
}

#[test]
fn passthrough_data_fail_async() {
    let data = "abcdef";
    let mut f = Fixture::new();
    let writer = f.expect_writer();
    writer.expect_write_response_head_ok(data.len());
    writer.expect_write_data(data.len(), ERR_FAILED);
    f.initialize(Usage::WriteBack, false);
    assert_eq!(f.write_headers(data.len()), PENDING);
    writer.complete_pending_write();
    assert_eq!(f.write_data(data), PENDING);
    writer.complete_pending_write();
    assert_eq!(f.last_error(), ERR_FAILED);
    assert!(f.write_complete());
    assert!(writer.all_expected_writes_done());
}

// Comparison tests: the cache writer has a reader for an existing cached
// response, so it compares the response being written against it.

#[test]
fn compare_data_ok_async() {
    let data1 = "abcdef";
    let response_size = data1.len();
    let mut f = Fixture::new();
    let reader = f.expect_reader();
    // The copy reader and writer are needed to create the cache writer.
    f.expect_reader();
    f.expect_writer();
    reader.expect_read_response_head_ok(response_size);
    reader.expect_read_data_ok(data1);
    f.initialize(Usage::Comparison, false);
    assert_eq!(f.write_headers(response_size), PENDING);
    reader.complete_pending_read();
    assert_eq!(f.write_data(data1), PENDING);
    reader.complete_pending_read();
    assert!(reader.all_expected_reads_done());
    assert_eq!(f.cache().bytes_written(), 0);
}

#[test]
fn compare_data_many_ok_async() {
    let expected_data = ["abcdef", "ghijkl", "mnopqr", "stuvwxyz"];
    let response_size: usize = expected_data.iter().map(|chunk| chunk.len()).sum();
    let mut f = Fixture::new();
    let reader = f.expect_reader();
    f.expect_reader();
    f.expect_writer();
    reader.expect_read_response_head_ok(response_size);
    for chunk in expected_data {
        reader.expect_read_data_ok(chunk);
    }
    f.initialize(Usage::Comparison, false);
    assert_eq!(f.write_headers(response_size), PENDING);
    reader.complete_pending_read();
    for chunk in expected_data {
        assert_eq!(f.write_data(chunk), PENDING);
        reader.complete_pending_read();
        assert_eq!(f.last_error(), OK);
    }
    assert!(reader.all_expected_reads_done());
    assert_eq!(f.cache().bytes_written(), 0);
}

/// Writes headers and three data blocks; data2 differs in the cached version.
/// The writer rewrites the headers and body, and the copy reader reads the
/// header and data1.
#[test]
fn compare_failed_copy() {
    let data1 = "abcdef";
    let cache_data2 = "ghijkl";
    let net_data2 = "mnopqr";
    let data3 = "stuvwxyz";
    let cache_response_size = data1.len() + cache_data2.len() + data3.len();
    let net_response_size = data1.len() + net_data2.len() + data3.len();
    let mut f = Fixture::new();
    let writer = f.expect_writer();
    let compare_reader = f.expect_reader();
    let copy_reader = f.expect_reader();
    compare_reader.expect_read_response_head_ok(cache_response_size);
    compare_reader.expect_read_data_ok(data1);
    compare_reader.expect_read_data_ok(cache_data2);
    copy_reader.expect_read_response_head_ok(cache_response_size);
    copy_reader.expect_read_data_ok(data1);
    writer.expect_write_response_head_ok(net_response_size);
    writer.expect_write_data_ok(data1.len());
    writer.expect_write_data_ok(net_data2.len());
    writer.expect_write_data_ok(data3.len());
    f.initialize(Usage::Comparison, false);
    assert_eq!(f.write_headers(net_response_size), PENDING);
    compare_reader.complete_pending_read();
    assert_eq!(f.last_error(), OK);
    assert_eq!(f.write_data(data1), PENDING);
    compare_reader.complete_pending_read();
    assert_eq!(f.last_error(), OK);
    assert_eq!(f.write_data(net_data2), PENDING);
    compare_reader.complete_pending_read();
    // At this point, the copy reader is asked to read the header and data1.
    copy_reader.complete_pending_read();
    writer.complete_pending_write();
    copy_reader.complete_pending_read();
    assert_eq!(f.last_error(), OK);
    writer.complete_pending_write();
    // A write of net_data2 to the writer.
    writer.complete_pending_write();
    // data3 goes directly to the response writer.
    assert_eq!(f.write_data(data3), PENDING);
    writer.complete_pending_write();
    assert!(writer.all_expected_writes_done());
    assert!(compare_reader.all_expected_reads_done());
    assert!(copy_reader.all_expected_reads_done());
}

/// The cached data is shorter than the network data.
#[test]
fn compare_failed_copy_short() {
    let data1 = "abcdef";
    let cache_data2 = "mnop";
    let net_data2 = "mnopqr";
    let data3 = "stuvwxyz";
    let cache_response_size = data1.len() + cache_data2.len() + data3.len();
    let net_response_size = data1.len() + net_data2.len() + data3.len();
    let mut f = Fixture::new();
    let writer = f.expect_writer();
    let compare_reader = f.expect_reader();
    let copy_reader = f.expect_reader();
    compare_reader.expect_read_response_head_ok(cache_response_size);
    compare_reader.expect_read_data_ok(data1);
    compare_reader.expect_read_data_ok(cache_data2);
    compare_reader.expect_read_data_ok(""); // EOF read
    copy_reader.expect_read_response_head_ok(cache_response_size);
    copy_reader.expect_read_data_ok(data1);
    writer.expect_write_response_head_ok(net_response_size);
    writer.expect_write_data_ok(data1.len());
    writer.expect_write_data_ok(net_data2.len());
    writer.expect_write_data_ok(data3.len());
    f.initialize(Usage::Comparison, false);
    assert_eq!(f.write_headers(net_response_size), PENDING);
    // Read the header from compare_reader.
    compare_reader.complete_pending_read();
    assert_eq!(f.last_error(), OK);
    assert_eq!(f.write_data(data1), PENDING);
    compare_reader.complete_pending_read();
    assert_eq!(f.last_error(), OK);
    assert_eq!(f.write_data(net_data2), PENDING);
    // Read cache_data2 and the EOF from compare_reader.
    compare_reader.complete_pending_read();
    compare_reader.complete_pending_read();
    // Then copy_reader reads the header and data1.
    copy_reader.complete_pending_read();
    writer.complete_pending_write();
    copy_reader.complete_pending_read();
    writer.complete_pending_write();
    assert_eq!(f.last_error(), OK);
    // net_data2 is written to the writer.
    writer.complete_pending_write();
    assert_eq!(f.write_data(data3), PENDING);
    writer.complete_pending_write();
    assert!(writer.all_expected_writes_done());
    assert!(compare_reader.all_expected_reads_done());
    assert!(copy_reader.all_expected_reads_done());
}

/// The cached data is longer than the network data.
#[test]
fn compare_failed_copy_long() {
    let data1 = "abcdef";
    let cache_data2 = "mnop";
    let net_data2 = "mnop";
    let cache_data3 = "qr";
    let cached_size = data1.len() + cache_data2.len() + cache_data3.len();
    let net_size = data1.len() + net_data2.len();
    let mut f = Fixture::new();
    let writer = f.expect_writer();
    let compare_reader = f.expect_reader();
    let copy_reader = f.expect_reader();
    compare_reader.expect_read_response_head_ok(cached_size);
    compare_reader.expect_read_data_ok(data1);
    compare_reader.expect_read_data_ok(cache_data2);
    // The comparison fails at the end of cache_data2, and then the network data
    // is written back from net_data2.
    copy_reader.expect_read_response_head_ok(cached_size);
    copy_reader.expect_read_data_ok(data1);
    copy_reader.expect_read_data_ok(net_data2);
    writer.expect_write_response_head_ok(net_size);
    writer.expect_write_data_ok(data1.len());
    writer.expect_write_data_ok(net_data2.len());
    f.initialize(Usage::Comparison, false);
    assert_eq!(f.write_headers(net_size), PENDING);
    compare_reader.complete_pending_read();
    assert_eq!(f.last_error(), OK);
    assert_eq!(f.write_data(data1), PENDING);
    compare_reader.complete_pending_read();
    assert_eq!(f.last_error(), OK);
    assert_eq!(f.write_data(net_data2), PENDING);
    compare_reader.complete_pending_read();
    assert_eq!(f.last_error(), OK);
    assert_eq!(f.write_data(""), PENDING);
    // The diff is found and copying starts.
    copy_reader.complete_pending_read();
    writer.complete_pending_write();
    copy_reader.complete_pending_read();
    writer.complete_pending_write();
    copy_reader.complete_pending_read();
    writer.complete_pending_write();
    assert_eq!(f.last_error(), OK);
    assert!(writer.all_expected_writes_done());
    assert!(compare_reader.all_expected_reads_done());
    assert!(copy_reader.all_expected_reads_done());
}

/// The compare reader does not complete in one read, so it issues another.
#[test]
fn multiple_comparison_in_single_write() {
    // Data for compare_reader: one byte per chunk.
    let data_from_cache = ["a", "b", "c"];
    // Data for the writer. The first two bytes come in a larger chunk.
    let data_from_net = ["ab", "x"];
    // Data for copy_reader: the comparison fails at the third byte.
    let data_to_copy = ["ab"];
    // The written data is identical with data_from_net.
    let data_expected = ["ab", "x"];
    let bytes_cached: usize = data_from_cache.iter().map(|d| d.len()).sum();
    let bytes_from_net: usize = data_from_net.iter().map(|d| d.len()).sum();
    let bytes_common: usize = data_to_copy.iter().map(|d| d.len()).sum();
    let mut f = Fixture::new();
    let writer = f.expect_writer();
    let compare_reader = f.expect_reader();
    let copy_reader = f.expect_reader();
    compare_reader.expect_read_response_head_ok(bytes_cached);
    for data in data_from_cache {
        compare_reader.expect_read_data_ok(data);
    }
    copy_reader.expect_read_response_head_ok(bytes_common);
    for data in data_to_copy {
        copy_reader.expect_read_data_ok(data);
    }
    writer.expect_write_response_head_ok(bytes_from_net);
    for data in data_expected {
        writer.expect_write_data_ok(data.len());
    }
    f.initialize(Usage::Comparison, false);
    assert_eq!(f.write_headers(bytes_from_net), PENDING);
    // Read the header from compare_reader.
    compare_reader.complete_pending_read();
    assert_eq!(f.last_error(), OK);
    for data in data_from_net {
        assert_eq!(f.write_data(data), PENDING);
        for _ in 0..data.len() {
            // Each chunk of data_from_cache is one byte.
            compare_reader.complete_pending_read();
            assert_eq!(f.last_error(), OK);
        }
    }
    // At the diff, the header and a chunk of the body are read from copy_reader.
    copy_reader.complete_pending_read();
    assert_eq!(f.last_error(), OK);
    writer.complete_pending_write();
    assert_eq!(f.last_error(), OK);
    copy_reader.complete_pending_read();
    assert_eq!(f.last_error(), OK);
    writer.complete_pending_write();
    assert_eq!(f.last_error(), OK);
    // data_from_net is written to the writer.
    writer.complete_pending_write();
    assert_eq!(f.last_error(), OK);
    assert!(writer.all_expected_writes_done());
    assert!(compare_reader.all_expected_reads_done());
    assert!(copy_reader.all_expected_reads_done());
}

/// pause_when_not_identical, with the write finishing asynchronously.
#[test]
fn pause_when_not_identical_async_write_data() {
    let data_from_cache = ["abcd"];
    let data_from_net = ["abxx"];
    let data_expected = ["abxx"];
    let bytes_cached: usize = data_from_cache.iter().map(|d| d.len()).sum();
    let bytes_from_net: usize = data_from_net.iter().map(|d| d.len()).sum();
    let bytes_expected: usize = data_expected.iter().map(|d| d.len()).sum();
    let mut f = Fixture::new();
    let writer = f.expect_writer();
    let compare_reader = f.expect_reader();
    let copy_reader = f.expect_reader();
    compare_reader.expect_read_response_head_ok(bytes_cached);
    for data in data_from_cache {
        compare_reader.expect_read_data_ok(data);
    }
    copy_reader.expect_read_response_head_ok(bytes_cached);
    writer.expect_write_response_head_ok(bytes_expected);
    for data in data_expected {
        writer.expect_write_data_ok(data.len());
    }
    f.initialize(Usage::Comparison, true);
    f.set_write_complete(false);
    assert_eq!(f.write_headers(bytes_from_net), PENDING);
    assert!(!f.write_complete());
    compare_reader.complete_pending_read();
    assert!(f.write_complete());
    // The comparison waits for the read of compare_reader, so the callback
    // does not run yet.
    f.set_write_complete(false);
    assert_eq!(f.write_data(data_from_net[0]), PENDING);
    assert!(!f.write_complete());
    // The stored data arrives. The comparison stops at the first block, and the
    // writer pauses with ERR_IO_PENDING.
    compare_reader.complete_pending_read();
    assert!(f.write_complete());
    assert_eq!(f.last_error(), PENDING);
    assert_eq!(f.cache().bytes_written(), 0);
    // Resume, with a callback that records its result.
    f.set_write_complete(false);
    let callback = f.write_callback();
    f.cache().resume(callback);
    assert!(!f.write_complete());
    // The header read from copy_reader finishes its work here.
    copy_reader.complete_pending_read();
    assert!(copy_reader.all_expected_reads_done());
    // The header write does not finish the writes to the storage.
    writer.complete_pending_write();
    assert!(!f.write_complete());
    assert_eq!(f.last_error(), PENDING);
    // The body write completes the work.
    writer.complete_pending_write();
    assert!(f.write_complete());
    assert_eq!(f.last_error(), OK);
    assert_eq!(f.cache().bytes_written(), bytes_expected as u64);
    assert!(writer.all_expected_writes_done());
    assert!(compare_reader.all_expected_reads_done());
}

/// A cache writer for copying a script, which finishes asynchronously.
#[test]
fn copy_script_async() {
    let data_from_cache = ["abcd"];
    let data_expected = ["abcd"];
    let bytes_cached: usize = data_from_cache.iter().map(|d| d.len()).sum();
    let bytes_expected: usize = data_expected.iter().map(|d| d.len()).sum();
    let mut f = Fixture::new();
    let writer = f.expect_writer();
    let copy_reader = f.expect_reader();
    copy_reader.expect_read_response_head_ok(bytes_cached);
    for data in data_from_cache {
        copy_reader.expect_read_data_ok(data);
    }
    writer.expect_write_response_head_ok(bytes_expected);
    for data in data_expected {
        writer.expect_write_data_ok(data.len());
    }
    f.initialize(Usage::Copy, false);
    f.set_write_complete(false);
    f.cache().start_copy(f.write_callback());
    assert!(!f.write_complete());
    // The header read does not finish the copy.
    copy_reader.complete_pending_read();
    assert!(!f.write_complete());
    // The header write does not finish the copy.
    writer.complete_pending_write();
    assert!(!f.write_complete());
    // The data read finishes the reads, but the write is not done yet.
    copy_reader.complete_pending_read();
    assert!(!f.write_complete());
    assert!(copy_reader.all_expected_reads_done());
    // The data write finishes the copy.
    writer.complete_pending_write();
    assert!(f.write_complete());
    assert_eq!(f.last_error(), OK);
    assert_eq!(f.cache().bytes_written(), bytes_expected as u64);
    assert!(writer.all_expected_writes_done());
}

/// A copy that reads several times and finishes asynchronously.
#[test]
fn copy_script_async_multiple_read() {
    let data_from_cache = ["a", "bc", "d"];
    let data_expected = ["a", "bc", "d"];
    let bytes_cached: usize = data_from_cache.iter().map(|d| d.len()).sum();
    let bytes_expected: usize = data_expected.iter().map(|d| d.len()).sum();
    let mut f = Fixture::new();
    let writer = f.expect_writer();
    let copy_reader = f.expect_reader();
    copy_reader.expect_read_response_head_ok(bytes_cached);
    for data in data_from_cache {
        copy_reader.expect_read_data_ok(data);
    }
    writer.expect_write_response_head_ok(bytes_expected);
    for data in data_expected {
        writer.expect_write_data_ok(data.len());
    }
    f.initialize(Usage::Copy, false);
    f.set_write_complete(false);
    f.cache().start_copy(f.write_callback());
    assert!(!f.write_complete());
    copy_reader.complete_pending_read();
    assert!(!f.write_complete());
    writer.complete_pending_write();
    assert!(!f.write_complete());
    // The read of block "a".
    copy_reader.complete_pending_read();
    assert!(!f.write_complete());
    // The write of block "a".
    writer.complete_pending_write();
    assert!(!f.write_complete());
    // The read of block "bc".
    copy_reader.complete_pending_read();
    assert!(!f.write_complete());
    // The write of block "bc".
    writer.complete_pending_write();
    assert!(!f.write_complete());
    // The read of block "d" finishes the reads.
    copy_reader.complete_pending_read();
    assert!(!f.write_complete());
    assert!(copy_reader.all_expected_reads_done());
    // The write of block "d" finishes the copy.
    writer.complete_pending_write();
    assert!(f.write_complete());
    assert_eq!(f.last_error(), OK);
    assert_eq!(f.cache().bytes_written(), bytes_expected as u64);
    assert!(writer.all_expected_writes_done());
}

#[test]
fn copy_script_with_updated_headers() {
    let data_from_cache = "abcd";
    let bytes_cached = data_from_cache.len();
    let mut f = Fixture::new();
    let writer = f.expect_writer();
    let copy_reader = f.expect_reader();
    copy_reader.expect_read_response_head_ok(bytes_cached);
    copy_reader.expect_read_data_ok(data_from_cache);
    writer.expect_write_response_head_ok(bytes_cached);
    writer.expect_write_data_ok(bytes_cached);
    let updated_headers = b"HTTP/1.1 200 OK\0Content-Security-Policy: script-src 'self'\0\0";
    let updated_response_head = Box::new(URLResponseHead {
        content_length: -1,
        headers: Some(MojoHeaders {
            headers: updated_headers.to_vec(),
        }),
        ..Default::default()
    });
    let copy_reader_box: Box<dyn ResourceReader> = Box::new(copy_reader.clone());
    let writer_box: Box<dyn ResourceWriter> = Box::new(writer.clone());
    let queue = f.queue.clone();
    f.cache_writer = Some(ServiceWorkerCacheWriter::create_for_copy(
        copy_reader_box,
        writer_box,
        0,
        Some(updated_response_head),
        &ReferencePrimitives,
        queue,
    ));
    let observer = Rc::new(MockObserver::new());
    f.cache()
        .set_write_observer(Some(observer.clone() as Rc<dyn WriteObserver>));
    f.set_write_complete(false);
    f.cache().start_copy(f.write_callback());
    assert!(!f.write_complete());
    copy_reader.complete_pending_read();
    assert!(observer.response_seen());
    let headers = observer
        .response_headers()
        .expect("the observer has headers");
    // The copy keeps the length of the cached body.
    assert_eq!(
        observer.response_content_length(),
        Some(bytes_cached as i64)
    );
    let parsed = HttpResponseHeaders::new(&TestDeps, &headers);
    assert_eq!(
        parsed.get_normalized_header(b"Content-Security-Policy"),
        Some(b"script-src 'self'".to_vec())
    );
    writer.complete_pending_write();
    copy_reader.complete_pending_read();
    writer.complete_pending_write();
    assert!(f.write_complete());
    assert_eq!(f.last_error(), OK);
    assert_eq!(f.cache().bytes_written(), bytes_cached as u64);
    assert!(writer.all_expected_writes_done());
    f.cache().set_write_observer(None);
}

/// The observer runs synchronously and the response writer runs asynchronously.
#[test]
fn observer_sync_response_writer_async() {
    let header_size: usize = 16;
    let data = "abcdef";
    let mut f = Fixture::new();
    let writer = f.expect_writer();
    writer.expect_write_response_head_ok(header_size);
    writer.expect_write_data_ok(data.len());
    f.initialize(Usage::WriteBack, false);
    let observer = Rc::new(MockObserver::new());
    f.cache()
        .set_write_observer(Some(observer.clone() as Rc<dyn WriteObserver>));
    assert_eq!(f.write_headers(header_size), PENDING);
    assert!(observer.response_seen());
    writer.complete_pending_write();
    assert!(f.write_complete());
    assert_eq!(f.last_error(), OK);
    assert_eq!(f.write_data(data), PENDING);
    assert_eq!(observer.data_length(), data.len());
    assert!(observer.data_seen());
    writer.complete_pending_write();
    assert!(f.write_complete());
    assert_eq!(f.last_error(), OK);
    f.cache().set_write_observer(None);
    assert!(writer.all_expected_writes_done());
    assert_eq!(f.cache().bytes_written(), data.len() as u64);
}

/// The observer and the response writer both run asynchronously.
#[test]
fn observer_async_response_writer_async() {
    let header_size: usize = 16;
    let data = "abcdef";
    let mut f = Fixture::new();
    let writer = f.expect_writer();
    writer.expect_write_response_head_ok(header_size);
    writer.expect_write_data_ok(data.len());
    f.initialize(Usage::WriteBack, false);
    let observer = Rc::new(MockObserver::new());
    observer.set_result(PENDING);
    f.cache()
        .set_write_observer(Some(observer.clone() as Rc<dyn WriteObserver>));
    assert_eq!(f.write_headers(header_size), PENDING);
    assert!(observer.response_seen());
    writer.complete_pending_write();
    assert!(f.write_complete());
    assert_eq!(f.last_error(), OK);
    assert_eq!(f.write_data(data), PENDING);
    observer.complete(OK);
    assert_eq!(observer.data_length(), data.len());
    assert!(observer.data_seen());
    writer.complete_pending_write();
    assert!(f.write_complete());
    assert_eq!(f.last_error(), OK);
    f.cache().set_write_observer(None);
    assert!(writer.all_expected_writes_done());
    assert_eq!(f.cache().bytes_written(), data.len() as u64);
}

/// The observer's WillWriteData fails synchronously.
#[test]
fn observer_sync_fail() {
    let header_size: usize = 16;
    let data = "abcdef";
    let mut f = Fixture::new();
    let writer = f.expect_writer();
    writer.expect_write_response_head_ok(header_size);
    writer.expect_write_data_ok(data.len());
    f.initialize(Usage::WriteBack, false);
    let observer = Rc::new(MockObserver::new());
    f.cache()
        .set_write_observer(Some(observer.clone() as Rc<dyn WriteObserver>));
    assert_eq!(f.write_headers(header_size), PENDING);
    assert!(observer.response_seen());
    writer.complete_pending_write();
    observer.set_result(ERR_FAILED);
    assert_eq!(f.write_data(data), ERR_FAILED);
    assert_eq!(f.cache().bytes_written(), 0);
    f.cache().set_write_observer(None);
}

/// The observer's WillWriteData fails asynchronously.
#[test]
fn observer_async_fail() {
    let header_size: usize = 16;
    let data = "abcdef";
    let mut f = Fixture::new();
    let writer = f.expect_writer();
    writer.expect_write_response_head_ok(header_size);
    writer.expect_write_data_ok(data.len());
    f.initialize(Usage::WriteBack, false);
    let observer = Rc::new(MockObserver::new());
    observer.set_result(PENDING);
    f.cache()
        .set_write_observer(Some(observer.clone() as Rc<dyn WriteObserver>));
    assert_eq!(f.write_headers(header_size), PENDING);
    assert!(observer.response_seen());
    writer.complete_pending_write();
    assert_eq!(f.write_data(data), PENDING);
    observer.complete(ERR_FAILED);
    assert!(f.write_complete());
    assert_eq!(f.last_error(), ERR_FAILED);
    assert_eq!(f.cache().bytes_written(), 0);
    f.cache().set_write_observer(None);
}

// The checksum of the written body. Its timing is a parameter of each test.

fn compare_data_ok_checksum(timing: ChecksumUpdateTiming) {
    let data = "abcdef";
    let response_size = data.len();
    let mut f = Fixture::new();
    let reader = f.expect_reader();
    f.expect_reader();
    f.expect_writer();
    reader.expect_read_response_head_ok(response_size);
    reader.expect_read_data_ok(data);
    f.initialize_with_timing(Usage::Comparison, false, timing);
    assert_eq!(f.write_headers(response_size), PENDING);
    reader.complete_pending_read();
    assert_eq!(f.write_data(data), PENDING);
    reader.complete_pending_read();
    assert!(reader.all_expected_reads_done());
    let expected = match timing {
        // SHA256("abcdef").
        ChecksumUpdateTiming::Always => {
            "BEF57EC7F53A6D40BEB640A780A639C83BC29AC8A9816F1FC6C5C6DCD93C4721"
        }
        // SHA256("") (nothing is written).
        ChecksumUpdateTiming::CacheMismatch => {
            "E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855"
        }
    };
    assert_eq!(f.cache().get_sha256_checksum(), expected);
}

fn compare_failed_checksum(timing: ChecksumUpdateTiming) {
    let data1 = "abcdef";
    let cache_data2 = "mnop";
    let net_data2 = "mnopqr";
    let data3 = "stuvwxyz";
    let cache_response_size = data1.len() + cache_data2.len() + data3.len();
    let net_response_size = data1.len() + net_data2.len() + data3.len();
    let mut f = Fixture::new();
    let writer = f.expect_writer();
    let compare_reader = f.expect_reader();
    let copy_reader = f.expect_reader();
    compare_reader.expect_read_response_head_ok(cache_response_size);
    compare_reader.expect_read_data_ok(data1);
    compare_reader.expect_read_data_ok(cache_data2);
    compare_reader.expect_read_data_ok(""); // EOF read
    copy_reader.expect_read_response_head_ok(cache_response_size);
    copy_reader.expect_read_data_ok(data1);
    writer.expect_write_response_head_ok(net_response_size);
    writer.expect_write_data_ok(data1.len());
    writer.expect_write_data_ok(net_data2.len());
    writer.expect_write_data_ok(data3.len());
    f.initialize_with_timing(Usage::Comparison, false, timing);
    assert_eq!(f.write_headers(net_response_size), PENDING);
    compare_reader.complete_pending_read();
    assert_eq!(f.last_error(), OK);
    assert_eq!(f.write_data(data1), PENDING);
    compare_reader.complete_pending_read();
    assert_eq!(f.last_error(), OK);
    assert_eq!(f.write_data(net_data2), PENDING);
    // Read cache_data2 and the EOF from compare_reader.
    compare_reader.complete_pending_read();
    compare_reader.complete_pending_read();
    // Then copy_reader reads the header and data1.
    copy_reader.complete_pending_read();
    writer.complete_pending_write();
    copy_reader.complete_pending_read();
    writer.complete_pending_write();
    assert_eq!(f.last_error(), OK);
    // net_data2 is written to the writer.
    writer.complete_pending_write();
    assert_eq!(f.write_data(data3), PENDING);
    writer.complete_pending_write();
    assert!(writer.all_expected_writes_done());
    assert!(compare_reader.all_expected_reads_done());
    assert!(copy_reader.all_expected_reads_done());
    // SHA256("abcdefmnopqrstuvwxyz").
    assert_eq!(
        f.cache().get_sha256_checksum(),
        "50DCEABE70B3474ACF0E608D9E77B1ED2700FB74431FA8D8E0ED62ECDA7DCFEB"
    );
}

#[test]
fn sha256_checksum_compare_data_ok_cache_mismatch() {
    compare_data_ok_checksum(ChecksumUpdateTiming::CacheMismatch);
}

#[test]
fn sha256_checksum_compare_data_ok_always() {
    compare_data_ok_checksum(ChecksumUpdateTiming::Always);
}

#[test]
fn sha256_checksum_compare_failed_cache_mismatch() {
    compare_failed_checksum(ChecksumUpdateTiming::CacheMismatch);
}

#[test]
fn sha256_checksum_compare_failed_always() {
    compare_failed_checksum(ChecksumUpdateTiming::Always);
}

// Disconnection tests: the remotes are disconnected at each point of a write.

#[test]
fn write_back_before_header() {
    let size: usize = 16;
    let mut f = Fixture::new();
    f.initialize_for_write_back();
    f.writer_mock().expect_write_response_head_ok(size);
    f.simulate_disconnection();
    assert_eq!(f.write_headers(size), ERR_FAILED);
}

#[test]
fn write_back_before_data() {
    let data1 = "abcdef";
    let response_size = data1.len();
    let mut f = Fixture::new();
    f.initialize_for_write_back();
    f.writer_mock().expect_write_response_head_ok(response_size);
    f.writer_mock().expect_write_data_ok(data1.len());
    assert_eq!(f.write_headers(response_size), PENDING);
    f.writer_mock().complete_pending_write();
    assert_eq!(f.last_error(), OK);
    assert!(f.write_complete());
    f.set_write_complete(false);
    f.simulate_disconnection();
    assert_eq!(f.write_data(data1), ERR_FAILED);
}

#[test]
fn write_back_during_data() {
    let data1 = "abcdef";
    let data2 = "ghijklmno";
    let response_size = data1.len() + data2.len();
    let mut f = Fixture::new();
    f.initialize_for_write_back();
    f.writer_mock().expect_write_response_head_ok(response_size);
    f.writer_mock().expect_write_data_ok(data1.len());
    f.writer_mock().expect_write_data_ok(data2.len());
    assert_eq!(f.write_headers(response_size), PENDING);
    f.writer_mock().complete_pending_write();
    assert_eq!(f.last_error(), OK);
    assert!(f.write_complete());
    f.set_write_complete(false);
    assert_eq!(f.write_data(data1), PENDING);
    f.writer_mock().complete_pending_write();
    assert_eq!(f.last_error(), OK);
    assert!(f.write_complete());
    f.set_write_complete(false);
    assert_eq!(f.write_data(data2), PENDING);
    f.simulate_disconnection();
    assert!(f.write_complete());
    assert_eq!(f.last_error(), ERR_FAILED);
}

#[test]
fn copy_before_start() {
    let data1 = "abcd";
    let response_size = data1.len();
    let mut f = Fixture::new();
    f.initialize_for_copy();
    f.writer_mock().expect_write_response_head_ok(response_size);
    f.writer_mock().expect_write_data_ok(data1.len());
    f.simulate_disconnection();
    f.set_write_complete(false);
    f.cache().start_copy(f.write_callback());
    assert!(f.write_complete());
    assert_eq!(f.last_error(), ERR_FAILED);
}

#[test]
fn copy_before_header_read() {
    let data1 = "abcd";
    let response_size = data1.len();
    let mut f = Fixture::new();
    f.initialize_for_copy();
    f.copy_mock().expect_read_response_head_ok(response_size);
    f.copy_mock().expect_read_data_ok(data1);
    f.writer_mock().expect_write_response_head_ok(response_size);
    f.writer_mock().expect_write_data_ok(data1.len());
    f.set_write_complete(false);
    f.cache().start_copy(f.write_callback());
    assert!(!f.write_complete());
    f.simulate_disconnection();
    assert_eq!(f.last_error(), ERR_FAILED);
    assert!(f.write_complete());
}

#[test]
fn copy_before_data_read() {
    let data1 = "abcd";
    let response_size = data1.len();
    let mut f = Fixture::new();
    f.initialize_for_copy();
    f.copy_mock().expect_read_response_head_ok(response_size);
    f.copy_mock().expect_read_data_ok(data1);
    f.writer_mock().expect_write_response_head_ok(response_size);
    f.writer_mock().expect_write_data_ok(data1.len());
    f.set_write_complete(false);
    f.cache().start_copy(f.write_callback());
    assert!(!f.write_complete());
    // The header read completes.
    f.copy_mock().complete_pending_read();
    assert_eq!(f.last_error(), OK);
    assert!(!f.write_complete());
    // The header write completes.
    f.writer_mock().complete_pending_write();
    assert_eq!(f.last_error(), OK);
    assert!(!f.write_complete());
    f.simulate_disconnection();
    assert_eq!(f.last_error(), ERR_FAILED);
    assert!(f.write_complete());
}

#[test]
fn copy_during_data_read() {
    let data1 = "abcd";
    let data2 = "efgh";
    let response_size = data1.len() + data2.len();
    let mut f = Fixture::new();
    f.initialize_for_copy();
    f.copy_mock().expect_read_response_head_ok(response_size);
    f.copy_mock().expect_read_data_ok(data1);
    f.copy_mock().expect_read_data_ok(data2);
    f.writer_mock().expect_write_response_head_ok(response_size);
    f.writer_mock().expect_write_data_ok(data1.len());
    f.writer_mock().expect_write_data_ok(data2.len());
    f.set_write_complete(false);
    f.cache().start_copy(f.write_callback());
    assert!(!f.write_complete());
    // The header read completes.
    f.copy_mock().complete_pending_read();
    assert_eq!(f.last_error(), OK);
    assert!(!f.write_complete());
    // The header write completes.
    f.writer_mock().complete_pending_write();
    assert_eq!(f.last_error(), OK);
    assert!(!f.write_complete());
    // The read of the first data chunk completes.
    f.copy_mock().complete_pending_read();
    assert_eq!(f.last_error(), OK);
    assert!(!f.write_complete());
    // The write of the first data chunk completes.
    f.writer_mock().complete_pending_write();
    assert_eq!(f.last_error(), OK);
    assert!(!f.write_complete());
    f.simulate_disconnection();
    assert_eq!(f.last_error(), ERR_FAILED);
    assert!(f.write_complete());
}

#[test]
fn comparison_before_header_read() {
    let data1 = "abcd";
    let response_size = data1.len();
    let mut f = Fixture::new();
    f.initialize_for_comparison(false);
    f.compare_mock().expect_read_response_head_ok(response_size);
    f.compare_mock().expect_read_data_ok(data1);
    assert_eq!(f.write_headers(response_size), PENDING);
    assert!(!f.write_complete());
    f.simulate_disconnection();
    assert_eq!(f.last_error(), ERR_FAILED);
    assert!(f.write_complete());
}

#[test]
fn comparison_before_data_write() {
    let data1 = "abcd";
    let response_size = data1.len();
    let mut f = Fixture::new();
    f.initialize_for_comparison(false);
    f.compare_mock().expect_read_response_head_ok(response_size);
    f.compare_mock().expect_read_data_ok(data1);
    // The header read completes.
    assert_eq!(f.write_headers(response_size), PENDING);
    assert!(!f.write_complete());
    f.compare_mock().complete_pending_read();
    assert!(f.write_complete());
    f.set_write_complete(false);
    f.simulate_disconnection();
    assert_eq!(f.write_data(data1), ERR_FAILED);
}

/// The remotes are disconnected during a copy that follows a failed comparison.
#[test]
fn comparison_during_copy() {
    let data1 = "abcdef";
    let cache_data2 = "ghijkl";
    let net_data2 = "mnopqr";
    let data3 = "stuvwxyz";
    let cache_response_size = data1.len() + cache_data2.len() + data3.len();
    let net_response_size = data1.len() + net_data2.len() + data3.len();
    let mut f = Fixture::new();
    f.initialize_for_comparison(false);
    f.compare_mock()
        .expect_read_response_head_ok(cache_response_size);
    f.compare_mock().expect_read_data_ok(data1);
    f.compare_mock().expect_read_data_ok(cache_data2);
    f.copy_mock()
        .expect_read_response_head_ok(cache_response_size);
    f.copy_mock().expect_read_data_ok(data1);
    f.writer_mock()
        .expect_write_response_head_ok(net_response_size);
    f.writer_mock().expect_write_data_ok(data1.len());
    f.writer_mock().expect_write_data_ok(net_data2.len());
    f.writer_mock().expect_write_data_ok(data3.len());
    // Complete the header comparison.
    assert_eq!(f.write_headers(net_response_size), PENDING);
    assert!(!f.write_complete());
    f.compare_mock().complete_pending_read();
    assert!(f.write_complete());
    f.set_write_complete(false);
    // Complete the data1 comparison.
    assert_eq!(f.write_data(data1), PENDING);
    assert!(!f.write_complete());
    f.compare_mock().complete_pending_read();
    assert!(f.write_complete());
    f.set_write_complete(false);
    // Finish the comparison of cache_data2 and net_data2.
    assert_eq!(f.write_data(net_data2), PENDING);
    assert!(!f.write_complete());
    f.compare_mock().complete_pending_read();
    // pause_when_not_identical is not enabled, so the callback waits.
    assert!(!f.write_complete());
    // copy_reader reads the header and data1, then writes them.
    f.copy_mock().complete_pending_read();
    f.writer_mock().complete_pending_write();
    f.copy_mock().complete_pending_read();
    f.writer_mock().complete_pending_write();
    // Complete the net_data2 write.
    f.writer_mock().complete_pending_write();
    assert!(f.write_complete());
    f.set_write_complete(false);
    assert_eq!(f.write_data(data3), PENDING);
    f.simulate_disconnection();
    assert_eq!(f.last_error(), ERR_FAILED);
    assert!(f.write_complete());
}

/// The remotes are disconnected before the comparison resumes.
#[test]
fn comparison_before_resume() {
    let data1 = "abcdef";
    let cache_data2 = "ghijkl";
    let net_data2 = "mnopqr";
    let data3 = "stuvwxyz";
    let cache_response_size = data1.len() + cache_data2.len() + data3.len();
    let net_response_size = data1.len() + net_data2.len() + data3.len();
    let mut f = Fixture::new();
    f.initialize_for_comparison(true);
    f.compare_mock()
        .expect_read_response_head_ok(cache_response_size);
    f.compare_mock().expect_read_data_ok(data1);
    f.compare_mock().expect_read_data_ok(cache_data2);
    f.copy_mock()
        .expect_read_response_head_ok(cache_response_size);
    f.copy_mock().expect_read_data_ok(data1);
    f.writer_mock()
        .expect_write_response_head_ok(net_response_size);
    f.writer_mock().expect_write_data_ok(data1.len());
    f.writer_mock().expect_write_data_ok(net_data2.len());
    f.writer_mock().expect_write_data_ok(data3.len());
    // Complete the header comparison.
    assert_eq!(f.write_headers(net_response_size), PENDING);
    assert!(!f.write_complete());
    f.compare_mock().complete_pending_read();
    assert!(f.write_complete());
    f.set_write_complete(false);
    // Complete the data1 comparison.
    assert_eq!(f.write_data(data1), PENDING);
    assert!(!f.write_complete());
    f.compare_mock().complete_pending_read();
    assert!(f.write_complete());
    f.set_write_complete(false);
    // Finish the comparison of cache_data2 and net_data2.
    assert_eq!(f.write_data(net_data2), PENDING);
    assert!(!f.write_complete());
    f.compare_mock().complete_pending_read();
    // pause_when_not_identical is enabled, so the callback runs with PENDING.
    assert!(f.write_complete());
    assert_eq!(f.last_error(), PENDING);
    f.simulate_disconnection();
    assert_eq!(f.write_data(data3), ERR_FAILED);
}
