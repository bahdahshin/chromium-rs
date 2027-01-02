// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/upload_file_element_reader.h` and
//! `net/base/upload_file_element_reader.cc`.
//!
//! `UploadFileElementReader` reads a byte range of a file as an upload element.
//! Its state machine is the one of the C++ class: open, seek, get the file
//! information, then read. Every step that is asynchronous in C++ returns
//! `ERR_IO_PENDING`, and its result is delivered by a task on the [`TaskQueue`]
//! that the reader was given. The file operations themselves run on the calling
//! thread, at the time of the call, with `std::fs`. A read writes its bytes into
//! the caller's slice before the call returns, so the caller sees the data once
//! the callback has run, as in C++.
//!
//! The C++ `FileStream` is not in any crate. Its calls are the ones below and
//! are written here as [`FileStream`].
//!
//! The global that C++ `ScopedOverridingContentLengthForTests` sets is a
//! `thread_local!` here, because the tests run on several threads.
//!
//! Differences from the C++:
//!
//! - `base::File` arguments of the first constructor are `std::fs::File`.
//! - `base::FilePath` is `std::path::PathBuf`.
//! - The `DCHECK`s are `debug_assert!`s.

use std::cell::{Cell, RefCell};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use net_base_s2::net_error_list::{
    Error, ERR_FAILED, ERR_IO_PENDING, ERR_UNEXPECTED, ERR_UPLOAD_FILE_CHANGED, OK,
};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::upload_element_reader::UploadElementReader;
use net_base_s7::net_errors_posix::map_system_error;

thread_local! {
    /// The value that `GetContentLength` returns instead, when it is not zero.
    static OVERRIDING_CONTENT_LENGTH: Cell<u64> = const { Cell::new(0) };
}

/// The file information that the reader needs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct FileInfo {
    size: i64,
    last_modified: Time,
}

/// The open file of a reader: `net::FileStream`, with the calls this reader makes.
///
/// A stream that is not open returns `ERR_UNEXPECTED` from its calls, as in C++.
#[derive(Debug, Default)]
struct FileStream {
    file: Option<File>,
}

impl FileStream {
    /// `FileStream::Open` with read access. The result is an error code.
    fn open(&mut self, path: &Path) -> Error {
        match File::open(path) {
            Ok(file) => {
                self.file = Some(file);
                OK
            }
            Err(error) => error.raw_os_error().map_or(ERR_FAILED, map_system_error),
        }
    }

    /// `FileStream::Seek`. Returns the error code, or `OK`.
    fn seek(&mut self, offset: u64) -> Error {
        let Some(file) = self.file.as_mut() else {
            return ERR_UNEXPECTED;
        };
        match file.seek(SeekFrom::Start(offset)) {
            Ok(_) => OK,
            Err(error) => error.raw_os_error().map_or(ERR_FAILED, map_system_error),
        }
    }

    /// `FileStream::Read`. Reads into `buf` and returns the number of bytes, or an error code.
    fn read(&mut self, buf: &mut [u8]) -> Error {
        let Some(file) = self.file.as_mut() else {
            return ERR_UNEXPECTED;
        };
        match file.read(buf) {
            Ok(count) => Error::try_from(count).unwrap_or(Error::MAX),
            Err(error) => error.raw_os_error().map_or(ERR_FAILED, map_system_error),
        }
    }

    /// `FileStream::GetFileInfo`. Returns the error code, and the information.
    fn get_file_info(&self) -> Result<FileInfo, Error> {
        let Some(file) = self.file.as_ref() else {
            return Err(ERR_UNEXPECTED);
        };
        let metadata = file
            .metadata()
            .map_err(|error| error.raw_os_error().map_or(ERR_FAILED, map_system_error))?;
        let modified = metadata
            .modified()
            .map_err(|error| error.raw_os_error().map_or(ERR_FAILED, map_system_error))?;
        Ok(FileInfo {
            size: i64::try_from(metadata.len()).unwrap_or(i64::MAX),
            last_modified: system_time_to_time(modified),
        })
    }
}

/// Converts a `SystemTime` to a [`Time`], with microsecond precision.
fn system_time_to_time(time: std::time::SystemTime) -> Time {
    let micros = match time.duration_since(std::time::UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_micros()).unwrap_or(i64::MAX),
        Err(before) => i64::try_from(before.duration().as_micros())
            .map(|micros| -micros)
            .unwrap_or(i64::MIN),
    };
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// The states of the reader, as in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// No async operation is pending.
    Idle,
    /// The ordered sequence of events started by calling `init`.
    /// Opens the file. The state is skipped if the file is already open.
    Open,
    OpenComplete,
    Seek,
    GetFileInfo,
    GetFileInfoComplete,
    /// There is no read state: reads start at once in `read`.
    ReadComplete,
}

/// The state of a reader. It is shared with the tasks that complete its operations.
struct Inner {
    this: Weak<RefCell<Inner>>,
    task_queue: TaskQueue,
    path: PathBuf,
    range_offset: u64,
    range_length: u64,
    expected_modification_time: Time,
    file_stream: Option<FileStream>,
    content_length: u64,
    bytes_remaining: u64,
    /// File information. Only valid during the `GetFileInfoComplete` state.
    file_info: FileInfo,
    next_state: State,
    pending_callback: Option<CompletionOnceCallback>,
    /// True if `init` was called while an async operation was in progress.
    init_called_while_operation_pending: bool,
}

/// `net::UploadFileElementReader`: an upload element that reads a range of a file.
pub struct UploadFileElementReader {
    inner: Rc<RefCell<Inner>>,
}

impl UploadFileElementReader {
    /// The reader of an open file. `file` is opened for reading, and `path` is
    /// only kept for [`Self::path`]: it is never used to open the file again.
    /// `task_queue` runs the completion of the file operations.
    pub fn new_with_file(
        task_queue: TaskQueue,
        file: File,
        path: impl AsRef<Path>,
        range_offset: u64,
        range_length: u64,
        expected_modification_time: Time,
    ) -> Self {
        let reader = Self::new(
            task_queue,
            path,
            range_offset,
            range_length,
            expected_modification_time,
        );
        reader.inner.borrow_mut().file_stream = Some(FileStream { file: Some(file) });
        reader
    }

    /// The reader of the file at `path`, which is opened by [`UploadElementReader::init`].
    pub fn new(
        task_queue: TaskQueue,
        path: impl AsRef<Path>,
        range_offset: u64,
        range_length: u64,
        expected_modification_time: Time,
    ) -> Self {
        let inner = Rc::new_cyclic(|this| {
            RefCell::new(Inner {
                this: this.clone(),
                task_queue,
                path: path.as_ref().to_path_buf(),
                range_offset,
                range_length,
                expected_modification_time,
                file_stream: None,
                content_length: 0,
                bytes_remaining: 0,
                file_info: FileInfo::default(),
                next_state: State::Idle,
                pending_callback: None,
                init_called_while_operation_pending: false,
            })
        });
        Self { inner }
    }

    /// The path of the file.
    pub fn path(&self) -> PathBuf {
        self.inner.borrow().path.clone()
    }

    /// The first byte of the range.
    pub fn range_offset(&self) -> u64 {
        self.inner.borrow().range_offset
    }

    /// The length of the range.
    pub fn range_length(&self) -> u64 {
        self.inner.borrow().range_length
    }

    /// The modification time that the file must still have.
    pub fn expected_modification_time(&self) -> Time {
        self.inner.borrow().expected_modification_time
    }

    /// Sets the value that [`UploadElementReader::get_content_length`] returns
    /// on this thread, until the guard is dropped.
    pub fn scoped_overriding_content_length_for_tests(
        value: u64,
    ) -> ScopedOverridingContentLengthForTests {
        OVERRIDING_CONTENT_LENGTH.with(|cell| cell.set(value));
        ScopedOverridingContentLengthForTests
    }
}

/// `UploadFileElementReader::ScopedOverridingContentLengthForTests`. Resets the
/// override when it is dropped.
#[must_use]
pub struct ScopedOverridingContentLengthForTests;

impl Drop for ScopedOverridingContentLengthForTests {
    fn drop(&mut self) {
        OVERRIDING_CONTENT_LENGTH.with(|cell| cell.set(0));
    }
}

/// Runs the result of an operation of `rc`, then the pending callback once the borrow has ended.
fn on_io_complete(rc: &Rc<RefCell<Inner>>, result: Error) {
    let completed = {
        let mut inner = rc.borrow_mut();
        let result = inner.do_loop(result);
        if result == ERR_IO_PENDING {
            None
        } else {
            inner
                .pending_callback
                .take()
                .map(|callback| (callback, result))
        }
    };
    if let Some((callback, result)) = completed {
        callback(result);
    }
}

impl Inner {
    /// Delivers `result` of an operation to [`on_io_complete`] in a later task.
    fn post_io_complete(&self, result: Error) {
        let weak = self.this.clone();
        self.task_queue.post(move || {
            if let Some(rc) = weak.upgrade() {
                on_io_complete(&rc, result);
            }
        });
    }

    fn content_length(&self) -> u64 {
        let overriding = OVERRIDING_CONTENT_LENGTH.with(Cell::get);
        if overriding != 0 {
            return overriding;
        }
        self.content_length
    }

    fn do_loop(&mut self, mut result: Error) -> Error {
        debug_assert_ne!(result, ERR_IO_PENDING);
        if self.init_called_while_operation_pending {
            // The file should already have been opened successfully.
            debug_assert_ne!(self.next_state, State::OpenComplete);
            self.next_state = State::Seek;
            self.init_called_while_operation_pending = false;
            result = OK;
        }
        while self.next_state != State::Idle && result != ERR_IO_PENDING {
            let state = self.next_state;
            self.next_state = State::Idle;
            result = match state {
                State::Idle => {
                    debug_assert!(false, "the idle state is never run");
                    result
                }
                // The previous result is ignored here. It is typically OK, but if
                // `init` interrupted the previous operation, it may be an error.
                State::Open => self.do_open(),
                State::OpenComplete => self.do_open_complete(result),
                State::Seek => {
                    debug_assert_eq!(OK, result);
                    self.do_seek()
                }
                State::GetFileInfo => self.do_get_file_info(result),
                State::GetFileInfoComplete => self.do_get_file_info_complete(result),
                State::ReadComplete => self.do_read_complete(result),
            };
        }
        result
    }

    fn do_open(&mut self) -> Error {
        debug_assert!(self.file_stream.is_none());
        self.next_state = State::OpenComplete;
        let mut stream = FileStream::default();
        let result = stream.open(&self.path);
        if result == OK {
            self.file_stream = Some(stream);
        }
        self.post_io_complete(result);
        ERR_IO_PENDING
    }

    fn do_open_complete(&mut self, result: Error) -> Error {
        if result < OK {
            self.file_stream = None;
            return result;
        }
        self.next_state = if self.range_offset != 0 {
            State::Seek
        } else {
            State::GetFileInfo
        };
        OK
    }

    fn do_seek(&mut self) -> Error {
        self.next_state = State::GetFileInfo;
        let offset = self.range_offset;
        let Some(stream) = self.file_stream.as_mut() else {
            return ERR_UNEXPECTED;
        };
        let result = stream.seek(offset);
        self.post_io_complete(result);
        ERR_IO_PENDING
    }

    fn do_get_file_info(&mut self, result: Error) -> Error {
        if result < OK {
            return result;
        }
        self.next_state = State::GetFileInfoComplete;
        let info = match self.file_stream.as_ref() {
            Some(stream) => stream.get_file_info(),
            None => Err(ERR_UNEXPECTED),
        };
        match info {
            Ok(info) => {
                self.file_info = info;
                self.post_io_complete(OK);
                ERR_IO_PENDING
            }
            Err(error) => {
                // `GetFileInfo` fails at once, without a callback, as in C++.
                error
            }
        }
    }

    fn do_get_file_info_complete(&mut self, result: Error) -> Error {
        if result != OK {
            return result;
        }
        let mut length = self.file_info.size.max(0) as u64;
        if self.range_offset < length {
            // Compensate for the offset.
            length = (length - self.range_offset).min(self.range_length);
        }
        // If the underlying file has changed and the expected modification time
        // is set, this is an error. The expected time may have gone through
        // conversions that lose precision, so the check only requires the two
        // times to be within one second of each other. Blink-provided files
        // use this check.
        if !self.expected_modification_time.is_null()
            && (self.expected_modification_time - self.file_info.last_modified).in_secs() != 0
        {
            return ERR_UPLOAD_FILE_CHANGED;
        }
        self.content_length = length;
        self.bytes_remaining = self.content_length();
        result
    }

    fn do_read_complete(&mut self, result: Error) -> Error {
        if result == 0 {
            // The end of the file was reached earlier than expected.
            return ERR_UPLOAD_FILE_CHANGED;
        }
        if result > 0 {
            let read = u64::try_from(result).unwrap_or(0);
            debug_assert!(self.bytes_remaining >= read);
            self.bytes_remaining = self.bytes_remaining.saturating_sub(read);
        }
        result
    }
}

impl UploadElementReader for UploadFileElementReader {
    fn init(&mut self, callback: CompletionOnceCallback) -> Error {
        let rc = self.inner.clone();
        // A callback that is replaced is dropped after the borrow ends.
        let replaced;
        let result = {
            let mut inner = rc.borrow_mut();
            inner.bytes_remaining = 0;
            inner.content_length = 0;
            replaced = inner.pending_callback.take();

            // If the file is being opened, update the callback and keep waiting.
            if inner.next_state == State::OpenComplete {
                debug_assert!(inner.file_stream.is_some());
                inner.pending_callback = Some(callback);
                ERR_IO_PENDING
            } else if inner.next_state != State::Idle {
                // If there is already a pending operation, wait for it to complete
                // before restarting the request.
                inner.init_called_while_operation_pending = true;
                inner.pending_callback = Some(callback);
                ERR_IO_PENDING
            } else {
                debug_assert!(!inner.init_called_while_operation_pending);
                inner.next_state = if inner.file_stream.is_some() {
                    // If the file is already open, re-use it.
                    State::Seek
                } else {
                    State::Open
                };
                let result = inner.do_loop(OK);
                if result == ERR_IO_PENDING {
                    inner.pending_callback = Some(callback);
                }
                result
            }
        };
        drop(replaced);
        result
    }

    fn get_content_length(&self) -> u64 {
        self.inner.borrow().content_length()
    }

    fn bytes_remaining(&self) -> u64 {
        self.inner.borrow().bytes_remaining
    }

    fn read(&mut self, buf: &mut [u8], callback: CompletionOnceCallback) -> Error {
        let rc = self.inner.clone();
        let mut inner = rc.borrow_mut();
        debug_assert_eq!(inner.next_state, State::Idle);
        debug_assert!(inner.file_stream.is_some());
        let bytes_remaining = inner.bytes_remaining;
        let count = usize::try_from(bytes_remaining)
            .unwrap_or(usize::MAX)
            .min(buf.len());
        if count == 0 {
            return 0;
        }
        inner.next_state = State::ReadComplete;
        let read = inner
            .file_stream
            .as_mut()
            .map(|stream| stream.read(&mut buf[..count]));
        let mut result = match read {
            Some(read) => {
                inner.post_io_complete(read);
                ERR_IO_PENDING
            }
            None => ERR_UNEXPECTED,
        };
        if result != ERR_IO_PENDING {
            result = inner.do_loop(result);
        }
        if result == ERR_IO_PENDING {
            inner.pending_callback = Some(callback);
        }
        result
    }
}
