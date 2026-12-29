// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/input_file.{h,cc}`.
//!
//! `base::File` is an `Option<std::fs::File>` here: `None` is an invalid file.

use std::fs::File;
use std::io::Read;
use std::time::SystemTime;

use super::{ByteArray, Exception};

/// `nearby::chrome::InputFile`.
#[derive(Debug)]
pub struct InputFile {
    /// `file_`: `None` when the file is invalid.
    file: Option<File>,
}

impl InputFile {
    /// `InputFile(file)`.
    pub fn new(file: Option<File>) -> Self {
        Self { file }
    }

    /// `GetFilePath()`: file paths are not supported, so this is always empty.
    pub fn get_file_path(&self) -> String {
        String::new()
    }

    /// `GetTotalSize()`: the length of the file, or -1 if the file is invalid or
    /// its length cannot be read.
    pub fn get_total_size(&self) -> i64 {
        let Some(file) = &self.file else {
            return -1;
        };
        file.metadata()
            .ok()
            .and_then(|metadata| i64::try_from(metadata.len()).ok())
            .unwrap_or(-1)
    }

    /// `GetLastModifiedTime()`. Not supported in Chromium Nearby, where the C++
    /// logs NOTIMPLEMENTED and returns the current time. This port does the
    /// same, without the log.
    pub fn get_last_modified_time(&self) -> SystemTime {
        SystemTime::now()
    }

    /// `Read(size)`: reads up to `size` bytes at the current position. Fails if
    /// the file is invalid or the read fails, or if more bytes were read than
    /// the file's total size. A negative `size` fails. The buffer is at most the
    /// file's length, so `size` does not decide how much memory is used.
    pub fn read(&mut self, size: i64) -> Result<ByteArray, Exception> {
        let total_size = self.get_total_size();
        let Some(file) = self.file.as_mut() else {
            return Err(Exception::Io);
        };
        if size == 0 {
            return Ok(ByteArray::new());
        }
        let wanted = usize::try_from(size).map_err(|_| Exception::Io)?;
        let capacity = usize::try_from(total_size).unwrap_or(0).min(wanted);
        let mut buf = vec![0u8; capacity];
        let bytes_read = file.read(&mut buf).map_err(|_| Exception::Io)?;
        let bytes_read_i64 = i64::try_from(bytes_read).map_err(|_| Exception::Io)?;
        if bytes_read_i64 > total_size {
            return Err(Exception::Io);
        }
        buf.truncate(bytes_read);
        Ok(buf)
    }

    /// `Close()`: closes the file. Fails if it was not valid.
    pub fn close(&mut self) -> Exception {
        match self.file.take() {
            None => Exception::Io,
            Some(file) => {
                drop(file);
                Exception::Success
            }
        }
    }

    /// `ExtractUnderlyingFile()`: takes the file out. The result is `None` if
    /// the file was not valid. The InputFile is left invalid.
    pub fn extract_underlying_file(&mut self) -> Option<File> {
        self.file.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    const CHUNK_SIZE: i64 = 1024 * 64;
    const TEST_DATA_SIZE: usize = 1024 * 1000;

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    /// A temporary directory, removed on drop.
    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "chrome-services-s1-input-file-{}-{counter}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("create test dir");
            Self(path)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Writes `size` bytes of 'a' and opens the file for reading and writing.
    fn create_valid_input_file(dir: &TestDir, size: usize) -> (InputFile, String) {
        let expected_data = "a".repeat(size);
        let path = dir.0.join("InputFileTest");
        std::fs::File::create(&path)
            .and_then(|mut file| file.write_all(expected_data.as_bytes()))
            .expect("write test file");
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .expect("open test file");
        (InputFile::new(Some(file)), expected_data)
    }

    fn verify_read(input_file: &mut InputFile, expected_data: &str, chunk_size: i64) {
        let mut file_data = Vec::new();
        loop {
            let byte_array = input_file.read(chunk_size).expect("read");
            if byte_array.is_empty() {
                break;
            }
            file_data.extend_from_slice(&byte_array);
        }
        assert_eq!(expected_data.as_bytes(), file_data.as_slice());
    }

    #[test]
    fn test_get_total_size_valid() {
        let dir = TestDir::new();
        let (input_file, _) = create_valid_input_file(&dir, TEST_DATA_SIZE);
        assert_eq!(input_file.get_total_size(), TEST_DATA_SIZE as i64);
    }

    #[test]
    fn test_get_total_size_invalid() {
        let input_file = InputFile::new(None);
        assert_eq!(input_file.get_total_size(), -1);
    }

    #[test]
    fn test_read_valid() {
        let dir = TestDir::new();
        let (mut input_file, expected) = create_valid_input_file(&dir, TEST_DATA_SIZE);
        verify_read(&mut input_file, &expected, CHUNK_SIZE);
    }

    #[test]
    fn test_read_valid_chunk_larger_than_file_size() {
        let dir = TestDir::new();
        let (mut input_file, expected) = create_valid_input_file(&dir, TEST_DATA_SIZE);
        verify_read(&mut input_file, &expected, (TEST_DATA_SIZE * 2) as i64);
    }

    #[test]
    fn test_read_valid_large_file_size() {
        let dir = TestDir::new();
        let (mut input_file, expected) = create_valid_input_file(&dir, TEST_DATA_SIZE * 100);
        verify_read(&mut input_file, &expected, CHUNK_SIZE);
    }

    #[test]
    fn test_read_invalid() {
        let mut input_file = InputFile::new(None);
        assert_eq!(input_file.read(CHUNK_SIZE), Err(Exception::Io));
    }

    #[test]
    fn test_read_negative_size_fails() {
        let dir = TestDir::new();
        let (mut input_file, _) = create_valid_input_file(&dir, 16);
        assert_eq!(input_file.read(-1), Err(Exception::Io));
    }

    #[test]
    fn test_close_valid() {
        let dir = TestDir::new();
        let (mut input_file, _) = create_valid_input_file(&dir, TEST_DATA_SIZE);
        assert_eq!(input_file.close(), Exception::Success);
    }

    #[test]
    fn test_close_invalid() {
        let mut input_file = InputFile::new(None);
        assert_eq!(input_file.close(), Exception::Io);
    }

    #[test]
    fn test_extract_underlying_file_valid() {
        let dir = TestDir::new();
        let (mut input_file, _) = create_valid_input_file(&dir, TEST_DATA_SIZE);
        let Some(file) = input_file.extract_underlying_file() else {
            panic!("file should be valid");
        };
        assert_eq!(
            file.metadata().map(|m| m.len()).ok(),
            Some(TEST_DATA_SIZE as u64)
        );
    }

    #[test]
    fn test_extract_underlying_file_invalid() {
        let mut input_file = InputFile::new(None);
        assert!(input_file.extract_underlying_file().is_none());
    }
}
