// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/core/common/copying_file_stream.h` and
//! `.cc`.
//!
//! The protobuf interfaces `CopyingInputStream` and `CopyingOutputStream` are
//! not ported, so the traits here have the methods that the two classes
//! implement. `base::File` is a `std::fs::File`.

use std::fs::File;
use std::io::{Read, Write};

/// `google::protobuf::io::CopyingInputStream`.
pub trait CopyingInputStream {
    /// Reads up to `buffer.len()` bytes. Returns the count, or -1 on an error.
    fn read(&mut self, buffer: &mut [u8]) -> i32;
}

/// `google::protobuf::io::CopyingOutputStream`.
pub trait CopyingOutputStream {
    /// Writes all of `buffer`. Returns false on an error.
    fn write(&mut self, buffer: &[u8]) -> bool;
}

/// Reads from a file one chunk at a time. Used with a protobuf stream adaptor.
#[derive(Debug)]
pub struct CopyingFileInputStream {
    file: File,
}

impl CopyingFileInputStream {
    /// Takes ownership of `file`.
    pub fn new(file: File) -> Self {
        Self { file }
    }
}

impl CopyingInputStream for CopyingFileInputStream {
    /// One read at the current position, which may return fewer bytes than
    /// asked. Returns -1 on an error.
    fn read(&mut self, buffer: &mut [u8]) -> i32 {
        match self.file.read(buffer) {
            Ok(count) => i32::try_from(count).unwrap_or(-1),
            Err(_) => -1,
        }
    }
}

/// Writes to a file. Used with a protobuf stream adaptor.
#[derive(Debug)]
pub struct CopyingFileOutputStream {
    file: File,
}

impl CopyingFileOutputStream {
    /// Takes ownership of `file`.
    pub fn new(file: File) -> Self {
        Self { file }
    }
}

impl CopyingOutputStream for CopyingFileOutputStream {
    /// Writes all of `buffer` at the current position. Returns false if any of
    /// it could not be written.
    fn write(&mut self, buffer: &[u8]) -> bool {
        self.file.write_all(buffer).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> (std::path::PathBuf, File) {
        let path = std::env::temp_dir().join(format!(
            "subresource-copying-{}-{}",
            std::process::id(),
            name
        ));
        let file = File::options()
            .create(true)
            .truncate(true)
            .read(true)
            .write(true)
            .open(&path);
        let file = file.unwrap_or_else(|error| panic!("cannot create test file: {error}"));
        (path, file)
    }

    #[test]
    fn writes_then_reads_back() {
        let (path, file) = temp_file("round-trip");
        let mut output = CopyingFileOutputStream::new(file);
        assert!(output.write(&[1, 2, 3]));
        assert!(output.write(&[]));
        let mut reopened = CopyingFileInputStream::new(
            File::open(&path).unwrap_or_else(|error| panic!("{error}")),
        );
        let mut buffer = [0u8; 8];
        assert_eq!(3, reopened.read(&mut buffer));
        assert_eq!([1, 2, 3], buffer[..3]);
        assert_eq!(0, reopened.read(&mut buffer));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn read_from_write_only_file_fails() {
        let (path, file) = temp_file("write-only");
        drop(file);
        let write_only = File::options()
            .write(true)
            .open(&path)
            .unwrap_or_else(|error| panic!("{error}"));
        let mut input = CopyingFileInputStream::new(write_only);
        let mut buffer = [0u8; 4];
        assert_eq!(-1, input.read(&mut buffer));
        let _ = std::fs::remove_file(path);
    }
}
