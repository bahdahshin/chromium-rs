// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/fileapi/copy_from_fd.{h,cc}`.
//!
//! Copies the bytes that remain in a file descriptor (from its current
//! position to the end of the file) to a `FileStreamWriter`, and then calls
//! the callback with the descriptor, the writer and the result.
//!
//! The C++ class `FromFDCopier` deletes itself in `Finish`. Here the copier is
//! an `Rc<RefCell<...>>` that the pending callbacks hold, so it lives until the
//! last of them has run. The reads run on a background thread through
//! [`crate::background::post_task_and_reply`], and their results are handled
//! on the task queue that the caller gives.
//!
//! A writer is taken out of the copier while it is called, so that the writer
//! may call back into the copier without a borrow that is still held.

use std::cell::RefCell;
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::os::fd::OwnedFd;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use net_base_s2::net_error_list::{Error, ERR_FAILED, ERR_INVALID_ARGUMENT, ERR_IO_PENDING, OK};
use net_base_s4::io_buffer::{DrainableIOBuffer, VectorIOBuffer};
use sql_s1::file_system_mount_option::FlushPolicy;
use storage_browser_s1::file_stream_writer::{FileStreamWriter, FlushMode};

use crate::background::post_task_and_reply;

/// `kBufferLen`: the size of one read.
const K_BUFFER_LEN: usize = 65536;

/// The callback of [`copy_from_file_descriptor`]. It gets the descriptor and
/// the writer back, as they were passed in, and the error. The descriptor is
/// `None` if none was given.
pub type CopyFromFileDescriptorCallback =
    Box<dyn FnOnce(Option<OwnedFd>, Option<Box<dyn FileStreamWriter>>, Error)>;

/// `ReadFromScopedFDOffTheIOThread`: reads up to one buffer from `fd`, which is
/// a duplicate of the source descriptor, so that it shares the file position.
/// Returns the number of bytes read, or `ERR_FAILED`, and the bytes. Runs on a
/// background thread.
fn read_from_scoped_fd_off_the_io_thread(fd: OwnedFd) -> (i32, Vec<u8>) {
    let mut file = File::from(fd);
    let mut buffer = vec![0u8; K_BUFFER_LEN];
    loop {
        match file.read(&mut buffer) {
            Ok(n) => {
                buffer.truncate(n);
                let Ok(count) = i32::try_from(n) else {
                    return (ERR_FAILED, Vec::new());
                };
                return (count, buffer);
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return (ERR_FAILED, Vec::new()),
        }
    }
}

/// `FromFDCopier`: the state of one copy.
struct FromFdCopier {
    /// The queue of the copy, where the results of the reads arrive.
    queue: TaskQueue,
    /// `scoped_fd_`: the source. It is returned to the callback.
    scoped_fd: Option<OwnedFd>,
    /// `fs_writer_`: the destination. It is `None` while a call is running.
    fs_writer: Option<Box<dyn FileStreamWriter>>,
    /// `dst_flush_policy_`.
    dst_flush_policy: FlushPolicy,
    /// `callback_`: run once, in `finish`.
    callback: Option<CopyFromFileDescriptorCallback>,
    /// `drainable_buffer_`: the bytes that are not written yet.
    drainable_buffer: Option<DrainableIOBuffer>,
}

type CopierRef = Rc<RefCell<FromFdCopier>>;

/// `FromFDCopier::CallRead`: reads the next part of the source on a background
/// thread.
fn call_read(copier: &CopierRef) {
    let (queue, duplicate) = {
        let state = copier.borrow();
        (
            state.queue.clone(),
            state.scoped_fd.as_ref().map(OwnedFd::try_clone),
        )
    };
    match duplicate {
        Some(Ok(fd)) => {
            let reader = Rc::clone(copier);
            post_task_and_reply(
                &queue,
                move || read_from_scoped_fd_off_the_io_thread(fd),
                move |(result, bytes)| on_read(&reader, result, bytes),
            );
        }
        _ => on_read(copier, ERR_FAILED, Vec::new()),
    }
}

/// `FromFDCopier::OnRead(result)`: writes the bytes that were read, or ends the
/// copy when there are no more.
fn on_read(copier: &CopierRef, result: i32, bytes: Vec<u8>) {
    {
        let state = copier.borrow();
        assert!(
            state.drainable_buffer.is_none(),
            "CHECK(!drainable_buffer_)"
        );
    }
    if result <= 0 {
        maybe_flush(copier, result);
        return;
    }
    let base = Rc::new(VectorIOBuffer::new(bytes));
    let size = usize::try_from(result).unwrap_or(0);
    copier.borrow_mut().drainable_buffer = Some(DrainableIOBuffer::new(base, size));
    call_write(copier, 0);
}

/// `FromFDCopier::CallWrite(result)`: consumes what was written, and writes the
/// rest. Continues with the next read when the buffer is empty.
fn call_write(copier: &CopierRef, mut result: i32) {
    loop {
        if result < 0 {
            maybe_flush(copier, result);
            return;
        }
        let remaining = {
            let mut state = copier.borrow_mut();
            let Some(buffer) = state.drainable_buffer.as_mut() else {
                panic!("CHECK(drainable_buffer_)");
            };
            buffer.did_consume(result);
            let remaining = buffer.bytes_remaining();
            if remaining <= 0 {
                state.drainable_buffer = None;
            }
            remaining
        };
        if remaining <= 0 {
            call_read(copier);
            return;
        }

        // The writer and the buffer are taken out while the write runs.
        let (writer, buffer) = {
            let mut state = copier.borrow_mut();
            (state.fs_writer.take(), state.drainable_buffer.take())
        };
        let (Some(mut writer), Some(buffer)) = (writer, buffer) else {
            panic!("the copier has its writer and buffer");
        };
        let next = Rc::clone(copier);
        let buffer_len = buffer.bytes_remaining();
        result = writer.write(
            &buffer,
            buffer_len,
            Box::new(move |write_result| call_write(&next, write_result)),
        );
        {
            let mut state = copier.borrow_mut();
            state.fs_writer = Some(writer);
            state.drainable_buffer = Some(buffer);
        }
        if result == ERR_IO_PENDING {
            // The write was asynchronous.
            return;
        }
    }
}

/// `FromFDCopier::MaybeFlush(result)`: flushes the writer on success, when the
/// policy asks for it, and then finishes.
fn maybe_flush(copier: &CopierRef, mut result: i32) {
    let flush = {
        let state = copier.borrow();
        result >= 0 && state.dst_flush_policy == FlushPolicy::FlushOnCompletion
    };
    if flush {
        let mut writer = copier.borrow_mut().fs_writer.take();
        let next = Rc::clone(copier);
        let flush_result = match writer.as_mut() {
            Some(writer) => writer.flush(
                FlushMode::EndOfFile,
                Box::new(move |flushed| finish(&next, flushed)),
            ),
            None => panic!("the copier has its writer"),
        };
        copier.borrow_mut().fs_writer = writer;
        if flush_result == ERR_IO_PENDING {
            // The flush was asynchronous.
            return;
        }
        result = flush_result;
    }
    finish(copier, result);
}

/// `FromFDCopier::Finish(result)`: runs the callback with the source, the
/// writer and the error. A result of zero or more is no error.
fn finish(copier: &CopierRef, result: i32) {
    let (callback, scoped_fd, fs_writer) = {
        let mut state = copier.borrow_mut();
        (
            state.callback.take(),
            state.scoped_fd.take(),
            state.fs_writer.take(),
        )
    };
    let error = if result >= 0 { OK } else { result };
    if let Some(callback) = callback {
        callback(scoped_fd, fs_writer, error);
    }
}

/// `CopyFromFileDescriptor`: copies the contents of `src_scoped_fd`, from its
/// current position to the end of the file, to `dst_fs_writer`. The callback
/// gets both back, with the result.
///
/// `src_scoped_fd` is `None` when the C++ `ScopedFD` is not valid, and
/// `dst_fs_writer` is `None` when the C++ `unique_ptr` is null. Either gives
/// `ERR_INVALID_ARGUMENT`, and the callback gets the arguments back.
///
/// `queue` is the task queue of the copy, which the C++ takes from the IO
/// thread.
pub fn copy_from_file_descriptor(
    queue: TaskQueue,
    src_scoped_fd: Option<OwnedFd>,
    dst_fs_writer: Option<Box<dyn FileStreamWriter>>,
    dst_flush_policy: FlushPolicy,
    callback: CopyFromFileDescriptorCallback,
) {
    let (src, writer) = match (src_scoped_fd, dst_fs_writer) {
        (Some(src), Some(writer)) => (src, writer),
        // The arguments are given back, as C++ does.
        (src, writer) => {
            callback(src, writer, ERR_INVALID_ARGUMENT);
            return;
        }
    };
    let copier = Rc::new(RefCell::new(FromFdCopier {
        queue,
        scoped_fd: Some(src),
        fs_writer: Some(writer),
        dst_flush_policy,
        callback: Some(callback),
        drainable_buffer: None,
    }));
    call_read(&copier);
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::io::{Seek, SeekFrom, Write};
    use std::os::fd::AsRawFd;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use std::time::Duration;

    use super::*;
    use storage_browser_s1::file_stream_writer::FlushMode as Mode;

    /// The state of the fake writer, which the test keeps a reference to.
    #[derive(Default)]
    struct FakeState {
        data: Vec<u8>,
        flushed: bool,
    }

    /// `FakeFileStreamWriter`: appends the bytes it gets, and records the flush.
    struct FakeFileStreamWriter {
        state: Rc<RefCell<FakeState>>,
    }

    impl FileStreamWriter for FakeFileStreamWriter {
        fn write(
            &mut self,
            buf: &dyn IOBuffer,
            _buf_len: i32,
            _callback: CompletionOnceCallback,
        ) -> i32 {
            self.state.borrow_mut().data.extend_from_slice(buf.span());
            buf.size()
        }

        fn cancel(&mut self, _callback: CompletionOnceCallback) -> i32 {
            ERR_NOT_IMPLEMENTED
        }

        fn flush(&mut self, _flush_mode: Mode, _callback: CompletionOnceCallback) -> i32 {
            self.state.borrow_mut().flushed = true;
            OK
        }
    }

    use net_base_s2::net_error_list::ERR_NOT_IMPLEMENTED;
    use net_base_s3::completion_once_callback::CompletionOnceCallback;
    use net_base_s4::io_buffer::IOBuffer;

    /// A temporary file that is removed when the test ends.
    struct TempFile {
        path: PathBuf,
    }

    impl TempFile {
        fn new(name: &str) -> Self {
            let unique = format!(
                "copy_from_fd_{}_{}_{name}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos())
            );
            Self {
                path: std::env::temp_dir().join(unique),
            }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    #[test]
    fn copy_from_file_descriptor_test_basic() {
        let queue = TaskQueue::default();
        let temp_file = TempFile::new("basic");
        let mut file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(temp_file.path())
            .expect("create the temporary file");
        assert_eq!(file.write(b"abcdefghij").ok(), Some(10));
        assert_eq!(file.seek(SeekFrom::Start(3)).ok(), Some(3));
        let scoped_fd = OwnedFd::from(file);
        let expected_fd = scoped_fd.as_raw_fd();

        let state = Rc::new(RefCell::new(FakeState::default()));
        let fs_writer: Box<dyn FileStreamWriter> = Box::new(FakeFileStreamWriter {
            state: Rc::clone(&state),
        });
        // The address of the writer, which the callback gets back.
        let expected_writer = &*fs_writer as *const dyn FileStreamWriter as *const () as usize;

        let done = Rc::new(Cell::new(false));
        let callback_done = Rc::clone(&done);
        let results: Rc<RefCell<Option<(i32, usize, Error)>>> = Rc::new(RefCell::new(None));
        let callback_results = Rc::clone(&results);
        let callback: CopyFromFileDescriptorCallback =
            Box::new(move |ret_fd, ret_fs_writer, ret_error| {
                let fd = ret_fd.map_or(-1, |fd| fd.as_raw_fd());
                let writer = ret_fs_writer.as_deref().map_or(0, |writer| {
                    writer as *const dyn FileStreamWriter as *const () as usize
                });
                *callback_results.borrow_mut() = Some((fd, writer, ret_error));
                callback_done.set(true);
            });

        copy_from_file_descriptor(
            queue.clone(),
            Some(scoped_fd),
            Some(fs_writer),
            FlushPolicy::FlushOnCompletion,
            callback,
        );

        for _ in 0..1000 {
            if done.get() {
                break;
            }
            queue.run_until_remote_task(Duration::from_secs(5));
        }
        assert!(done.get(), "the copy finished");

        let (ret_fd, ret_writer, ret_error) = results.borrow().expect("the callback ran");
        assert_eq!(ret_fd, expected_fd);
        assert_eq!(ret_writer, expected_writer);
        assert_eq!(ret_error, OK);
        assert_eq!(state.borrow().data.len(), 10 - 3);
        assert_eq!(state.borrow().data, b"defghij".to_vec());
        assert!(state.borrow().flushed);
    }

    #[test]
    fn missing_arguments_are_given_back_with_invalid_argument() {
        let queue = TaskQueue::default();
        let result: Rc<Cell<Option<Error>>> = Rc::new(Cell::new(None));
        let callback_result = Rc::clone(&result);
        copy_from_file_descriptor(
            queue,
            None,
            None,
            FlushPolicy::NoFlushOnCompletion,
            Box::new(move |fd, writer, error| {
                assert!(fd.is_none());
                assert!(writer.is_none());
                callback_result.set(Some(error));
            }),
        );
        assert_eq!(result.get(), Some(ERR_INVALID_ARGUMENT));
    }
}
