// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/basic_cache_file.{h,cc}`: the default `CacheFile`,
//! which wraps a file and delegates each operation to it.
//!
//! `base::File` is not ported. The wrapped file is a [`std::fs::File`], read
//! and written at offsets with [`std::os::unix::fs::FileExt`]. The errors are
//! the `base::File::Error` numbers, and only the common `errno` values are
//! mapped; the rest become `FILE_ERROR_FAILED`.

use std::fs::File;
use std::io::{self, ErrorKind};
use std::os::unix::fs::FileExt;

use chromium_base::time::{Time, TimeDelta};
use net_http_s4::cache_file::CacheFile;
use net_http_s4::disk_cache::{FileError, FileInfo};

/// `base::File::FILE_OK`.
pub const FILE_OK: FileError = FileError(0);
/// `base::File::FILE_ERROR_FAILED`.
pub const FILE_ERROR_FAILED: FileError = FileError(-1);
/// `base::File::FILE_ERROR_EXISTS`.
pub const FILE_ERROR_EXISTS: FileError = FileError(-3);
/// `base::File::FILE_ERROR_NOT_FOUND`.
pub const FILE_ERROR_NOT_FOUND: FileError = FileError(-4);
/// `base::File::FILE_ERROR_ACCESS_DENIED`.
pub const FILE_ERROR_ACCESS_DENIED: FileError = FileError(-5);
/// `base::File::FILE_ERROR_INVALID_OPERATION`.
pub const FILE_ERROR_INVALID_OPERATION: FileError = FileError(-10);
/// `base::File::FILE_ERROR_NO_SPACE`.
pub const FILE_ERROR_NO_SPACE: FileError = FileError(-8);
/// `base::File::FILE_ERROR_NOT_A_DIRECTORY`.
pub const FILE_ERROR_NOT_A_DIRECTORY: FileError = FileError(-9);
/// `base::File::FILE_ERROR_NOT_A_FILE`.
pub const FILE_ERROR_NOT_A_FILE: FileError = FileError(-13);
/// `base::File::FILE_ERROR_IO`.
pub const FILE_ERROR_IO: FileError = FileError(-16);

/// `BasicCacheFile`: a `CacheFile` that wraps a file.
#[derive(Debug)]
pub struct BasicCacheFile {
    /// The file. `None` if it could not be opened.
    file: Option<File>,
    /// The error of the last failed operation, `base::File::error_details()`.
    error: FileError,
}

impl BasicCacheFile {
    /// `BasicCacheFile(base::File file)`. The argument is the result of opening
    /// the file: an `Err` is an invalid file, whose error is mapped from the
    /// I/O error.
    pub fn new(file: io::Result<File>) -> Self {
        match file {
            Ok(file) => Self {
                file: Some(file),
                error: FILE_OK,
            },
            Err(err) => Self {
                file: None,
                error: error_from_io(&err),
            },
        }
    }

    /// Runs `op` on the file. If the file is invalid, the operation fails with
    /// `FILE_ERROR_INVALID_OPERATION`.
    fn with_file<T>(&mut self, op: impl FnOnce(&File) -> io::Result<T>) -> Result<T, FileError> {
        let Some(file) = self.file.as_ref() else {
            self.error = FILE_ERROR_INVALID_OPERATION;
            return Err(FILE_ERROR_INVALID_OPERATION);
        };
        match op(file) {
            Ok(value) => Ok(value),
            Err(err) => {
                self.error = error_from_io(&err);
                Err(self.error)
            }
        }
    }
}

impl CacheFile for BasicCacheFile {
    /// `IsValid()`.
    fn is_valid(&self) -> bool {
        self.file.is_some()
    }

    /// `error_details()`.
    fn error_details(&self) -> FileError {
        self.error
    }

    /// `Read(offset, data)`: one positional read. Returns the number of bytes
    /// read, or `None` on error.
    fn read(&mut self, offset: i64, data: &mut [u8]) -> Option<usize> {
        let offset = u64::try_from(offset).ok()?;
        self.with_file(|file| read_once(file, data, offset)).ok()
    }

    /// `Write(offset, data)`: one positional write. Returns the number of bytes
    /// written, or `None` on error.
    fn write(&mut self, offset: i64, data: &[u8]) -> Option<usize> {
        let offset = u64::try_from(offset).ok()?;
        self.with_file(|file| write_once(file, data, offset)).ok()
    }

    /// `GetInfo(file_info)`. Returns false if the information cannot be read.
    fn get_info(&mut self, file_info: &mut FileInfo) -> bool {
        let info = self.with_file(|file| {
            let metadata = file.metadata()?;
            Ok(FileInfo {
                size: i64::try_from(metadata.len()).unwrap_or(i64::MAX),
                is_directory: metadata.is_dir(),
                // The file is opened, not a path, so it is never a link.
                is_symbolic_link: false,
                last_modified: metadata
                    .modified()
                    .map(system_time_to_time)
                    .unwrap_or_default(),
                last_accessed: metadata
                    .accessed()
                    .map(system_time_to_time)
                    .unwrap_or_default(),
                creation_time: metadata
                    .created()
                    .map(system_time_to_time)
                    .unwrap_or_default(),
            })
        });
        match info {
            Ok(info) => {
                *file_info = info;
                true
            }
            Err(_) => false,
        }
    }

    /// `GetLength()`. Returns -1 on error.
    fn get_length(&mut self) -> i64 {
        match self.with_file(|file| file.metadata().map(|metadata| metadata.len())) {
            Ok(len) => i64::try_from(len).unwrap_or(i64::MAX),
            Err(_) => -1,
        }
    }

    /// `SetLength(length)`: truncates or extends the file with zeros.
    fn set_length(&mut self, length: i64) -> bool {
        let Ok(length) = u64::try_from(length) else {
            return false;
        };
        self.with_file(|file| file.set_len(length)).is_ok()
    }

    /// `ReadAndCheck(offset, data)`: reads all of `data`. Returns false if the
    /// file ends first or an error occurs.
    fn read_and_check(&mut self, offset: i64, data: &mut [u8]) -> bool {
        let Ok(mut position) = u64::try_from(offset) else {
            return false;
        };
        let mut done = 0;
        while done < data.len() {
            let Some(read) = self.read(position_as_i64(position), &mut data[done..]) else {
                return false;
            };
            if read == 0 {
                return false;
            }
            done += read;
            position += read as u64;
        }
        true
    }

    /// `WriteAndCheck(offset, data)`: writes all of `data`. Returns false if
    /// fewer bytes were written or an error occurs.
    fn write_and_check(&mut self, offset: i64, data: &[u8]) -> bool {
        let Ok(mut position) = u64::try_from(offset) else {
            return false;
        };
        let mut done = 0;
        while done < data.len() {
            let Some(written) = self.write(position_as_i64(position), &data[done..]) else {
                return false;
            };
            if written == 0 {
                return false;
            }
            done += written;
            position += written as u64;
        }
        true
    }
}

/// One positional read, retried on `EINTR`.
fn read_once(file: &File, data: &mut [u8], offset: u64) -> io::Result<usize> {
    loop {
        match file.read_at(data, offset) {
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            result => return result,
        }
    }
}

/// One positional write, retried on `EINTR`.
fn write_once(file: &File, data: &[u8], offset: u64) -> io::Result<usize> {
    loop {
        match file.write_at(data, offset) {
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            result => return result,
        }
    }
}

/// Converts a file offset that fits in `i64`. A larger offset cannot be read,
/// so it is clamped, and the read then fails.
fn position_as_i64(position: u64) -> i64 {
    i64::try_from(position).unwrap_or(i64::MAX)
}

/// Maps an I/O error to a `base::File::Error`, for the common `errno` values.
fn error_from_io(err: &io::Error) -> FileError {
    match err.raw_os_error() {
        Some(2) => return FILE_ERROR_NOT_FOUND, // ENOENT
        Some(5) => return FILE_ERROR_IO,        // EIO
        Some(1) | Some(13) => return FILE_ERROR_ACCESS_DENIED, // EPERM, EACCES
        Some(17) => return FILE_ERROR_EXISTS,   // EEXIST
        Some(20) => return FILE_ERROR_NOT_A_DIRECTORY, // ENOTDIR
        Some(21) => return FILE_ERROR_NOT_A_FILE, // EISDIR
        Some(28) => return FILE_ERROR_NO_SPACE, // ENOSPC
        _ => {}
    }
    match err.kind() {
        ErrorKind::NotFound => FILE_ERROR_NOT_FOUND,
        ErrorKind::PermissionDenied => FILE_ERROR_ACCESS_DENIED,
        ErrorKind::AlreadyExists => FILE_ERROR_EXISTS,
        _ => FILE_ERROR_FAILED,
    }
}

/// Converts a `SystemTime` to a `Time`, with microsecond precision.
fn system_time_to_time(time: std::time::SystemTime) -> Time {
    let delta = match time.duration_since(std::time::UNIX_EPOCH) {
        Ok(after) => TimeDelta::from_micros(i64::try_from(after.as_micros()).unwrap_or(i64::MAX)),
        Err(before) => {
            let micros = i64::try_from(before.duration().as_micros()).unwrap_or(i64::MAX);
            TimeDelta::ZERO - TimeDelta::from_micros(micros)
        }
    };
    Time::UNIX_EPOCH + delta
}
