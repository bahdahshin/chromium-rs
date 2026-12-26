// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `BodyReader` from `simple_url_loader.cc`: reads a response body pipe, and
//! hands the data to a delegate, until the pipe closes, the size limit is hit,
//! or the delegate fails.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::DataPipeConsumer;
use net_base_s2::net_error_list::{Error, ERR_INSUFFICIENT_RESOURCES, OK};

use crate::simple_watcher::{SimpleWatcher, SimpleWatcherFactory};

/// `BodyReader::Delegate`.
pub trait BodyReaderDelegate {
    /// The data was read. Returns `OK` to go on, `ERR_IO_PENDING` to stop until
    /// [`BodyReader::resume`] is called, or another error to close the pipe.
    /// It is safe to drop the reader during this call.
    fn on_data_read(&self, data: &[u8]) -> Error;

    /// The pipe was closed by the other side, the size limit was reached, or
    /// `on_data_read` failed. `error` is `OK` if the pipe was closed.
    fn on_done(&self, error: Error, total_bytes: i64);
}

struct ReaderState {
    body_data_pipe: Option<DataPipeConsumer>,
    handle_watcher: Option<Box<dyn SimpleWatcher>>,
    total_bytes_read: i64,
    // Set when the limit is exceeded or the delegate fails in the middle of a
    // read. It is reported when the delegate resumes the reader.
    pending_error: Error,
    started: bool,
}

/// Drives the reading of a body pipe. A reader is used once. A request that is
/// retried needs a new one.
pub struct BodyReader {
    delegate: Weak<dyn BodyReaderDelegate>,
    max_body_size: i64,
    state: RefCell<ReaderState>,
}

impl BodyReader {
    /// `BodyReader(delegate, max_body_size, ...)`. `max_body_size` must not be
    /// negative. The delegate is kept as a `Weak`, since the delegate owns the
    /// reader.
    pub fn new(delegate: Weak<dyn BodyReaderDelegate>, max_body_size: i64) -> Rc<Self> {
        debug_assert!(max_body_size >= 0);
        Rc::new(Self {
            delegate,
            max_body_size,
            state: RefCell::new(ReaderState {
                body_data_pipe: None,
                handle_watcher: None,
                total_bytes_read: 0,
                pending_error: OK,
                started: false,
            }),
        })
    }

    /// `Start(body_data_pipe)`: reads from `pipe` until one of the stop
    /// conditions. The watcher is made by `watchers`, which watches `pipe`.
    /// May only be called once.
    pub fn start(self: &Rc<Self>, pipe: DataPipeConsumer, watchers: &dyn SimpleWatcherFactory) {
        let weak = Rc::downgrade(self);
        let on_ready: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(reader) = weak.upgrade() {
                reader.clone().read_data();
            }
        });
        let watcher = watchers.watch_consumer(&pipe, on_ready);
        {
            let mut state = self.state.borrow_mut();
            debug_assert!(!state.started);
            state.started = true;
            state.body_data_pipe = Some(pipe);
            state.handle_watcher = Some(watcher);
        }
        self.clone().read_data();
    }

    /// `Resume()`: continues reading after `on_data_read` returned
    /// `ERR_IO_PENDING`. It must not be called from inside `on_data_read`.
    pub fn resume(self: &Rc<Self>) {
        self.clone().read_data();
    }

    /// `total_bytes_read()`.
    pub fn total_bytes_read(&self) -> i64 {
        self.state.borrow().total_bytes_read
    }

    /// `ReadData()`. The delegate is called with no borrow of `state` held,
    /// since it may call back into this reader.
    fn read_data(self: Rc<Self>) {
        let this = self;
        loop {
            let pending = this.state.borrow().pending_error;
            if pending != OK {
                this.close_pipe();
                // This call may drop the reader's owner.
                if let Some(delegate) = this.delegate.upgrade() {
                    let total = this.total_bytes_read();
                    delegate.on_done(pending, total);
                }
                return;
            }

            // Take what is available. C++ peeks with BeginReadData and consumes
            // the whole chunk with EndReadData, so all of it is consumed, even
            // past the limit.
            let read = {
                let state = this.state.borrow();
                match state.body_data_pipe.as_ref() {
                    Some(pipe) => pipe.read(usize::MAX),
                    None => return,
                }
            };
            let body = match read {
                Ok(body) => body,
                Err(chromium_mojom::bindings::DataPipeError::ShouldWait) => {
                    let state = this.state.borrow();
                    if let Some(watcher) = state.handle_watcher.as_ref() {
                        watcher.arm_or_notify();
                    }
                    return;
                }
                Err(chromium_mojom::bindings::DataPipeError::Closed) => {
                    // The pipe was closed, so it is unclear whether this was an
                    // error or success. The consumer is told how much data
                    // arrived.
                    this.close_pipe();
                    if let Some(delegate) = this.delegate.upgrade() {
                        let total = this.total_bytes_read();
                        delegate.on_done(OK, total);
                    }
                    return;
                }
            };

            // Check the size against the limit.
            let mut copy_size = body.len() as i64;
            let limit = {
                let state = this.state.borrow();
                this.max_body_size
                    .saturating_sub(state.total_bytes_read)
                    .max(0)
            };
            if copy_size > limit {
                copy_size = limit;
            }
            {
                let mut state = this.state.borrow_mut();
                state.total_bytes_read = state.total_bytes_read.saturating_add(copy_size);
                if copy_size < body.len() as i64 {
                    state.pending_error = ERR_INSUFFICIENT_RESOURCES;
                }
            }

            let Some(delegate) = this.delegate.upgrade() else {
                // The owner is gone, so there is nothing to tell.
                this.close_pipe();
                return;
            };
            let slice = body.get(..copy_size as usize).unwrap_or(&[]);
            let error = delegate.on_data_read(slice);
            drop(delegate);

            // The owner may have dropped the reader during the call. Only this
            // function's Rc is left then.
            if Rc::strong_count(&this) == 1 {
                return;
            }

            // Wait for `resume` on ERR_IO_PENDING.
            if error == net_base_s2::net_error_list::ERR_IO_PENDING {
                return;
            }
            if error != OK {
                this.state.borrow_mut().pending_error = error;
            }
        }
    }

    /// `ClosePipe()`: frees the pipe and the watcher.
    fn close_pipe(&self) {
        let mut state = self.state.borrow_mut();
        state.handle_watcher = None;
        state.body_data_pipe = None;
    }
}
