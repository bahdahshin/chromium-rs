// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `chunked_data_pipe_upload_data_stream`, ported from
//! `services/network/chunked_data_pipe_upload_data_stream_unittest.cc`.
//!
//! The C++ fixture waits for the getter's calls in a `RunLoop`. Here the
//! [`TaskQueue`] runs them, and the watcher is a [`FakeWatcherFactory`]: a
//! watch fires when the test signals the pipe, after the test wrote to it, as
//! the mojo watcher does when the pipe becomes readable.

use super::*;

use std::cell::RefCell;

use crate::test_support::*;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, DataPipeProducer, Receiver};
use chromium_mojom::services::network::public::mojom::chunked_data_pipe_getter::ChunkedDataPipeGetter;
use net_base_s2::net_error_list::{ERR_FAILED, ERR_IO_PENDING, OK};

/// `TestChunkedDataPipeGetter`: a getter that the test answers.
#[derive(Default)]
struct GetterState {
    received_size_callback: bool,
    get_size_callback: Option<Box<dyn FnOnce(Option<u64>)>>,
    write_pipe: Option<DataPipeProducer>,
}

struct FakeChunkedDataPipeGetter(Rc<RefCell<GetterState>>);

impl ChunkedDataPipeGetter for FakeChunkedDataPipeGetter {
    fn get_size(&self, callback: Box<dyn FnOnce(Option<u64>)>) {
        let mut state = self.0.borrow_mut();
        assert!(!state.received_size_callback);
        assert!(state.get_size_callback.is_none());
        state.received_size_callback = true;
        state.get_size_callback = Some(callback);
    }

    fn start_reading(&self, pipe: DataPipeProducer) {
        let mut state = self.0.borrow_mut();
        assert!(state.write_pipe.is_none());
        assert!(state.received_size_callback);
        state.write_pipe = Some(pipe);
    }
}

/// One getter with its receiver. The receiver closes the pipe when dropped.
struct TestGetter {
    state: Rc<RefCell<GetterState>>,
    /// `receiver_`. `None` once the test closes the pipe.
    receiver: Option<Receiver<dyn ChunkedDataPipeGetter>>,
}

/// The fixture of `ChunkedDataPipeUploadDataStreamTest`.
struct Fixture {
    queue: TaskQueue,
    watcher_factory: Rc<FakeWatcherFactory>,
    getter: Option<TestGetter>,
    stream: Option<ChunkedDataPipeUploadDataStream>,
    get_size_callback: Option<Box<dyn FnOnce(Option<u64>)>>,
    write_pipe: Option<DataPipeProducer>,
}

impl Fixture {
    /// `ChunkedDataPipeUploadDataStreamTest()`: creates the stream and inits it.
    fn new() -> Self {
        let queue = TaskQueue::default();
        let watcher_factory = FakeWatcherFactory::new(&queue);
        let mut fixture = Self {
            queue,
            watcher_factory,
            getter: None,
            stream: None,
            get_size_callback: None,
            write_pipe: None,
        };
        fixture.create_and_init_chunked_upload_stream();
        fixture
    }

    fn create_and_init_chunked_upload_stream(&mut self) {
        self.create_chunked_upload_stream();
        self.init_chunked_upload_stream();
    }

    fn create_chunked_upload_stream(&mut self) {
        let (pending_remote, pending_receiver) = pipe::<dyn ChunkedDataPipeGetter>(&self.queue);
        let state = Rc::new(RefCell::new(GetterState::default()));
        let receiver = pending_receiver.bind(Rc::new(FakeChunkedDataPipeGetter(state.clone())));
        self.getter = Some(TestGetter {
            state,
            receiver: Some(receiver),
        });
        self.stream = Some(ChunkedDataPipeUploadDataStream::new(
            ResourceRequestBody::create_from_bytes(Vec::new()),
            pending_remote,
            self.watcher_factory.clone(),
        ));
    }

    fn init_chunked_upload_stream(&mut self) {
        // Nothing interesting happens before Init, so always wait for it in the
        // test fixture.
        let stream = self.stream.as_mut().expect("a stream");
        assert_eq!(OK, stream.init());
        self.get_size_callback = Some(self.wait_for_get_size());
        self.write_pipe = Some(self.wait_for_start_reading());
        assert!(self.stream().is_chunked());
        assert!(!self.stream().is_eof());
        assert!(!self.stream().is_in_memory());
    }

    fn stream(&self) -> &ChunkedDataPipeUploadDataStream {
        self.stream.as_ref().expect("a stream")
    }

    fn stream_mut(&mut self) -> &mut ChunkedDataPipeUploadDataStream {
        self.stream.as_mut().expect("a stream")
    }

    /// `WaitForGetSize()`: runs the queue until the getter has the callback.
    fn wait_for_get_size(&self) -> Box<dyn FnOnce(Option<u64>)> {
        self.queue.run_until_idle();
        let getter = self.getter.as_ref().expect("a getter");
        let callback = getter.state.borrow_mut().get_size_callback.take();
        callback.expect("GetSize should have been called")
    }

    /// `WaitForStartReading()`: runs the queue until the pipe is given.
    fn wait_for_start_reading(&self) -> DataPipeProducer {
        self.queue.run_until_idle();
        let getter = self.getter.as_ref().expect("a getter");
        let pipe = getter.state.borrow_mut().write_pipe.take();
        pipe.expect("StartReading should have been called")
    }

    /// `RunLoop().RunUntilIdle()`.
    fn run_until_idle(&self) {
        self.queue.run_until_idle();
    }

    /// `mojo::BlockingCopyFromString(data, write_pipe_)`, then the signal that
    /// the pipe is readable.
    fn copy_to_write_pipe(&mut self, data: &[u8]) {
        let pipe = self.write_pipe.as_ref().expect("a write pipe");
        let mut offset = 0;
        while offset < data.len() {
            match pipe.write(&data[offset..]) {
                Ok(written) => offset += written,
                // BlockingCopyFromString() reports a closed pipe, and the tests
                // ignore it.
                Err(_) => break,
            }
        }
        self.watcher_factory.signal(PipeSignal::Readable);
    }

    /// Replies to `GetSize` with `size`, as the callback of the test does.
    fn run_get_size_callback(&mut self, size: Option<u64>) {
        let callback = self.get_size_callback.take().expect("a GetSize callback");
        callback(size);
    }

    /// Takes the write pipe away, as the test closing the data pipe does.
    fn close_write_pipe(&mut self) {
        self.write_pipe = None;
        self.watcher_factory.signal(PipeSignal::PeerClosed);
    }

    /// `chunked_data_pipe_getter_->ClosePipe()`: closes the getter's receiver.
    fn close_getter_pipe(&mut self) {
        if let Some(getter) = self.getter.as_mut() {
            getter.receiver = None;
        }
    }

    /// `chunked_data_pipe_getter_.reset()`: destroys the getter.
    fn reset_getter(&mut self) {
        self.getter = None;
    }

    fn read(&mut self, buffer: &Rc<TestBuffer>, buf_len: usize, callback: &TestCallback) -> i32 {
        let shared: Rc<dyn WritableIOBuffer> = buffer.clone();
        self.stream_mut().read(shared, buf_len, callback.callback())
    }

    /// `Init`, then the getter's `StartReading`, which gives the write pipe.
    fn init_again(&mut self) {
        assert_eq!(OK, self.stream_mut().init());
        self.write_pipe = Some(self.wait_for_start_reading());
    }
}

/// `Test just reading through the response body once, where reads are
/// initiated before data is received.`
#[test]
fn read_before_data_ready() {
    let data = b"1234567890";
    for consumer_read_size in [5usize, 10, 20] {
        for num_writes in 0..3 {
            let mut fixture = Fixture::new();
            for _ in 0..num_writes {
                let mut read_data = Vec::new();
                while read_data.len() < data.len() {
                    let callback = TestCallback::default();
                    let buffer = TestBuffer::new(consumer_read_size);
                    let rv = fixture.read(&buffer, consumer_read_size, &callback);
                    if read_data.is_empty() {
                        fixture.copy_to_write_pipe(data);
                    }
                    let result = callback.get_result(&fixture.queue, rv);
                    assert!(0 < result);
                    assert!(result as usize <= consumer_read_size);
                    read_data.extend(buffer.data(result as usize));
                    assert!(!fixture.stream().is_eof());
                }
                assert_eq!(read_data, data);
            }
            let callback = TestCallback::default();
            let buffer = TestBuffer::new(consumer_read_size);
            let rv = fixture.read(&buffer, consumer_read_size, &callback);
            assert_eq!(ERR_IO_PENDING, rv);
            let size = u64::try_from(num_writes * data.len()).unwrap_or(0);
            fixture.run_get_size_callback(Some(size));
            assert_eq!(OK, callback.get_result(&fixture.queue, rv));
            assert!(fixture.stream().is_eof());
        }
    }
}

/// `Test just reading through the response body once, where reads are
/// initiated after data has been received.`
#[test]
fn read_after_data_ready() {
    let data = b"1234567890";
    for consumer_read_size in [5usize, 10, 20] {
        for num_writes in 0..3 {
            let mut fixture = Fixture::new();
            for _ in 0..num_writes {
                fixture.copy_to_write_pipe(data);
                fixture.run_until_idle();
                let mut read_data = Vec::new();
                while read_data.len() < data.len() {
                    let buffer = TestBuffer::new(consumer_read_size);
                    let callback = TestCallback::default();
                    let rv = fixture.read(&buffer, consumer_read_size, &callback);
                    assert!(0 < rv);
                    assert!(rv as usize <= consumer_read_size);
                    read_data.extend(buffer.data(rv as usize));
                    assert!(!fixture.stream().is_eof());
                }
                assert_eq!(read_data, data);
            }
            let size = u64::try_from(num_writes * data.len()).unwrap_or(0);
            fixture.run_get_size_callback(Some(size));
            fixture.run_until_idle();
            let callback = TestCallback::default();
            let buffer = TestBuffer::new(consumer_read_size);
            assert_eq!(OK, fixture.read(&buffer, consumer_read_size, &callback));
            assert!(fixture.stream().is_eof());
        }
    }
}

/// `Test the case where the URLRequest reads through the request body multiple
/// times, as can happen in the case of redirects or retries.`
#[test]
fn multiple_read_through() {
    let data = b"1234567890";
    let mut fixture = Fixture::new();
    // Send size up front: cases where the size is not known are checked
    // elsewhere.
    fixture.run_get_size_callback(Some(data.len() as u64));
    fixture.run_until_idle();
    // 3 is an arbitrary number greater than 1.
    for i in 0..3 {
        // Already initialized before the loop runs for the first time.
        if i != 0 {
            fixture.init_again();
        }
        fixture.copy_to_write_pipe(data);
        let mut read_data = Vec::new();
        while read_data.len() < data.len() {
            let callback = TestCallback::default();
            let buffer = TestBuffer::new(data.len());
            let rv = fixture.read(&buffer, data.len(), &callback);
            let result = callback.get_result(&fixture.queue, rv);
            assert!(0 < result);
            assert!(result as usize <= data.len());
            read_data.extend(buffer.data(result as usize));
            assert_eq!(read_data.len() == data.len(), fixture.stream().is_eof());
        }
        assert_eq!(read_data, data);
        let callback = TestCallback::default();
        let buffer = TestBuffer::new(1);
        let rv = fixture.read(&buffer, 1, &callback);
        assert_eq!(OK, callback.get_result(&fixture.queue, rv));
        assert!(fixture.stream().is_eof());
        fixture.stream_mut().reset();
    }
}

/// `Test the case where the URLRequest partially reads through the request body
/// multiple times, as can happen in the case of retries. The size is known from
/// the start.`
#[test]
fn multiple_partial_read_through_with_known_size() {
    let data = b"1234567890";
    let mut fixture = Fixture::new();
    fixture.run_get_size_callback(Some(data.len() as u64));
    // Wait for the stream to learn the size, to avoid any races.
    fixture.run_until_idle();
    // In each iteration, read through more of the body. Reset the stream after
    // each loop iteration but the last, which reads the entire body.
    for num_bytes_to_read in 0..=data.len() {
        // Already initialized before the loop runs for the first time.
        if num_bytes_to_read != 0 {
            fixture.init_again();
        }
        fixture.copy_to_write_pipe(&data[..num_bytes_to_read]);
        let mut read_data = Vec::new();
        while read_data.len() < num_bytes_to_read {
            let callback = TestCallback::default();
            let buffer = TestBuffer::new(data.len());
            let rv = fixture.read(&buffer, data.len(), &callback);
            let result = callback.get_result(&fixture.queue, rv);
            assert!(0 < result);
            assert!(result as usize <= data.len());
            read_data.extend(buffer.data(result as usize));
            assert_eq!(read_data.len() == data.len(), fixture.stream().is_eof());
        }
        assert_eq!(&data[..num_bytes_to_read], read_data.as_slice());
        if num_bytes_to_read != data.len() {
            fixture.stream_mut().reset();
        }
    }
    let callback = TestCallback::default();
    let buffer = TestBuffer::new(1);
    let rv = fixture.read(&buffer, 1, &callback);
    assert_eq!(OK, callback.get_result(&fixture.queue, rv));
    assert!(fixture.stream().is_eof());
}

/// `Test the case where the URLRequest partially reads through the request body
/// multiple times, as can happen in the case of retries. The size isn't known
/// until the end.`
#[test]
fn multiple_partial_read_through_size_not_known() {
    let data = b"1234567890";
    let mut fixture = Fixture::new();
    for num_bytes_to_read in 0..=data.len() {
        // Already initialized before the loop runs for the first time.
        if num_bytes_to_read != 0 {
            fixture.init_again();
        }
        fixture.copy_to_write_pipe(&data[..num_bytes_to_read]);
        let mut read_data = Vec::new();
        while read_data.len() < num_bytes_to_read {
            let callback = TestCallback::default();
            let buffer = TestBuffer::new(data.len());
            let rv = fixture.read(&buffer, data.len(), &callback);
            let result = callback.get_result(&fixture.queue, rv);
            assert!(0 < result);
            assert!(result as usize <= data.len());
            read_data.extend(buffer.data(result as usize));
            assert!(!fixture.stream().is_eof());
        }
        assert_eq!(&data[..num_bytes_to_read], read_data.as_slice());
        if num_bytes_to_read != data.len() {
            fixture.stream_mut().reset();
        }
    }
    fixture.run_get_size_callback(Some(data.len() as u64));
    fixture.run_until_idle();
    let callback = TestCallback::default();
    let buffer = TestBuffer::new(1);
    let rv = fixture.read(&buffer, 1, &callback);
    assert_eq!(OK, callback.get_result(&fixture.queue, rv));
    assert!(fixture.stream().is_eof());
}

/// `Test where GetSize() is invoked before the upload is initialized.`
#[test]
fn get_size_succeeds_before_init() {
    let data = b"1234567890";
    let mut fixture = Fixture::new();
    fixture.create_chunked_upload_stream();
    fixture.get_size_callback = Some(fixture.wait_for_get_size());
    fixture.run_get_size_callback(Some(data.len() as u64));
    // Wait for the stream to receive the size.
    fixture.run_until_idle();
    assert_eq!(OK, fixture.stream_mut().init());
    fixture.write_pipe = Some(fixture.wait_for_start_reading());
    assert!(fixture.stream().is_chunked());
    assert!(!fixture.stream().is_eof());
    fixture.copy_to_write_pipe(data);
    let mut read_data = Vec::new();
    while read_data.len() < data.len() {
        let read_size = data.len() - read_data.len();
        let callback = TestCallback::default();
        let buffer = TestBuffer::new(read_size);
        let rv = fixture.read(&buffer, read_size, &callback);
        let result = callback.get_result(&fixture.queue, rv);
        assert!(0 < result);
        assert!(result as usize <= read_size);
        read_data.extend(buffer.data(result as usize));
        assert_eq!(read_data.len() == data.len(), fixture.stream().is_eof());
    }
}

/// `Test where GetSize() is only invoked after the upload is reset.`
#[test]
fn get_size_succeeds_after_reset() {
    let data = b"1234567890";
    let mut fixture = Fixture::new();
    // Read through the body once, without a size.
    let mut read_data = Vec::new();
    fixture.copy_to_write_pipe(data);
    while read_data.len() < data.len() {
        let callback = TestCallback::default();
        let read_size = data.len() - read_data.len();
        let buffer = TestBuffer::new(read_size);
        let rv = fixture.read(&buffer, read_size, &callback);
        let result = callback.get_result(&fixture.queue, rv);
        assert!(0 < result);
        assert!(result as usize <= read_size);
        read_data.extend(buffer.data(result as usize));
        assert!(!fixture.stream().is_eof());
    }
    // Reset, get the size, and read through the body again.
    fixture.stream_mut().reset();
    fixture.run_get_size_callback(Some(data.len() as u64));
    // Wait for the stream to receive the size.
    fixture.run_until_idle();
    assert_eq!(OK, fixture.stream_mut().init());
    fixture.write_pipe = Some(fixture.wait_for_start_reading());
    read_data.clear();
    fixture.copy_to_write_pipe(data);
    while read_data.len() < data.len() {
        let read_size = data.len() - read_data.len();
        let callback = TestCallback::default();
        let buffer = TestBuffer::new(read_size);
        let rv = fixture.read(&buffer, read_size, &callback);
        let result = callback.get_result(&fixture.queue, rv);
        assert!(0 < result);
        assert!(result as usize <= read_size);
        read_data.extend(buffer.data(result as usize));
        assert_eq!(read_data.len() == data.len(), fixture.stream().is_eof());
    }
}

/// `Test where GetSize() is invoked with an error before the upload is
/// initialized.`
#[test]
fn get_size_fails_before_init() {
    let mut fixture = Fixture::new();
    fixture.create_chunked_upload_stream();
    fixture.get_size_callback = Some(fixture.wait_for_get_size());
    fixture.run_get_size_callback(None);
    // Wait for the stream to receive the size.
    fixture.run_until_idle();
    assert_eq!(ERR_FAILED, fixture.stream_mut().init());
}

/// `Test where GetSize() is only invoked with an error after the upload is reset.`
#[test]
fn get_size_fails_after_reset() {
    let data = b"1234567890";
    let mut fixture = Fixture::new();
    // Read through the body once, without a size.
    let mut read_data = Vec::new();
    fixture.copy_to_write_pipe(data);
    while read_data.len() < data.len() {
        let callback = TestCallback::default();
        let read_size = data.len() - read_data.len();
        let buffer = TestBuffer::new(read_size);
        let rv = fixture.read(&buffer, read_size, &callback);
        let result = callback.get_result(&fixture.queue, rv);
        assert!(0 < result);
        read_data.extend(buffer.data(result as usize));
        assert!(!fixture.stream().is_eof());
    }
    // Reset, get the size, and read through the body again.
    fixture.stream_mut().reset();
    fixture.run_get_size_callback(None);
    // Wait for the stream to receive the size.
    fixture.run_until_idle();
    assert_eq!(ERR_FAILED, fixture.stream_mut().init());
}

/// `Test where GetSize() is invoked with an error after data has been read and
/// while a read is pending. Re-initializing the stream after a reset should also
/// fail.`
#[test]
fn get_size_fails_during_read() {
    let data = b"1234567890";
    let mut fixture = Fixture::new();
    // Read all the data, so the error is received mid-upload.
    fixture.copy_to_write_pipe(data);
    let mut read_data = Vec::new();
    while read_data.len() < data.len() {
        let callback = TestCallback::default();
        let read_size = data.len() - read_data.len();
        let buffer = TestBuffer::new(read_size);
        let rv = fixture.read(&buffer, read_size, &callback);
        let result = callback.get_result(&fixture.queue, rv);
        assert!(0 < result);
        read_data.extend(buffer.data(result as usize));
    }
    assert_eq!(read_data, data);
    // Start a read that waits on the size, then fail it.
    let read_callback = TestCallback::default();
    let buffer = TestBuffer::new(1);
    let rv = fixture.read(&buffer, 1, &read_callback);
    assert_eq!(ERR_IO_PENDING, rv);
    fixture.run_get_size_callback(None);
    assert_eq!(ERR_FAILED, read_callback.get_result(&fixture.queue, rv));
    fixture.stream_mut().reset();
    assert_eq!(ERR_FAILED, fixture.stream_mut().init());
}

/// `Test where the whole body is read before GetSize() is invoked, so the size
/// completes a pending read. Resetting the stream afterwards, as happens when a
/// request is retried, should replay the body.`
#[test]
fn get_size_succeeds_at_end_then_replay() {
    let data = b"1234567890";
    let mut fixture = Fixture::new();
    fixture.copy_to_write_pipe(data);
    let mut read_data = Vec::new();
    while read_data.len() < data.len() {
        let callback = TestCallback::default();
        let read_size = data.len() - read_data.len();
        let buffer = TestBuffer::new(read_size);
        let rv = fixture.read(&buffer, read_size, &callback);
        let result = callback.get_result(&fixture.queue, rv);
        assert!(0 < result);
        read_data.extend(buffer.data(result as usize));
    }
    assert_eq!(read_data, data);
    // Start a read that waits on the size, then complete the upload.
    let final_callback = TestCallback::default();
    let final_buffer = TestBuffer::new(1);
    let final_result = fixture.read(&final_buffer, 1, &final_callback);
    assert_eq!(ERR_IO_PENDING, final_result);
    fixture.run_get_size_callback(Some(data.len() as u64));
    assert_eq!(OK, final_callback.get_result(&fixture.queue, final_result));
    assert!(fixture.stream().is_eof());
    // Reset and read through the body again.
    fixture.stream_mut().reset();
    assert_eq!(OK, fixture.stream_mut().init());
    fixture.write_pipe = Some(fixture.wait_for_start_reading());
    read_data.clear();
    fixture.copy_to_write_pipe(data);
    while read_data.len() < data.len() {
        let callback = TestCallback::default();
        let read_size = data.len() - read_data.len();
        let buffer = TestBuffer::new(read_size);
        let rv = fixture.read(&buffer, read_size, &callback);
        let result = callback.get_result(&fixture.queue, rv);
        assert!(0 < result);
        read_data.extend(buffer.data(result as usize));
        assert_eq!(read_data.len() == data.len(), fixture.stream().is_eof());
    }
    assert_eq!(read_data, data);
}

/// `Three variations on when the stream can be closed before a request succeeds.
/// Stream is closed, then a read attempted, then the GetSizeCallback is invoked.
/// The read should notice the close body pipe, but not report anything until the
/// GetSizeCallback is invoked.`
#[test]
fn close_body_pipe_before_success1() {
    fixture_close_body_pipe_before_success(1);
}

/// `A read attempt, stream is closed, then the GetSizeCallback is invoked. The
/// watcher should see the close, but not report anything until the
/// GetSizeCallback is invoked.`
#[test]
fn close_body_pipe_before_success2() {
    fixture_close_body_pipe_before_success(2);
}

/// `The stream is closed, the GetSizeCallback is invoked, and then a read
/// attempt. The read attempt should notice the request already successfully
/// completed.`
#[test]
fn close_body_pipe_before_success3() {
    fixture_close_body_pipe_before_success(3);
}

fn fixture_close_body_pipe_before_success(variant: u32) {
    let mut fixture = Fixture::new();
    match variant {
        1 => {
            fixture.close_write_pipe();
            fixture.run_until_idle();
            let callback = TestCallback::default();
            let buffer = TestBuffer::new(1);
            let rv = fixture.read(&buffer, 1, &callback);
            assert_eq!(ERR_IO_PENDING, rv);
            assert!(!fixture.stream().is_eof());
            fixture.run_get_size_callback(Some(0));
            assert_eq!(OK, callback.get_result(&fixture.queue, rv));
            assert!(fixture.stream().is_eof());
        }
        2 => {
            let callback = TestCallback::default();
            let buffer = TestBuffer::new(1);
            let rv = fixture.read(&buffer, 1, &callback);
            assert_eq!(ERR_IO_PENDING, rv);
            fixture.close_write_pipe();
            fixture.run_until_idle();
            assert!(!callback.has_result());
            assert!(!fixture.stream().is_eof());
            fixture.run_get_size_callback(Some(0));
            assert_eq!(OK, callback.get_result(&fixture.queue, rv));
            assert!(fixture.stream().is_eof());
        }
        _ => {
            fixture.close_write_pipe();
            fixture.run_until_idle();
            fixture.run_get_size_callback(Some(0));
            fixture.run_until_idle();
            assert!(!fixture.stream().is_eof());
            let callback = TestCallback::default();
            let buffer = TestBuffer::new(1);
            let rv = fixture.read(&buffer, 1, &callback);
            assert_eq!(OK, callback.get_result(&fixture.queue, rv));
            assert!(fixture.stream().is_eof());
        }
    }
}

/// `Same cases as above, but the GetSizeCallback indicates the response was
/// truncated.`
#[test]
fn close_body_pipe_before_truncation1() {
    let mut fixture = Fixture::new();
    fixture.close_write_pipe();
    fixture.run_until_idle();
    let callback = TestCallback::default();
    let buffer = TestBuffer::new(1);
    let rv = fixture.read(&buffer, 1, &callback);
    assert_eq!(ERR_IO_PENDING, rv);
    fixture.run_get_size_callback(Some(1));
    assert_eq!(ERR_FAILED, callback.get_result(&fixture.queue, rv));
}

#[test]
fn close_body_pipe_before_truncation2() {
    let mut fixture = Fixture::new();
    let callback = TestCallback::default();
    let buffer = TestBuffer::new(1);
    let rv = fixture.read(&buffer, 1, &callback);
    assert_eq!(ERR_IO_PENDING, rv);
    fixture.close_write_pipe();
    fixture.run_until_idle();
    assert!(!callback.has_result());
    fixture.run_get_size_callback(Some(1));
    assert_eq!(ERR_FAILED, callback.get_result(&fixture.queue, rv));
}

#[test]
fn close_body_pipe_before_truncation3() {
    let mut fixture = Fixture::new();
    fixture.close_write_pipe();
    fixture.run_until_idle();
    fixture.run_get_size_callback(Some(1));
    let callback = TestCallback::default();
    let buffer = TestBuffer::new(1);
    let rv = fixture.read(&buffer, 1, &callback);
    assert_eq!(ERR_FAILED, callback.get_result(&fixture.queue, rv));
}

/// `Same cases as above, but the GetSizeCallback indicates an error.`
#[test]
fn close_body_pipe_before_failure1() {
    let mut fixture = Fixture::new();
    fixture.close_write_pipe();
    fixture.run_until_idle();
    let callback = TestCallback::default();
    let buffer = TestBuffer::new(1);
    let rv = fixture.read(&buffer, 1, &callback);
    assert_eq!(ERR_IO_PENDING, rv);
    fixture.run_get_size_callback(None);
    assert_eq!(ERR_FAILED, callback.get_result(&fixture.queue, rv));
}

#[test]
fn close_body_pipe_before_failure2() {
    let mut fixture = Fixture::new();
    let callback = TestCallback::default();
    let buffer = TestBuffer::new(1);
    let rv = fixture.read(&buffer, 1, &callback);
    assert_eq!(ERR_IO_PENDING, rv);
    fixture.close_write_pipe();
    fixture.run_until_idle();
    assert!(!callback.has_result());
    fixture.run_get_size_callback(None);
    assert_eq!(ERR_FAILED, callback.get_result(&fixture.queue, rv));
}

#[test]
fn close_body_pipe_before_failure3() {
    let mut fixture = Fixture::new();
    fixture.close_write_pipe();
    fixture.run_until_idle();
    fixture.run_get_size_callback(None);
    let callback = TestCallback::default();
    let buffer = TestBuffer::new(1);
    let rv = fixture.read(&buffer, 1, &callback);
    assert_eq!(ERR_FAILED, callback.get_result(&fixture.queue, rv));
}

/// `Closing the DataPipeGetter before the size arrives fails the read, whichever
/// of the body pipe and the getter is closed first.`
#[test]
fn close_body_pipe_before_close_getter1() {
    let mut fixture = Fixture::new();
    fixture.close_write_pipe();
    fixture.run_until_idle();
    let callback = TestCallback::default();
    let buffer = TestBuffer::new(1);
    let rv = fixture.read(&buffer, 1, &callback);
    assert_eq!(ERR_IO_PENDING, rv);
    fixture.reset_getter();
    assert_eq!(ERR_FAILED, callback.get_result(&fixture.queue, rv));
}

#[test]
fn close_body_pipe_before_close_getter2() {
    let mut fixture = Fixture::new();
    let callback = TestCallback::default();
    let buffer = TestBuffer::new(1);
    let rv = fixture.read(&buffer, 1, &callback);
    assert_eq!(ERR_IO_PENDING, rv);
    fixture.close_write_pipe();
    fixture.run_until_idle();
    assert!(!callback.has_result());
    fixture.reset_getter();
    assert_eq!(ERR_FAILED, callback.get_result(&fixture.queue, rv));
}

#[test]
fn close_body_pipe_before_close_getter3() {
    let mut fixture = Fixture::new();
    fixture.close_write_pipe();
    fixture.run_until_idle();
    fixture.reset_getter();
    let callback = TestCallback::default();
    let buffer = TestBuffer::new(1);
    let rv = fixture.read(&buffer, 1, &callback);
    assert_eq!(ERR_FAILED, callback.get_result(&fixture.queue, rv));
}

/// `The body has more bytes than the size. The extra bytes fail the upload.`
#[test]
fn extra_bytes1() {
    let data = b"123";
    let mut fixture = Fixture::new();
    fixture.copy_to_write_pipe(data);
    let mut read_data = Vec::new();
    while read_data.len() < data.len() {
        let callback = TestCallback::default();
        let buffer = TestBuffer::new(data.len());
        let rv = fixture.read(&buffer, data.len(), &callback);
        let result = callback.get_result(&fixture.queue, rv);
        assert!(0 < result);
        read_data.extend(buffer.data(result as usize));
        assert!(read_data.len() <= data.len());
        assert!(!fixture.stream().is_eof());
    }
    let callback = TestCallback::default();
    let buffer = TestBuffer::new(1);
    let rv = fixture.read(&buffer, 1, &callback);
    assert_eq!(ERR_IO_PENDING, rv);
    fixture.run_get_size_callback(Some(data.len() as u64 - 1));
    assert_eq!(ERR_FAILED, callback.get_result(&fixture.queue, rv));
}

/// `Data copied after the size is known, past the size, is ignored.`
#[test]
fn extra_bytes2() {
    let data = b"123";
    let mut fixture = Fixture::new();
    // Read first byte.
    fixture.copy_to_write_pipe(&data[..1]);
    let callback = TestCallback::default();
    let buffer = TestBuffer::new(1);
    let rv = fixture.read(&buffer, 1, &callback);
    assert_eq!(1, callback.get_result(&fixture.queue, rv));
    assert!(!fixture.stream().is_eof());
    // Start another read.
    let callback2 = TestCallback::default();
    assert_eq!(ERR_IO_PENDING, fixture.read(&buffer, 1, &callback2));
    // Learn the size was only one byte. Read should complete, indicating the end
    // of the stream was reached.
    fixture.run_get_size_callback(Some(1));
    assert_eq!(OK, callback2.get_result(&fixture.queue, ERR_IO_PENDING));
    assert!(fixture.stream().is_eof());
    // More data is copied to the stream unexpectedly. It should be ignored.
    fixture.copy_to_write_pipe(&data[1..]);
    fixture.run_until_idle();
    assert!(fixture.stream().is_eof());
}

/// `The DataPipeGetter pipe is closed before Init. Init fails.`
#[test]
fn close_pipe_getter_before_init() {
    let mut fixture = Fixture::new();
    fixture.create_chunked_upload_stream();
    // Destroy the DataPipeGetter pipe, which is the pipe used for
    // GetSizeCallback.
    fixture.close_getter_pipe();
    fixture.run_until_idle();
    // Init should fail in this case.
    assert_eq!(ERR_FAILED, fixture.stream_mut().init());
}

/// `EXPECT_READ`: a read with a buffer of 7 bytes, which gives `expected`.
fn expect_read(fixture: &mut Fixture, buffer: &Rc<TestBuffer>, expected: &[u8]) {
    let rv = fixture.read(buffer, buffer.size() as usize, &TestCallback::default());
    assert!(0 < rv);
    assert_eq!(buffer.data(rv as usize), expected);
}

/// `EXPECT_EOF`: a one byte read that is pending until the size is `size`.
fn expect_eof(fixture: &mut Fixture, size: u64) {
    let callback = TestCallback::default();
    let buffer = TestBuffer::new(1);
    let rv = fixture.read(&buffer, 1, &callback);
    assert_eq!(ERR_IO_PENDING, rv);
    fixture.run_get_size_callback(Some(size));
    assert_eq!(OK, callback.get_result(&fixture.queue, rv));
    assert!(fixture.stream().is_eof());
}

#[test]
fn cache_not_used() {
    let data = b"1234567890";
    let mut fixture = Fixture::new();
    fixture.stream_mut().enable_cache_default();
    fixture.copy_to_write_pipe(data);
    let buffer = TestBuffer::new(7);
    expect_read(&mut fixture, &buffer, b"1234567");
    assert!(!fixture.stream().is_eof());
    expect_read(&mut fixture, &buffer, b"890");
    assert!(!fixture.stream().is_eof());
    expect_eof(&mut fixture, data.len() as u64);
}

#[test]
fn cache_enable_before_init1() {
    let mut fixture = Fixture::new();
    fixture.create_chunked_upload_stream();
    fixture.stream_mut().enable_cache_default();
    fixture.init_chunked_upload_stream();
    let buffer = TestBuffer::new(7);
    let callback = TestCallback::default();
    let rv = fixture.read(&buffer, 7, &callback);
    assert_eq!(ERR_IO_PENDING, rv);
    // Destroy the DataPipeGetter pipe, which is the pipe used for
    // GetSizeCallback.
    fixture.close_getter_pipe();
}

#[test]
fn cache_enable_before_init2() {
    let data = b"1234567890";
    let mut fixture = Fixture::new();
    fixture.create_chunked_upload_stream();
    fixture.stream_mut().enable_cache_default();
    fixture.init_chunked_upload_stream();
    fixture.copy_to_write_pipe(data);
    let buffer = TestBuffer::new(7);
    expect_read(&mut fixture, &buffer, b"1234567");
    assert!(!fixture.stream().is_eof());
    assert_eq!(OK, fixture.stream_mut().init());
    expect_read(&mut fixture, &buffer, b"1234567");
    expect_read(&mut fixture, &buffer, b"890");
    assert!(!fixture.stream().is_eof());
    expect_eof(&mut fixture, 10);
}

#[test]
fn cache_read() {
    let data = b"1234567890";
    let mut fixture = Fixture::new();
    fixture.stream_mut().enable_cache_default();
    fixture.copy_to_write_pipe(data);
    let buffer = TestBuffer::new(7);
    expect_read(&mut fixture, &buffer, b"1234567");
    assert!(!fixture.stream().is_eof());
    assert_eq!(OK, fixture.stream_mut().init());
    expect_read(&mut fixture, &buffer, b"1234567");
    expect_read(&mut fixture, &buffer, b"890");
    assert!(!fixture.stream().is_eof());
    expect_eof(&mut fixture, 10);
}

#[test]
fn cache_over_window_once() {
    let data = b"1234567890";
    let mut fixture = Fixture::new();
    fixture.stream_mut().enable_cache(4);
    fixture.copy_to_write_pipe(data);
    let buffer = TestBuffer::new(7);
    expect_read(&mut fixture, &buffer, b"1234567");
    assert!(!fixture.stream().is_eof());
    assert_eq!(OK, fixture.stream_mut().init());
    expect_read(&mut fixture, &buffer, b"1234567");
    expect_read(&mut fixture, &buffer, b"890");
    assert!(!fixture.stream().is_eof());
    expect_eof(&mut fixture, 10);
}

#[test]
fn cache_over_window_twice() {
    let data = b"1234567890";
    let mut fixture = Fixture::new();
    fixture.stream_mut().enable_cache(4);
    fixture.copy_to_write_pipe(data);
    let buffer = TestBuffer::new(7);
    expect_read(&mut fixture, &buffer, b"1234567");
    expect_read(&mut fixture, &buffer, b"890");
    assert_eq!(ERR_FAILED, fixture.stream_mut().init());
    // Destroy the DataPipeGetter pipe, which is the pipe used for
    // GetSizeCallback.
    fixture.close_getter_pipe();
}

#[test]
fn cache_init_while_read() {
    let data = b"1234567890";
    let mut fixture = Fixture::new();
    fixture.stream_mut().enable_cache_default();
    fixture.copy_to_write_pipe(data);
    let mut buffer = TestBuffer::new(7);
    expect_read(&mut fixture, &buffer, b"1234567");
    buffer = TestBuffer::new(3);
    assert_eq!(OK, fixture.stream_mut().init());
    expect_read(&mut fixture, &buffer, b"123");
    expect_read(&mut fixture, &buffer, b"456");
    assert!(!fixture.stream().is_eof());
    // Re-init in the middle of reading from the cache.
    assert_eq!(OK, fixture.stream_mut().init());
    expect_read(&mut fixture, &buffer, b"123");
    expect_read(&mut fixture, &buffer, b"456");
    expect_read(&mut fixture, &buffer, b"7");
    assert!(!fixture.stream().is_eof());
    // Re-init exactly after reading the last cached bit.
    assert_eq!(OK, fixture.stream_mut().init());
    expect_read(&mut fixture, &buffer, b"123");
    expect_read(&mut fixture, &buffer, b"456");
    expect_read(&mut fixture, &buffer, b"7");
    expect_read(&mut fixture, &buffer, b"890");
    assert!(!fixture.stream().is_eof());
    // Reading "890" over the first cache should append "890" to the cache.
    buffer = TestBuffer::new(7);
    assert_eq!(OK, fixture.stream_mut().init());
    expect_read(&mut fixture, &buffer, b"1234567");
    expect_read(&mut fixture, &buffer, b"890");
    assert!(!fixture.stream().is_eof());
    expect_eof(&mut fixture, 10);
}

#[test]
fn cache_read_append_data_before_init() {
    let data = b"1234567890";
    let mut fixture = Fixture::new();
    fixture.stream_mut().enable_cache_default();
    fixture.copy_to_write_pipe(data);
    let buffer = TestBuffer::new(7);
    expect_read(&mut fixture, &buffer, b"1234567");
    expect_read(&mut fixture, &buffer, b"890");
    assert!(!fixture.stream().is_eof());
    let callback = TestCallback::default();
    let rv = fixture.read(&buffer, buffer.size() as usize, &callback);
    assert_eq!(ERR_IO_PENDING, rv);
    fixture.copy_to_write_pipe(b"abc");
    assert_eq!(OK, fixture.stream_mut().init());
    // Wait for mojo.
    fixture.run_until_idle();
    // The second mojo data is not received.
    assert!(!callback.has_result());
    expect_read(&mut fixture, &buffer, b"1234567");
    expect_read(&mut fixture, &buffer, b"890");
    expect_read(&mut fixture, &buffer, b"abc");
    expect_eof(&mut fixture, 13);
}

#[test]
fn cache_read_append_data_after_init() {
    let data = b"1234567890";
    let mut fixture = Fixture::new();
    fixture.stream_mut().enable_cache_default();
    fixture.copy_to_write_pipe(data);
    let buffer = TestBuffer::new(7);
    expect_read(&mut fixture, &buffer, b"1234567");
    expect_read(&mut fixture, &buffer, b"890");
    assert!(!fixture.stream().is_eof());
    let callback = TestCallback::default();
    let rv = fixture.read(&buffer, buffer.size() as usize, &callback);
    assert_eq!(ERR_IO_PENDING, rv);
    assert_eq!(OK, fixture.stream_mut().init());
    fixture.copy_to_write_pipe(b"abc");
    // Wait for mojo.
    fixture.run_until_idle();
    // The second mojo data is not received.
    assert!(!callback.has_result());
    expect_read(&mut fixture, &buffer, b"1234567");
    expect_read(&mut fixture, &buffer, b"890");
    expect_read(&mut fixture, &buffer, b"abc");
    expect_eof(&mut fixture, 13);
}

#[test]
fn cache_read_append_data_during_read() {
    let data = b"1234567890";
    let mut fixture = Fixture::new();
    fixture.stream_mut().enable_cache_default();
    fixture.copy_to_write_pipe(data);
    let buffer = TestBuffer::new(7);
    expect_read(&mut fixture, &buffer, b"1234567");
    expect_read(&mut fixture, &buffer, b"890");
    assert!(!fixture.stream().is_eof());
    let callback = TestCallback::default();
    let rv = fixture.read(&buffer, buffer.size() as usize, &callback);
    assert_eq!(ERR_IO_PENDING, rv);
    assert_eq!(OK, fixture.stream_mut().init());
    // The second mojo data is not received.
    assert!(!callback.has_result());
    expect_read(&mut fixture, &buffer, b"1234567");
    fixture.copy_to_write_pipe(b"abc");
    // Wait for mojo.
    fixture.run_until_idle();
    expect_read(&mut fixture, &buffer, b"890");
    expect_read(&mut fixture, &buffer, b"abc");
    expect_eof(&mut fixture, 13);
}

/// `The size fails, then the DataPipeGetter closes. Nothing else happens.`
#[test]
fn error_and_detach() {
    let mut fixture = Fixture::new();
    fixture.create_chunked_upload_stream();
    fixture.get_size_callback = Some(fixture.wait_for_get_size());
    fixture.run_get_size_callback(None);
    fixture.run_until_idle();
    fixture.close_getter_pipe();
    fixture.run_until_idle();
}

#[test]
fn cache_init_before_read() {
    let data = b"1234567890";
    let mut fixture = Fixture::new();
    fixture.stream_mut().enable_cache_default();
    fixture.copy_to_write_pipe(data);
    assert_eq!(OK, fixture.stream_mut().init());
    let buffer = TestBuffer::new(7);
    expect_read(&mut fixture, &buffer, b"1234567");
    expect_read(&mut fixture, &buffer, b"890");
    assert!(!fixture.stream().is_eof());
    expect_eof(&mut fixture, 10);
}

/// `The DataPipeGetter pipe is closed, and no read is pending. The read fails.`
#[test]
fn close_pipe_getter_without_calling_get_size_callback_no_pending_read() {
    let mut fixture = Fixture::new();
    // Destroy the DataPipeGetter pipe, which is the pipe used for
    // GetSizeCallback.
    fixture.close_getter_pipe();
    fixture.run_until_idle();
    let callback = TestCallback::default();
    let buffer = TestBuffer::new(1);
    let rv = fixture.read(&buffer, 1, &callback);
    assert_eq!(ERR_FAILED, callback.get_result(&fixture.queue, rv));
}

/// `The DataPipeGetter pipe is closed while a read is pending. The read fails.`
#[test]
fn close_pipe_getter_without_calling_get_size_callback_pending_read() {
    let mut fixture = Fixture::new();
    let callback = TestCallback::default();
    let buffer = TestBuffer::new(1);
    let rv = fixture.read(&buffer, 1, &callback);
    assert_eq!(ERR_IO_PENDING, rv);
    // Destroy the DataPipeGetter pipe, which is the pipe used for
    // GetSizeCallback.
    fixture.close_getter_pipe();
    assert_eq!(ERR_FAILED, callback.get_result(&fixture.queue, rv));
}

/// `The size is known before the getter's pipe closes. The body still reads,
/// once, and a new Init fails.`
#[test]
fn close_pipe_getter_after_calling_get_size_callback() {
    let data = b"1";
    let data_len = data.len();
    let mut fixture = Fixture::new();
    fixture.run_get_size_callback(Some(data_len as u64));
    // Destroy the DataPipeGetter pipe, which is the pipe used for
    // GetSizeCallback.
    fixture.close_getter_pipe();
    fixture.run_until_idle();
    let callback = TestCallback::default();
    let buffer = TestBuffer::new(data_len);
    let rv = fixture.read(&buffer, data_len, &callback);
    assert_eq!(ERR_IO_PENDING, rv);
    fixture.copy_to_write_pipe(data);
    // Since the pipe was closed the GetSizeCallback was invoked, reading the
    // upload body should succeed once.
    assert_eq!(data_len as i32, callback.get_result(&fixture.queue, rv));
    assert!(fixture.stream().is_eof());
    let callback2 = TestCallback::default();
    assert_eq!(0, fixture.read(&buffer, data_len, &callback2));
    // But trying again will result in failure.
    fixture.stream_mut().reset();
    assert_eq!(ERR_FAILED, fixture.stream_mut().init());
}
