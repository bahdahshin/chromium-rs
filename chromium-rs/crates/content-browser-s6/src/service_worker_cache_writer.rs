// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of content/browser/service_worker/service_worker_cache_writer.h and
//! service_worker_cache_writer.cc.
//!
//! The storage reader and writer are traits (`ResourceReader`, `ResourceWriter`),
//! because their mojo interfaces are not in the source tree. Their calls are
//! asynchronous, and their callbacks run later, from the caller's thread, the
//! way mojo runs them. Data pipes are the trait `DataPipeConsumer`, with a
//! watcher that calls back when data is readable or the peer has closed.
//!
//! The state machine lives in `Inner`, behind `Rc<RefCell<_>>`. Every callback
//! holds a `Weak` to it. A `RefCell` borrow is never held while a callback or an
//! observer runs, and the posted reads run as tasks of the `TaskQueue`, as the
//! C++ posts them to its sequence.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::strings::hex_encode;
use chromium_base::task::TaskQueue;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use crypto_s1::hash::{HashKind, Hasher};
use crypto_s1::primitives::Primitives;
use net_base_s2::net_error_list::{ERR_FAILED, ERR_IO_PENDING, OK};
use net_base_s4::io_buffer::{IOBuffer, VectorIOBuffer};

/// `kCopyBufferSize`: 16 KiB.
const COPY_BUFFER_SIZE: usize = 16 * 1024;

/// The size of a SHA-256 digest.
const SHA256_SIZE: usize = 32;

/// `blink::mojom::kInvalidServiceWorkerResourceId`: `const int64 ... = -1` in
/// third_party/blink/public/mojom/service_worker/service_worker_database.mojom.
pub const INVALID_SERVICE_WORKER_RESOURCE_ID: i64 = -1;

/// `net::Error` values are `i32`, as in the C++ code.
pub type OnWriteCompleteCallback = Box<dyn FnOnce(i32)>;

/// `ServiceWorkerCacheWriter::ChecksumUpdateTiming`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChecksumUpdateTiming {
    /// Update the checksum when a cache mismatch happens and data is written back.
    CacheMismatch,
    /// Update the checksum regardless of whether there is a cache mismatch.
    Always,
}

/// `ServiceWorkerCacheWriter::WriteObserver`.
pub trait WriteObserver {
    /// Called before the response head is written. Returns `OK` on success.
    fn will_write_response_head(&self, response_head: &URLResponseHead) -> i32;

    /// Called before the response data is written. Returns a net error code.
    /// `ERR_IO_PENDING` means `callback` runs later, from the caller's thread.
    fn will_write_data(
        &self,
        data: Rc<dyn IOBuffer>,
        length: usize,
        callback: Box<dyn FnOnce(i32)>,
    ) -> i32;
}

/// The result of one read of a data pipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PipeRead {
    /// This many bytes were copied into the buffer. Zero is never used for this.
    Data(usize),
    /// No data yet, and the peer is still open.
    ShouldWait,
    /// The peer is closed, and no data is left: the end of the body or an error.
    Closed,
}

/// The reading end of a mojo data pipe, as the cache writer uses it.
pub trait DataPipeConsumer {
    /// `ReadData`: copies up to `buf.len()` bytes from the start of the pipe.
    fn read(&mut self, buf: &mut [u8]) -> PipeRead;

    /// `SimpleWatcher::Watch`: installs the callback that runs when the pipe
    /// becomes readable or its peer closes. It runs only once the watcher is armed.
    fn watch(&mut self, on_ready: Rc<dyn Fn()>);

    /// `SimpleWatcher::ArmOrNotify`: arms the watcher, or runs the callback at
    /// once if the pipe is already readable or closed.
    fn arm_or_notify(&mut self);
}

/// `storage::mojom::ServiceWorkerResourceReader`.
pub trait ResourceReader {
    /// `mojo::Remote::is_connected`.
    fn is_connected(&self) -> bool;

    /// `mojo::Remote::set_disconnect_handler`. The handler runs once the peer has gone.
    fn set_disconnect_handler(&self, handler: Box<dyn FnOnce()>);

    /// `ReadResponseHead`. The callback gets the result and the head.
    fn read_response_head(&self, done: ReadHeadCallback);

    /// `PrepareReadData(-1, ...)`. The callback gets the consumer, or `None` if
    /// creating the pipe failed on the other side.
    fn prepare_read_data(&self, done: PrepareReadCallback);

    /// `ReadData({})`: tells the reader that the caller is reading the body.
    fn read_data(&self);
}

/// The callback of `read_response_head`: the result, and the head when it was read.
pub type ReadHeadCallback = Box<dyn FnOnce(i32, Option<Box<URLResponseHead>>)>;

/// The callback of `prepare_read_data`: the consumer of the pipe, if it was made.
pub type PrepareReadCallback = Box<dyn FnOnce(Option<Box<dyn DataPipeConsumer>>)>;

/// `storage::mojom::ServiceWorkerResourceWriter`.
pub trait ResourceWriter {
    /// `mojo::Remote::is_connected`.
    fn is_connected(&self) -> bool;

    /// `mojo::Remote::set_disconnect_handler`.
    fn set_disconnect_handler(&self, handler: Box<dyn FnOnce()>);

    /// `WriteResponseHead`. `done` gets the net error code.
    fn write_response_head(&self, head: Box<URLResponseHead>, done: Box<dyn FnOnce(i32)>);

    /// `WriteData`. The bytes are copied by the caller. `done` gets the net error code.
    fn write_data(&self, data: Vec<u8>, done: Box<dyn FnOnce(i32)>);
}

/// Which reader a read uses: the reader for comparison, or the one for copying.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Compare,
    Copy,
}

/// The state machine's states. The flow is the same as in the C++ code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Start,
    ReadHeadersForCompare,
    ReadHeadersForCompareDone,
    ReadDataForCompare,
    ReadDataForCompareDone,
    Pausing,
    ReadHeadersForCopy,
    ReadHeadersForCopyDone,
    WriteHeadersForCopy,
    WriteHeadersForCopyDone,
    ReadDataForCopy,
    ReadDataForCopyDone,
    WriteDataForCopy,
    WriteDataForCopyDone,
    WriteHeadersForPassthrough,
    WriteHeadersForPassthroughDone,
    WriteDataForPassthrough,
    WriteDataForPassthroughDone,
    Done,
}

/// `ServiceWorkerCacheWriter::DataPipeReader`: the data pipe of one reader.
#[derive(Default)]
struct DataPipeReader {
    /// `data_`: set once the reader has prepared the pipe.
    pipe: Option<Box<dyn DataPipeConsumer>>,
    /// `num_bytes_to_read_`.
    num_bytes_to_read: usize,
}

/// `AsyncOnlyCompletionCallbackAdaptor`: the callback runs `do_loop` only when
/// the operation finished asynchronously, and otherwise records the result.
struct AsyncOnlyAdaptor {
    owner: Weak<RefCell<Inner>>,
    is_async: Cell<bool>,
    result: Cell<i32>,
}

impl AsyncOnlyAdaptor {
    fn new(owner: Weak<RefCell<Inner>>) -> Self {
        Self {
            owner,
            is_async: Cell::new(false),
            result: Cell::new(ERR_IO_PENDING),
        }
    }

    fn complete(&self, result: i32) {
        self.result.set(result);
        if self.is_async.get() {
            async_do_loop(&self.owner, result);
        }
    }
}

/// `ServiceWorkerCacheWriter::ReadResponseHeadCallbackAdapter`.
struct HeadAdaptor {
    owner: Weak<RefCell<Inner>>,
    is_async: Cell<bool>,
    result: Cell<i32>,
    /// The head, when the read completed before `read_response_head` returned.
    head: RefCell<Option<Box<URLResponseHead>>>,
}

impl HeadAdaptor {
    fn complete(&self, result: i32, head: Option<Box<URLResponseHead>>) {
        self.result.set(result);
        if !self.is_async.get() {
            *self.head.borrow_mut() = head;
            return;
        }
        if let Some(owner) = self.owner.upgrade() {
            owner.borrow_mut().response_head_to_read = head;
        }
        async_do_loop(&self.owner, result);
    }
}

/// The callback of `WillWriteData`: it runs `on_will_write_data_completed` once
/// the observer has finished.
struct ObserverAdaptor {
    owner: Weak<RefCell<Inner>>,
    data: Rc<dyn IOBuffer>,
    length: usize,
    is_async: Cell<bool>,
    sync_error: Cell<Option<i32>>,
}

impl ObserverAdaptor {
    fn complete(&self, error: i32) {
        if !self.is_async.get() {
            self.sync_error.set(Some(error));
            return;
        }
        on_will_write_data_completed(&self.owner, Rc::clone(&self.data), self.length, error);
    }
}

/// The state behind one cache writer.
struct Inner {
    self_weak: Weak<RefCell<Inner>>,
    task_queue: TaskQueue,
    state: State,
    io_pending: bool,
    comparing: bool,
    response_head_to_read: Option<Box<URLResponseHead>>,
    response_head_to_write: Option<Box<URLResponseHead>>,
    /// `data_to_read_`: the compared bytes, read from the start of the buffer.
    data_to_read: Vec<u8>,
    len_to_read: usize,
    /// `data_to_copy_`: the copy buffer.
    data_to_copy: Vec<u8>,
    data_to_write: Option<Rc<dyn IOBuffer>>,
    len_to_write: usize,
    pending_callback: Option<OnWriteCompleteCallback>,
    cached_length: u64,
    compare_offset: u64,
    bytes_compared: u64,
    bytes_to_copy: u64,
    bytes_copied: u64,
    bytes_written: u64,
    did_replace: bool,
    pause_when_not_identical: bool,
    write_observer: Option<Rc<dyn WriteObserver>>,
    compare_reader: Option<Box<dyn ResourceReader>>,
    compare_dp: DataPipeReader,
    copy_reader: Option<Box<dyn ResourceReader>>,
    copy_dp: DataPipeReader,
    writer: Box<dyn ResourceWriter>,
    writer_resource_id: i64,
    checksum_update_timing: ChecksumUpdateTiming,
    checksum: Hasher,
}

/// Returns the value, or panics: the C++ `CHECK` of a pointer.
fn required<T>(value: Option<T>, what: &str) -> T {
    match value {
        Some(value) => value,
        None => panic!("CHECK failed: {what}"),
    }
}

/// `checked_cast<uint64_t>`: panics on a negative value.
fn to_u64(value: i64) -> u64 {
    match u64::try_from(value) {
        Ok(value) => value,
        Err(_) => panic!("CHECK failed: {value} is negative"),
    }
}

/// `checked_cast<size_t>` of a byte count.
fn to_usize(value: u64) -> usize {
    match usize::try_from(value) {
        Ok(value) => value,
        Err(_) => panic!("CHECK failed: {value} does not fit in a size"),
    }
}

/// A `net::Error` from the result of a completed call: `OK` for any success.
fn as_net_error(result: i32) -> i32 {
    if result >= 0 {
        OK
    } else {
        result
    }
}

/// `AsyncDoLoop`, run through a weak pointer. The callback runs after the borrow ends.
fn async_do_loop(owner: &Weak<RefCell<Inner>>, result: i32) {
    let Some(strong) = owner.upgrade() else {
        return;
    };
    let to_run = strong.borrow_mut().async_do_loop_step(result);
    if let Some((callback, error)) = to_run {
        callback(error);
    }
}

/// `OnWillWriteDataCompleted`, for a completion that arrives asynchronously.
fn on_will_write_data_completed(
    owner: &Weak<RefCell<Inner>>,
    data: Rc<dyn IOBuffer>,
    length: usize,
    error: i32,
) {
    let Some(strong) = owner.upgrade() else {
        return;
    };
    let next = strong
        .borrow_mut()
        .on_will_write_data_completed_step(data, length, error);
    if let Some(result) = next {
        async_do_loop(owner, result);
    }
}

/// `OnRemoteDisconnected`.
fn on_remote_disconnected(owner: &Weak<RefCell<Inner>>) {
    let Some(strong) = owner.upgrade() else {
        return;
    };
    let to_run = {
        let mut inner = strong.borrow_mut();
        if inner.state == State::Done {
            return;
        }
        inner.state = State::Done;
        inner.async_do_loop_step(ERR_FAILED)
    };
    if let Some((callback, error)) = to_run {
        callback(error);
    }
}

/// `ReadInternal` of a data pipe reader. It runs as a posted task.
fn read_internal(owner: Weak<RefCell<Inner>>, source: Source) {
    let Some(strong) = owner.upgrade() else {
        return;
    };
    let next = strong.borrow_mut().read_internal_step(source);
    if let Some(result) = next {
        async_do_loop(&owner, result);
    }
}

/// `OnReadDataPrepared`. It runs as a posted task, once the reader has made the pipe.
fn on_read_data_prepared(
    owner: Weak<RefCell<Inner>>,
    source: Source,
    pipe: Option<Box<dyn DataPipeConsumer>>,
) {
    let Some(strong) = owner.upgrade() else {
        return;
    };
    let Some(pipe) = pipe else {
        // An invalid pipe means that creating it failed on the other side. No
        // `ReadData` is sent for it.
        async_do_loop(&owner, ERR_FAILED);
        return;
    };
    let next = strong.borrow_mut().on_read_data_prepared_step(source, pipe);
    // In C++, `ReadInternal` runs the state machine (`AsyncDoLoop`) before the
    // reader is told with `ReadData({})`, so the message follows that.
    if let Some(result) = next {
        async_do_loop(&owner, result);
    }
    strong.borrow().reader(source).read_data();
}

impl Inner {
    fn is_copying(&self) -> bool {
        self.compare_reader.is_none() && self.copy_reader.is_some()
    }

    fn reader(&self, source: Source) -> &dyn ResourceReader {
        let reader = match source {
            Source::Compare => self.compare_reader.as_deref(),
            Source::Copy => self.copy_reader.as_deref(),
        };
        required(reader, "reader is set")
    }

    fn data_pipe(&mut self, source: Source) -> &mut DataPipeReader {
        match source {
            Source::Compare => &mut self.compare_dp,
            Source::Copy => &mut self.copy_dp,
        }
    }

    /// `DoLoop`: steps the state machine until a step is pending or the state is `Done`.
    fn do_loop(&mut self, mut status: i32) -> i32 {
        loop {
            status = match self.state {
                State::Start => self.do_start(status),
                State::ReadHeadersForCompare => self.do_read_headers_for_compare(status),
                State::ReadHeadersForCompareDone => self.do_read_headers_for_compare_done(status),
                State::ReadDataForCompare => self.do_read_data_for_compare(status),
                State::ReadDataForCompareDone => self.do_read_data_for_compare_done(status),
                State::ReadHeadersForCopy => self.do_read_headers_for_copy(status),
                State::ReadHeadersForCopyDone => self.do_read_headers_for_copy_done(status),
                State::ReadDataForCopy => self.do_read_data_for_copy(status),
                State::ReadDataForCopyDone => self.do_read_data_for_copy_done(status),
                State::WriteHeadersForPassthrough => self.do_write_headers_for_passthrough(status),
                State::WriteHeadersForPassthroughDone => {
                    self.do_write_headers_for_passthrough_done(status)
                }
                State::WriteDataForPassthrough => self.do_write_data_for_passthrough(status),
                State::WriteDataForPassthroughDone => {
                    self.do_write_data_for_passthrough_done(status)
                }
                State::WriteHeadersForCopy => self.do_write_headers_for_copy(status),
                State::WriteHeadersForCopyDone => self.do_write_headers_for_copy_done(status),
                State::WriteDataForCopy => self.do_write_data_for_copy(status),
                State::WriteDataForCopyDone => self.do_write_data_for_copy_done(status),
                State::Done => self.do_done(status),
                State::Pausing => panic!("Unknown state in DoLoop"),
            };
            if status == ERR_IO_PENDING || self.state == State::Done {
                break;
            }
        }
        self.io_pending = status == ERR_IO_PENDING;
        status
    }

    fn do_start(&mut self, _result: i32) -> i32 {
        self.bytes_written = 0;
        if self.compare_reader.is_some() {
            self.state = State::ReadHeadersForCompare;
            self.comparing = true;
        } else if self.is_copying() {
            self.state = State::ReadHeadersForCopy;
            self.comparing = false;
        } else {
            // No existing reader: the headers are written back directly.
            self.state = State::WriteHeadersForPassthrough;
            self.comparing = false;
        }
        OK
    }

    fn do_read_headers_for_compare(&mut self, result: i32) -> i32 {
        assert!(result >= 0, "CHECK_GE(result, 0)");
        assert!(self.response_head_to_write.is_some());
        let reader = required(self.compare_reader.as_deref(), "compare_reader_");
        if !reader.is_connected() {
            self.state = State::Done;
            return ERR_FAILED;
        }
        self.state = State::ReadHeadersForCompareDone;
        self.read_response_head(Source::Compare)
    }

    fn do_read_headers_for_compare_done(&mut self, result: i32) -> i32 {
        if result < 0 {
            self.state = State::Done;
            return result;
        }
        let length = required(
            self.response_head_to_read.as_ref(),
            "response_head_to_read_",
        )
        .content_length;
        self.cached_length = to_u64(length);
        self.bytes_compared = 0;
        self.state = State::Done;
        OK
    }

    fn do_read_data_for_compare(&mut self, result: i32) -> i32 {
        assert!(result >= 0, "CHECK_GE(result, 0)");
        assert!(self.data_to_write.is_some());
        self.data_to_read = vec![0; self.len_to_write];
        self.len_to_read = self.len_to_write;
        self.state = State::ReadDataForCompareDone;
        self.compare_offset = 0;
        let mut result = result;
        // An EOF does not issue a read.
        if self.len_to_write > 0 {
            let reader = required(self.compare_reader.as_deref(), "compare_reader_");
            if !reader.is_connected() {
                self.state = State::Done;
                return ERR_FAILED;
            }
            result = self.read_data_helper(Source::Compare, self.len_to_read);
        }
        result
    }

    /// The state after a comparison or copy ends, when the data differs.
    fn mismatch_state(&mut self) -> i32 {
        self.comparing = false;
        if self.pause_when_not_identical {
            self.state = State::Pausing;
            ERR_IO_PENDING
        } else {
            self.state = State::ReadHeadersForCopy;
            OK
        }
    }

    fn do_read_data_for_compare_done(&mut self, result: i32) -> i32 {
        assert_eq!(self.len_to_read, self.len_to_write, "CHECK_EQ(len_to_read)");
        if result < 0 {
            self.state = State::Done;
            return result;
        }
        let result_bytes = to_u64(i64::from(result));
        assert!(
            result_bytes + self.compare_offset <= to_u64(self.len_to_write as i64),
            "CHECK_LE(result_bytes + compare_offset)"
        );
        // A premature EOF while reading the cached script fails the comparison.
        if result_bytes == 0 && self.len_to_write > 0 {
            return self.mismatch_state();
        }
        let result_as_size = to_usize(result_bytes);
        let offset = to_usize(self.compare_offset);
        let same = {
            let written = required(self.data_to_write.as_ref(), "data_to_write_");
            let net = written.span();
            let cached = self.data_to_read.get(..result_as_size);
            let fresh = net.get(offset..offset + result_as_size);
            match (cached, fresh) {
                (Some(cached), Some(fresh)) => cached == fresh,
                _ => false,
            }
        };
        if !same {
            // Every byte through `bytes_compared` was identical, so the copy
            // starts from the first changed byte.
            return self.mismatch_state();
        }
        self.compare_offset += result_bytes;
        // The comparison of this block may need another read.
        if self.compare_offset < to_u64(self.len_to_read as i64) {
            let reader = required(self.compare_reader.as_deref(), "compare_reader_");
            if !reader.is_connected() {
                self.state = State::Done;
                return ERR_FAILED;
            }
            self.state = State::ReadDataForCompareDone;
            let remaining = to_usize(to_u64(self.len_to_read as i64) - self.compare_offset);
            return self.read_data_helper(Source::Compare, remaining);
        }
        // The cached entry is longer than the network entry, and the prefix matches.
        if self.len_to_read == 0 && self.bytes_compared + self.compare_offset < self.cached_length {
            return self.mismatch_state();
        }
        self.bytes_compared += self.compare_offset;
        self.state = State::Done;
        OK
    }

    fn do_read_headers_for_copy(&mut self, result: i32) -> i32 {
        assert!(result >= 0, "CHECK_GE(result, 0)");
        let reader = required(self.copy_reader.as_deref(), "copy_reader_");
        if !reader.is_connected() {
            self.state = State::Done;
            return ERR_FAILED;
        }
        self.bytes_copied = 0;
        self.data_to_copy = vec![0; COPY_BUFFER_SIZE];
        self.state = State::ReadHeadersForCopyDone;
        self.read_response_head(Source::Copy)
    }

    fn do_read_headers_for_copy_done(&mut self, result: i32) -> i32 {
        if result < 0 {
            self.state = State::Done;
            return result;
        }
        self.state = State::WriteHeadersForCopy;
        OK
    }

    /// Writes the just-read headers back. The headers given to
    /// `create_for_copy` replace the read ones, and keep the cached body length.
    fn do_write_headers_for_copy(&mut self, result: i32) -> i32 {
        assert!(result >= 0, "CHECK_GE(result, 0)");
        self.state = State::WriteHeadersForCopyDone;
        if self.is_copying() {
            let content_length = required(
                self.response_head_to_read.as_ref(),
                "response_head_to_read_",
            )
            .content_length;
            // A length of -1 (unknown) copies without a limit.
            self.bytes_to_copy = u64::try_from(content_length).unwrap_or(u64::MAX);
            if let Some(mut head) = self.response_head_to_write.take() {
                head.content_length = content_length;
                return self.write_response_head(head);
            }
            let head = required(self.response_head_to_read.take(), "response_head_to_read_");
            self.write_response_head(head)
        } else {
            let head = required(
                self.response_head_to_write.take(),
                "response_head_to_write_",
            );
            self.write_response_head(head)
        }
    }

    fn do_write_headers_for_copy_done(&mut self, result: i32) -> i32 {
        if result < 0 {
            self.state = State::Done;
            return result;
        }
        self.state = State::ReadDataForCopy;
        OK
    }

    fn do_read_data_for_copy(&mut self, result: i32) -> i32 {
        assert!(result >= 0, "CHECK_GE(result, 0)");
        let reader = required(self.copy_reader.as_deref(), "copy_reader_");
        if !reader.is_connected() {
            self.state = State::Done;
            return ERR_FAILED;
        }
        // A copy-only writer reads the size from the header; a comparison reads
        // the bytes compared so far.
        let total = if self.is_copying() {
            self.bytes_to_copy
        } else {
            self.bytes_compared
        };
        assert!(
            total >= self.bytes_copied,
            "CHECK: bytes copied past the total"
        );
        let remaining = total - self.bytes_copied;
        let to_read = remaining.min(COPY_BUFFER_SIZE as u64);
        if to_read == 0 {
            self.state = if self.is_copying() {
                State::Done
            } else {
                State::WriteDataForPassthrough
            };
            return OK;
        }
        self.state = State::ReadDataForCopyDone;
        self.read_data_helper(Source::Copy, to_usize(to_read))
    }

    fn do_read_data_for_copy_done(&mut self, result: i32) -> i32 {
        if result < 0 {
            self.state = State::Done;
            return result;
        }
        self.state = State::WriteDataForCopy;
        result
    }

    fn do_write_data_for_copy(&mut self, result: i32) -> i32 {
        self.state = State::WriteDataForCopyDone;
        assert!(result > 0, "CHECK_GT(result, 0)");
        let length = to_usize(to_u64(i64::from(result)));
        // The observer gets the whole copy buffer with the count, as in C++.
        let data: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::new(self.data_to_copy.clone()));
        self.write_data(data, length)
    }

    fn do_write_data_for_copy_done(&mut self, result: i32) -> i32 {
        if result < 0 {
            self.state = State::Done;
            return result;
        }
        let written = to_u64(i64::from(result));
        self.bytes_written += written;
        self.bytes_copied += written;
        self.state = State::ReadDataForCopy;
        result
    }

    fn do_write_headers_for_passthrough(&mut self, result: i32) -> i32 {
        assert!(result >= 0, "CHECK_GE(result, 0)");
        let head = required(
            self.response_head_to_write.take(),
            "response_head_to_write_",
        );
        self.state = State::WriteHeadersForPassthroughDone;
        self.write_response_head(head)
    }

    fn do_write_headers_for_passthrough_done(&mut self, result: i32) -> i32 {
        self.state = State::Done;
        result
    }

    fn do_write_data_for_passthrough(&mut self, result: i32) -> i32 {
        assert!(result >= 0, "CHECK_GE(result, 0)");
        self.state = State::WriteDataForPassthroughDone;
        let mut result = result;
        if self.len_to_write > 0 {
            let data = required(self.data_to_write.clone(), "data_to_write_");
            result = self.write_data(data, self.len_to_write);
        }
        result
    }

    fn do_write_data_for_passthrough_done(&mut self, result: i32) -> i32 {
        if result < 0 {
            self.state = State::Done;
            return result;
        }
        self.bytes_written += to_u64(i64::from(result));
        self.state = State::Done;
        OK
    }

    fn do_done(&mut self, result: i32) -> i32 {
        self.state = State::Done;
        result
    }

    /// `ReadResponseHead` of the reader. Returns the result, or `ERR_IO_PENDING`.
    fn read_response_head(&mut self, source: Source) -> i32 {
        let adaptor = Rc::new(HeadAdaptor {
            owner: self.self_weak.clone(),
            is_async: Cell::new(false),
            result: Cell::new(ERR_IO_PENDING),
            head: RefCell::new(None),
        });
        let callback_adaptor = Rc::clone(&adaptor);
        self.reader(source)
            .read_response_head(Box::new(move |result, head| {
                callback_adaptor.complete(result, head);
            }));
        adaptor.is_async.set(true);
        if let Some(head) = adaptor.head.borrow_mut().take() {
            self.response_head_to_read = Some(head);
        }
        adaptor.result.get()
    }

    /// `ReadDataHelper`: reads `length` bytes into the source's buffer.
    fn read_data_helper(&mut self, source: Source, length: usize) -> i32 {
        self.data_pipe_read(source, length);
        ERR_IO_PENDING
    }

    /// `DataPipeReader::Read`: prepares the pipe on the first call, and reads it later.
    fn data_pipe_read(&mut self, source: Source, num_bytes: usize) {
        let has_pipe = {
            let data_pipe = self.data_pipe(source);
            data_pipe.num_bytes_to_read = num_bytes;
            data_pipe.pipe.is_some()
        };
        let owner = self.self_weak.clone();
        let task_queue = self.task_queue.clone();
        if has_pipe {
            let _ = task_queue.post(move || read_internal(owner, source));
            return;
        }
        self.reader(source).prepare_read_data(Box::new(move |pipe| {
            let owner = owner.clone();
            let _ = task_queue.post(move || on_read_data_prepared(owner, source, pipe));
        }));
    }

    /// The body of `DataPipeReader::ReadInternal`. Returns the result for the
    /// owner, or `None` if the watcher is armed and the read waits.
    fn read_internal_step(&mut self, source: Source) -> Option<i32> {
        let (data_pipe, buffer) = match source {
            Source::Compare => (&mut self.compare_dp, &mut self.data_to_read),
            Source::Copy => (&mut self.copy_dp, &mut self.data_to_copy),
        };
        let num_bytes = data_pipe.num_bytes_to_read;
        let Some(pipe) = data_pipe.pipe.as_mut() else {
            return Some(ERR_FAILED);
        };
        let Some(out) = buffer.get_mut(..num_bytes) else {
            return Some(ERR_FAILED);
        };
        match pipe.read(out) {
            PipeRead::Data(count) => {
                data_pipe.num_bytes_to_read = count;
                Some(i32::try_from(count).unwrap_or(i32::MAX))
            }
            PipeRead::ShouldWait => {
                pipe.arm_or_notify();
                None
            }
            PipeRead::Closed => {
                // The end of the body, or an error while reading it.
                data_pipe.num_bytes_to_read = 0;
                Some(0)
            }
        }
    }

    /// The body of `DataPipeReader::OnReadDataPrepared`, up to the first read.
    /// Returns the result for the owner, or `None` if the read waits. The
    /// caller tells the reader with `ReadData` after that.
    fn on_read_data_prepared_step(
        &mut self,
        source: Source,
        mut pipe: Box<dyn DataPipeConsumer>,
    ) -> Option<i32> {
        let owner = self.self_weak.clone();
        let task_queue = self.task_queue.clone();
        let on_ready: Rc<dyn Fn()> = Rc::new(move || {
            let owner = owner.clone();
            let task_queue = task_queue.clone();
            let _ = task_queue.post(move || read_internal(owner, source));
        });
        pipe.watch(on_ready);
        self.data_pipe(source).pipe = Some(pipe);
        self.read_internal_step(source)
    }

    /// `WriteResponseHead`: calls the observer first, if there is one.
    fn write_response_head(&mut self, head: Box<URLResponseHead>) -> i32 {
        if let Some(observer) = self.write_observer.clone() {
            let result = observer.will_write_response_head(&head);
            if result != OK {
                assert_ne!(result, ERR_IO_PENDING, "CHECK_NE(result, ERR_IO_PENDING)");
                self.state = State::Done;
                return result;
            }
        }
        self.write_response_head_to_response_writer(head)
    }

    fn write_response_head_to_response_writer(&mut self, head: Box<URLResponseHead>) -> i32 {
        if !self.writer.is_connected() {
            self.state = State::Done;
            return ERR_FAILED;
        }
        self.did_replace = true;
        let adaptor = Rc::new(AsyncOnlyAdaptor::new(self.self_weak.clone()));
        let callback_adaptor = Rc::clone(&adaptor);
        self.writer.write_response_head(
            head,
            Box::new(move |result| callback_adaptor.complete(result)),
        );
        adaptor.is_async.set(true);
        adaptor.result.get()
    }

    /// `WriteData`: calls the observer first, if there is one.
    fn write_data(&mut self, data: Rc<dyn IOBuffer>, length: usize) -> i32 {
        let Some(observer) = self.write_observer.clone() else {
            return self.write_data_to_response_writer(data, length);
        };
        let adaptor = Rc::new(ObserverAdaptor {
            owner: self.self_weak.clone(),
            data: Rc::clone(&data),
            length,
            is_async: Cell::new(false),
            sync_error: Cell::new(None),
        });
        let callback_adaptor = Rc::clone(&adaptor);
        let result = observer.will_write_data(
            Rc::clone(&data),
            length,
            Box::new(move |error| callback_adaptor.complete(error)),
        );
        adaptor.is_async.set(true);
        // The observer should not run its callback before it returns. If it
        // did, that error is the result of this write.
        if let Some(error) = adaptor.sync_error.take() {
            if error != OK {
                self.state = State::Done;
                return error;
            }
            return self.write_data_to_response_writer(data, length);
        }
        if result == OK {
            return self.write_data_to_response_writer(data, length);
        }
        if result < 0 && result != ERR_IO_PENDING {
            self.state = State::Done;
        }
        result
    }

    fn write_data_to_response_writer(&mut self, data: Rc<dyn IOBuffer>, length: usize) -> i32 {
        if !self.writer.is_connected() {
            self.state = State::Done;
            return ERR_FAILED;
        }
        let adaptor = Rc::new(AsyncOnlyAdaptor::new(self.self_weak.clone()));
        // With kAlways the checksum is updated in maybe_write_data.
        if self.checksum_update_timing == ChecksumUpdateTiming::CacheMismatch {
            self.checksum.update(data.first(length));
        }
        let bytes = data.first(length).to_vec();
        let callback_adaptor = Rc::clone(&adaptor);
        self.writer.write_data(
            bytes,
            Box::new(move |result| callback_adaptor.complete(result)),
        );
        adaptor.is_async.set(true);
        adaptor.result.get()
    }

    /// `OnWillWriteDataCompleted`, for a completion that arrives asynchronously.
    /// Returns the result for `async_do_loop`, or `None` if the write waits.
    fn on_will_write_data_completed_step(
        &mut self,
        data: Rc<dyn IOBuffer>,
        length: usize,
        error: i32,
    ) -> Option<i32> {
        assert_ne!(error, ERR_IO_PENDING, "CHECK_NE(error, ERR_IO_PENDING)");
        self.io_pending = false;
        if error != OK {
            self.state = State::Done;
            return Some(error);
        }
        let result = self.write_data_to_response_writer(data, length);
        if result != ERR_IO_PENDING {
            Some(result)
        } else {
            None
        }
    }

    /// `AsyncDoLoop`'s body. Returns the callback to run, with its error.
    fn async_do_loop_step(&mut self, result: i32) -> Option<(OnWriteCompleteCallback, i32)> {
        let result = self.do_loop(result);
        if result != ERR_IO_PENDING {
            self.io_pending = false;
            // The callback may already have been taken, for example when the
            // remotes disconnected.
            return self
                .pending_callback
                .take()
                .map(|callback| (callback, as_net_error(result)));
        }
        if self.state == State::Pausing {
            assert!(
                self.pause_when_not_identical,
                "CHECK(pause_when_not_identical_)"
            );
            return self
                .pending_callback
                .take()
                .map(|callback| (callback, ERR_IO_PENDING));
        }
        None
    }

    fn maybe_write_headers(
        &mut self,
        response_head: Box<URLResponseHead>,
        callback: OnWriteCompleteCallback,
    ) -> Option<(OnWriteCompleteCallback, i32)> {
        assert!(!self.io_pending, "CHECK(!io_pending_)");
        assert!(!self.is_copying(), "CHECK(!IsCopying())");
        if !self.writer.is_connected() {
            return Some((callback, ERR_FAILED));
        }
        self.response_head_to_write = Some(response_head);
        assert_eq!(self.state, State::Start, "CHECK_EQ(STATE_START)");
        let result = self.do_loop(OK);
        if result == ERR_IO_PENDING {
            debug_assert!(matches!(
                self.state,
                State::ReadHeadersForCompareDone
                    | State::WriteHeadersForCopyDone
                    | State::WriteHeadersForPassthroughDone
            ));
            self.io_pending = true;
            self.pending_callback = Some(callback);
            return None;
        }
        assert_eq!(self.state, State::Done, "CHECK_EQ(STATE_DONE)");
        Some((callback, as_net_error(result)))
    }

    fn maybe_write_data(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_size: usize,
        callback: OnWriteCompleteCallback,
    ) -> Option<(OnWriteCompleteCallback, i32)> {
        assert!(!self.io_pending, "CHECK(!io_pending_)");
        assert!(!self.is_copying(), "CHECK(!IsCopying())");
        if !self.writer.is_connected() {
            return Some((callback, ERR_FAILED));
        }
        if self.checksum_update_timing == ChecksumUpdateTiming::Always && buf_size > 0 {
            self.checksum.update(buf.first(buf_size));
        }
        self.data_to_write = Some(buf);
        self.len_to_write = buf_size;
        self.state = if self.comparing {
            State::ReadDataForCompare
        } else {
            State::WriteDataForPassthrough
        };
        let result = self.do_loop(OK);
        if result == ERR_IO_PENDING {
            if self.state == State::Pausing {
                return Some((callback, ERR_IO_PENDING));
            }
            debug_assert!(matches!(
                self.state,
                State::ReadDataForCompareDone
                    | State::ReadHeadersForCopyDone
                    | State::ReadDataForCopyDone
                    | State::WriteHeadersForCopyDone
                    | State::WriteDataForCopyDone
                    | State::WriteDataForPassthroughDone
            ));
            self.pending_callback = Some(callback);
            return None;
        }
        assert_eq!(self.state, State::Done, "CHECK_EQ(STATE_DONE)");
        Some((callback, as_net_error(result)))
    }

    fn resume(
        &mut self,
        callback: OnWriteCompleteCallback,
    ) -> Option<(OnWriteCompleteCallback, i32)> {
        assert!(
            self.pause_when_not_identical,
            "CHECK(pause_when_not_identical_)"
        );
        assert_eq!(self.state, State::Pausing, "CHECK_EQ(STATE_PAUSING)");
        assert!(self.io_pending, "CHECK(io_pending_)");
        assert!(!self.is_copying(), "CHECK(!IsCopying())");
        let connected = self
            .copy_reader
            .as_deref()
            .is_some_and(ResourceReader::is_connected);
        if !connected {
            return Some((callback, ERR_FAILED));
        }
        self.io_pending = false;
        self.state = State::ReadHeadersForCopy;
        let result = self.do_loop(OK);
        if result == ERR_IO_PENDING {
            debug_assert!(matches!(
                self.state,
                State::ReadHeadersForCopyDone
                    | State::WriteHeadersForCopyDone
                    | State::ReadDataForCopyDone
                    | State::WriteDataForCopyDone
                    | State::WriteDataForPassthroughDone
            ));
            self.pending_callback = Some(callback);
            return None;
        }
        assert_eq!(self.state, State::Done, "CHECK_EQ(STATE_DONE)");
        Some((callback, as_net_error(result)))
    }

    fn start_copy(
        &mut self,
        callback: OnWriteCompleteCallback,
    ) -> Option<(OnWriteCompleteCallback, i32)> {
        assert!(self.is_copying(), "CHECK(IsCopying())");
        let connected = self
            .copy_reader
            .as_deref()
            .is_some_and(ResourceReader::is_connected);
        if !connected {
            return Some((callback, ERR_FAILED));
        }
        let result = self.do_loop(OK);
        if result == ERR_IO_PENDING {
            debug_assert!(matches!(
                self.state,
                State::ReadHeadersForCopyDone
                    | State::WriteHeadersForCopyDone
                    | State::ReadDataForCopyDone
                    | State::WriteDataForCopyDone
            ));
            self.pending_callback = Some(callback);
            return None;
        }
        assert_eq!(self.state, State::Done, "CHECK_EQ(STATE_DONE)");
        Some((callback, as_net_error(result)))
    }
}

/// `ServiceWorkerCacheWriter`: updates the script cache entry of an installed
/// service worker, copying or writing back only what differs.
pub struct ServiceWorkerCacheWriter {
    inner: Rc<RefCell<Inner>>,
}

impl ServiceWorkerCacheWriter {
    /// `CreateForCopy`: copies a script that is already in storage. If
    /// `response_head_to_write` is given, it replaces the read head.
    ///
    /// # Panics
    ///
    /// Panics if the readers or the writer are not connected.
    pub fn create_for_copy(
        copy_reader: Box<dyn ResourceReader>,
        writer: Box<dyn ResourceWriter>,
        writer_resource_id: i64,
        response_head_to_write: Option<Box<URLResponseHead>>,
        primitives: &dyn Primitives,
        task_queue: TaskQueue,
    ) -> Box<Self> {
        assert!(
            copy_reader.is_connected(),
            "CHECK(copy_reader.is_connected())"
        );
        assert!(writer.is_connected(), "CHECK(writer.is_connected())");
        let cache_writer = Self::construct(
            None,
            Some(copy_reader),
            writer,
            writer_resource_id,
            false,
            ChecksumUpdateTiming::CacheMismatch,
            primitives,
            task_queue,
        );
        cache_writer.inner.borrow_mut().response_head_to_write = response_head_to_write;
        cache_writer
    }

    /// `CreateForWriteBack`: writes the supplied data back unconditionally.
    ///
    /// # Panics
    ///
    /// Panics if the writer is not connected.
    pub fn create_for_write_back(
        writer: Box<dyn ResourceWriter>,
        writer_resource_id: i64,
        primitives: &dyn Primitives,
        task_queue: TaskQueue,
    ) -> Box<Self> {
        assert!(writer.is_connected(), "CHECK(writer.is_connected())");
        Self::construct(
            None,
            None,
            writer,
            writer_resource_id,
            false,
            ChecksumUpdateTiming::CacheMismatch,
            primitives,
            task_queue,
        )
    }

    /// `CreateForComparison`: compares the supplied data with the stored script.
    ///
    /// # Panics
    ///
    /// Panics if one of the readers or the writer is not connected.
    // The C++ signature has six parameters. `primitives` and `task_queue` are
    // the dependencies that the port takes in their place.
    #[allow(clippy::too_many_arguments)]
    pub fn create_for_comparison(
        compare_reader: Box<dyn ResourceReader>,
        copy_reader: Box<dyn ResourceReader>,
        writer: Box<dyn ResourceWriter>,
        writer_resource_id: i64,
        pause_when_not_identical: bool,
        checksum_update_timing: ChecksumUpdateTiming,
        primitives: &dyn Primitives,
        task_queue: TaskQueue,
    ) -> Box<Self> {
        assert!(
            compare_reader.is_connected(),
            "CHECK(compare_reader.is_connected())"
        );
        assert!(
            copy_reader.is_connected(),
            "CHECK(copy_reader.is_connected())"
        );
        assert!(writer.is_connected(), "CHECK(writer.is_connected())");
        Self::construct(
            Some(compare_reader),
            Some(copy_reader),
            writer,
            writer_resource_id,
            pause_when_not_identical,
            checksum_update_timing,
            primitives,
            task_queue,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn construct(
        compare_reader: Option<Box<dyn ResourceReader>>,
        copy_reader: Option<Box<dyn ResourceReader>>,
        writer: Box<dyn ResourceWriter>,
        writer_resource_id: i64,
        pause_when_not_identical: bool,
        checksum_update_timing: ChecksumUpdateTiming,
        primitives: &dyn Primitives,
        task_queue: TaskQueue,
    ) -> Box<Self> {
        let inner = Rc::new_cyclic(|weak| {
            RefCell::new(Inner {
                self_weak: weak.clone(),
                task_queue,
                state: State::Start,
                io_pending: false,
                comparing: false,
                response_head_to_read: None,
                response_head_to_write: None,
                data_to_read: Vec::new(),
                len_to_read: 0,
                data_to_copy: Vec::new(),
                data_to_write: None,
                len_to_write: 0,
                pending_callback: None,
                cached_length: 0,
                compare_offset: 0,
                bytes_compared: 0,
                bytes_to_copy: 0,
                bytes_copied: 0,
                bytes_written: 0,
                did_replace: false,
                pause_when_not_identical,
                write_observer: None,
                compare_reader,
                compare_dp: DataPipeReader::default(),
                copy_reader,
                copy_dp: DataPipeReader::default(),
                writer,
                writer_resource_id,
                checksum_update_timing,
                checksum: Hasher::new(primitives, HashKind::Sha256),
            })
        });
        {
            let state = inner.borrow();
            let handler = |weak: &Weak<RefCell<Inner>>| -> Box<dyn FnOnce()> {
                let weak = weak.clone();
                Box::new(move || on_remote_disconnected(&weak))
            };
            let weak = Rc::downgrade(&inner);
            if let Some(reader) = state.compare_reader.as_deref() {
                reader.set_disconnect_handler(handler(&weak));
            }
            if let Some(reader) = state.copy_reader.as_deref() {
                reader.set_disconnect_handler(handler(&weak));
            }
            state.writer.set_disconnect_handler(handler(&weak));
        }
        Box::new(Self { inner })
    }

    /// `MaybeWriteHeaders`: writes the head back, or compares it with the stored one.
    /// `callback` runs once, synchronously or later.
    ///
    /// # Panics
    ///
    /// Panics on a call while an earlier one is pending, as a `CHECK` does.
    pub fn maybe_write_headers(
        &self,
        response_head: Box<URLResponseHead>,
        callback: OnWriteCompleteCallback,
    ) {
        let run = self
            .inner
            .borrow_mut()
            .maybe_write_headers(response_head, callback);
        if let Some((callback, error)) = run {
            callback(error);
        }
    }

    /// `MaybeWriteData`: writes or compares one block of body data. `buf` is the
    /// block, and `buf_size` its length. `callback` runs once.
    ///
    /// # Panics
    ///
    /// Panics on a call while an earlier one is pending, as a `CHECK` does.
    pub fn maybe_write_data(
        &self,
        buf: Rc<dyn IOBuffer>,
        buf_size: usize,
        callback: OnWriteCompleteCallback,
    ) {
        let run = self
            .inner
            .borrow_mut()
            .maybe_write_data(buf, buf_size, callback);
        if let Some((callback, error)) = run {
            callback(error);
        }
    }

    /// `bytes_written()`: the bytes written back to the cache.
    pub fn bytes_written(&self) -> u64 {
        self.inner.borrow().bytes_written
    }

    /// `did_replace()`: whether the response writer was asked to replace the entry.
    pub fn did_replace(&self) -> bool {
        self.inner.borrow().did_replace
    }

    /// `is_pausing()`: whether the writer is paused after a difference was found.
    pub fn is_pausing(&self) -> bool {
        self.inner.borrow().state == State::Pausing
    }

    /// `Resume`: resumes a writer that paused at a difference. `callback` runs once.
    ///
    /// # Panics
    ///
    /// Panics unless the writer is paused, as a `CHECK` does.
    pub fn resume(&self, callback: OnWriteCompleteCallback) {
        let run = self.inner.borrow_mut().resume(callback);
        if let Some((callback, error)) = run {
            callback(error);
        }
    }

    /// `StartCopy`: copies the stored script to the new entry. `callback` runs once.
    ///
    /// # Panics
    ///
    /// Panics unless the writer copies, as a `CHECK` does.
    pub fn start_copy(&self, callback: OnWriteCompleteCallback) {
        let run = self.inner.borrow_mut().start_copy(callback);
        if let Some((callback, error)) = run {
            callback(error);
        }
    }

    /// `IsCopying()`: whether the writer was made by `create_for_copy`.
    pub fn is_copying(&self) -> bool {
        self.inner.borrow().is_copying()
    }

    /// `writer_resource_id()`: the resource id that is written.
    ///
    /// # Panics
    ///
    /// Panics if the id is `INVALID_SERVICE_WORKER_RESOURCE_ID`, as the C++
    /// `CHECK_NE` does.
    pub fn writer_resource_id(&self) -> i64 {
        let id = self.inner.borrow().writer_resource_id;
        assert_ne!(
            id, INVALID_SERVICE_WORKER_RESOURCE_ID,
            "CHECK_NE(writer_resource_id_, kInvalidServiceWorkerResourceId)"
        );
        id
    }

    /// `set_write_observer`: sets the observer, or removes it with `None`.
    pub fn set_write_observer(&self, write_observer: Option<Rc<dyn WriteObserver>>) {
        self.inner.borrow_mut().write_observer = write_observer;
    }

    /// `FlushRemotesForTesting`: runs the tasks that are waiting, such as
    /// disconnection handlers and posted reads.
    pub fn flush_remotes_for_testing(&self) {
        let task_queue = self.inner.borrow().task_queue.clone();
        task_queue.run_until_idle();
    }

    /// `GetSha256Checksum`: the hex-encoded SHA-256 of the written body. It can be
    /// taken once, at `Done`.
    ///
    /// # Panics
    ///
    /// Panics unless the writer is at `Done`, as a `CHECK` does.
    pub fn get_sha256_checksum(&self) -> String {
        let mut inner = self.inner.borrow_mut();
        assert_eq!(inner.state, State::Done, "CHECK_EQ(STATE_DONE)");
        let mut digest = [0u8; SHA256_SIZE];
        inner.checksum.finish(&mut digest);
        hex_encode(&digest)
    }

    /// `checksum_update_timing()`.
    pub fn checksum_update_timing(&self) -> ChecksumUpdateTiming {
        self.inner.borrow().checksum_update_timing
    }

    /// `TakeResponseHeadToWrite`: takes the head given to `maybe_write_headers`.
    ///
    /// # Panics
    ///
    /// Panics if there is no head.
    pub fn take_response_head_to_write(&self) -> Box<URLResponseHead> {
        required(
            self.inner.borrow_mut().response_head_to_write.take(),
            "response_head_to_write_",
        )
    }
}

#[cfg(test)]
mod tests;
