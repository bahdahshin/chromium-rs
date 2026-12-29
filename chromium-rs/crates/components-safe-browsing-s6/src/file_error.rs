// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The `base::File::Error` values that this slice records and returns.
//!
//! Port of the parts of `base/files/file.h` and `File::OSErrorToFileError`
//! (`base/files/file_posix.cc`) that the store uses. The numeric values are
//! the ones of `file.h`. The mapping goes through [`std::io::ErrorKind`]
//! where Rust has a kind, and through the Linux `errno` numbers of x86-64 and
//! AArch64 for `EIO`, `ENFILE` and `EMFILE`, which have no kind.

use std::io;

/// `base::File::Error`. The values are persisted in histograms, so they must
/// not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileError {
    Ok,
    Failed,
    InUse,
    Exists,
    NotFound,
    AccessDenied,
    TooManyOpened,
    NoMemory,
    NoSpace,
    NotADirectory,
    InvalidOperation,
    Security,
    Abort,
    NotAFile,
    NotEmpty,
    InvalidUrl,
    Io,
}

/// `base::File::FILE_ERROR_MAX`.
pub const FILE_ERROR_MAX: i32 = -17;

impl FileError {
    /// The value of the enumerator in `base/files/file.h`.
    pub const fn value(self) -> i32 {
        match self {
            Self::Ok => 0,
            Self::Failed => -1,
            Self::InUse => -2,
            Self::Exists => -3,
            Self::NotFound => -4,
            Self::AccessDenied => -5,
            Self::TooManyOpened => -6,
            Self::NoMemory => -7,
            Self::NoSpace => -8,
            Self::NotADirectory => -9,
            Self::InvalidOperation => -10,
            Self::Security => -11,
            Self::Abort => -12,
            Self::NotAFile => -13,
            Self::NotEmpty => -14,
            Self::InvalidUrl => -15,
            Self::Io => -16,
        }
    }
}

/// Linux `EIO`, `ENFILE` and `EMFILE` on x86-64 and AArch64.
const EIO: i32 = 5;
const ENFILE: i32 = 23;
const EMFILE: i32 = 24;

/// `File::OSErrorToFileError`: the file error for an operating system error.
///
/// Errors without a matching `errno` value map to [`FileError::Failed`], as the
/// C++ default case does.
pub fn os_error_to_file_error(error: &io::Error) -> FileError {
    if let Some(code) = error.raw_os_error() {
        match code {
            EIO => return FileError::Io,
            ENFILE | EMFILE => return FileError::TooManyOpened,
            _ => {}
        }
    }
    match error.kind() {
        io::ErrorKind::NotFound => FileError::NotFound,
        // EACCES, EPERM, EISDIR, EROFS and EAGAIN.
        io::ErrorKind::PermissionDenied
        | io::ErrorKind::IsADirectory
        | io::ErrorKind::ReadOnlyFilesystem
        | io::ErrorKind::WouldBlock => FileError::AccessDenied,
        // EBUSY and ETXTBSY.
        io::ErrorKind::ResourceBusy | io::ErrorKind::ExecutableFileBusy => FileError::InUse,
        io::ErrorKind::AlreadyExists => FileError::Exists,
        io::ErrorKind::OutOfMemory => FileError::NoMemory,
        io::ErrorKind::StorageFull => FileError::NoSpace,
        io::ErrorKind::NotADirectory => FileError::NotADirectory,
        _ => FileError::Failed,
    }
}
