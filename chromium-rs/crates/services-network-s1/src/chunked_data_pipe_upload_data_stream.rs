// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/chunked_data_pipe_upload_data_stream.h` and
//! `services/network/chunked_data_pipe_upload_data_stream.cc`.
//!
//! The stream reads a chunked upload from the data pipe that a
//! `ChunkedDataPipeGetter` gives. The getter is a remote, and its calls run on
//! a [`TaskQueue`]. The stream is shared as an `Rc<RefCell<..>>`, because the
//! replies of the getter and the signals of the watcher come later, and they
//! complete a read that is pending.
//!
//! Differences from the C++:
//!
//! - The base class `net::UploadDataStream` is not used. Its pending callback
//!   lives in a state that its own methods reach, so a reply from outside
//!   cannot complete a read through it. This stream keeps the same state
//!   (position, end of stream, initialized) and the same steps, in this module.
//!   The `NetLogWithSource` events of the base class are not written.
//! - A pending `Read` keeps the buffer as `Rc<dyn WritableIOBuffer>`, since the
//!   data arrives later.
//! - The watcher is created by a [`SimpleWatcherFactory`] when a read first
//!   needs it, and dropping it is `Cancel()`.
//! - `LOG(ERROR)` lines are not written.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{data_pipe, DataPipeConsumer, DataPipeError, PendingRemote, Remote};
use chromium_mojom::services::network::public::mojom::chunked_data_pipe_getter::ChunkedDataPipeGetter;
use net_base_s2::net_error_list::{Error, ERR_FAILED, ERR_IO_PENDING, OK};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::upload_progress::UploadProgress;

use crate::mojo_watch::{PipeSignal, SimpleWatcher, SimpleWatcherFactory, WritableIOBuffer};
use crate::resource_request_body::ResourceRequestBody;

/// `ChunkedDataPipeUploadDataStream::kDefaultDestinationWindowSize`.
pub const DEFAULT_DESTINATION_WINDOW_SIZE: usize = 65535;

/// The capacity of a pipe made by `mojo::CreateDataPipe(nullptr, ...)`, which
/// the Mojo core gives when no capacity is set: 64 KiB.
pub const DEFAULT_DATA_PIPE_CAPACITY: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CacheState {
    Disabled,
    Active,
    Exhausted,
}

/// The state of the stream, which the replies of the getter and the watcher
/// change.
struct Core {
    this: Weak<RefCell<Core>>,
    resource_request_body: Rc<ResourceRequestBody>,
    chunked_data_pipe_getter: Remote<dyn ChunkedDataPipeGetter>,
    watcher_factory: Rc<dyn SimpleWatcherFactory>,
    data_pipe: Option<DataPipeConsumer>,
    /// `handle_watcher_`. Only armed while there's a pending read. Dropping it
    /// cancels the watch.
    handle_watcher: Option<Box<dyn SimpleWatcher>>,
    /// `buf_`: set while a read is pending.
    buf: Option<Rc<dyn WritableIOBuffer>>,
    buf_len: usize,
    /// `size_`: the total size, from `GetSize`.
    size: Option<u64>,
    bytes_read: u64,
    /// `status_`: an error that fails the upload, or `OK`.
    status: Error,
    cache_state: CacheState,
    dst_window_size: usize,
    cache: Vec<u8>,
    // The state of `net::UploadDataStream`.
    initialized_successfully: bool,
    is_eof: bool,
    current_position: u64,
    /// The callback of the pending read.
    read_callback: Option<CompletionOnceCallback>,
}

/// `network::ChunkedDataPipeUploadDataStream`.
pub struct ChunkedDataPipeUploadDataStream {
    core: Rc<RefCell<Core>>,
}

impl ChunkedDataPipeUploadDataStream {
    /// `resource_request_body` is kept for the life of the stream.
    /// `chunked_data_pipe_getter` must be valid, which the C++ `CHECK`s.
    /// `queue` is the queue of the calls to the getter.
    ///
    /// The constructor asks for the size at once, so the size arrives later.
    pub fn new(
        resource_request_body: Rc<ResourceRequestBody>,
        chunked_data_pipe_getter: PendingRemote<dyn ChunkedDataPipeGetter>,
        watcher_factory: Rc<dyn SimpleWatcherFactory>,
    ) -> Self {
        let getter = chunked_data_pipe_getter.bind();
        assert!(getter.is_connected());
        let core = Rc::new_cyclic(|this| {
            RefCell::new(Core {
                this: this.clone(),
                resource_request_body,
                chunked_data_pipe_getter: getter,
                watcher_factory,
                data_pipe: None,
                handle_watcher: None,
                buf: None,
                buf_len: 0,
                size: None,
                bytes_read: 0,
                status: OK,
                cache_state: CacheState::Disabled,
                dst_window_size: DEFAULT_DESTINATION_WINDOW_SIZE,
                cache: Vec::new(),
                initialized_successfully: false,
                is_eof: false,
                current_position: 0,
                read_callback: None,
            })
        });
        let weak = core.borrow().this.clone();
        let weak_for_size = weak.clone();
        let core_ref = core.borrow();
        core_ref
            .chunked_data_pipe_getter
            .set_disconnect_handler(move || {
                if let Some(core) = weak.upgrade() {
                    on_data_pipe_getter_closed(&core);
                }
            });
        core_ref.chunked_data_pipe_getter.call(move |getter| {
            getter.get_size(Box::new(move |size| {
                if let Some(core) = weak_for_size.upgrade() {
                    on_size_received(&core, size);
                }
            }));
        });
        drop(core_ref);
        Self { core }
    }

    /// `AllowHTTP1()`.
    pub fn allow_http1(&self) -> bool {
        self.core
            .borrow()
            .resource_request_body
            .allow_http1_for_streaming_upload()
    }

    /// `is_chunked()` of the base class: always true.
    pub fn is_chunked(&self) -> bool {
        true
    }

    /// `IsInMemory()` of the base class: always false.
    pub fn is_in_memory(&self) -> bool {
        false
    }

    /// `identifier()` of the request body.
    pub fn identifier(&self) -> i64 {
        self.core.borrow().resource_request_body.identifier()
    }

    /// `Init`. `InitInternal` never waits, so this returns the result at once.
    /// It rewinds the stream.
    pub fn init(&mut self) -> Error {
        self.reset();
        debug_assert!(!self.core.borrow().initialized_successfully);
        let result = init_internal(&mut self.core.borrow_mut());
        if result == OK {
            self.core.borrow_mut().initialized_successfully = true;
        }
        result
    }

    /// `Read`. Reads at most `buf_len` bytes into `buf`, and returns the count,
    /// `OK` at the end, an error, or `ERR_IO_PENDING`. For `ERR_IO_PENDING`,
    /// `callback` runs once with the result, and `buf` keeps the data that
    /// arrives.
    pub fn read(
        &mut self,
        buf: Rc<dyn WritableIOBuffer>,
        buf_len: usize,
        callback: CompletionOnceCallback,
    ) -> Error {
        let mut core = self.core.borrow_mut();
        debug_assert!(core.initialized_successfully);
        let mut result = 0;
        if !core.is_eof {
            result = read_internal(&mut core, buf, buf_len);
        }
        if result == ERR_IO_PENDING {
            core.read_callback = Some(callback);
        } else {
            // A read that finished at once has no callback to run.
            update_position(&mut core, result);
        }
        result
    }

    /// `IsEOF()`.
    pub fn is_eof(&self) -> bool {
        self.core.borrow().is_eof
    }

    /// `Reset()`. A pending read is dropped without its callback running.
    pub fn reset(&mut self) {
        let mut core = self.core.borrow_mut();
        core.read_callback = None;
        core.current_position = 0;
        core.initialized_successfully = false;
        core.is_eof = false;
        reset_internal(&mut core);
    }

    /// `GetUploadProgress()`. The size of a chunked upload is 0.
    pub fn get_upload_progress(&self) -> UploadProgress {
        let core = self.core.borrow();
        if !core.initialized_successfully {
            return UploadProgress::new();
        }
        UploadProgress::from_position_and_size(core.current_position, 0)
    }

    /// `EnableCache(dst_window_size)`. Only before the first read.
    pub fn enable_cache(&mut self, dst_window_size: usize) {
        let mut core = self.core.borrow_mut();
        debug_assert_eq!(core.bytes_read, 0);
        debug_assert_eq!(core.cache_state, CacheState::Disabled);
        debug_assert!(core.cache.is_empty());
        core.cache_state = CacheState::Active;
        core.dst_window_size = dst_window_size;
    }

    /// `EnableCache()` with the default window size.
    pub fn enable_cache_default(&mut self) {
        self.enable_cache(DEFAULT_DESTINATION_WINDOW_SIZE);
    }
}

/// `InitInternal`.
fn init_internal(core: &mut Core) -> Error {
    if core.status != OK {
        return core.status;
    }
    if !core.chunked_data_pipe_getter.is_connected() {
        return ERR_FAILED;
    }
    match core.cache_state {
        CacheState::Active => {
            if core.data_pipe.is_some() {
                return OK;
            }
        }
        CacheState::Exhausted => return ERR_FAILED,
        CacheState::Disabled => {}
    }
    // Get a new data pipe and start.
    let (producer, consumer) = data_pipe(DEFAULT_DATA_PIPE_CAPACITY);
    core.chunked_data_pipe_getter
        .call(move |getter| getter.start_reading(producer));
    core.data_pipe = Some(consumer);
    OK
}

/// `ReadInternal`. Returns the count, `OK` at the end, an error, or
/// `ERR_IO_PENDING`.
fn read_internal(core: &mut Core, buf: Rc<dyn WritableIOBuffer>, buf_len: usize) -> Error {
    assert!(core.buf.is_none());
    debug_assert!(buf_len > 0);
    if core.status != OK {
        return core.status;
    }
    // Nothing else to do, if the entire body was read.
    if let Some(size) = core.size {
        if core.bytes_read == size {
            debug_assert!(!core.is_eof);
            set_is_final_chunk(core);
            return OK;
        }
    }
    let cache_read_len = read_from_cache_if_needed(core, &buf, buf_len);
    if cache_read_len > 0 {
        return cache_read_len;
    }
    // Only start watching once a read starts, since `on_handle_readable` uses
    // `buf` implicitly, assuming that this has been called.
    if core.handle_watcher.is_none() {
        if let Some(pipe) = core.data_pipe.as_ref() {
            let weak = core.this.clone();
            let on_signal: Rc<dyn Fn(PipeSignal)> = Rc::new(move |signal| {
                if let Some(core) = weak.upgrade() {
                    on_handle_readable(&core, signal);
                }
            });
            core.handle_watcher = Some(core.watcher_factory.watch(pipe, on_signal));
        }
    }
    // Don't read more bytes than the total size allows.
    let mut num_bytes = buf_len;
    if let Some(size) = core.size {
        let remaining = size.saturating_sub(core.bytes_read);
        if u64::try_from(num_bytes).map_or(true, |n| n > remaining) {
            num_bytes = usize::try_from(remaining).unwrap_or(usize::MAX);
        }
    }
    let read = match core.data_pipe.as_ref() {
        Some(pipe) => pipe.read(num_bytes),
        None => Err(DataPipeError::Closed),
    };
    match read {
        Ok(data) => {
            let received = data.len();
            core.bytes_read += received as u64;
            // Not needed for correctness, but this allows the consumer to send
            // the final chunk and the end of stream message together.
            if core.size == Some(core.bytes_read) {
                set_is_final_chunk(core);
            }
            write_to_cache_if_needed(core, &data);
            buf.copy_prefix_from(&data);
            i32::try_from(received).unwrap_or(i32::MAX)
        }
        Err(DataPipeError::ShouldWait) => {
            if let Some(watcher) = core.handle_watcher.as_mut() {
                watcher.arm_or_notify();
            }
            core.buf = Some(buf);
            core.buf_len = buf_len;
            ERR_IO_PENDING
        }
        Err(DataPipeError::Closed) => {
            // The pipe was closed. If the size isn't known yet, this could be a
            // success or a failure.
            if core.size.is_none() {
                // The buffer is kept: its presence shows a pending read.
                core.buf = Some(buf);
                core.buf_len = buf_len;
                core.handle_watcher = None;
                core.data_pipe = None;
                return ERR_IO_PENDING;
            }
            // The pipe was closed before all bytes were received.
            ERR_FAILED
        }
    }
}

/// `ResetInternal`.
fn reset_internal(core: &mut Core) {
    core.buf = None;
    core.buf_len = 0;
    core.handle_watcher = None;
    core.bytes_read = 0;
    if core.cache_state != CacheState::Disabled {
        return;
    }
    // Init rewinds the stream. Throw away the current state, other than the
    // size and the status.
    core.data_pipe = None;
}

/// `OnSizeReceived`: the reply of `GetSize`.
fn on_size_received(core_rc: &Rc<RefCell<Core>>, size: Option<u64>) {
    let completion = {
        let mut core = core_rc.borrow_mut();
        debug_assert!(core.size.is_none());
        debug_assert_eq!(core.status, OK);
        match size {
            None => core.status = ERR_FAILED,
            Some(size) => {
                core.size = Some(size);
                if size == core.bytes_read {
                    // Only set this as a final chunk if there's a read in
                    // progress. Setting it asynchronously could result in
                    // confusing consumers.
                    if core.buf.is_some() {
                        set_is_final_chunk(&mut core);
                    }
                } else if size < core.bytes_read || (core.buf.is_some() && core.data_pipe.is_none())
                {
                    // More data was received than was expected, or a pending
                    // read found the data pipe closed before all the bytes came.
                    core.status = ERR_FAILED;
                }
            }
        }
        // If this is done, and there's a pending read, complete the pending read.
        if core.buf.is_some() && (core.is_eof || core.status != OK) {
            // `data_pipe` isn't needed any more, and the watcher is cancelled.
            core.handle_watcher = None;
            core.data_pipe = None;
            // Clear `buf` as well, so it's only set while there's a pending read.
            core.buf = None;
            core.buf_len = 0;
            let status = core.status;
            Some(complete_read(&mut core, status))
        } else {
            None
        }
    };
    run_completion(completion);
}

/// `OnHandleReadable`: the watcher signalled.
fn on_handle_readable(core_rc: &Rc<RefCell<Core>>, _signal: PipeSignal) {
    let completion = {
        let mut core = core_rc.borrow_mut();
        // CHECK(buf_): the watcher is armed only by a pending read.
        assert!(core.buf.is_some());
        // Swap out `buf` and `buf_len`.
        let Some(buf) = core.buf.take() else {
            return;
        };
        let buf_len = core.buf_len;
        core.buf_len = 0;
        // Both signals end up in `read_internal`, which reads the pipe itself.
        let rv = read_internal(&mut core, buf, buf_len);
        if rv != ERR_IO_PENDING {
            Some(complete_read(&mut core, rv))
        } else {
            None
        }
    };
    run_completion(completion);
}

/// `OnDataPipeGetterClosed`: the getter went away.
fn on_data_pipe_getter_closed(core_rc: &Rc<RefCell<Core>>) {
    // If the size hasn't been received yet, this is an error.
    let needs_size = {
        let core = core_rc.borrow();
        core.status == OK && core.size.is_none()
    };
    if needs_size {
        on_size_received(core_rc, None);
    }
}

/// `set_is_final_chunk` of the base class.
fn set_is_final_chunk(core: &mut Core) {
    debug_assert!(core.initialized_successfully);
    debug_assert!(!core.is_eof);
    core.is_eof = true;
}

/// `ReadFromCacheIfNeeded`.
fn read_from_cache_if_needed(
    core: &mut Core,
    buf: &Rc<dyn WritableIOBuffer>,
    buf_len: usize,
) -> i32 {
    if core.cache_state != CacheState::Active {
        return 0;
    }
    if (core.cache.len() as u64) <= core.bytes_read {
        return 0;
    }
    let available = core.cache.len() as u64 - core.bytes_read;
    let read_size = usize::try_from(available).map_or(buf_len, |a| a.min(buf_len));
    let start = core.bytes_read as usize;
    buf.copy_prefix_from(&core.cache[start..start + read_size]);
    core.bytes_read += read_size as u64;
    i32::try_from(read_size).unwrap_or(i32::MAX)
}

/// `WriteToCacheIfNeeded`. `data` holds the bytes that were just read.
fn write_to_cache_if_needed(core: &mut Core, data: &[u8]) {
    if core.cache_state != CacheState::Active {
        return;
    }
    // `cache.len() >= bytes_read` means that reads come from the cache.
    if (core.cache.len() as u64) >= core.bytes_read {
        return;
    }
    if core.cache.len() >= core.dst_window_size {
        // Attempted to write over the max size. Replay must be failed.
        core.cache_state = CacheState::Exhausted;
        return;
    }
    core.cache.extend_from_slice(data);
}

/// `OnReadCompleted` of the base class for a read that was pending: updates the
/// position and takes the callback. The caller runs it outside the borrow.
fn complete_read(core: &mut Core, result: Error) -> (CompletionOnceCallback, Error) {
    update_position(core, result);
    let callback = core
        .read_callback
        .take()
        .unwrap_or_else(|| Box::new(|_| {}));
    (callback, result)
}

fn run_completion(completion: Option<(CompletionOnceCallback, Error)>) {
    if let Some((callback, result)) = completion {
        callback(result);
    }
}

/// The position of the base class, after a read of `result` bytes.
fn update_position(core: &mut Core, result: Error) {
    if let Ok(read) = u64::try_from(result) {
        if read > 0 {
            core.current_position = core.current_position.saturating_add(read);
        }
    }
}

#[cfg(test)]
#[path = "chunked_data_pipe_upload_data_stream_tests.rs"]
mod tests;
