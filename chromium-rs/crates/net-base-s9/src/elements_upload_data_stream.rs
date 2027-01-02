// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/elements_upload_data_stream.h` and
//! `net/base/elements_upload_data_stream.cc`.
//!
//! `ElementsUploadDataStream` is a non-chunked upload that reads its data from a
//! list of [`UploadElementReader`]s, in order. The readers may complete later, as
//! the C++ readers do, so the stream is shared as `Rc<RefCell<..>>`: a reader
//! completes through a callback that holds a `Weak` of the stream, and the
//! callback does nothing once the stream has been reset, as the weak pointers of
//! C++ do.
//!
//! Differences from the C++:
//!
//! - The base class `net::UploadDataStream` is not used. Its pending callback is
//!   kept in a state that its methods reach, so a reader cannot complete a read
//!   through it. This stream keeps the same state (size, position, end of
//!   stream, initialization) and the same steps, in this module, as the chunked
//!   stream of `services-network-s1` does.
//! - The `NetLogWithSource` events of the base class are not written, and `Init`
//!   takes no net log.
//! - A read buffer is a [`SharedBuffer`], since a reader can complete after the
//!   call. A reader writes into the slice that it is given during its call, and
//!   the stream then counts the bytes that were read.
//! - The `DCHECK`s are `debug_assert!`s, and `LOG(ERROR)` lines are not written.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use net_base_s2::net_error_list::{Error, ERR_FAILED, ERR_FILE_TOO_BIG, ERR_IO_PENDING, OK};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::upload_element_reader::UploadElementReader;
use net_base_s4::upload_progress::UploadProgress;

/// The buffer that a read fills. It is shared, so that a reader can finish later.
pub type SharedBuffer = Rc<RefCell<Vec<u8>>>;

/// The part of a [`SharedBuffer`] that a read fills: the bytes from the start of
/// the buffer up to `total`, of which `consumed` are filled.
struct ReadView {
    buffer: SharedBuffer,
    total: usize,
    consumed: usize,
}

impl ReadView {
    fn remaining(&self) -> usize {
        self.total.saturating_sub(self.consumed)
    }
}

/// The state of a stream. The callbacks of the readers hold a `Weak` of it.
struct Core {
    this: Weak<RefCell<Core>>,
    element_readers: Vec<Box<dyn UploadElementReader>>,
    /// Index of the current upload element, the element being read.
    element_index: usize,
    /// Set to the error if a read fails, otherwise `OK`.
    read_error: Error,
    identifier: i64,
    /// The total size, known once the stream is initialized.
    total_size: u64,
    /// The number of bytes read so far.
    current_position: u64,
    initialized_successfully: bool,
    is_eof: bool,
    /// The callback of a pending `init` or `read`.
    callback: Option<CompletionOnceCallback>,
    /// The buffer of the read in progress.
    read_view: Option<ReadView>,
    /// Changed by every reset. A completion from an earlier generation does nothing.
    generation: u64,
}

/// `net::ElementsUploadDataStream`: a non-chunked upload of one or more upload elements.
pub struct ElementsUploadDataStream {
    core: Rc<RefCell<Core>>,
}

impl ElementsUploadDataStream {
    /// Creates a stream over `element_readers`, with `identifier` as its identifier.
    pub fn new(element_readers: Vec<Box<dyn UploadElementReader>>, identifier: i64) -> Self {
        let core = Rc::new_cyclic(|this| {
            RefCell::new(Core {
                this: this.clone(),
                element_readers,
                element_index: 0,
                read_error: OK,
                identifier,
                total_size: 0,
                current_position: 0,
                initialized_successfully: false,
                is_eof: false,
                callback: None,
                read_view: None,
                generation: 0,
            })
        });
        Self { core }
    }

    /// Creates a stream with a single reader. The identifier is 0, which means that it is unspecified.
    pub fn create_with_reader(reader: Box<dyn UploadElementReader>) -> Self {
        Self::new(vec![reader], 0)
    }

    /// The identifier of the stream.
    pub fn identifier(&self) -> i64 {
        self.core.borrow().identifier
    }

    /// Whether every reader of the stream is entirely in memory.
    pub fn is_in_memory(&self) -> bool {
        self.core
            .borrow()
            .element_readers
            .iter()
            .all(|reader| reader.is_in_memory())
    }

    /// The total size of the upload. It is known once the stream is initialized.
    pub fn size(&self) -> u64 {
        self.core.borrow().total_size
    }

    /// The number of bytes read so far.
    pub fn position(&self) -> u64 {
        self.core.borrow().current_position
    }

    /// Whether the end of the stream has been reached.
    pub fn is_eof(&self) -> bool {
        self.core.borrow().is_eof
    }

    /// The readers of the stream, for the duration of `f`.
    pub fn with_element_readers<R>(
        &self,
        f: impl FnOnce(&[Box<dyn UploadElementReader>]) -> R,
    ) -> R {
        f(&self.core.borrow().element_readers)
    }

    /// The progress of the upload. While initialization or rewinding is in
    /// progress, this is empty.
    pub fn upload_progress(&self) -> UploadProgress {
        let core = self.core.borrow();
        if !core.initialized_successfully {
            return UploadProgress::new();
        }
        UploadProgress::from_position_and_size(core.current_position, core.total_size)
    }

    /// Initializes the stream. Calling it again resets the stream first, which
    /// drops a pending `init` or `read` without running its callback.
    ///
    /// Returns `OK`, an error, or `ERR_IO_PENDING`, and then `callback` runs with
    /// the result.
    pub fn init(&mut self, callback: Option<CompletionOnceCallback>) -> Error {
        let rc = Rc::clone(&self.core);
        let (dropped, result, to_run) = {
            let mut core = rc.borrow_mut();
            let dropped = core.reset();
            let result = core.init_elements(0);
            if result == ERR_IO_PENDING {
                core.callback = callback;
                (dropped, result, None)
            } else {
                // The result is returned at once, so `callback` is not run.
                let to_run = core.on_init_completed(result);
                (dropped, result, to_run)
            }
        };
        // The dropped callback may hold a reference to this stream: it is
        // dropped outside the borrow.
        drop(dropped);
        if let Some(callback) = to_run {
            callback(result);
        }
        result
    }

    /// Reads into `buf`, at most `buf_len` bytes. `callback` is kept if the
    /// result is `ERR_IO_PENDING`, and it then runs with the result.
    pub fn read(
        &mut self,
        buf: &SharedBuffer,
        buf_len: usize,
        callback: Option<CompletionOnceCallback>,
    ) -> Error {
        let rc = Rc::clone(&self.core);
        let (result, to_run) = {
            let mut core = rc.borrow_mut();
            let mut result = 0;
            if !core.is_eof {
                result = core.read_internal(buf, buf_len);
            }
            if result == ERR_IO_PENDING {
                core.callback = callback;
                return ERR_IO_PENDING;
            }
            let to_run = core.on_read_completed(result);
            (result, to_run)
        };
        if let Some(callback) = to_run {
            callback(result);
        }
        result
    }

    /// Resets the stream, so that it can be initialized again. A pending `init`
    /// or `read` is dropped.
    pub fn reset(&mut self) {
        let dropped = self.core.borrow_mut().reset();
        drop(dropped);
    }
}

/// Runs the completion of the initialization of the reader at `index`, if the
/// stream has not been reset since the reader was started.
fn on_init_element_completed(rc: &Rc<RefCell<Core>>, generation: u64, index: usize, result: Error) {
    let to_run = {
        let mut core = rc.borrow_mut();
        if core.generation != generation {
            return;
        }
        debug_assert_ne!(ERR_IO_PENDING, result);
        let mut result = result;
        // Starts the readers after the one that completed.
        if result == OK {
            result = core.init_elements(index + 1);
        }
        if result == ERR_IO_PENDING {
            None
        } else {
            core.on_init_completed(result).map(|cb| (cb, result))
        }
    };
    if let Some((callback, result)) = to_run {
        callback(result);
    }
}

/// Runs the completion of the read of the reader at the current index, if the
/// stream has not been reset since that read started.
fn on_read_element_completed(rc: &Rc<RefCell<Core>>, generation: u64, result: Error) {
    let to_run = {
        let mut core = rc.borrow_mut();
        if core.generation != generation {
            return;
        }
        core.process_read_result(result);
        let result = core.read_elements();
        if result == ERR_IO_PENDING {
            None
        } else {
            core.on_read_completed(result).map(|cb| (cb, result))
        }
    };
    if let Some((callback, result)) = to_run {
        callback(result);
    }
}

impl Core {
    /// `ResetInternal` and the reset of the base class. Returns the callback that
    /// was pending, which the caller drops outside the borrow.
    fn reset(&mut self) -> Option<CompletionOnceCallback> {
        self.current_position = 0;
        self.initialized_successfully = false;
        self.is_eof = false;
        self.total_size = 0;
        let dropped = self.callback.take();
        self.generation = self.generation.wrapping_add(1);
        self.read_error = OK;
        self.element_index = 0;
        self.read_view = None;
        dropped
    }

    /// Runs `Init()` on every reader from `start_index`. Returns `OK`, an
    /// error, or `ERR_IO_PENDING`. The size is set when every reader is ready.
    fn init_elements(&mut self, start_index: usize) -> Error {
        let this = self.this.clone();
        let generation = self.generation;
        for (index, reader) in self
            .element_readers
            .iter_mut()
            .enumerate()
            .skip(start_index)
        {
            // When the result is `ERR_IO_PENDING`, the next reader is started by
            // `on_init_element_completed` with `index + 1`.
            let weak = this.clone();
            let callback: CompletionOnceCallback = Box::new(move |result| {
                if let Some(rc) = weak.upgrade() {
                    on_init_element_completed(&rc, generation, index, result);
                }
            });
            let result = reader.init(callback);
            debug_assert!(result != ERR_IO_PENDING || !reader.is_in_memory());
            debug_assert!(result <= OK);
            if result != OK {
                return result;
            }
        }

        let mut total: Option<u64> = Some(0);
        for reader in &self.element_readers {
            total = total.and_then(|sum| sum.checked_add(reader.get_content_length()));
        }
        let Some(total) = total else {
            return ERR_FILE_TOO_BIG;
        };
        self.total_size = total;
        OK
    }

    /// `OnInitCompleted` of the base class: records the result and returns the
    /// pending callback, which the caller runs outside the borrow.
    fn on_init_completed(&mut self, result: Error) -> Option<CompletionOnceCallback> {
        debug_assert_ne!(ERR_IO_PENDING, result);
        debug_assert!(!self.initialized_successfully);
        debug_assert_eq!(0, self.current_position);
        debug_assert!(!self.is_eof);
        if result == OK {
            self.initialized_successfully = true;
            if self.total_size == 0 {
                self.is_eof = true;
            }
        }
        self.callback.take()
    }

    /// `OnReadCompleted` of the base class: records the result and returns the
    /// pending callback, which the caller runs outside the borrow.
    fn on_read_completed(&mut self, result: Error) -> Option<CompletionOnceCallback> {
        debug_assert!(self.initialized_successfully);
        debug_assert_ne!(ERR_IO_PENDING, result);
        self.read_view = None;
        if let Ok(read) = u64::try_from(result) {
            if read > 0 {
                self.current_position = self.current_position.saturating_add(read);
                if self.current_position == self.total_size {
                    self.is_eof = true;
                }
            }
        }
        self.callback.take()
    }

    /// `ReadInternal`: starts a read of up to `buf_len` bytes into `buf`.
    fn read_internal(&mut self, buf: &SharedBuffer, buf_len: usize) -> Error {
        debug_assert!(buf_len > 0);
        let total = buf_len.min(buf.borrow().len());
        self.read_view = Some(ReadView {
            buffer: Rc::clone(buf),
            total,
            consumed: 0,
        });
        self.read_elements()
    }

    /// `ReadElements`: reads from the readers in order. Returns the bytes read,
    /// an error, or `ERR_IO_PENDING`.
    fn read_elements(&mut self) -> Error {
        let this = self.this.clone();
        let generation = self.generation;
        while self.read_error == OK && self.element_index < self.element_readers.len() {
            let index = self.element_index;
            let Some(reader) = self.element_readers.get_mut(index) else {
                break;
            };
            if reader.bytes_remaining() == 0 {
                self.element_index += 1;
                continue;
            }
            let Some(view) = self.read_view.as_ref() else {
                break;
            };
            if view.remaining() == 0 {
                break;
            }
            let buffer = Rc::clone(&view.buffer);
            let (start, end) = (view.consumed, view.total);
            let weak = this.clone();
            let callback: CompletionOnceCallback = Box::new(move |result| {
                if let Some(rc) = weak.upgrade() {
                    on_read_element_completed(&rc, generation, result);
                }
            });
            let result = {
                let mut bytes = buffer.borrow_mut();
                match bytes.get_mut(start..end) {
                    Some(slice) => reader.read(slice, callback),
                    None => ERR_FAILED,
                }
            };
            if result == ERR_IO_PENDING {
                return ERR_IO_PENDING;
            }
            self.process_read_result(result);
        }

        let consumed = self.read_view.as_ref().map_or(0, |view| view.consumed);
        if consumed > 0 {
            return Error::try_from(consumed).unwrap_or(Error::MAX);
        }
        self.read_error
    }

    /// `ProcessReadResult`: on success, moves the view past the bytes read. On
    /// failure, records the error, and later reads return it.
    fn process_read_result(&mut self, result: Error) {
        debug_assert_ne!(ERR_IO_PENDING, result);
        debug_assert_eq!(OK, self.read_error);
        if result >= OK {
            if let Some(view) = self.read_view.as_mut() {
                let bytes = usize::try_from(result).unwrap_or(0);
                view.consumed = view.consumed.saturating_add(bytes).min(view.total);
            }
        } else {
            self.read_error = result;
        }
    }
}
