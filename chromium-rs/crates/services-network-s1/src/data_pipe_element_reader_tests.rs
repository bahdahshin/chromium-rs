// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `data_pipe_element_reader`, ported from
//! `services/network/data_pipe_element_reader_unittest.cc`.

use super::*;

use std::cell::RefCell;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, DataPipeProducer, Receiver};
use chromium_mojom::mojo::public::mojom::base::byte_size::ByteSize;
use chromium_mojom::services::network::public::mojom::data_pipe_getter::DataPipeGetter;
use net_base_s2::net_error_list::{
    ERR_ABORTED, ERR_ACCESS_DENIED, ERR_BLOB_DEREFERENCED_WHILE_BUILDING,
    ERR_BLOB_FILE_WRITE_FAILED, ERR_BLOB_INVALID_CONSTRUCTION_ARGUMENTS, ERR_BLOB_OUT_OF_MEMORY,
    ERR_BLOB_REFERENCED_BLOB_BROKEN, ERR_BLOB_REFERENCED_FILE_UNAVAILABLE,
    ERR_BLOB_SOURCE_DIED_IN_TRANSIT, ERR_CERT_DATE_INVALID, ERR_DNS_NAME_HTTPS_ONLY,
    ERR_FILE_NOT_FOUND, ERR_FILE_TOO_BIG, ERR_INCONSISTENT_IP_ADDRESS_SPACE,
    ERR_LOCAL_NETWORK_PERMISSION_MISSING, ERR_SSL_CLIENT_AUTH_CERT_NEEDED, ERR_UPLOAD_FILE_CHANGED,
};

use crate::test_support::*;

type ReadReply = Box<dyn FnOnce(Result<ByteSize, i32>)>;

#[derive(Default)]
struct GetterState {
    write_pipe: Option<DataPipeProducer>,
    read_callback: Option<ReadReply>,
}

/// `PassThroughDataPipeGetter`: a getter that the test answers.
struct FakeDataPipeGetter(Rc<RefCell<GetterState>>);

impl DataPipeGetter for FakeDataPipeGetter {
    fn read(&self, pipe: DataPipeProducer, callback: ReadReply) {
        let mut state = self.0.borrow_mut();
        assert!(state.write_pipe.is_none());
        assert!(state.read_callback.is_none());
        state.write_pipe = Some(pipe);
        state.read_callback = Some(callback);
    }

    fn clone(&self, _receiver: chromium_mojom::bindings::PendingReceiver<dyn DataPipeGetter>) {
        panic!("Clone is not used by these tests");
    }
}

/// The getter and its receiver, which the test can close.
struct TestGetter {
    state: Rc<RefCell<GetterState>>,
    _receiver: Receiver<dyn DataPipeGetter>,
}

struct Fixture {
    queue: TaskQueue,
    watcher_factory: Rc<FakeWatcherFactory>,
    getter: TestGetter,
    element_reader: DataPipeElementReader,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let watcher_factory = FakeWatcherFactory::new(&queue);
        let (pending_remote, pending_receiver) = pipe::<dyn DataPipeGetter>(&queue);
        let state = Rc::new(RefCell::new(GetterState::default()));
        let receiver = pending_receiver.bind(Rc::new(FakeDataPipeGetter(state.clone())));
        let element_reader = DataPipeElementReader::new(
            ResourceRequestBody::create_from_bytes(Vec::new()),
            pending_remote,
            watcher_factory.clone(),
        );
        Self {
            queue,
            watcher_factory,
            getter: TestGetter {
                state,
                _receiver: receiver,
            },
            element_reader,
        }
    }

    /// `WaitForRead`: runs the queue until the getter has the pipe and the reply.
    fn wait_for_read(&self) -> (DataPipeProducer, ReadReply) {
        self.queue.run_until_idle();
        let mut state = self.getter.state.borrow_mut();
        let pipe = state
            .write_pipe
            .take()
            .expect("Read should have been called");
        let callback = state
            .read_callback
            .take()
            .expect("Read should have a callback");
        (pipe, callback)
    }

    /// `mojo::BlockingCopyFromString(data, pipe)`, then the signal that the pipe
    /// is readable.
    fn copy_to(&self, pipe: &DataPipeProducer, data: &[u8]) {
        let mut offset = 0;
        while offset < data.len() {
            match pipe.write(&data[offset..]) {
                Ok(written) => offset += written,
                Err(_) => break,
            }
        }
        self.watcher_factory.signal(PipeSignal::Readable);
    }

    /// `ExpectInitError`: calls `Init`, has the getter fail the read with
    /// `input_error`, and expects `Init` to fail with `expected_error`.
    fn expect_init_error(&mut self, input_error: i32, expected_error: i32) {
        let init_callback = TestCallback::default();
        assert_eq!(
            ERR_IO_PENDING,
            self.element_reader.init(init_callback.callback())
        );
        // Wait for DataPipeGetter::Read() to be called.
        let (_write_pipe, read_callback) = self.wait_for_read();
        read_callback(Err(input_error));
        assert_eq!(
            expected_error,
            init_callback.get_result(&self.queue, ERR_IO_PENDING)
        );
    }

    /// `Init` with the getter's reply of `size` bytes, which is `OK`.
    fn init_with_size(&mut self, size: u64) -> DataPipeProducer {
        let init_callback = TestCallback::default();
        assert_eq!(
            ERR_IO_PENDING,
            self.element_reader.init(init_callback.callback())
        );
        let (write_pipe, read_callback) = self.wait_for_read();
        read_callback(Ok(ByteSize { size }));
        assert_eq!(OK, init_callback.get_result(&self.queue, ERR_IO_PENDING));
        write_pipe
    }
}

#[test]
fn bad_status_code() {
    // Returned as final net error codes, but these are invalid completion codes.
    for test_case in [ERR_IO_PENDING, 1] {
        let mut fixture = Fixture::new();
        fixture.expect_init_error(test_case, ERR_INVALID_ARGUMENT);
    }
}

#[test]
fn allowed_errors_passed_through() {
    let test_cases = [
        ERR_FAILED,
        ERR_FILE_NOT_FOUND,
        ERR_FILE_TOO_BIG,
        ERR_ACCESS_DENIED,
        ERR_UPLOAD_FILE_CHANGED,
        ERR_BLOB_INVALID_CONSTRUCTION_ARGUMENTS,
        ERR_BLOB_OUT_OF_MEMORY,
        ERR_BLOB_FILE_WRITE_FAILED,
        ERR_BLOB_SOURCE_DIED_IN_TRANSIT,
        ERR_BLOB_DEREFERENCED_WHILE_BUILDING,
        ERR_BLOB_REFERENCED_BLOB_BROKEN,
        ERR_BLOB_REFERENCED_FILE_UNAVAILABLE,
    ];
    for test_case in test_cases {
        let mut fixture = Fixture::new();
        fixture.expect_init_error(test_case, test_case);
    }
}

#[test]
fn unexpected_errors_mapped_to_failed() {
    let test_cases = [
        ERR_LOCAL_NETWORK_PERMISSION_MISSING,
        ERR_CERT_DATE_INVALID,
        ERR_SSL_CLIENT_AUTH_CERT_NEEDED,
        ERR_DNS_NAME_HTTPS_ONLY,
        ERR_INCONSISTENT_IP_ADDRESS_SPACE,
        ERR_ABORTED,
        i32::MIN,
    ];
    for test_case in test_cases {
        let mut fixture = Fixture::new();
        fixture.expect_init_error(test_case, ERR_FAILED);
    }
}

#[test]
fn too_much_written() {
    // Body that's written over the pipe.
    let body = b"body+";
    // Advertised size of the body.
    let advertised_size = body.len() - 1;
    let mut fixture = Fixture::new();
    let write_pipe = fixture.init_with_size(advertised_size as u64);
    assert_eq!(
        advertised_size as u64,
        fixture.element_reader.get_content_length()
    );
    // Write the full body. Even though nothing is read yet, the body is short
    // enough that it should be buffered.
    fixture.copy_to(&write_pipe, body);
    // Try to read from the body. It should typically be consumed in a single
    // read, with the next read returning OK, but handle multiple reads too.
    let mut read_data = Vec::new();
    loop {
        assert_eq!(
            advertised_size as u64 - read_data.len() as u64,
            fixture.element_reader.bytes_remaining()
        );
        let io_buffer = TestBuffer::new(10);
        let callback = TestCallback::default();
        let rv = fixture
            .element_reader
            .read(io_buffer.clone(), 10, callback.callback());
        let bytes_read = callback.get_result(&fixture.queue, rv);
        if bytes_read == OK {
            break;
        }
        assert!(0 < bytes_read);
        read_data.extend(io_buffer.data(bytes_read as usize));
    }
    assert_eq!(read_data, &body[..advertised_size]);
    assert_eq!(0, fixture.element_reader.bytes_remaining());
}

#[test]
fn init_interrupts_init() {
    // Value deliberately outside of the range of an uint32_t, to catch any
    // accidental conversions to an int.
    let response_body_size = u64::from(u32::MAX);
    let mut fixture = Fixture::new();
    // The network stack calls Init.
    let first_init_callback = TestCallback::default();
    assert_eq!(
        ERR_IO_PENDING,
        fixture.element_reader.init(first_init_callback.callback())
    );
    // Wait for DataPipeGetter::Read() to be called.
    let (first_write_pipe, first_read_callback) = fixture.wait_for_read();
    // The network stack calls Init again, interrupting the previous call.
    let second_init_callback = TestCallback::default();
    assert_eq!(
        ERR_IO_PENDING,
        fixture.element_reader.init(second_init_callback.callback())
    );
    // Wait for DataPipeGetter::Read() to be called again.
    let (second_write_pipe, second_read_callback) = fixture.wait_for_read();
    // Sending data on the first read pipe should do nothing.
    first_read_callback(Err(ERR_FAILED));
    // Run any pending tasks, to make sure nothing unexpected is queued.
    fixture.queue.run_until_idle();
    assert!(!first_init_callback.has_result());
    assert!(!second_init_callback.has_result());
    // Sending data on the second pipe should result in the second init callback
    // being invoked.
    second_read_callback(Ok(ByteSize {
        size: response_body_size,
    }));
    assert_eq!(
        OK,
        second_init_callback.get_result(&fixture.queue, ERR_IO_PENDING)
    );
    assert!(!first_init_callback.has_result());
    assert_eq!(
        response_body_size,
        fixture.element_reader.get_content_length()
    );
    assert_eq!(response_body_size, fixture.element_reader.bytes_remaining());
    // Try to read from the body.
    let io_buffer = TestBuffer::new(10);
    let read_callback = TestCallback::default();
    assert_eq!(
        ERR_IO_PENDING,
        fixture
            .element_reader
            .read(io_buffer.clone(), 10, read_callback.callback())
    );
    // Writes to the first write pipe should either fail, or succeed but be
    // ignored.
    fixture.copy_to(&first_write_pipe, b"foo");
    fixture.queue.run_until_idle();
    assert!(!read_callback.has_result());
    drop(second_write_pipe);
}

#[test]
fn init_interrupts_read() {
    // Value deliberately outside of the range of an uint32_t, to catch any
    // accidental conversions to an int.
    let response_body_size = u64::from(u32::MAX);
    let mut fixture = Fixture::new();
    // The network stack calls Init.
    let first_init_callback = TestCallback::default();
    assert_eq!(
        ERR_IO_PENDING,
        fixture.element_reader.init(first_init_callback.callback())
    );
    // Wait for DataPipeGetter::Read() to be called.
    let (first_write_pipe, first_read_callback) = fixture.wait_for_read();
    first_read_callback(Ok(ByteSize {
        size: response_body_size,
    }));
    assert_eq!(
        OK,
        first_init_callback.get_result(&fixture.queue, ERR_IO_PENDING)
    );
    let first_io_buffer = TestBuffer::new(10);
    let first_read_callback_result = TestCallback::default();
    assert_eq!(
        ERR_IO_PENDING,
        fixture.element_reader.read(
            first_io_buffer.clone(),
            10,
            first_read_callback_result.callback()
        )
    );
    // The network stack calls Init again, interrupting the previous read.
    let second_init_callback = TestCallback::default();
    assert_eq!(
        ERR_IO_PENDING,
        fixture.element_reader.init(second_init_callback.callback())
    );
    // Wait for DataPipeGetter::Read() to be called again.
    let (second_write_pipe, second_read_callback) = fixture.wait_for_read();
    // Run any pending tasks, to make sure nothing unexpected is queued.
    fixture.queue.run_until_idle();
    assert!(!first_read_callback_result.has_result());
    assert!(!second_init_callback.has_result());
    // Sending data on the second pipe should result in the second init callback
    // being invoked.
    second_read_callback(Ok(ByteSize {
        size: response_body_size,
    }));
    assert_eq!(
        OK,
        second_init_callback.get_result(&fixture.queue, ERR_IO_PENDING)
    );
    assert_eq!(
        response_body_size,
        fixture.element_reader.get_content_length()
    );
    assert_eq!(response_body_size, fixture.element_reader.bytes_remaining());
    // Try to read from the body.
    let io_buffer = TestBuffer::new(10);
    let second_read_callback_result = TestCallback::default();
    assert_eq!(
        ERR_IO_PENDING,
        fixture.element_reader.read(
            io_buffer.clone(),
            10,
            second_read_callback_result.callback()
        )
    );
    // Writes to the first write pipe should either fail, or succeed but be
    // ignored.
    fixture.copy_to(&first_write_pipe, b"foo");
    fixture.queue.run_until_idle();
    assert!(!second_read_callback_result.has_result());
    drop(second_write_pipe);
}

/// The C++ watcher watches readable only. A closed producer with no data left
/// does not wake it, so the read stays pending.
#[test]
fn peer_closed_without_data_keeps_the_read_pending() {
    let mut fixture = Fixture::new();
    let _write_pipe = fixture.init_with_size(4);
    let io_buffer = TestBuffer::new(4);
    let callback = TestCallback::default();
    let rv = fixture
        .element_reader
        .read(io_buffer.clone(), 4, callback.callback());
    assert_eq!(ERR_IO_PENDING, rv);
    fixture.watcher_factory.signal(PipeSignal::PeerClosed);
    fixture.queue.run_until_idle();
    assert!(!callback.has_result());
}

/// A bad reply closes the getter's pipe, as `mojo::ReportBadMessage` does in C++.
#[test]
fn bad_reply_closes_the_getter_pipe() {
    let mut fixture = Fixture::new();
    fixture.expect_init_error(1, ERR_INVALID_ARGUMENT);
    assert!(fixture
        .element_reader
        .core
        .borrow()
        .data_pipe_getter
        .is_none());
}
