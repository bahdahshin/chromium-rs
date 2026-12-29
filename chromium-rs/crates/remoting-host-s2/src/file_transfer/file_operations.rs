// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/file_transfer/file_operations.h`.
//!
//! The C++ `base::FilePath` is `std::path::Path`.

use std::path::Path;

use remoting_base_s2::protocol::file_transfer_helpers::FileTransferResult;

/// `FileOperations::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The reader or writer has been newly created. No file is open yet.
    Created = 0,
    /// The file has been opened. `write_chunk()`, `read_chunk()` and `close()`
    /// can be called.
    Ready = 1,
    /// A file operation is being processed. `write_chunk()`, `read_chunk()` and
    /// `close()` cannot be called until the state is `Ready` again.
    Busy = 2,
    /// EOF has been reached (when reading), or `close()` has succeeded (when
    /// writing).
    Complete = 3,
    /// An error has occurred.
    Failed = 4,
}

/// `FileOperations::Reader::OpenCallback`.
pub type OpenCallback = Box<dyn FnOnce(FileTransferResult<()>)>;

/// `FileOperations::Reader::ReadCallback`. On success the result holds the read
/// data, or an empty vector on EOF.
pub type ReadCallback = Box<dyn FnOnce(FileTransferResult<Vec<u8>>)>;

/// `FileOperations::Writer::Callback`.
pub type WriterCallback = Box<dyn FnOnce(FileTransferResult<()>)>;

/// `FileOperations::Reader`: reads a file.
///
/// Once destroyed, no further callbacks are invoked.
pub trait Reader {
    /// Prompts the user to select a file and opens it for reading.
    fn open(&mut self, callback: OpenCallback);

    /// Reads a chunk of at most `size` bytes. The reader attempts to read as
    /// much as requested, but may return less.
    ///
    /// Once EOF is reached, the state becomes `Complete`, and no more
    /// operations may be performed.
    fn read_chunk(&mut self, size: usize, callback: ReadCallback);

    /// The name of the file.
    fn filename(&self) -> &Path;

    /// The size of the file in bytes.
    fn size(&self) -> u64;

    /// The state of the reader.
    fn state(&self) -> State;
}

/// `FileOperations::Writer`: writes a file.
///
/// Destroying the writer before the file is completely written and closed
/// deletes the partial file. If the writer is destroyed after `close()` but
/// before its callback runs, the file may be complete or deleted. No further
/// callbacks run once the object is destroyed.
pub trait Writer {
    /// Starts writing a new file to the default location. A temporary file is
    /// created at that location, and is renamed when writing is complete.
    fn open(&mut self, filename: &Path, callback: WriterCallback);

    /// Writes a chunk to the file. Chunks cannot be queued: the caller waits
    /// until the callback runs before calling `write_chunk()` again or
    /// `close()`.
    fn write_chunk(&mut self, data: Vec<u8>, callback: WriterCallback);

    /// Closes the file, flushing data still in the OS buffer, and moves the file
    /// to its final location.
    fn close(&mut self, callback: WriterCallback);

    /// The state of the writer.
    fn state(&self) -> State;
}

/// Interface for reading and writing file transfers.
pub trait FileOperations {
    /// Creates a reader for reading files. Returns `None` if reading is not
    /// supported by this implementation.
    fn create_reader(&mut self) -> Option<Box<dyn Reader>>;

    /// Creates a writer for writing files. Returns `None` if writing is not
    /// supported by this implementation.
    fn create_writer(&mut self) -> Option<Box<dyn Writer>>;
}
