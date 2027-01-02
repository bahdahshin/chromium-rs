// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::ScopedFileWriter`: writes a file and remembers whether all writes
//! succeeded.

use std::fs::File;
use std::io::Write;
use std::path::Path;

/// Creates (or truncates) a file and writes to it. `valid` becomes false at the
/// first failed operation, and later writes are skipped.
pub struct ScopedFileWriter {
    valid: bool,
    file: Option<File>,
}

impl ScopedFileWriter {
    /// Opens `path` for writing, creating it or truncating it. Check `valid`
    /// to see whether that worked.
    pub fn new(path: &Path) -> Self {
        match File::create(path) {
            Ok(file) => Self {
                valid: true,
                file: Some(file),
            },
            Err(_) => Self {
                valid: false,
                file: None,
            },
        }
    }

    /// Returns true if the last operation was successful.
    pub fn valid(&self) -> bool {
        self.valid
    }

    /// Writes `data`, unless a previous operation already failed. Empty data is
    /// not written and does not change `valid`.
    pub fn write(&mut self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        if !self.valid {
            return;
        }
        let written = match self.file.as_mut() {
            Some(file) => file.write_all(data).is_ok(),
            None => false,
        };
        if !written {
            self.valid = false;
        }
    }

    /// Closes the file and returns true if all previous operations succeeded.
    /// The close itself is not checked for errors, as in `base::File::Close`.
    pub fn close(&mut self) -> bool {
        self.file = None;
        self.valid
    }
}

impl Drop for ScopedFileWriter {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "ui_base_s5_scoped_file_writer_{}_{}",
            std::process::id(),
            name
        ))
    }

    #[test]
    fn writes_data_and_closes() {
        let path = temp_path("writes");
        let mut writer = ScopedFileWriter::new(&path);
        assert!(writer.valid());
        writer.write(b"abc");
        writer.write(&[]);
        writer.write(b"\xff\x00");
        assert!(writer.close());
        assert_eq!(fs::read(&path).unwrap_or_default(), b"abc\xff\x00".to_vec());
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn invalid_path_is_not_valid() {
        let path = temp_path("no_such_directory").join("file");
        let mut writer = ScopedFileWriter::new(&path);
        assert!(!writer.valid());
        writer.write(b"abc");
        assert!(!writer.close());
    }

    #[test]
    fn write_after_close_is_not_valid() {
        let path = temp_path("after_close");
        let mut writer = ScopedFileWriter::new(&path);
        assert!(writer.close());
        writer.write(b"x");
        assert!(!writer.valid());
        let _ = fs::remove_file(&path);
    }
}
