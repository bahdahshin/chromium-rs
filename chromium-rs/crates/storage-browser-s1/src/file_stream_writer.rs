// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/file_system/file_stream_writer.h`: the interface of
//! a writer to a file-like object.
//!
//! `FileStreamWriter::CreateForLocalFile` is declared in the header, but its
//! definition is in `file_stream_writer.cc`, which is not in the source tree. It
//! is not ported here. The implementations of this trait are made by the callers.

use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::IOBuffer;

/// `FlushMode`: whether a flush is in the middle of a file or at its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlushMode {
    /// A flush in the middle of the file.
    Default,
    /// The flush at the end of the file, the equivalent of close. Some writers
    /// upload their data in this flush only.
    EndOfFile,
}

/// `FileStreamWriter::OpenOrCreate`: how the file of a local writer is opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenOrCreate {
    /// The file must exist.
    OpenExistingFile,
    /// The file must not exist, and is created.
    CreateNewFile,
    /// The file is created, and replaces an existing one.
    CreateNewFileAlways,
}

/// `FileStreamWriter`: a generic interface for writing to a file-like object.
///
/// Dropping the writer closes the file. If an operation is in flight, it is
/// cancelled, and its callback is not called.
pub trait FileStreamWriter {
    /// `Write(buf, buf_len, callback)`: writes up to `buf_len` bytes of `buf` at
    /// the current position. Partial writes are allowed. Returns the number of
    /// bytes written if the write completed synchronously, an error code if it
    /// could not be done, or `ERR_IO_PENDING`. In the last case `callback` runs
    /// when the write completes.
    ///
    /// After the last write, `flush(FlushMode::EndOfFile)` must be called if the
    /// file system was mounted with `FlushOnCompletion`.
    ///
    /// Errors: `ERR_FILE_NOT_FOUND` if the target file is not found,
    /// `ERR_ACCESS_DENIED` if it is a directory or cannot be written, and
    /// `ERR_FILE_NO_SPACE` if the write is over the quota or the disk is full.
    ///
    /// It is invalid to call this while another operation is in flight.
    fn write(&mut self, buf: &dyn IOBuffer, buf_len: i32, callback: CompletionOnceCallback) -> i32;

    /// `Cancel(callback)`: cancels the operation in flight. Returns `OK` if the
    /// cancel finished synchronously, an error code if it could not be done,
    /// `ERR_UNEXPECTED` if there is no operation in flight, or `ERR_IO_PENDING`
    /// with `callback` run when the cancel completes. The callback of the
    /// operation in flight is not called.
    fn cancel(&mut self, callback: CompletionOnceCallback) -> i32;

    /// `Flush(flush_mode, callback)`: flushes the data written so far. The mode
    /// exists for writers that upload at the end only. Returns `OK` if the flush
    /// finished synchronously, an error code if it could not be done, or
    /// `ERR_IO_PENDING` with `callback` run when it completes.
    ///
    /// It is invalid to call this while another operation is in flight.
    fn flush(&mut self, flush_mode: FlushMode, callback: CompletionOnceCallback) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flush_modes_differ() {
        assert_ne!(FlushMode::Default, FlushMode::EndOfFile);
        assert_ne!(OpenOrCreate::OpenExistingFile, OpenOrCreate::CreateNewFile);
    }
}
