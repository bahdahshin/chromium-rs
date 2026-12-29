// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/memory_data_source.h` and `memory_data_source.cc`.
//!
//! [`MemoryDataSource`] is a data source that reads from memory. The C++ class
//! either keeps a span of the caller's bytes or owns a copy of a string. Here
//! both are a `Cow`: a borrowed slice keeps the lifetime `'a`, and an owned
//! `Vec<u8>` (see [`MemoryDataSource::from_vec`]) is `'static`.

use media_base_s6::data_source::{DataSource, DataSourceInfo, ReadCb, READ_ERROR};
use std::borrow::Cow;

/// A data source that reads from memory. See the module documentation.
#[derive(Debug)]
pub struct MemoryDataSource<'a> {
    data: Cow<'a, [u8]>,
    /// `is_stopped_`. The C++ flag is an atomic, since `Stop()` may come from
    /// another thread. The Rust trait takes `&mut self`, so a plain flag is
    /// enough.
    is_stopped: bool,
}

impl<'a> MemoryDataSource<'a> {
    /// The C++ constructor from `base::span<const uint8_t>`. The data must
    /// outlive the source.
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data: Cow::Borrowed(data),
            is_stopped: false,
        }
    }
}

impl MemoryDataSource<'static> {
    /// The C++ constructor from `std::string`, which takes ownership of the
    /// bytes. The bytes may be anything, so they are a `Vec<u8>`.
    pub fn from_vec(data: Vec<u8>) -> Self {
        Self {
            data: Cow::Owned(data),
            is_stopped: false,
        }
    }
}

impl DataSourceInfo for MemoryDataSource<'_> {
    fn get_memory_usage(&mut self) -> i64 {
        media_base_s6::data_source::data_source_get_memory_usage(self)
    }

    fn would_taint_origin(&self) -> bool {
        // There are no HTTP responses, so this can safely return false.
        false
    }

    fn is_streaming(&self) -> bool {
        false
    }
}

impl DataSource for MemoryDataSource<'_> {
    fn read(&mut self, position: i64, data: &mut [u8], read_cb: ReadCb) {
        let total = self.data.len();
        let start = match usize::try_from(position) {
            Ok(start) if !self.is_stopped && start <= total => start,
            _ => {
                read_cb(READ_ERROR);
                return;
            }
        };

        let source = &self.data[start..];
        // Cap the size within bounds.
        let clamped_size = data.len().min(source.len());
        if clamped_size > 0 {
            data[..clamped_size].copy_from_slice(&source[..clamped_size]);
        }
        read_cb(i32::try_from(clamped_size).unwrap_or(i32::MAX));
    }

    fn stop(&mut self) {
        self.is_stopped = true;
    }

    fn abort(&mut self) {}

    fn get_size(&mut self) -> Option<i64> {
        i64::try_from(self.data.len()).ok()
    }

    fn set_bitrate(&mut self, _bitrate: i32) {}

    fn passed_timing_allow_origin_check(&mut self) -> bool {
        // There are no HTTP responses, so this can safely return true.
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    /// Runs one read and returns what the callback received, and the bytes
    /// that were written into `data`.
    fn read_once(source: &mut dyn DataSource, position: i64, size: usize) -> (i32, Vec<u8>) {
        let mut data = vec![0u8; size];
        let result = Rc::new(Cell::new(None));
        let result_cb = Rc::clone(&result);
        source.read(
            position,
            &mut data,
            Box::new(move |n| result_cb.set(Some(n))),
        );
        let n = result.get();
        assert!(n.is_some(), "the read callback did not run");
        (n.unwrap_or(0), data)
    }

    /// Checks that `read` returned `expected_read_size` bytes, and that they
    /// are the bytes of `source_data` at `position`. An error is not checked
    /// for bytes.
    fn read_and_expect(
        source: &mut dyn DataSource,
        source_data: &[u8],
        position: i64,
        size: usize,
        expected_read_size: i32,
    ) {
        let (read, data) = read_once(source, position, size);
        assert_eq!(read, expected_read_size);
        if expected_read_size != READ_ERROR {
            let n = usize::try_from(expected_read_size).unwrap_or(0);
            let start = usize::try_from(position).unwrap_or(0);
            assert_eq!(&data[..n], &source_data[start..start + n]);
        }
    }

    fn random_bytes(size: usize) -> Vec<u8> {
        // A fixed pattern is enough, since the tests compare the bytes read
        // with the bytes of the source.
        (0..size).map(|i| (i * 131 + 7) as u8).collect()
    }

    #[test]
    fn empty_source() {
        let data = random_bytes(0);
        let mut source = MemoryDataSource::new(&data);
        assert_eq!(source.get_size(), Some(0));
        read_and_expect(&mut source, &data, 0, 0, 0);
    }

    #[test]
    fn read_data() {
        let data = random_bytes(128);
        let mut source = MemoryDataSource::new(&data);
        assert_eq!(source.get_size(), Some(128));
        read_and_expect(&mut source, &data, 0, 0, 0);
        read_and_expect(&mut source, &data, 0, 128, 128);
        read_and_expect(&mut source, &data, 12, 64, 64);
        read_and_expect(&mut source, &data, 128, 0, 0);
    }

    #[test]
    fn read_data_invalid_position() {
        let data = random_bytes(128);
        let mut source = MemoryDataSource::new(&data);
        read_and_expect(&mut source, &data, -7, 64, READ_ERROR);
        read_and_expect(&mut source, &data, 129, 64, READ_ERROR);
    }

    #[test]
    fn read_data_partial_read() {
        let data = random_bytes(128);
        let mut source = MemoryDataSource::new(&data);
        read_and_expect(&mut source, &data, 0, 129, 128);
        read_and_expect(&mut source, &data, 96, 100, 32);
    }

    #[test]
    fn owned_source_reads_the_same_bytes() {
        let data = random_bytes(64);
        let mut source = MemoryDataSource::from_vec(data.clone());
        read_and_expect(&mut source, &data, 10, 20, 20);
        assert_eq!(source.get_size(), Some(64));
    }

    /// All reads fail after `stop()`.
    #[test]
    fn stop() {
        let data = random_bytes(128);
        let mut source = MemoryDataSource::new(&data);
        read_and_expect(&mut source, &data, 12, 64, 64);
        source.stop();
        read_and_expect(&mut source, &data, 12, 64, READ_ERROR);
    }

    /// Reads do not affect the size.
    #[test]
    fn get_size() {
        let data = random_bytes(128);
        let mut source = MemoryDataSource::new(&data);
        read_and_expect(&mut source, &data, 12, 64, 64);
        assert_eq!(source.get_size(), Some(128));
        read_and_expect(&mut source, &data, -7, 64, READ_ERROR);
        assert_eq!(source.get_size(), Some(128));
    }

    #[test]
    fn info_queries() {
        let data = random_bytes(16);
        let mut source = MemoryDataSource::new(&data);
        assert!(!source.is_streaming());
        assert!(!source.would_taint_origin());
        assert!(source.passed_timing_allow_origin_check());
        assert_eq!(source.get_memory_usage(), 16);
        source.set_bitrate(1000);
        source.abort();
        // Abort does not stop reads.
        read_and_expect(&mut source, &data, 0, 4, 4);
    }
}
