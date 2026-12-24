// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `drive::FileError`, from `components/drive/file_errors.h`.

/// Errors from Drive operations. The values are the ones in
/// `components/drive/file_errors.h`. Negative values are errors, and the
/// histograms use `1 - value`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum FileError {
    Ok = 0,
    Failed = -1,
    InUse = -2,
    Exists = -3,
    NotFound = -4,
    AccessDenied = -5,
    TooManyOpened = -6,
    NoMemory = -7,
    NoServerSpace = -8,
    NotADirectory = -9,
    InvalidOperation = -10,
    Security = -11,
    Abort = -12,
    NotAFile = -13,
    NotEmpty = -14,
    InvalidUrl = -15,
    NoConnection = -16,
    NoLocalSpace = -17,
    ServiceUnavailable = -18,
    OkWithMoreResults = -19,
}

/// The largest `FileError` value, `FILE_ERROR_MAX`.
pub const FILE_ERROR_MAX: i32 = FileError::OkWithMoreResults as i32;

/// `drive::IsFileErrorOk`: true for `Ok` and for `OkWithMoreResults`.
pub fn is_file_error_ok(error: FileError) -> bool {
    matches!(error, FileError::Ok | FileError::OkWithMoreResults)
}
