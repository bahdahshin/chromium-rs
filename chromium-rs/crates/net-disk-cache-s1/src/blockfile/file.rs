// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/blockfile/file.{h,cc}`: a simple wrapper around a
//! file that allows asynchronous operations.
//!
//! The C++ class posts the operation to a thread pool, and runs the callback on
//! the thread that queued it. Here the operation runs on the calling thread,
//! before the call returns. The callback is posted to the reply runner, which
//! the caller sets with [`File::set_reply_task_runner`]. The callback therefore
//! runs later, on that runner, as in C++. Without a reply runner, an
//! asynchronous call with a callback returns false.

use std::path::Path;
use std::rc::Rc;

use net_base_s2::net_error_list::{ERR_CACHE_READ_FAILURE, ERR_CACHE_WRITE_FAILURE};
use net_http_s4::cache_file::CacheFile;
use net_http_s4::disk_cache::FileSystem;
use net_http_s4::external::SequencedTaskRunner;

/// `base::File::FLAG_OPEN`.
pub const FLAG_OPEN: u32 = 1 << 0;
/// `base::File::FLAG_READ`.
pub const FLAG_READ: u32 = 1 << 5;
/// `base::File::FLAG_WRITE`.
pub const FLAG_WRITE: u32 = 1 << 6;

/// `FileIOCallback`: notified of the number of bytes read or written. The
/// value is negative if an error occurred.
pub trait FileIoCallback {
    /// `OnFileIOComplete`.
    fn on_file_io_complete(&self, bytes_copied: i32);
}

/// `disk_cache::File`: a file that supports asynchronous reads and writes.
pub struct File {
    /// Whether `init` was called, or the file came from a `base::File`.
    init: bool,
    /// Whether synchronous operations are allowed alongside asynchronous ones.
    mixed: bool,
    /// The file, `base_file_`. `None` before `init`.
    base_file: Option<Box<dyn CacheFile>>,
    /// Runs the callbacks of asynchronous operations.
    reply_runner: Option<Rc<dyn SequencedTaskRunner>>,
}

impl Default for File {
    /// `File()`.
    fn default() -> Self {
        Self::with_mixed_mode(false)
    }
}

impl File {
    /// `File(bool mixed_mode)`. `mixed_mode` set to true enables the regular
    /// synchronous operations for the file.
    pub fn with_mixed_mode(mixed_mode: bool) -> Self {
        Self {
            init: false,
            mixed: mixed_mode,
            base_file: None,
            reply_runner: None,
        }
    }

    /// `explicit File(base::File file)`: uses the file that is passed in, and
    /// does not open it with `init`. The object is mixed-mode.
    pub fn from_file(file: Box<dyn CacheFile>) -> Self {
        Self {
            init: true,
            mixed: true,
            base_file: Some(file),
            reply_runner: None,
        }
    }

    /// Sets the runner for the callbacks of asynchronous operations. It is the
    /// runner of the sequence that owns this object.
    pub fn set_reply_task_runner(&mut self, runner: Rc<dyn SequencedTaskRunner>) {
        self.reply_runner = Some(runner);
    }

    /// `Init(name)`: opens the file, which must already exist on disk and allow
    /// shared read and write. Returns false if it is already valid, or if the
    /// file could not be opened.
    pub fn init(&mut self, file_system: &dyn FileSystem, name: &Path) -> bool {
        if self.is_valid() {
            return false;
        }
        let flags = FLAG_OPEN | FLAG_READ | FLAG_WRITE;
        self.base_file = Some(file_system.open_file(name, flags));
        self.is_valid()
    }

    /// `init_`: true if the file was set by [`File::init`] or [`File::from_file`].
    /// C++ reads it only on Windows, so it is kept here as a query.
    pub fn is_init(&self) -> bool {
        self.init
    }

    /// `mixed_`: true if synchronous operations are allowed alongside the
    /// asynchronous ones. C++ reads it only on Windows.
    pub fn is_mixed_mode(&self) -> bool {
        self.mixed
    }

    /// `IsValid()`: true if the file was opened properly.
    pub fn is_valid(&self) -> bool {
        self.base_file.as_ref().is_some_and(|file| file.is_valid())
    }

    /// `Read(buffer, offset)`: synchronous read at `offset`. Returns true if
    /// the whole buffer was read.
    pub fn read(&mut self, buffer: &mut [u8], offset: usize) -> bool {
        if !fits_int32(buffer.len()) || !fits_int32(offset) {
            return false;
        }
        match self.base_file.as_mut() {
            Some(file) => file.read(offset as i64, buffer) == Some(buffer.len()),
            None => false,
        }
    }

    /// `Write(buffer, offset)`: synchronous write at `offset`. Returns true if
    /// the whole buffer was written.
    pub fn write(&mut self, buffer: &[u8], offset: usize) -> bool {
        if !fits_int32(buffer.len()) || !fits_int32(offset) {
            return false;
        }
        match self.base_file.as_mut() {
            Some(file) => file.write(offset as i64, buffer) == Some(buffer.len()),
            None => false,
        }
    }

    /// `Read(buffer, offset, callback, completed)`: asynchronous read. Without a
    /// callback this is the synchronous read, and `completed` is set to true.
    /// With one, `completed` is set to false, and the callback runs later with
    /// the number of bytes read, or `ERR_CACHE_READ_FAILURE`.
    pub fn read_async(
        &mut self,
        buffer: &mut [u8],
        offset: usize,
        callback: Option<Rc<dyn FileIoCallback>>,
        completed: Option<&mut bool>,
    ) -> bool {
        let Some(callback) = callback else {
            if let Some(completed) = completed {
                *completed = true;
            }
            return self.read(buffer, offset);
        };
        if !fits_int32(buffer.len()) || !fits_int32(offset) {
            return false;
        }
        let Some(runner) = self.reply_runner.clone() else {
            return false;
        };
        // The read happens now, and its reply is posted.
        let result = self.do_read(buffer, offset);
        post_callback(&runner, callback, result);
        if let Some(completed) = completed {
            *completed = false;
        }
        true
    }

    /// `Write(buffer, offset, callback, completed)`: asynchronous write. See
    /// [`File::read_async`].
    pub fn write_async(
        &mut self,
        buffer: &[u8],
        offset: usize,
        callback: Option<Rc<dyn FileIoCallback>>,
        completed: Option<&mut bool>,
    ) -> bool {
        let Some(callback) = callback else {
            if let Some(completed) = completed {
                *completed = true;
            }
            return self.write(buffer, offset);
        };
        if !fits_int32(buffer.len()) || !fits_int32(offset) {
            return false;
        }
        let Some(runner) = self.reply_runner.clone() else {
            return false;
        };
        // The write happens now, and its reply is posted.
        let result = self.do_write(buffer, offset);
        post_callback(&runner, callback, result);
        if let Some(completed) = completed {
            *completed = false;
        }
        true
    }

    /// `SetLength(length)`: truncates the file or extends it with zeros. Fails
    /// for a length above `u32::MAX`.
    pub fn set_length(&mut self, length: usize) -> bool {
        if length > u32::MAX as usize {
            return false;
        }
        match self.base_file.as_mut() {
            Some(file) => file.set_length(length as i64),
            None => false,
        }
    }

    /// `GetLength()`: the length of the file, clamped to `0..=u32::MAX`.
    pub fn get_length(&mut self) -> usize {
        let len = match self.base_file.as_mut() {
            Some(file) => file.get_length(),
            None => -1,
        };
        if len < 0 {
            return 0;
        }
        if len > i64::from(u32::MAX) {
            return u32::MAX as usize;
        }
        len as usize
    }

    /// `DoRead`: runs on the worker thread in C++. Returns the number of bytes
    /// read, or `ERR_CACHE_READ_FAILURE`.
    fn do_read(&mut self, buffer: &mut [u8], offset: usize) -> i32 {
        if self.read(buffer, offset) {
            return buffer.len() as i32;
        }
        ERR_CACHE_READ_FAILURE
    }

    /// `DoWrite`: runs on the worker thread in C++. Returns the number of bytes
    /// written, or `ERR_CACHE_WRITE_FAILURE`.
    fn do_write(&mut self, buffer: &[u8], offset: usize) -> i32 {
        if self.write(buffer, offset) {
            return buffer.len() as i32;
        }
        ERR_CACHE_WRITE_FAILURE
    }
}

/// `WaitForPendingIOForTesting`. The operations of this port finish before the
/// call returns, and their callbacks are posted to the reply runner. A test
/// must flush that runner itself. Nothing is waited for here.
pub fn wait_for_pending_io_for_testing(_num_pending_io: &mut i32) {}

/// `DropPendingIO`. The operations of this port finish before the call
/// returns, so there is nothing to drop.
pub fn drop_pending_io() {}

/// `OnOperationComplete`: runs the callback with the result.
fn post_callback(
    runner: &Rc<dyn SequencedTaskRunner>,
    callback: Rc<dyn FileIoCallback>,
    result: i32,
) {
    runner.post_task(Box::new(move || callback.on_file_io_complete(result)));
}

/// `base::IsValueInRangeForNumericType<int32_t>`.
fn fits_int32(value: usize) -> bool {
    i32::try_from(value).is_ok()
}
