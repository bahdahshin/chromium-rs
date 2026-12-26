// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/cache_file.h`.

use crate::disk_cache::{FileError, FileInfo};

/// `disk_cache::CacheFile`: a file that the disk cache reads and writes at
/// offsets. Only the interface is ported. The implementation, `BasicCacheFile`,
/// wraps `base::File` and is supplied by the caller.
pub trait CacheFile {
    /// `IsValid`.
    fn is_valid(&self) -> bool;

    /// `error_details`: the error of the last failed operation.
    fn error_details(&self) -> FileError;

    /// `Read`: reads into `data` from `offset`. `None` on error.
    fn read(&mut self, offset: i64, data: &mut [u8]) -> Option<usize>;

    /// `Write`: writes `data` at `offset`. `None` on error.
    fn write(&mut self, offset: i64, data: &[u8]) -> Option<usize>;

    /// `GetInfo`. Returns false if the information cannot be read.
    fn get_info(&mut self, file_info: &mut FileInfo) -> bool;

    /// `GetLength`.
    fn get_length(&mut self) -> i64;

    /// `SetLength`. Returns false on error.
    fn set_length(&mut self, length: i64) -> bool;

    /// `ReadAndCheck`: reads all of `data` from `offset`. Returns false if
    /// fewer bytes were read.
    fn read_and_check(&mut self, offset: i64, data: &mut [u8]) -> bool;

    /// `WriteAndCheck`: writes all of `data` at `offset`. Returns false if
    /// fewer bytes were written.
    fn write_and_check(&mut self, offset: i64, data: &[u8]) -> bool;
}
