// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/file_data_source.h` and `file_data_source.cc`.
//!
//! `FileDataSource` reads media bytes from a local file.
//!
//! `base::MemoryMappedFile` is not in `std`, so the whole file is read into
//! memory. A file that is empty, or that cannot be read, is invalid, as with
//! the C++ mapping (an empty mapping is rejected by `Initialize`).

use media_base_s6::data_source::{
    data_source_get_memory_usage, DataSource, DataSourceInfo, ReadCb, READ_ERROR,
};
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// `media::FileDataSource`.
#[derive(Debug, Default)]
pub struct FileDataSource {
    // `None` when the file is not valid. This is `base::MemoryMappedFile`.
    file: Option<Vec<u8>>,
    force_read_errors: bool,
    force_streaming: bool,
    bytes_read: u64,
}

impl FileDataSource {
    /// `FileDataSource()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Initialize(const base::FilePath& file_path)`. Returns false if the file
    /// cannot be opened or mapped, which includes an empty file.
    #[must_use]
    pub fn initialize_path(&mut self, file_path: &Path) -> bool {
        debug_assert!(self.file.is_none());
        match std::fs::read(file_path) {
            Ok(bytes) => self.set_mapping(bytes),
            Err(_) => false,
        }
    }

    /// `Initialize(base::File file)`. Returns false if the file cannot be read,
    /// which includes an empty file.
    #[must_use]
    pub fn initialize_file(&mut self, mut file: File) -> bool {
        debug_assert!(self.file.is_none());
        let mut bytes = Vec::new();
        match file.read_to_end(&mut bytes) {
            Ok(_) => self.set_mapping(bytes),
            Err(_) => false,
        }
    }

    fn set_mapping(&mut self, bytes: Vec<u8>) -> bool {
        // `MemoryMappedFile` rejects a zero-length map.
        if bytes.is_empty() {
            return false;
        }
        self.file = Some(bytes);
        true
    }

    /// `force_read_errors_for_testing()`.
    pub fn force_read_errors_for_testing(&mut self) {
        self.force_read_errors = true;
    }

    /// `force_streaming_for_testing()`.
    pub fn force_streaming_for_testing(&mut self) {
        self.force_streaming = true;
    }

    /// `bytes_read_for_testing()`.
    pub fn bytes_read_for_testing(&self) -> u64 {
        self.bytes_read
    }

    /// `reset_bytes_read_for_testing()`.
    pub fn reset_bytes_read_for_testing(&mut self) {
        self.bytes_read = 0;
    }

    /// The bytes of the mapped file. An invalid file has no bytes.
    fn file_bytes(&self) -> &[u8] {
        self.file.as_deref().unwrap_or(&[])
    }
}

impl DataSourceInfo for FileDataSource {
    fn get_memory_usage(&mut self) -> i64 {
        data_source_get_memory_usage(self)
    }

    /// There are no HTTP responses, so this returns false.
    fn would_taint_origin(&self) -> bool {
        false
    }

    fn is_streaming(&self) -> bool {
        self.force_streaming
    }
}

impl DataSource for FileDataSource {
    fn read(&mut self, position: i64, data: &mut [u8], read_cb: ReadCb) {
        if self.force_read_errors || self.file.is_none() {
            read_cb(READ_ERROR);
            return;
        }
        assert!(position >= 0, "CHECK_GE(position, 0)");

        // Cap the position and size within the bounds of the file.
        let file_data = self.file_bytes();
        let start = usize::try_from(position)
            .unwrap_or(usize::MAX)
            .min(file_data.len());
        let file_data_range = file_data.get(start..).unwrap_or(&[]);
        let clamped_size = data.len().min(file_data_range.len());
        for (dst, src) in data.iter_mut().zip(file_data_range) {
            *dst = *src;
        }
        self.bytes_read += clamped_size as u64;
        read_cb(i32::try_from(clamped_size).unwrap_or(i32::MAX));
    }

    fn stop(&mut self) {}

    fn abort(&mut self) {}

    /// The size is the size of the mapped file: 0 when the file is invalid.
    /// This always succeeds.
    fn get_size(&mut self) -> Option<i64> {
        Some(self.file_bytes().len() as i64)
    }

    fn set_bitrate(&mut self, _bitrate: i32) {}

    /// There are no HTTP responses, so this returns true.
    fn passed_timing_allow_origin_check(&mut self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    /// The C++ test reads `media/test/data/ten_byte_file`, which holds
    /// "0123456789" and is not in this tree. The same bytes are written to a
    /// file of the test's own.
    fn write_test_file(name: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!(
            "media-filters-s4-file-data-source-{}-{name}",
            std::process::id()
        ));
        std::fs::write(&path, b"0123456789").expect("write test file");
        path
    }

    /// Runs `read` and returns the size that the callback got.
    fn read_size(source: &mut FileDataSource, position: i64, data: &mut [u8]) -> i32 {
        let got = Rc::new(Cell::new(None));
        let got_in_cb = Rc::clone(&got);
        source.read(
            position,
            data,
            Box::new(move |size| got_in_cb.set(Some(size))),
        );
        got.get().expect("the read callback runs")
    }

    #[test]
    fn read_data() {
        let path = write_test_file("read_data");
        let mut data_source = FileDataSource::new();
        assert!(data_source.initialize_path(&path));
        assert_eq!(Some(10), data_source.get_size());

        let mut ten_bytes = [0u8; 10];
        assert_eq!(10, read_size(&mut data_source, 0, &mut ten_bytes));
        assert_eq!(b'0', ten_bytes[0]);
        assert_eq!(b'5', ten_bytes[5]);
        assert_eq!(b'9', ten_bytes[9]);

        let mut one = [0u8; 1];
        assert_eq!(1, read_size(&mut data_source, 9, &mut one));
        assert_eq!(b'9', one[0]);

        assert_eq!(0, read_size(&mut data_source, 10, &mut ten_bytes));

        // A read that is clamped to the end of the file.
        let mut five = [0u8; 10];
        assert_eq!(5, read_size(&mut data_source, 5, &mut five));
        assert_eq!(b'5', five[0]);
        assert_eq!(b'9', five[4]);
        assert_eq!(16, data_source.bytes_read_for_testing());

        data_source.stop();
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn read_past_end_is_clamped_to_zero() {
        let path = write_test_file("past_end");
        let mut data_source = FileDataSource::new();
        assert!(data_source.initialize_path(&path));
        let mut buf = [0u8; 4];
        // A position beyond the file size, and a huge position, read nothing.
        assert_eq!(0, read_size(&mut data_source, 1000, &mut buf));
        assert_eq!(0, read_size(&mut data_source, i64::MAX, &mut buf));
        assert_eq!(0, data_source.bytes_read_for_testing());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn forced_read_errors() {
        let path = write_test_file("forced_errors");
        let mut data_source = FileDataSource::new();
        assert!(data_source.initialize_path(&path));
        data_source.force_read_errors_for_testing();
        let mut buf = [0u8; 4];
        assert_eq!(READ_ERROR, read_size(&mut data_source, 0, &mut buf));
        assert_eq!(0, data_source.bytes_read_for_testing());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn invalid_source_reports_read_error_and_zero_size() {
        let mut data_source = FileDataSource::new();
        let mut buf = [0u8; 4];
        assert_eq!(READ_ERROR, read_size(&mut data_source, 0, &mut buf));
        assert_eq!(Some(0), data_source.get_size());
    }

    #[test]
    fn missing_file_does_not_initialize() {
        let mut data_source = FileDataSource::new();
        let path = std::env::temp_dir().join("media-filters-s4-no-such-file-xyz");
        assert!(!data_source.initialize_path(&path));
    }

    #[test]
    fn streaming_flag_and_origin_checks() {
        let mut data_source = FileDataSource::new();
        assert!(!data_source.is_streaming());
        data_source.force_streaming_for_testing();
        assert!(data_source.is_streaming());
        assert!(!data_source.would_taint_origin());
        assert!(data_source.passed_timing_allow_origin_check());
    }
}
