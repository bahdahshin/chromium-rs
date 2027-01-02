// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/file_system_provider/fileapi/buffering_file_stream_writer.{h,cc}`.
//!
//! The C++ class holds a `WeakPtr` for its callbacks. Here the state lives in
//! an `Rc<RefCell<Inner>>`, and the callbacks hold a `Weak` of it. A callback
//! that finds the writer gone does nothing, like a `WeakPtr` that is
//! invalidated.
//!
//! The C++ passes the caller's `scoped_refptr<IOBuffer>` to the callbacks that
//! run later. The Rust `IOBuffer` is only borrowed during `write`, so the bytes
//! that a later callback needs are copied when `write` is called.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use net_base_s2::net_error_list::{ERR_INVALID_ARGUMENT, ERR_IO_PENDING, OK};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::{IOBuffer, IOBufferWithSize, VectorIOBuffer};
use storage_browser_s1::file_stream_writer::{FileStreamWriter, FlushMode};

struct Inner {
    /// The inner writer. It is taken out while one of its calls runs, so no
    /// borrow of `Inner` is held across that call. See [`take_writer`].
    file_stream_writer: Option<Box<dyn FileStreamWriter>>,
    intermediate_buffer_length: i32,
    intermediate_buffer: IOBufferWithSize,
    buffered_bytes: i32,
}

/// Takes the inner writer out of `inner` for one call to it.
///
/// # Panics
///
/// Panics if the inner writer is already taken, which happens only when the
/// inner writer calls back into this writer before it returns.
fn take_writer(inner: &Rc<RefCell<Inner>>) -> Box<dyn FileStreamWriter> {
    let taken = inner.borrow_mut().file_stream_writer.take();
    match taken {
        Some(writer) => writer,
        None => panic!("the inner file stream writer is already in use"),
    }
}

/// Puts the inner writer back after its call has returned.
fn put_back_writer(inner: &Rc<RefCell<Inner>>, writer: Box<dyn FileStreamWriter>) {
    inner.borrow_mut().file_stream_writer = Some(writer);
}

/// `BufferingFileStreamWriter`: wraps a file stream writer with an
/// intermediate buffer. Writes go to the inner writer in chunks of
/// `intermediate_buffer_length` bytes, or fewer for the last chunk or when
/// `flush` is called.
///
/// The inner writer must not return a result synchronously except
/// `ERR_IO_PENDING`: its results arrive through the callbacks. Partial writes
/// are not supported.
pub struct BufferingFileStreamWriter {
    inner: Rc<RefCell<Inner>>,
}

impl BufferingFileStreamWriter {
    /// Creates the writer.
    ///
    /// # Panics
    ///
    /// Panics if `intermediate_buffer_length` is negative.
    #[must_use]
    pub fn new(
        file_stream_writer: Box<dyn FileStreamWriter>,
        intermediate_buffer_length: i32,
    ) -> Self {
        let size = usize::try_from(intermediate_buffer_length)
            .unwrap_or_else(|_| panic!("negative intermediate buffer length"));
        Self {
            inner: Rc::new(RefCell::new(Inner {
                file_stream_writer: Some(file_stream_writer),
                intermediate_buffer_length,
                intermediate_buffer: IOBufferWithSize::new(size),
                buffered_bytes: 0,
            })),
        }
    }

    /// Number of bytes held in the intermediate buffer and not yet passed to
    /// the inner writer.
    #[must_use]
    pub fn buffered_bytes(&self) -> i32 {
        self.inner.borrow().buffered_bytes
    }
}

impl Drop for BufferingFileStreamWriter {
    fn drop(&mut self) {
        if self.inner.borrow().buffered_bytes != 0 {
            eprintln!("File stream writer not flushed. Data will be lost.");
        }
    }
}

/// `CopyToIntermediateBuffer`.
///
/// # Panics
///
/// Panics (CHECK) if `buffer_length` is larger than the span of `buffer`, or
/// if the data does not fit into the intermediate buffer.
fn copy_to_intermediate_buffer(
    inner: &mut Inner,
    buffer: &dyn IOBuffer,
    buffer_offset: i32,
    buffer_length: i32,
) {
    let offset = to_usize(buffer_offset);
    let length = to_usize(buffer_length);
    let span = buffer.span();
    assert!(length <= span.len(), "buffer_length larger than the buffer");
    assert!(
        inner.intermediate_buffer_length >= buffer_length + inner.buffered_bytes,
        "the intermediate buffer is too small"
    );
    let start = to_usize(inner.buffered_bytes);
    let target = &mut inner.intermediate_buffer.span_mut()[start..start + length];
    target.copy_from_slice(&span[offset..offset + length]);
    inner.buffered_bytes += buffer_length;
}

/// Converts a length that is known to be non-negative to `usize`.
fn to_usize(value: i32) -> usize {
    usize::try_from(value).unwrap_or(0)
}

/// `FlushIntermediateBuffer`: writes the buffered bytes to the inner writer.
/// `callback` runs with the result of that write.
fn flush_intermediate_buffer(inner: &Rc<RefCell<Inner>>, callback: CompletionOnceCallback) {
    let weak = Rc::downgrade(inner);
    // The inner writer reads the bytes only during its call, so they are
    // copied out of `Inner` first.
    let (buffered, data) = {
        let guard = inner.borrow();
        let buffered = guard.buffered_bytes;
        let data = guard.intermediate_buffer.span()[..to_usize(buffered)].to_vec();
        (buffered, data)
    };
    let mut writer = take_writer(inner);
    let buffer = VectorIOBuffer::new(data);
    let result = writer.write(
        &buffer,
        buffered,
        Box::new(move |write_result| {
            on_flush_intermediate_buffer_completed(&weak, buffered, callback, write_result);
        }),
    );
    put_back_writer(inner, writer);
    assert_eq!(
        result, ERR_IO_PENDING,
        "the inner writer must return pending"
    );
}

/// `OnFlushIntermediateBufferCompleted`.
fn on_flush_intermediate_buffer_completed(
    inner: &Weak<RefCell<Inner>>,
    length: i32,
    callback: CompletionOnceCallback,
    result: i32,
) {
    let Some(inner) = inner.upgrade() else {
        return;
    };
    if result < 0 {
        callback(result);
        return;
    }
    debug_assert_eq!(length, result, "Partial writes are not supported.");
    inner.borrow_mut().buffered_bytes = 0;
    callback(OK);
}

/// `OnFlushIntermediateBufferForDirectWriteCompleted`: writes the large buffer
/// directly to the inner writer, after the intermediate buffer is flushed.
fn on_flush_intermediate_buffer_for_direct_write_completed(
    inner: &Weak<RefCell<Inner>>,
    data: Vec<u8>,
    length: i32,
    callback: CompletionOnceCallback,
    result: i32,
) {
    let Some(inner) = inner.upgrade() else {
        return;
    };
    if result < 0 {
        callback(result);
        return;
    }
    {
        let guard = inner.borrow();
        // The following logic is only valid if the intermediate buffer is empty.
        assert_eq!(
            0, guard.buffered_bytes,
            "the intermediate buffer is not empty"
        );
    }
    let direct = VectorIOBuffer::new(data);
    let mut writer = take_writer(&inner);
    let write_result = writer.write(&direct, length, callback);
    put_back_writer(&inner, writer);
    assert_eq!(
        ERR_IO_PENDING, write_result,
        "the inner writer must return pending"
    );
}

/// `OnFlushIntermediateBufferForBufferedWriteCompleted`: the intermediate
/// buffer is flushed, so the rest of the caller's data is copied into it.
fn on_flush_intermediate_buffer_for_buffered_write_completed(
    inner: &Weak<RefCell<Inner>>,
    rest: Vec<u8>,
    buffered_bytes: i32,
    bytes_left: i32,
    callback: CompletionOnceCallback,
    result: i32,
) {
    let Some(inner) = inner.upgrade() else {
        return;
    };
    if result < 0 {
        callback(result);
        return;
    }
    {
        let mut guard = inner.borrow_mut();
        // Copy the rest of bytes to the buffer.
        assert_eq!(OK, result, "the flush did not succeed");
        assert_eq!(
            0, guard.buffered_bytes,
            "the intermediate buffer is not empty"
        );
        assert!(
            guard.intermediate_buffer_length >= bytes_left,
            "the rest does not fit into the intermediate buffer"
        );
        let rest_buffer = VectorIOBuffer::new(rest);
        copy_to_intermediate_buffer(&mut guard, &rest_buffer, 0, bytes_left);
    }
    callback(buffered_bytes + bytes_left);
}

/// `OnFlushIntermediateBufferForFlushCompleted`: after the buffered bytes are
/// written, the inner writer is flushed.
fn on_flush_intermediate_buffer_for_flush_completed(
    inner: &Weak<RefCell<Inner>>,
    callback: CompletionOnceCallback,
    flush_mode: FlushMode,
    result: i32,
) {
    let Some(inner) = inner.upgrade() else {
        return;
    };
    if result < 0 {
        callback(result);
        return;
    }
    let mut writer = take_writer(&inner);
    let flush_result = writer.flush(flush_mode, callback);
    put_back_writer(&inner, writer);
    assert_eq!(
        ERR_IO_PENDING, flush_result,
        "the inner writer must return pending"
    );
}

/// `OnFlushIntermediateBufferForBufferedWriteCompleted` is called for the
/// buffered path of `write`: the intermediate buffer was full.
fn on_flush_for_buffered_write_from_write(
    inner: &Weak<RefCell<Inner>>,
    rest: Vec<u8>,
    buffered_bytes: i32,
    bytes_left: i32,
    callback: CompletionOnceCallback,
) -> Box<dyn FnOnce(i32)> {
    let weak = inner.clone();
    Box::new(move |result| {
        on_flush_intermediate_buffer_for_buffered_write_completed(
            &weak,
            rest,
            buffered_bytes,
            bytes_left,
            callback,
            result,
        );
    })
}

impl FileStreamWriter for BufferingFileStreamWriter {
    /// `Write`.
    ///
    /// # Panics
    ///
    /// Panics (CHECK) if the inner writer does not return `ERR_IO_PENDING`
    /// where the C++ expects it, or if `buffer_length` is larger than the span
    /// of `buffer` for a buffered write.
    fn write(
        &mut self,
        buffer: &dyn IOBuffer,
        buffer_length: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        // A buffer shorter than the length is refused here. The C++ reads the
        // whole length, so the data that a later callback copies is always valid.
        if buffer_length < 0 || buffer.span().len() < to_usize(buffer_length) {
            return ERR_INVALID_ARGUMENT;
        }
        let intermediate_length = self.inner.borrow().intermediate_buffer_length;

        // If |buffer_length| is larger than the intermediate buffer, then call the
        // inner file stream writer directly. Note, that the intermediate buffer
        // (used for buffering) must be flushed first.
        if buffer_length > intermediate_length {
            let data = buffer.span()[..to_usize(buffer_length)].to_vec();
            let buffered = self.inner.borrow().buffered_bytes;
            let weak = Rc::downgrade(&self.inner);
            if buffered != 0 {
                flush_intermediate_buffer(
                    &self.inner,
                    Box::new(move |result| {
                        on_flush_intermediate_buffer_for_direct_write_completed(
                            &weak,
                            data,
                            buffer_length,
                            callback,
                            result,
                        );
                    }),
                );
            } else {
                // Nothing to flush, so skip it.
                on_flush_intermediate_buffer_for_direct_write_completed(
                    &weak,
                    data,
                    buffer_length,
                    callback,
                    OK,
                );
            }
            return ERR_IO_PENDING;
        }

        // Buffer consecutive writes to larger chunks.
        let buffered = self.inner.borrow().buffered_bytes;
        let buffer_bytes = (intermediate_length - buffered).min(buffer_length);

        {
            let mut guard = self.inner.borrow_mut();
            copy_to_intermediate_buffer(&mut guard, buffer, 0, buffer_bytes);
        }
        let bytes_left = buffer_length - buffer_bytes;

        if self.inner.borrow().buffered_bytes == intermediate_length {
            let rest = buffer.span()[to_usize(buffer_bytes)..to_usize(buffer_length)].to_vec();
            let weak = Rc::downgrade(&self.inner);
            flush_intermediate_buffer(
                &self.inner,
                on_flush_for_buffered_write_from_write(
                    &weak,
                    rest,
                    buffer_bytes,
                    bytes_left,
                    callback,
                ),
            );
            return ERR_IO_PENDING;
        }

        // Optimistically return a success.
        buffer_length
    }

    /// `Cancel`: passes the cancel to the inner writer.
    fn cancel(&mut self, callback: CompletionOnceCallback) -> i32 {
        // Since there is no any asynchronous call in this class other than on
        // |file_stream_writer_|, then there must be an in-flight operation going on.
        let mut writer = take_writer(&self.inner);
        let result = writer.cancel(callback);
        put_back_writer(&self.inner, writer);
        result
    }

    /// `Flush`: flushes the buffered bytes, then flushes the inner writer.
    fn flush(&mut self, flush_mode: FlushMode, callback: CompletionOnceCallback) -> i32 {
        let weak = Rc::downgrade(&self.inner);
        flush_intermediate_buffer(
            &self.inner,
            Box::new(move |result| {
                on_flush_intermediate_buffer_for_flush_completed(
                    &weak, callback, flush_mode, result,
                );
            }),
        );
        ERR_IO_PENDING
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s2::net_error_list::ERR_FAILED;
    use std::collections::VecDeque;

    /// `kIntermediateBufferLength` of the C++ test.
    const INTERMEDIATE_BUFFER_LENGTH: i32 = 8;
    /// `kShortTextToWrite` of the C++ test.
    const SHORT_TEXT: &[u8] = b"Kitty";
    /// `kLongTextToWrite` of the C++ test.
    const LONG_TEXT: &[u8] = b"Welcome to my world!";

    /// What the inner writer of the C++ test records.
    #[derive(Default)]
    struct FakeLog {
        /// `inner_write_log`: the bytes of each write.
        write_log: Vec<Vec<u8>>,
        /// `inner_flush_log`: the bytes written since the last flush, for each
        /// flush.
        flush_log: Vec<usize>,
        /// `inner_cancel_counter`.
        cancel_counter: usize,
        /// `pending_bytes_` of the fake.
        pending_bytes: usize,
        /// The operations that are started and not completed yet, in order,
        /// with their results. The C++ fake posts these callbacks as tasks.
        posted: VecDeque<(CompletionOnceCallback, i32)>,
    }

    /// `FakeFileStreamWriter`.
    struct FakeWriter {
        log: Rc<RefCell<FakeLog>>,
        write_error: i32,
    }

    impl FileStreamWriter for FakeWriter {
        fn write(
            &mut self,
            buf: &dyn IOBuffer,
            buf_len: i32,
            callback: CompletionOnceCallback,
        ) -> i32 {
            let len = usize::try_from(buf_len).unwrap_or(0);
            let mut log = self.log.borrow_mut();
            log.write_log.push(buf.span()[..len].to_vec());
            log.pending_bytes += len;
            let result = if self.write_error == OK {
                buf_len
            } else {
                self.write_error
            };
            log.posted.push_back((callback, result));
            ERR_IO_PENDING
        }

        fn cancel(&mut self, callback: CompletionOnceCallback) -> i32 {
            let mut log = self.log.borrow_mut();
            log.cancel_counter += 1;
            log.posted.push_back((callback, OK));
            ERR_IO_PENDING
        }

        fn flush(&mut self, _flush_mode: FlushMode, callback: CompletionOnceCallback) -> i32 {
            let mut log = self.log.borrow_mut();
            let pending = log.pending_bytes;
            log.flush_log.push(pending);
            log.pending_bytes = 0;
            log.posted.push_back((callback, OK));
            ERR_IO_PENDING
        }
    }

    /// `base::RunLoop().RunUntilIdle()`: runs the posted callbacks in order,
    /// outside of the borrow of the log.
    fn run_until_idle(log: &Rc<RefCell<FakeLog>>) {
        loop {
            let next = log.borrow_mut().posted.pop_front();
            let Some((callback, result)) = next else {
                break;
            };
            callback(result);
        }
    }

    fn new_writer(log: &Rc<RefCell<FakeLog>>, write_error: i32) -> BufferingFileStreamWriter {
        BufferingFileStreamWriter::new(
            Box::new(FakeWriter {
                log: log.clone(),
                write_error,
            }),
            INTERMEDIATE_BUFFER_LENGTH,
        )
    }

    /// `LogValue`: a callback that records its result.
    fn recorder() -> (Rc<RefCell<Vec<i32>>>, CompletionOnceCallback) {
        let results = Rc::new(RefCell::new(Vec::new()));
        let sink = results.clone();
        (
            results,
            Box::new(move |result| sink.borrow_mut().push(result)),
        )
    }

    fn clear_inner_logs(log: &Rc<RefCell<FakeLog>>) {
        let mut log = log.borrow_mut();
        log.write_log.clear();
        log.flush_log.clear();
    }

    #[test]
    fn write() {
        let log = Rc::new(RefCell::new(FakeLog::default()));
        let mut writer = new_writer(&log, OK);
        let short = VectorIOBuffer::new(SHORT_TEXT.to_vec());

        // Writing for the first time should succeed, but buffer the write
        // without calling the inner file stream writer.
        {
            let (write_log, callback) = recorder();
            let result = writer.write(&short, 5, callback);
            run_until_idle(&log);
            assert_eq!(5, result);
            assert!(write_log.borrow().is_empty());
            assert!(log.borrow().write_log.is_empty());
            assert!(log.borrow().flush_log.is_empty());
        }

        // Writing for the second time should however flush the intermediate
        // buffer, since it is full.
        {
            clear_inner_logs(&log);
            let (write_log, callback) = recorder();
            let result = writer.write(&short, 5, callback);
            run_until_idle(&log);
            assert_eq!(ERR_IO_PENDING, result);
            assert_eq!(vec![b"KittyKit".to_vec()], log.borrow().write_log);
            assert_eq!(vec![5], *write_log.borrow());
            assert!(log.borrow().flush_log.is_empty());
        }

        // There should be a remainder in the intermediate buffer. Calling flush
        // should invoke a write on the inner file stream writer.
        {
            clear_inner_logs(&log);
            let (flush_results, callback) = recorder();
            let result = writer.flush(FlushMode::EndOfFile, callback);
            run_until_idle(&log);
            assert_eq!(ERR_IO_PENDING, result);
            assert_eq!(vec![OK], *flush_results.borrow());
            assert_eq!(vec![b"ty".to_vec()], log.borrow().write_log);
            assert_eq!(vec![10], log.borrow().flush_log);
        }
    }

    #[test]
    fn write_negative_length() {
        let log = Rc::new(RefCell::new(FakeLog::default()));
        let mut writer = new_writer(&log, ERR_FAILED);
        let short = VectorIOBuffer::new(SHORT_TEXT.to_vec());
        let (write_log, callback) = recorder();
        let result = writer.write(&short, -123_456, callback);
        run_until_idle(&log);
        assert_eq!(ERR_INVALID_ARGUMENT, result);
        assert!(write_log.borrow().is_empty());
        assert!(log.borrow().write_log.is_empty());
        assert!(log.borrow().flush_log.is_empty());
    }

    #[test]
    fn write_with_error() {
        let log = Rc::new(RefCell::new(FakeLog::default()));
        let mut writer = new_writer(&log, ERR_FAILED);
        let short = VectorIOBuffer::new(SHORT_TEXT.to_vec());

        // The first write is buffered, so the error is not generated until the
        // intermediate buffer is flushed.
        {
            let (write_log, callback) = recorder();
            let result = writer.write(&short, 5, callback);
            run_until_idle(&log);
            assert_eq!(5, result);
            assert!(write_log.borrow().is_empty());
            assert!(log.borrow().write_log.is_empty());
            assert!(log.borrow().flush_log.is_empty());
        }

        // The second write flushes the full intermediate buffer, and the error
        // of the inner writer is the result.
        {
            clear_inner_logs(&log);
            let (write_log, callback) = recorder();
            let result = writer.write(&short, 5, callback);
            run_until_idle(&log);
            assert_eq!(ERR_IO_PENDING, result);
            assert_eq!(vec![b"KittyKit".to_vec()], log.borrow().write_log);
            assert_eq!(vec![ERR_FAILED], *write_log.borrow());
            assert!(log.borrow().flush_log.is_empty());
        }
    }

    #[test]
    fn write_directly() {
        let log = Rc::new(RefCell::new(FakeLog::default()));
        let mut writer = new_writer(&log, OK);
        let short = VectorIOBuffer::new(SHORT_TEXT.to_vec());
        let long = VectorIOBuffer::new(LONG_TEXT.to_vec());

        // Write few bytes first, so the intermediate buffer is not empty.
        {
            let (write_log, callback) = recorder();
            let result = writer.write(&short, 5, callback);
            run_until_idle(&log);
            assert_eq!(5, result);
            assert!(write_log.borrow().is_empty());
            assert!(log.borrow().flush_log.is_empty());
        }

        // A long chunk is longer than the intermediate buffer: the buffered
        // bytes are written first, then the chunk.
        {
            clear_inner_logs(&log);
            let (write_log, callback) = recorder();
            let result = writer.write(&long, 20, callback);
            run_until_idle(&log);
            assert_eq!(ERR_IO_PENDING, result);
            assert_eq!(
                vec![SHORT_TEXT.to_vec(), LONG_TEXT.to_vec()],
                log.borrow().write_log
            );
            assert_eq!(vec![20], *write_log.borrow());
            assert!(log.borrow().flush_log.is_empty());
        }

        // A long chunk again, with an empty intermediate buffer.
        {
            clear_inner_logs(&log);
            let (write_log, callback) = recorder();
            let result = writer.write(&long, 20, callback);
            run_until_idle(&log);
            assert_eq!(ERR_IO_PENDING, result);
            assert_eq!(vec![LONG_TEXT.to_vec()], log.borrow().write_log);
            assert_eq!(vec![20], *write_log.borrow());
            assert!(log.borrow().flush_log.is_empty());
        }
    }

    #[test]
    fn cancel() {
        let log = Rc::new(RefCell::new(FakeLog::default()));
        let mut writer = new_writer(&log, OK);
        let long = VectorIOBuffer::new(LONG_TEXT.to_vec());

        // Write directly, so there is something to actually cancel.
        let (write_log, write_callback) = recorder();
        let write_result = writer.write(&long, 20, write_callback);
        assert_eq!(ERR_IO_PENDING, write_result);

        let (cancel_log, cancel_callback) = recorder();
        let cancel_result = writer.cancel(cancel_callback);
        run_until_idle(&log);

        assert_eq!(ERR_IO_PENDING, cancel_result);
        assert_eq!(vec![OK], *cancel_log.borrow());
        assert_eq!(1, log.borrow().cancel_counter);
        assert_eq!(vec![20], *write_log.borrow());
    }

    #[test]
    fn flush() {
        let log = Rc::new(RefCell::new(FakeLog::default()));
        let mut writer = new_writer(&log, OK);
        let short = VectorIOBuffer::new(SHORT_TEXT.to_vec());

        // Write less bytes than the size of the intermediate buffer.
        let (write_log, write_callback) = recorder();
        let write_result = writer.write(&short, 5, write_callback);
        run_until_idle(&log);
        assert_eq!(5, write_result);
        assert!(write_log.borrow().is_empty());
        assert!(log.borrow().write_log.is_empty());
        assert!(log.borrow().flush_log.is_empty());

        // Flush forces the intermediate buffer out before it is full.
        let (flush_log, flush_callback) = recorder();
        let flush_result = writer.flush(FlushMode::EndOfFile, flush_callback);
        run_until_idle(&log);
        assert_eq!(ERR_IO_PENDING, flush_result);
        assert_eq!(vec![OK], *flush_log.borrow());
        assert_eq!(vec![SHORT_TEXT.to_vec()], log.borrow().write_log);
        assert_eq!(vec![5], log.borrow().flush_log);
    }

    #[test]
    fn flush_after_write_error() {
        let log = Rc::new(RefCell::new(FakeLog::default()));
        let mut writer = new_writer(&log, ERR_FAILED);
        let short = VectorIOBuffer::new(SHORT_TEXT.to_vec());

        // Write less bytes than the size of the intermediate buffer. This
        // succeeds, since the inner file stream writer is not invoked.
        let (write_log, write_callback) = recorder();
        let write_result = writer.write(&short, 5, write_callback);
        run_until_idle(&log);
        assert_eq!(5, write_result);
        assert!(write_log.borrow().is_empty());
        assert!(log.borrow().write_log.is_empty());
        assert!(log.borrow().flush_log.is_empty());

        // Flush forces the intermediate buffer out, which fails.
        let (flush_log, flush_callback) = recorder();
        let flush_result = writer.flush(FlushMode::EndOfFile, flush_callback);
        run_until_idle(&log);
        assert_eq!(ERR_IO_PENDING, flush_result);
        assert_eq!(vec![ERR_FAILED], *flush_log.borrow());
        assert_eq!(vec![SHORT_TEXT.to_vec()], log.borrow().write_log);
        // The flush of the inner writer is not invoked.
        assert!(log.borrow().flush_log.is_empty());
    }
}
