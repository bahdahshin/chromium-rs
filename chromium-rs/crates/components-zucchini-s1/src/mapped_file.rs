// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/mapped_file.{h,cc}`.
//!
//! The C++ maps files to memory with `base::MemoryMappedFile`. This port has no
//! memory mapping in `std`, so it reads the whole file into a `Vec<u8>`.
//!
//! `MappedFileWriter` therefore keeps its region in memory, and writes it to
//! the file when it is dropped, unless the file is to be deleted. A reader of
//! the file must wait until the writer is dropped. The C++ writes through the
//! mapping, so those writes are visible at once.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use components_signin_s1::buffer_view::{ConstBufferView, MutableBufferView};

/// Maps a file to memory for reading. Also validates the file. Errors are
/// available via `has_error()` and `error()`.
#[derive(Debug)]
pub struct MappedFileReader {
    error: String,
    buffer: Vec<u8>,
}

impl MappedFileReader {
    /// Reads `file` into memory. `None` stands for a `base::File` that is not
    /// valid.
    pub fn new(file: Option<File>) -> Self {
        let mut reader = MappedFileReader {
            error: String::new(),
            buffer: Vec::new(),
        };
        let Some(mut file) = file else {
            reader.error = "Invalid file.".to_string();
            return reader; // The buffer is empty, and therefore invalid.
        };
        if file.read_to_end(&mut reader.buffer).is_err() {
            reader.buffer.clear();
            reader.error = "Can't map file to memory.".to_string();
        }
        reader
    }

    /// The bytes of the file.
    pub fn region(&self) -> ConstBufferView<'_> {
        ConstBufferView::new(&self.buffer)
    }

    /// Whether an error happened. In C++ this is also true when the mapping is
    /// invalid, but an invalid mapping always comes with an error message.
    pub fn has_error(&self) -> bool {
        !self.error.is_empty()
    }

    /// The error message, or an empty string.
    pub fn error(&self) -> &str {
        &self.error
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OnCloseDeleteBehavior {
    Keep,
    ManualDeleteOnClose,
}

/// Maps a file to memory for writing. Errors are available via `has_error()`
/// and `error()`.
#[derive(Debug)]
pub struct MappedFileWriter {
    error: String,
    file_path: PathBuf,
    // `None` if the file was not valid, or its size could not be set.
    file_handle: Option<File>,
    buffer: Vec<u8>,
    delete_behavior: OnCloseDeleteBehavior,
}

impl MappedFileWriter {
    /// Maps `file` for writing, with `length` bytes. `file_path` is used to
    /// delete the file on drop, and can be empty if no deletion is needed.
    /// `None` stands for a `base::File` that is not valid.
    pub fn new(file_path: &Path, file: Option<File>, length: usize) -> Self {
        let mut writer = MappedFileWriter {
            error: String::new(),
            file_path: file_path.to_path_buf(),
            file_handle: None,
            buffer: Vec::new(),
            delete_behavior: OnCloseDeleteBehavior::ManualDeleteOnClose,
        };
        let Some(mut file) = file else {
            writer.error = "Invalid file.".to_string();
            return writer; // The buffer is empty, and therefore invalid.
        };
        // Like the C++ READ_WRITE_EXTEND mapping, the file is extended to
        // `length` bytes, but never shortened. The region shows the bytes that
        // the file already has.
        let Ok(current_len) = file.metadata().map(|m| m.len()) else {
            writer.error = "Can't map file to memory.".to_string();
            return writer;
        };
        if current_len < length as u64 && file.set_len(length as u64).is_err() {
            writer.error = "Can't map file to memory.".to_string();
            return writer;
        }
        let mut buffer = vec![0; length];
        let kept = usize::try_from(current_len)
            .unwrap_or(usize::MAX)
            .min(length);
        let read = match buffer.get_mut(..kept) {
            Some(head) => file
                .seek(SeekFrom::Start(0))
                .and_then(|_| file.read_exact(head)),
            None => Ok(()),
        };
        if read.is_err() {
            writer.error = "Can't map file to memory.".to_string();
            return writer;
        }
        writer.buffer = buffer;
        writer.file_handle = Some(file);
        writer
    }

    /// The bytes to write.
    pub fn region(&mut self) -> MutableBufferView<'_> {
        MutableBufferView::new(&mut self.buffer)
    }

    /// Whether an error happened.
    pub fn has_error(&self) -> bool {
        !self.error.is_empty() || self.file_handle.is_none()
    }

    /// The error message, or an empty string.
    pub fn error(&self) -> &str {
        &self.error
    }

    /// Marks the file as not to be deleted on drop. Returns true. The C++ can
    /// fail here only on Windows.
    pub fn keep(&mut self) -> bool {
        self.delete_behavior = OnCloseDeleteBehavior::Keep;
        true
    }

    // Writes the region to the file, from the start.
    fn flush(&mut self) -> bool {
        let Some(file) = self.file_handle.as_mut() else {
            return false;
        };
        let result = file
            .seek(SeekFrom::Start(0))
            .and_then(|_| file.write_all(&self.buffer));
        result.is_ok()
    }
}

impl Drop for MappedFileWriter {
    fn drop(&mut self) {
        if !self.has_error()
            && self.delete_behavior == OnCloseDeleteBehavior::ManualDeleteOnClose
            && !self.file_path.as_os_str().is_empty()
        {
            // Close the handle first, so that the file can be deleted.
            self.file_handle = None;
            if std::fs::remove_file(&self.file_path).is_err() {
                self.error = "Failed to delete file.".to_string();
            }
            return;
        }
        if !self.has_error() {
            // The region is kept: write it out.
            if !self.flush() {
                self.error = "Can't map file to memory.".to_string();
            }
        }
    }
}

#[cfg(test)]
mod tests;
