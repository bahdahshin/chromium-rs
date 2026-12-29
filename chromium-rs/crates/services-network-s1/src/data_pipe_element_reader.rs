// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/data_pipe_element_reader.h` and
//! `services/network/data_pipe_element_reader.cc`.
//!
//! The reader asks a `DataPipeGetter` for the bytes of one upload element. The
//! getter answers later, through a [`TaskQueue`]-run call, and the bytes come
//! through a data pipe, so the reader is shared as an `Rc<RefCell<..>>`.
//!
//! Differences from the C++:
//!
//! - The reader does not implement `net::UploadElementReader`. That trait's
//!   `read` takes a `&mut [u8]`, and a read that is pending keeps the buffer
//!   until the data arrives. So [`DataPipeElementReader::read`] takes the
//!   buffer as `Rc<dyn WritableIOBuffer>`, and the methods are inherent.
//! - `mojo::ReportBadMessage` is not called. A bad reply gives
//!   `ERR_INVALID_ARGUMENT` and closes the getter's pipe, as it does in C++.
//! - The `base::WeakPtr` that `Init` invalidates is a generation number: a
//!   reply from an older `Init` does nothing.
//! - A read of a pipe that was never created (before `Init`) gives
//!   `ERR_FAILED`, where C++ would dereference a null handle.
//! - The watcher factory also reports the peer-closed signal. The reader
//!   ignores it, since the C++ watcher watches readable only.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{data_pipe, DataPipeConsumer, DataPipeError, PendingRemote, Remote};
use chromium_mojom::services::network::public::mojom::data_pipe_getter::DataPipeGetter;
use net_base_s2::net_error_list::{
    Error, ERR_ACCESS_DENIED, ERR_BLOB_DEREFERENCED_WHILE_BUILDING, ERR_BLOB_FILE_WRITE_FAILED,
    ERR_BLOB_INVALID_CONSTRUCTION_ARGUMENTS, ERR_BLOB_OUT_OF_MEMORY,
    ERR_BLOB_REFERENCED_BLOB_BROKEN, ERR_BLOB_REFERENCED_FILE_UNAVAILABLE,
    ERR_BLOB_SOURCE_DIED_IN_TRANSIT, ERR_FAILED, ERR_FILE_NOT_FOUND, ERR_FILE_TOO_BIG,
    ERR_INVALID_ARGUMENT, ERR_IO_PENDING, ERR_UPLOAD_FILE_CHANGED, OK,
};
use net_base_s3::completion_once_callback::CompletionOnceCallback;

use crate::chunked_data_pipe_upload_data_stream::DEFAULT_DATA_PIPE_CAPACITY;
use crate::mojo_watch::{PipeSignal, SimpleWatcher, SimpleWatcherFactory, WritableIOBuffer};
use crate::resource_request_body::ResourceRequestBody;

/// `SanitizeDataPipeGetterError`: a file or blob error is kept, any other
/// error becomes `ERR_FAILED`.
fn sanitize_data_pipe_getter_error(error: Error) -> Error {
    match error {
        ERR_FAILED
        // File errors.
        | ERR_FILE_NOT_FOUND
        | ERR_FILE_TOO_BIG
        | ERR_ACCESS_DENIED
        | ERR_UPLOAD_FILE_CHANGED
        // Blob errors.
        | ERR_BLOB_INVALID_CONSTRUCTION_ARGUMENTS
        | ERR_BLOB_OUT_OF_MEMORY
        | ERR_BLOB_FILE_WRITE_FAILED
        | ERR_BLOB_SOURCE_DIED_IN_TRANSIT
        | ERR_BLOB_DEREFERENCED_WHILE_BUILDING
        | ERR_BLOB_REFERENCED_BLOB_BROKEN
        | ERR_BLOB_REFERENCED_FILE_UNAVAILABLE => error,
        _ => ERR_FAILED,
    }
}

struct Core {
    this: Weak<RefCell<Core>>,
    _resource_request_body: Rc<ResourceRequestBody>,
    /// `data_pipe_getter_`. `None` once a bad reply has closed the pipe.
    data_pipe_getter: Option<Remote<dyn DataPipeGetter>>,
    watcher_factory: Rc<dyn SimpleWatcherFactory>,
    data_pipe: Option<DataPipeConsumer>,
    handle_watcher: Option<Box<dyn SimpleWatcher>>,
    /// `buf_`: set while a read is pending.
    buf: Option<Rc<dyn WritableIOBuffer>>,
    buf_length: i32,
    /// `size_`: the size, as the getter reported it.
    size: u64,
    bytes_read: u64,
    init_callback: Option<CompletionOnceCallback>,
    read_callback: Option<CompletionOnceCallback>,
    /// Incremented by each `Init`. A reply of an older `Init` does nothing.
    generation: u64,
}

/// `network::DataPipeElementReader`.
pub struct DataPipeElementReader {
    core: Rc<RefCell<Core>>,
}

impl DataPipeElementReader {
    /// `resource_request_body` is kept for the life of the reader.
    pub fn new(
        resource_request_body: Rc<ResourceRequestBody>,
        data_pipe_getter: PendingRemote<dyn DataPipeGetter>,
        watcher_factory: Rc<dyn SimpleWatcherFactory>,
    ) -> Self {
        let core = Rc::new_cyclic(|this| {
            RefCell::new(Core {
                this: this.clone(),
                _resource_request_body: resource_request_body,
                data_pipe_getter: Some(data_pipe_getter.bind()),
                watcher_factory,
                data_pipe: None,
                handle_watcher: None,
                buf: None,
                buf_length: 0,
                size: 0,
                bytes_read: 0,
                init_callback: None,
                read_callback: None,
                generation: 0,
            })
        });
        Self { core }
    }

    /// `Init`. Rewinds the reader and asks the getter for the data. Returns
    /// `ERR_IO_PENDING`, and `callback` runs with the result, or `ERR_FAILED`
    /// if no pipe can be made.
    pub fn init(&mut self, callback: CompletionOnceCallback) -> Error {
        let weak = {
            let mut core = self.core.borrow_mut();
            // Init rewinds the stream. Throw away the current state.
            core.read_callback = None;
            core.buf = None;
            core.buf_length = 0;
            core.handle_watcher = None;
            core.size = 0;
            core.bytes_read = 0;
            // A reply to an earlier Init must not run.
            core.generation += 1;
            core.this.clone()
        };
        // Get a new data pipe and start.
        let (producer, consumer) = data_pipe(DEFAULT_DATA_PIPE_CAPACITY);
        let generation = self.core.borrow().generation;
        let weak_for_reply = weak.clone();
        let core = self.core.borrow();
        if let Some(data_pipe_getter) = core.data_pipe_getter.as_ref() {
            data_pipe_getter.call(move |getter| {
                getter.read(
                    producer,
                    Box::new(move |size| {
                        if let Some(core) = weak_for_reply.upgrade() {
                            read_callback(&core, generation, size.map(|size| size.size));
                        }
                    }),
                );
            });
        }
        drop(core);
        let mut core = self.core.borrow_mut();
        core.data_pipe = Some(consumer);
        let on_signal: Rc<dyn Fn(PipeSignal)> = Rc::new(move |signal| {
            if let Some(core) = weak.upgrade() {
                on_handle_readable(&core, signal);
            }
        });
        let watcher = match core.data_pipe.as_ref() {
            Some(pipe) => core.watcher_factory.watch(pipe, on_signal),
            None => return ERR_FAILED,
        };
        core.handle_watcher = Some(watcher);
        core.init_callback = Some(callback);
        ERR_IO_PENDING
    }

    /// `GetContentLength()`: the size the getter reported, or 0 before that.
    pub fn get_content_length(&self) -> u64 {
        self.core.borrow().size
    }

    /// `BytesRemaining()`.
    pub fn bytes_remaining(&self) -> u64 {
        let core = self.core.borrow();
        core.size.saturating_sub(core.bytes_read)
    }

    /// `Read`. Reads at most `buf_length` bytes into `buf`. Returns the count,
    /// an error, or `ERR_IO_PENDING`; then `callback` runs once with the result.
    pub fn read(
        &mut self,
        buf: Rc<dyn WritableIOBuffer>,
        buf_length: i32,
        callback: CompletionOnceCallback,
    ) -> Error {
        let mut core = self.core.borrow_mut();
        debug_assert!(core.read_callback.is_none());
        debug_assert!(core.init_callback.is_none());
        debug_assert!(core.buf.is_none());
        let result = read_internal(&mut core, &buf, buf_length);
        if result == ERR_IO_PENDING {
            core.buf = Some(buf);
            core.buf_length = buf_length;
            core.read_callback = Some(callback);
        }
        result
    }
}

/// `ReadCallback`: the reply of the getter's `Read`.
fn read_callback(core_rc: &Rc<RefCell<Core>>, generation: u64, size: Result<u64, i32>) {
    let mut bad_reply_getter = None;
    let callback = {
        let mut core = core_rc.borrow_mut();
        if core.generation != generation {
            return;
        }
        let status = match size {
            Ok(size) => {
                core.size = size;
                OK
            }
            // Only the net errors are allowed. As `mojo::ReportBadMessage` does
            // in C++, a bad reply closes the getter's pipe. The pipe is dropped
            // outside the borrow.
            Err(error) if error > 0 || error == ERR_IO_PENDING => {
                bad_reply_getter = core.data_pipe_getter.take();
                ERR_INVALID_ARGUMENT
            }
            Err(error) => sanitize_data_pipe_getter_error(error),
        };
        core.init_callback.take().map(|callback| (callback, status))
    };
    drop(bad_reply_getter);
    if let Some((callback, status)) = callback {
        callback(status);
    }
}

/// `OnHandleReadable`: the watcher signalled while a read is pending.
fn on_handle_readable(core_rc: &Rc<RefCell<Core>>, signal: PipeSignal) {
    let completion = {
        let mut core = core_rc.borrow_mut();
        debug_assert!(core.read_callback.is_some());
        debug_assert!(core.buf.is_some());
        let read_result = match signal {
            PipeSignal::Readable => {
                let Some(buf) = core.buf.clone() else {
                    return;
                };
                let buf_length = core.buf_length;
                let result = read_internal(&mut core, &buf, buf_length);
                if result == ERR_IO_PENDING {
                    return;
                }
                result
            }
            // The C++ watcher watches readable only. A closed producer with no
            // data left does not wake it, so the read stays pending, as in C++.
            PipeSignal::PeerClosed => return,
        };
        core.buf = None;
        core.buf_length = 0;
        core.read_callback
            .take()
            .map(|callback| (callback, read_result))
    };
    if let Some((callback, result)) = completion {
        callback(result);
    }
}

/// `ReadInternal`.
/// # Panics
///
/// If `buf_length` is not positive, as the `CHECK_GT` of the C++ does.
fn read_internal(core: &mut Core, buf: &Rc<dyn WritableIOBuffer>, buf_length: i32) -> Error {
    assert!(buf_length > 0);
    if bytes_remaining(core) == 0 {
        return OK;
    }
    // Don't try to read more bytes than the advertised size of the element.
    let max_bytes = usize::try_from(buf_length)
        .unwrap_or(0)
        .min(usize::try_from(bytes_remaining(core)).unwrap_or(usize::MAX));
    let read = match core.data_pipe.as_ref() {
        Some(pipe) => pipe.read(max_bytes),
        None => return ERR_FAILED,
    };
    match read {
        Ok(data) => {
            core.bytes_read += data.len() as u64;
            buf.copy_prefix_from(&data);
            i32::try_from(data.len()).unwrap_or(i32::MAX)
        }
        Err(DataPipeError::ShouldWait) => {
            if let Some(watcher) = core.handle_watcher.as_mut() {
                watcher.arm_or_notify();
            }
            ERR_IO_PENDING
        }
        Err(DataPipeError::Closed) => ERR_FAILED,
    }
}

fn bytes_remaining(core: &Core) -> u64 {
    core.size.saturating_sub(core.bytes_read)
}

#[cfg(test)]
#[path = "data_pipe_element_reader_tests.rs"]
mod tests;
