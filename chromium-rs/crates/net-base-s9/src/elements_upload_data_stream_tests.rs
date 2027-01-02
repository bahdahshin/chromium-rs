// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `elements_upload_data_stream`, the port of
//! `net/base/elements_upload_data_stream_unittest.cc`.
//!
//! The gmock mock of `UploadElementReader` is [`MockUploadElementReader`]. Its
//! expectations are checked when it is dropped, as gmock checks them at the end.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use net_base_s2::net_error_list::{
    Error, ERR_FAILED, ERR_FILE_TOO_BIG, ERR_IO_PENDING, ERR_UPLOAD_FILE_CHANGED, OK,
};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::upload_element_reader::UploadElementReader;
use net_socket_s3::upload_bytes_element_reader::UploadBytesElementReader;

use crate::elements_upload_data_stream::{ElementsUploadDataStream, SharedBuffer};
use crate::upload_file_element_reader::UploadFileElementReader;

const TEST_DATA: &[u8] = b"0123456789";
const TEST_BUFFER_SIZE: usize = 1 << 14; // 16KB.

/// A buffer that the tests share with the stream.
fn shared_buffer(size: usize, fill: u8) -> SharedBuffer {
    Rc::new(RefCell::new(vec![fill; size]))
}

/// `TestCompletionCallback`: records the result of a callback, and waits for it
/// by running the queue.
struct TestCompletionCallback {
    result: Rc<Cell<Option<i32>>>,
    queue: TaskQueue,
}

impl TestCompletionCallback {
    fn new(queue: &TaskQueue) -> Self {
        Self {
            result: Rc::new(Cell::new(None)),
            queue: queue.clone(),
        }
    }

    fn callback(&self) -> CompletionOnceCallback {
        let result = Rc::clone(&self.result);
        Box::new(move |value| result.set(Some(value)))
    }

    fn have_result(&self) -> bool {
        self.result.get().is_some()
    }

    fn wait_for_result(&self) -> i32 {
        self.queue.run_until_idle();
        self.result.get().expect("the callback did not run")
    }
}

/// A directory of the test that is removed when the test ends.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "net-base-s9-elements-upload-{}-{unique}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("create the test directory");
        Self(path)
    }

    /// Creates a file with `data` in the directory, and returns its path.
    fn write_file(&self, data: &[u8]) -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = self
            .0
            .join(format!("file-{}", NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::write(&path, data).expect("write the test file");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The modification time of a file, as the reader sees it.
fn file_modified_time(path: &Path) -> Time {
    let modified = std::fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .expect("read the modification time");
    let micros = match modified.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_micros()).expect("time fits"),
        Err(_) => panic!("the test file is older than 1970"),
    };
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// Reads the whole stream, and returns the bytes.
fn read_from_upload_data_stream(
    stream: &mut ElementsUploadDataStream,
    queue: &TaskQueue,
) -> Vec<u8> {
    let mut data_read = Vec::new();
    let buf = shared_buffer(TEST_BUFFER_SIZE, 0);
    while !stream.is_eof() {
        let callback = TestCompletionCallback::new(queue);
        let result = stream.read(&buf, TEST_BUFFER_SIZE, Some(callback.callback()));
        let bytes_read = if result != ERR_IO_PENDING {
            result
        } else {
            callback.wait_for_result()
        };
        let count = usize::try_from(bytes_read).unwrap_or(0);
        data_read.extend_from_slice(&buf.borrow()[..count]);
    }
    data_read
}

#[derive(Clone, Copy)]
struct Step {
    /// Whether the result is delivered by a task, and `init` returns `ERR_IO_PENDING`.
    pending: bool,
    result: Error,
}

/// `MockUploadElementReader`. Each expectation is met once, as `WillOnce` is.
struct MockUploadElementReader {
    queue: TaskQueue,
    content_length: u64,
    bytes_remaining: u64,
    is_in_memory: bool,
    init_step: Option<Step>,
    read_result: Option<Error>,
    init_calls: u32,
    read_calls: u32,
    expect_init: bool,
    expect_read: bool,
}

impl MockUploadElementReader {
    fn new(queue: &TaskQueue, content_length: u64, is_in_memory: bool) -> Self {
        Self {
            queue: queue.clone(),
            content_length,
            bytes_remaining: content_length,
            is_in_memory,
            init_step: None,
            read_result: None,
            init_calls: 0,
            read_calls: 0,
            expect_init: false,
            expect_read: false,
        }
    }

    /// `EXPECT_CALL(Init).WillOnce(Return(result))`.
    fn expect_init_sync(mut self, result: Error) -> Self {
        self.init_step = Some(Step {
            pending: false,
            result,
        });
        self.expect_init = true;
        self
    }

    /// `SetAsyncInitExpectation(result)`: `Init` returns `ERR_IO_PENDING`, and
    /// the callback gets `result` from a task.
    fn set_async_init_expectation(mut self, result: Error) -> Self {
        self.init_step = Some(Step {
            pending: true,
            result,
        });
        self.expect_init = true;
        self
    }

    /// `SetReadExpectation(result)`.
    fn set_read_expectation(mut self, result: Error) -> Self {
        self.read_result = Some(result);
        self.expect_read = true;
        self
    }
}

impl Drop for MockUploadElementReader {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        if self.expect_init {
            assert_eq!(1, self.init_calls, "Init() was expected once");
        }
        if self.expect_read {
            assert_eq!(1, self.read_calls, "Read() was expected once");
        }
    }
}

impl UploadElementReader for MockUploadElementReader {
    fn init(&mut self, callback: CompletionOnceCallback) -> Error {
        self.init_calls += 1;
        let step = self.init_step.expect("Init() was not expected");
        if step.pending {
            let result = step.result;
            self.queue.post(move || callback(result));
            return ERR_IO_PENDING;
        }
        step.result
    }

    fn get_content_length(&self) -> u64 {
        self.content_length
    }

    fn bytes_remaining(&self) -> u64 {
        self.bytes_remaining
    }

    fn is_in_memory(&self) -> bool {
        self.is_in_memory
    }

    fn read(&mut self, _buf: &mut [u8], callback: CompletionOnceCallback) -> Error {
        self.read_calls += 1;
        let read_result = self.read_result.expect("Read() was not expected");
        if read_result > 0 {
            let read = u64::try_from(read_result).unwrap_or(0);
            self.bytes_remaining = self.bytes_remaining.saturating_sub(read);
        }
        if self.is_in_memory {
            return read_result;
        }
        self.queue.post(move || callback(read_result));
        ERR_IO_PENDING
    }
}

/// A reader of a huge length, which is in memory.
struct SimpleHugeElementReader {
    length: u64,
}

impl UploadElementReader for SimpleHugeElementReader {
    fn init(&mut self, _callback: CompletionOnceCallback) -> Error {
        OK
    }

    fn get_content_length(&self) -> u64 {
        self.length
    }

    fn bytes_remaining(&self) -> u64 {
        self.length
    }

    fn is_in_memory(&self) -> bool {
        true
    }

    fn read(&mut self, _buf: &mut [u8], _callback: CompletionOnceCallback) -> Error {
        0
    }
}

fn boxed(reader: impl UploadElementReader + 'static) -> Box<dyn UploadElementReader> {
    Box::new(reader)
}

#[test]
fn empty_upload_data() {
    let mut stream = ElementsUploadDataStream::new(Vec::new(), 0);
    assert_eq!(OK, stream.init(None));
    assert!(stream.is_in_memory());
    assert_eq!(0, stream.size());
    assert_eq!(0, stream.position());
    assert!(stream.is_eof());
}

#[test]
fn consume_all_bytes() {
    let mut stream =
        ElementsUploadDataStream::new(vec![boxed(UploadBytesElementReader::new(TEST_DATA))], 0);
    assert_eq!(OK, stream.init(None));
    assert!(stream.is_in_memory());
    assert_eq!(TEST_DATA.len() as u64, stream.size());
    assert_eq!(0, stream.position());
    assert!(!stream.is_eof());
    let buf = shared_buffer(TEST_BUFFER_SIZE, 0);
    while !stream.is_eof() {
        let bytes_read = stream.read(&buf, TEST_BUFFER_SIZE, None);
        assert!(bytes_read >= 0, "not an error");
    }
    assert_eq!(TEST_DATA.len() as u64, stream.position());
    assert!(stream.is_eof());
}

#[test]
fn file() {
    let queue = TaskQueue::default();
    let temp_dir = TempDir::new();
    let path = temp_dir.write_file(TEST_DATA);
    let mut stream = ElementsUploadDataStream::new(
        vec![boxed(UploadFileElementReader::new(
            queue.clone(),
            &path,
            0,
            u64::MAX,
            Time::default(),
        ))],
        0,
    );

    let init_callback = TestCompletionCallback::new(&queue);
    assert_eq!(ERR_IO_PENDING, stream.init(Some(init_callback.callback())));
    assert_eq!(OK, init_callback.wait_for_result());
    assert!(!stream.is_in_memory());
    assert_eq!(TEST_DATA.len() as u64, stream.size());
    assert_eq!(0, stream.position());
    assert!(!stream.is_eof());
    let buf = shared_buffer(TEST_BUFFER_SIZE, 0);
    while !stream.is_eof() {
        let read_callback = TestCompletionCallback::new(&queue);
        assert_eq!(
            ERR_IO_PENDING,
            stream.read(&buf, TEST_BUFFER_SIZE, Some(read_callback.callback()))
        );
        assert!(read_callback.wait_for_result() >= 0, "not an error");
    }
    assert_eq!(TEST_DATA.len() as u64, stream.position());
    assert!(stream.is_eof());
}

#[test]
fn file_smaller_than_length() {
    let queue = TaskQueue::default();
    let temp_dir = TempDir::new();
    let path = temp_dir.write_file(TEST_DATA);
    let fake_size = TEST_DATA.len() as u64 * 2;

    let _overriding_content_length =
        UploadFileElementReader::scoped_overriding_content_length_for_tests(fake_size);

    let mut stream = ElementsUploadDataStream::new(
        vec![boxed(UploadFileElementReader::new(
            queue.clone(),
            &path,
            0,
            u64::MAX,
            Time::default(),
        ))],
        0,
    );

    let init_callback = TestCompletionCallback::new(&queue);
    assert_eq!(ERR_IO_PENDING, stream.init(Some(init_callback.callback())));
    assert_eq!(OK, init_callback.wait_for_result());
    assert!(!stream.is_in_memory());
    assert_eq!(fake_size, stream.size());
    assert_eq!(0, stream.position());

    let buf = shared_buffer(TEST_BUFFER_SIZE, 0);
    assert!(!stream.is_eof());

    let read_callback = TestCompletionCallback::new(&queue);
    assert_eq!(
        ERR_IO_PENDING,
        stream.read(&buf, TEST_BUFFER_SIZE, Some(read_callback.callback()))
    );
    let bytes_read = read_callback.wait_for_result();

    assert_eq!(10, bytes_read);
    assert_eq!(10, stream.position());

    // The stream returns an error when something is wrong.
    assert_eq!(
        ERR_UPLOAD_FILE_CHANGED,
        stream.read(&buf, TEST_BUFFER_SIZE, Some(read_callback.callback()))
    );
    assert_eq!(10, stream.position());

    assert!(!stream.is_eof());
}

#[test]
fn read_error_sync() {
    let queue = TaskQueue::default();
    // This element cannot be read.
    let reader = MockUploadElementReader::new(&queue, TEST_DATA.len() as u64, true)
        .expect_init_sync(OK)
        .set_read_expectation(ERR_FAILED);

    // This element is ignored because of the error from the previous reader.
    let mut stream = ElementsUploadDataStream::new(
        vec![
            boxed(reader),
            boxed(UploadBytesElementReader::new(TEST_DATA)),
        ],
        0,
    );

    // Run Init().
    assert_eq!(OK, stream.init(None));
    assert_eq!(TEST_DATA.len() as u64 * 2, stream.size());
    assert_eq!(0, stream.position());
    assert!(!stream.is_eof());

    // A buffer filled with non-zero data.
    let buf = shared_buffer(TEST_BUFFER_SIZE, 0xff);

    // The read fails with the error of the reader.
    assert_eq!(ERR_FAILED, stream.read(&buf, TEST_BUFFER_SIZE, None));
    assert_eq!(0, stream.position());
    assert!(!stream.is_eof());

    // Nothing was written, so no byte is zero.
    assert_eq!(0, buf.borrow().iter().filter(|byte| **byte == 0).count());
}

#[test]
fn read_error_async() {
    let queue = TaskQueue::default();
    // This element cannot be read.
    let reader = MockUploadElementReader::new(&queue, TEST_DATA.len() as u64, false)
        .set_async_init_expectation(OK)
        .set_read_expectation(ERR_FAILED);

    // This element is ignored because of the error from the previous reader.
    let mut stream = ElementsUploadDataStream::new(
        vec![
            boxed(reader),
            boxed(UploadBytesElementReader::new(TEST_DATA)),
        ],
        0,
    );

    // Run Init().
    let init_callback = TestCompletionCallback::new(&queue);
    assert_eq!(ERR_IO_PENDING, stream.init(Some(init_callback.callback())));
    assert_eq!(OK, init_callback.wait_for_result());
    assert_eq!(TEST_DATA.len() as u64 * 2, stream.size());
    assert_eq!(0, stream.position());
    assert!(!stream.is_eof());

    // A buffer filled with non-zero data.
    let buf = shared_buffer(TEST_BUFFER_SIZE, 0xff);

    // The read fails with the error of the reader.
    let read_callback = TestCompletionCallback::new(&queue);
    assert_eq!(
        ERR_IO_PENDING,
        stream.read(&buf, TEST_BUFFER_SIZE, Some(read_callback.callback()))
    );
    assert_eq!(ERR_FAILED, read_callback.wait_for_result());
    assert_eq!(0, stream.position());
    assert!(!stream.is_eof());

    // Nothing was written, so no byte is zero.
    assert_eq!(0, buf.borrow().iter().filter(|byte| **byte == 0).count());
}

#[test]
fn file_and_bytes() {
    let queue = TaskQueue::default();
    let temp_dir = TempDir::new();
    let path = temp_dir.write_file(TEST_DATA);

    let file_range_offset = 1;
    let file_range_length = 4;
    let mut stream = ElementsUploadDataStream::new(
        vec![
            boxed(UploadFileElementReader::new(
                queue.clone(),
                &path,
                file_range_offset,
                file_range_length,
                Time::default(),
            )),
            boxed(UploadBytesElementReader::new(TEST_DATA)),
        ],
        0,
    );

    let stream_size = TEST_DATA.len() as u64 + file_range_length;
    let init_callback = TestCompletionCallback::new(&queue);
    assert_eq!(ERR_IO_PENDING, stream.init(Some(init_callback.callback())));
    assert_eq!(OK, init_callback.wait_for_result());
    assert!(!stream.is_in_memory());
    assert_eq!(stream_size, stream.size());
    assert_eq!(0, stream.position());
    assert!(!stream.is_eof());
    let buf = shared_buffer(TEST_BUFFER_SIZE, 0);
    while !stream.is_eof() {
        let read_callback = TestCompletionCallback::new(&queue);
        let result = stream.read(&buf, TEST_BUFFER_SIZE, Some(read_callback.callback()));
        let bytes_read = if result != ERR_IO_PENDING {
            result
        } else {
            read_callback.wait_for_result()
        };
        assert!(bytes_read >= 0, "not an error");
    }
    assert_eq!(stream_size, stream.position());
    assert!(stream.is_eof());
}

/// `Init()` with on-memory and not-on-memory readers.
#[test]
fn init_async() {
    let queue = TaskQueue::default();
    let len = TEST_DATA.len() as u64;
    let mut stream = ElementsUploadDataStream::new(
        vec![
            boxed(MockUploadElementReader::new(&queue, len, true).expect_init_sync(OK)),
            boxed(MockUploadElementReader::new(&queue, len, true).expect_init_sync(OK)),
            boxed(MockUploadElementReader::new(&queue, len, false).set_async_init_expectation(OK)),
            boxed(MockUploadElementReader::new(&queue, len, false).set_async_init_expectation(OK)),
            boxed(MockUploadElementReader::new(&queue, len, true).expect_init_sync(OK)),
        ],
        0,
    );

    // Run Init().
    let callback = TestCompletionCallback::new(&queue);
    assert_eq!(ERR_IO_PENDING, stream.init(Some(callback.callback())));
    assert_eq!(OK, callback.wait_for_result());
}

/// `Init()` of a reader fails asynchronously.
#[test]
fn init_async_failure_async() {
    let queue = TaskQueue::default();
    let mut stream = ElementsUploadDataStream::new(
        vec![boxed(
            MockUploadElementReader::new(&queue, TEST_DATA.len() as u64, false)
                .set_async_init_expectation(ERR_FAILED),
        )],
        0,
    );

    // Run Init().
    let callback = TestCompletionCallback::new(&queue);
    assert_eq!(ERR_IO_PENDING, stream.init(Some(callback.callback())));
    assert_eq!(ERR_FAILED, callback.wait_for_result());
}

/// `Init()` of a reader fails synchronously.
#[test]
fn init_async_failure_sync() {
    let queue = TaskQueue::default();
    let len = TEST_DATA.len() as u64;
    let mut stream = ElementsUploadDataStream::new(
        vec![
            boxed(MockUploadElementReader::new(&queue, len, false).set_async_init_expectation(OK)),
            boxed(MockUploadElementReader::new(&queue, len, true).expect_init_sync(ERR_FAILED)),
        ],
        0,
    );

    // Run Init().
    let callback = TestCompletionCallback::new(&queue);
    assert_eq!(ERR_IO_PENDING, stream.init(Some(callback.callback())));
    assert_eq!(ERR_FAILED, callback.wait_for_result());
}

/// A read with a buffer whose size is the same as the data.
#[test]
fn read_async_with_exact_size_buffer() {
    let mut stream =
        ElementsUploadDataStream::new(vec![boxed(UploadBytesElementReader::new(TEST_DATA))], 0);

    assert_eq!(OK, stream.init(None));
    assert!(stream.is_in_memory());
    assert_eq!(TEST_DATA.len() as u64, stream.size());
    assert_eq!(0, stream.position());
    assert!(!stream.is_eof());
    let buf = shared_buffer(TEST_DATA.len(), 0);
    let bytes_read = stream.read(&buf, TEST_DATA.len(), None);
    assert_ne!(0, bytes_read, "not an error");
    assert_eq!(TEST_DATA.len() as u64, stream.position());
    assert!(stream.is_eof());
}

/// An async `Read()` with on-memory and not-on-memory readers.
#[test]
fn read_async() {
    let queue = TaskQueue::default();
    let len = TEST_DATA.len() as u64;
    let data_len = TEST_DATA.len() as i32;
    let mut stream = ElementsUploadDataStream::new(
        vec![
            boxed(
                MockUploadElementReader::new(&queue, len, true)
                    .expect_init_sync(OK)
                    .set_read_expectation(data_len),
            ),
            boxed(
                MockUploadElementReader::new(&queue, len, false)
                    .set_async_init_expectation(OK)
                    .set_read_expectation(data_len),
            ),
            boxed(
                MockUploadElementReader::new(&queue, len, true)
                    .expect_init_sync(OK)
                    .set_read_expectation(data_len),
            ),
            boxed(
                MockUploadElementReader::new(&queue, len, false)
                    .set_async_init_expectation(OK)
                    .set_read_expectation(data_len),
            ),
        ],
        0,
    );

    // Run Init().
    let init_callback = TestCompletionCallback::new(&queue);
    assert_eq!(ERR_IO_PENDING, stream.init(Some(init_callback.callback())));
    assert_eq!(OK, init_callback.wait_for_result());

    let buf = shared_buffer(TEST_BUFFER_SIZE, 0);

    // Consume the first element.
    let read_callback1 = TestCompletionCallback::new(&queue);
    assert!(stream.read(&buf, TEST_DATA.len(), Some(read_callback1.callback())) != 0);
    queue.run_until_idle();
    assert!(!read_callback1.have_result());

    // Consume the second element.
    let read_callback2 = TestCompletionCallback::new(&queue);
    assert_eq!(
        ERR_IO_PENDING,
        stream.read(&buf, TEST_DATA.len(), Some(read_callback2.callback()))
    );
    assert!(read_callback2.wait_for_result() != 0);

    // Consume the third and the fourth elements.
    let read_callback3 = TestCompletionCallback::new(&queue);
    assert_eq!(
        ERR_IO_PENDING,
        stream.read(&buf, TEST_DATA.len() * 2, Some(read_callback3.callback()))
    );
    assert_eq!(
        (TEST_DATA.len() * 2) as i32,
        read_callback3.wait_for_result()
    );
}

/// Reads a range of the file, which must still have `time` as its modification time.
fn file_changed_helper(queue: &TaskQueue, path: &Path, time: Time, error_expected: bool) {
    // A new stream: the readers of one stream are not used by another.
    let mut stream = ElementsUploadDataStream::new(
        vec![boxed(UploadFileElementReader::new(
            queue.clone(),
            path,
            1,
            2,
            time,
        ))],
        0,
    );

    let init_callback = TestCompletionCallback::new(queue);
    assert_eq!(ERR_IO_PENDING, stream.init(Some(init_callback.callback())));
    let error_code = init_callback.wait_for_result();
    if error_expected {
        assert_eq!(ERR_UPLOAD_FILE_CHANGED, error_code);
    } else {
        assert_eq!(OK, error_code);
    }
}

#[test]
fn file_changed() {
    let queue = TaskQueue::default();
    let temp_dir = TempDir::new();
    let path = temp_dir.write_file(TEST_DATA);

    let last_modified = file_modified_time(&path);

    // The file is not changed.
    file_changed_helper(&queue, &path, last_modified, false);

    // The file is changed.
    file_changed_helper(&queue, &path, last_modified - TimeDelta::from_secs(1), true);
}

#[test]
fn multiple_init() {
    let queue = TaskQueue::default();
    let temp_dir = TempDir::new();
    let path = temp_dir.write_file(TEST_DATA);

    // Prepare data.
    let mut stream = ElementsUploadDataStream::new(
        vec![
            boxed(UploadBytesElementReader::new(TEST_DATA)),
            boxed(UploadFileElementReader::new(
                queue.clone(),
                &path,
                0,
                u64::MAX,
                Time::default(),
            )),
        ],
        0,
    );

    let expected_data = [TEST_DATA, TEST_DATA].concat();

    // Call Init().
    let init_callback1 = TestCompletionCallback::new(&queue);
    assert_eq!(ERR_IO_PENDING, stream.init(Some(init_callback1.callback())));
    assert_eq!(OK, init_callback1.wait_for_result());
    assert!(!stream.is_eof());
    assert_eq!(TEST_DATA.len() as u64 * 2, stream.size());

    // Read.
    assert_eq!(
        expected_data,
        read_from_upload_data_stream(&mut stream, &queue)
    );
    assert!(stream.is_eof());

    // Call Init() again to reset.
    let init_callback2 = TestCompletionCallback::new(&queue);
    assert_eq!(ERR_IO_PENDING, stream.init(Some(init_callback2.callback())));
    assert_eq!(OK, init_callback2.wait_for_result());
    assert!(!stream.is_eof());
    assert_eq!(TEST_DATA.len() as u64 * 2, stream.size());

    // Read again.
    assert_eq!(
        expected_data,
        read_from_upload_data_stream(&mut stream, &queue)
    );
    assert!(stream.is_eof());
}

#[test]
fn multiple_init_async() {
    let queue = TaskQueue::default();
    let temp_dir = TempDir::new();
    let path = temp_dir.write_file(TEST_DATA);
    let test_callback = TestCompletionCallback::new(&queue);

    // Prepare data.
    let mut stream = ElementsUploadDataStream::new(
        vec![
            boxed(UploadBytesElementReader::new(TEST_DATA)),
            boxed(UploadFileElementReader::new(
                queue.clone(),
                &path,
                0,
                u64::MAX,
                Time::default(),
            )),
        ],
        0,
    );

    let expected_data = [TEST_DATA, TEST_DATA].concat();

    // Call Init().
    assert_eq!(ERR_IO_PENDING, stream.init(Some(test_callback.callback())));
    assert_eq!(OK, test_callback.wait_for_result());
    assert!(!stream.is_eof());
    assert_eq!(TEST_DATA.len() as u64 * 2, stream.size());

    // Read.
    assert_eq!(
        expected_data,
        read_from_upload_data_stream(&mut stream, &queue)
    );
    assert!(stream.is_eof());

    // Call Init() again to reset.
    let second_callback = TestCompletionCallback::new(&queue);
    assert_eq!(
        ERR_IO_PENDING,
        stream.init(Some(second_callback.callback()))
    );
    assert_eq!(OK, second_callback.wait_for_result());
    assert!(!stream.is_eof());
    assert_eq!(TEST_DATA.len() as u64 * 2, stream.size());

    // Read again.
    assert_eq!(
        expected_data,
        read_from_upload_data_stream(&mut stream, &queue)
    );
    assert!(stream.is_eof());
}

#[test]
fn init_to_reset() {
    let queue = TaskQueue::default();
    let temp_dir = TempDir::new();
    let path = temp_dir.write_file(TEST_DATA);

    // Prepare data.
    let mut stream = ElementsUploadDataStream::new(
        vec![
            boxed(UploadBytesElementReader::new(TEST_DATA)),
            boxed(UploadFileElementReader::new(
                queue.clone(),
                &path,
                0,
                u64::MAX,
                Time::default(),
            )),
        ],
        0,
    );
    let expected_data = [TEST_DATA, TEST_DATA].concat();

    // Call Init().
    let init_callback1 = TestCompletionCallback::new(&queue);
    assert_eq!(ERR_IO_PENDING, stream.init(Some(init_callback1.callback())));
    assert_eq!(OK, init_callback1.wait_for_result());
    assert!(!stream.is_eof());
    assert_eq!(TEST_DATA.len() as u64 * 2, stream.size());

    // Read some.
    let read_callback1 = TestCompletionCallback::new(&queue);
    let buf1_len = TEST_DATA.len() + TEST_DATA.len() / 2;
    let buf1 = shared_buffer(buf1_len, 0);
    assert_eq!(
        ERR_IO_PENDING,
        stream.read(&buf1, buf1_len, Some(read_callback1.callback()))
    );
    assert_eq!(buf1_len as i32, read_callback1.wait_for_result());
    assert_eq!(buf1_len as u64, stream.position());

    // Call Init to reset the state.
    let init_callback2 = TestCompletionCallback::new(&queue);
    assert_eq!(ERR_IO_PENDING, stream.init(Some(init_callback2.callback())));
    assert_eq!(OK, init_callback2.wait_for_result());
    assert!(!stream.is_eof());
    assert_eq!(TEST_DATA.len() as u64 * 2, stream.size());

    // Read.
    let read_callback2 = TestCompletionCallback::new(&queue);
    let buf2_len = TEST_DATA.len() * 2;
    let buf2 = shared_buffer(buf2_len, 0);
    assert_eq!(
        ERR_IO_PENDING,
        stream.read(&buf2, buf2_len, Some(read_callback2.callback()))
    );
    assert_eq!(buf2_len as i32, read_callback2.wait_for_result());
    assert_eq!(expected_data, buf2.borrow()[..buf2_len]);
}

#[test]
fn init_during_async_init() {
    let queue = TaskQueue::default();
    let temp_dir = TempDir::new();
    let path = temp_dir.write_file(TEST_DATA);

    // Prepare data.
    let mut stream = ElementsUploadDataStream::new(
        vec![
            boxed(UploadBytesElementReader::new(TEST_DATA)),
            boxed(UploadFileElementReader::new(
                queue.clone(),
                &path,
                0,
                u64::MAX,
                Time::default(),
            )),
        ],
        0,
    );
    let expected_data = [TEST_DATA, TEST_DATA].concat();

    // Start Init.
    let init_callback1 = TestCompletionCallback::new(&queue);
    assert_eq!(ERR_IO_PENDING, stream.init(Some(init_callback1.callback())));

    // Call Init again to cancel the previous init.
    let init_callback2 = TestCompletionCallback::new(&queue);
    assert_eq!(ERR_IO_PENDING, stream.init(Some(init_callback2.callback())));
    assert_eq!(OK, init_callback2.wait_for_result());
    assert!(!stream.is_eof());
    assert_eq!(TEST_DATA.len() as u64 * 2, stream.size());

    // Read.
    let read_callback2 = TestCompletionCallback::new(&queue);
    let buf2_len = TEST_DATA.len() * 2;
    let buf2 = shared_buffer(buf2_len, 0);
    assert_eq!(
        ERR_IO_PENDING,
        stream.read(&buf2, buf2_len, Some(read_callback2.callback()))
    );
    assert_eq!(buf2_len as i32, read_callback2.wait_for_result());
    assert_eq!(expected_data, buf2.borrow()[..buf2_len]);
    assert!(stream.is_eof());

    // Callbacks are not called for cancelled operations.
    assert!(!init_callback1.have_result());
}

#[test]
fn init_during_async_read() {
    let queue = TaskQueue::default();
    let temp_dir = TempDir::new();
    let path = temp_dir.write_file(TEST_DATA);

    // Prepare data.
    let mut stream = ElementsUploadDataStream::new(
        vec![
            boxed(UploadBytesElementReader::new(TEST_DATA)),
            boxed(UploadFileElementReader::new(
                queue.clone(),
                &path,
                0,
                u64::MAX,
                Time::default(),
            )),
        ],
        0,
    );
    let expected_data = [TEST_DATA, TEST_DATA].concat();

    // Call Init().
    let init_callback1 = TestCompletionCallback::new(&queue);
    assert_eq!(ERR_IO_PENDING, stream.init(Some(init_callback1.callback())));
    assert_eq!(OK, init_callback1.wait_for_result());
    assert!(!stream.is_eof());
    assert_eq!(TEST_DATA.len() as u64 * 2, stream.size());

    // Start reading.
    let read_callback1 = TestCompletionCallback::new(&queue);
    let buf1_len = TEST_DATA.len() * 2;
    let buf1 = shared_buffer(buf1_len, 0);
    assert_eq!(
        ERR_IO_PENDING,
        stream.read(&buf1, buf1_len, Some(read_callback1.callback()))
    );

    // Call Init to cancel the previous read.
    let init_callback2 = TestCompletionCallback::new(&queue);
    assert_eq!(ERR_IO_PENDING, stream.init(Some(init_callback2.callback())));
    assert_eq!(OK, init_callback2.wait_for_result());
    assert!(!stream.is_eof());
    assert_eq!(TEST_DATA.len() as u64 * 2, stream.size());

    // Read.
    let read_callback2 = TestCompletionCallback::new(&queue);
    let buf2_len = TEST_DATA.len() * 2;
    let buf2 = shared_buffer(buf2_len, 0);
    assert_eq!(
        ERR_IO_PENDING,
        stream.read(&buf2, buf2_len, Some(read_callback2.callback()))
    );
    assert_eq!(buf2_len as i32, read_callback2.wait_for_result());
    assert_eq!(expected_data, buf2.borrow()[..buf2_len]);
    assert!(stream.is_eof());

    // Callbacks are not called for cancelled operations.
    assert!(!read_callback1.have_result());
}

/// A regression test for a total size that overflows.
#[test]
fn total_size_overflow() {
    let mut stream = ElementsUploadDataStream::new(
        vec![
            boxed(SimpleHugeElementReader { length: u64::MAX }),
            boxed(SimpleHugeElementReader { length: 10 }),
        ],
        0,
    );
    assert_eq!(ERR_FILE_TOO_BIG, stream.init(None));
}
