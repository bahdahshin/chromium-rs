// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/output_file.{h,cc}`.
//!
//! `base::File` is a trait here, [`FileIo`], that the caller supplies. It has
//! the four calls that the C++ class makes.

use chrome_services_s1::sharing::nearby::platform::{ByteArray, Exception};

/// The calls that the class makes on `base::File`.
pub trait FileIo {
    /// `IsValid()`.
    fn is_valid(&self) -> bool;
    /// `WriteAtCurrentPosAndCheck(span)`: writes all the bytes, at the current
    /// position of the file. Returns false when not all of them were written.
    fn write_at_current_pos_and_check(&mut self, data: &[u8]) -> bool;
    /// `Flush()`. Returns false on failure.
    fn flush(&mut self) -> bool;
    /// `Close()`.
    fn close(&mut self);
}

/// `nearby::chrome::OutputFile`.
#[derive(Debug)]
pub struct OutputFile<F: FileIo> {
    /// `file_`.
    file: F,
}

impl<F: FileIo> OutputFile<F> {
    /// `OutputFile(base::File file)`.
    pub fn new(file: F) -> Self {
        Self { file }
    }

    /// `Write(data)`.
    pub fn write(&mut self, data: &ByteArray) -> Exception {
        if !self.file.is_valid() {
            return Exception::Io;
        }
        if !self.file.write_at_current_pos_and_check(data) {
            return Exception::Io;
        }
        Exception::Success
    }

    /// `SetLastModifiedTime()`. Not supported in Chromium Nearby. The C++ code
    /// calls NOTIMPLEMENTED() and does nothing else, and so does this method.
    pub fn set_last_modified_time(&mut self) {}

    /// `Flush()`.
    pub fn flush(&mut self) -> Exception {
        if !self.file.is_valid() {
            return Exception::Io;
        }
        if !self.file.flush() {
            return Exception::Io;
        }
        Exception::Success
    }

    /// `Close()`. The file is closed, and it is not valid after this.
    pub fn close(&mut self) -> Exception {
        if !self.file.is_valid() {
            return Exception::Io;
        }
        self.file.close();
        Exception::Success
    }

    /// The file, for the caller.
    pub fn file(&self) -> &F {
        &self.file
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file that records what is written.
    #[derive(Debug, Default)]
    struct FakeFile {
        valid: bool,
        write_ok: bool,
        flush_ok: bool,
        written: Vec<u8>,
        closed: bool,
    }

    impl FileIo for FakeFile {
        fn is_valid(&self) -> bool {
            self.valid && !self.closed
        }
        fn write_at_current_pos_and_check(&mut self, data: &[u8]) -> bool {
            if self.write_ok {
                self.written.extend_from_slice(data);
            }
            self.write_ok
        }
        fn flush(&mut self) -> bool {
            self.flush_ok
        }
        fn close(&mut self) {
            self.closed = true;
        }
    }

    fn file(valid: bool, write_ok: bool, flush_ok: bool) -> FakeFile {
        FakeFile {
            valid,
            write_ok,
            flush_ok,
            ..FakeFile::default()
        }
    }

    #[test]
    fn write_appends_the_data() {
        let mut output = OutputFile::new(file(true, true, true));
        assert_eq!(output.write(&vec![1, 2, 3]), Exception::Success);
        assert_eq!(output.file().written, vec![1, 2, 3]);
    }

    #[test]
    fn write_fails_on_an_invalid_file() {
        let mut output = OutputFile::new(file(false, true, true));
        assert_eq!(output.write(&vec![1]), Exception::Io);
        assert!(output.file().written.is_empty());
    }

    #[test]
    fn write_fails_when_the_file_does_not_take_all_bytes() {
        let mut output = OutputFile::new(file(true, false, true));
        assert_eq!(output.write(&vec![1]), Exception::Io);
    }

    #[test]
    fn flush_reports_the_result() {
        let mut ok = OutputFile::new(file(true, true, true));
        assert_eq!(ok.flush(), Exception::Success);
        let mut failed = OutputFile::new(file(true, true, false));
        assert_eq!(failed.flush(), Exception::Io);
        let mut invalid = OutputFile::new(file(false, true, true));
        assert_eq!(invalid.flush(), Exception::Io);
    }

    #[test]
    fn close_closes_a_valid_file_only_once() {
        let mut output = OutputFile::new(file(true, true, true));
        assert_eq!(output.close(), Exception::Success);
        assert!(output.file().closed);
        // The file is not valid after closing, so a second close fails.
        assert_eq!(output.close(), Exception::Io);
        assert_eq!(output.write(&vec![1]), Exception::Io);
    }

    #[test]
    fn set_last_modified_time_changes_nothing() {
        let mut output = OutputFile::new(file(true, true, true));
        output.set_last_modified_time();
        assert!(output.file().written.is_empty());
        assert!(!output.file().closed);
    }
}
