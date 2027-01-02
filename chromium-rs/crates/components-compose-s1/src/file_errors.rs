// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/drive/file_errors.{h,cc}`.

use google_apis_common_s1::api_error_codes::ApiErrorCode;

use crate::base_file_error::BaseFileError;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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

impl FileError {
    /// `FILE_ERROR_MAX`: the last value that is not an alias.
    pub const MAX: Self = Self::OkWithMoreResults;
    /// The C++ name of the value, as `FileErrorToString` returns it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ok => "FILE_ERROR_OK",
            Self::Failed => "FILE_ERROR_FAILED",
            Self::InUse => "FILE_ERROR_IN_USE",
            Self::Exists => "FILE_ERROR_EXISTS",
            Self::NotFound => "FILE_ERROR_NOT_FOUND",
            Self::AccessDenied => "FILE_ERROR_ACCESS_DENIED",
            Self::TooManyOpened => "FILE_ERROR_TOO_MANY_OPENED",
            Self::NoMemory => "FILE_ERROR_NO_MEMORY",
            Self::NoServerSpace => "FILE_ERROR_NO_SERVER_SPACE",
            Self::NotADirectory => "FILE_ERROR_NOT_A_DIRECTORY",
            Self::InvalidOperation => "FILE_ERROR_INVALID_OPERATION",
            Self::Security => "FILE_ERROR_SECURITY",
            Self::Abort => "FILE_ERROR_ABORT",
            Self::NotAFile => "FILE_ERROR_NOT_A_FILE",
            Self::NotEmpty => "FILE_ERROR_NOT_EMPTY",
            Self::InvalidUrl => "FILE_ERROR_INVALID_URL",
            Self::NoConnection => "FILE_ERROR_NO_CONNECTION",
            Self::NoLocalSpace => "FILE_ERROR_NO_LOCAL_SPACE",
            Self::ServiceUnavailable => "FILE_ERROR_SERVICE_UNAVAILABLE",
            Self::OkWithMoreResults => "FILE_ERROR_OK_WITH_MORE_RESULTS",
        }
    }
}

/// `IsFileErrorOk`. Both `FILE_ERROR_OK` and `FILE_ERROR_OK_WITH_MORE_RESULTS`
/// are successful.
pub const fn is_file_error_ok(error: FileError) -> bool {
    match error {
        FileError::Ok | FileError::OkWithMoreResults => true,
        FileError::Failed
        | FileError::InUse
        | FileError::Exists
        | FileError::NotFound
        | FileError::AccessDenied
        | FileError::TooManyOpened
        | FileError::NoMemory
        | FileError::NoServerSpace
        | FileError::NotADirectory
        | FileError::InvalidOperation
        | FileError::Security
        | FileError::Abort
        | FileError::NotAFile
        | FileError::NotEmpty
        | FileError::InvalidUrl
        | FileError::NoConnection
        | FileError::NoLocalSpace
        | FileError::ServiceUnavailable => false,
    }
}

/// `FileErrorToString`: the C++ name of the value.
pub const fn file_error_to_string(error: FileError) -> &'static str {
    error.name()
}

/// `FileErrorToBaseFileError`. Several errors have no `base::File` value of
/// their own, and become `FILE_ERROR_FAILED`.
pub const fn file_error_to_base_file_error(error: FileError) -> BaseFileError {
    match error {
        FileError::Ok | FileError::OkWithMoreResults => BaseFileError::Ok,
        FileError::Failed => BaseFileError::Failed,
        FileError::InUse => BaseFileError::InUse,
        FileError::Exists => BaseFileError::Exists,
        FileError::NotFound => BaseFileError::NotFound,
        FileError::AccessDenied => BaseFileError::AccessDenied,
        FileError::TooManyOpened => BaseFileError::TooManyOpened,
        FileError::NoMemory => BaseFileError::NoMemory,
        FileError::NoServerSpace => BaseFileError::NoSpace,
        FileError::NotADirectory => BaseFileError::NotADirectory,
        FileError::InvalidOperation => BaseFileError::InvalidOperation,
        FileError::Security => BaseFileError::Security,
        FileError::Abort => BaseFileError::Abort,
        FileError::NotAFile => BaseFileError::NotAFile,
        FileError::NotEmpty => BaseFileError::NotEmpty,
        FileError::InvalidUrl => BaseFileError::InvalidUrl,
        FileError::NoConnection | FileError::NoLocalSpace | FileError::ServiceUnavailable => {
            BaseFileError::Failed
        }
    }
}

/// `GDataToFileError`. Converts a Google APIs error code into a Drive file error.
pub fn gdata_to_file_error(status: ApiErrorCode) -> FileError {
    match status {
        ApiErrorCode::HTTP_SUCCESS | ApiErrorCode::HTTP_CREATED | ApiErrorCode::HTTP_NO_CONTENT => {
            FileError::Ok
        }
        ApiErrorCode::HTTP_UNAUTHORIZED | ApiErrorCode::HTTP_FORBIDDEN => FileError::AccessDenied,
        ApiErrorCode::HTTP_NOT_FOUND | ApiErrorCode::HTTP_GONE => FileError::NotFound,
        ApiErrorCode::HTTP_INTERNAL_SERVER_ERROR | ApiErrorCode::HTTP_SERVICE_UNAVAILABLE => {
            FileError::ServiceUnavailable
        }
        ApiErrorCode::HTTP_NOT_IMPLEMENTED => FileError::InvalidOperation,
        ApiErrorCode::CANCELLED => FileError::Abort,
        ApiErrorCode::NO_CONNECTION => FileError::NoConnection,
        ApiErrorCode::DRIVE_NO_SPACE => FileError::NoServerSpace,
        _ => FileError::Failed,
    }
}

impl std::fmt::Display for FileError {
    /// `operator<<`: writes the C++ name of the value.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_display() {
        assert_eq!("FILE_ERROR_OK", file_error_to_string(FileError::Ok));
        assert_eq!(
            "FILE_ERROR_NO_SERVER_SPACE",
            FileError::NoServerSpace.to_string()
        );
        assert_eq!(
            "FILE_ERROR_OK_WITH_MORE_RESULTS",
            FileError::OkWithMoreResults.to_string()
        );
    }

    #[test]
    fn values_are_persisted_values() {
        assert_eq!(0, FileError::Ok as i32);
        assert_eq!(-1, FileError::Failed as i32);
        assert_eq!(-19, FileError::OkWithMoreResults as i32);
        assert_eq!(FileError::OkWithMoreResults, FileError::MAX);
    }

    #[test]
    fn ok_errors() {
        assert!(is_file_error_ok(FileError::Ok));
        assert!(is_file_error_ok(FileError::OkWithMoreResults));
        assert!(!is_file_error_ok(FileError::Failed));
        assert!(!is_file_error_ok(FileError::ServiceUnavailable));
    }

    #[test]
    fn base_file_errors() {
        assert_eq!(
            BaseFileError::Ok,
            file_error_to_base_file_error(FileError::OkWithMoreResults)
        );
        assert_eq!(
            BaseFileError::NoSpace,
            file_error_to_base_file_error(FileError::NoServerSpace)
        );
        assert_eq!(
            BaseFileError::Failed,
            file_error_to_base_file_error(FileError::NoConnection)
        );
        assert_eq!(
            BaseFileError::Failed,
            file_error_to_base_file_error(FileError::NoLocalSpace)
        );
        assert_eq!(
            BaseFileError::Failed,
            file_error_to_base_file_error(FileError::ServiceUnavailable)
        );
        assert_eq!(BaseFileError::Io as i32, -16);
        assert_eq!(BaseFileError::InvalidUrl as i32, -15);
    }

    #[test]
    fn gdata_codes() {
        assert_eq!(
            FileError::Ok,
            gdata_to_file_error(ApiErrorCode::HTTP_CREATED)
        );
        assert_eq!(
            FileError::Ok,
            gdata_to_file_error(ApiErrorCode::HTTP_NO_CONTENT)
        );
        assert_eq!(
            FileError::AccessDenied,
            gdata_to_file_error(ApiErrorCode::HTTP_FORBIDDEN)
        );
        assert_eq!(
            FileError::NotFound,
            gdata_to_file_error(ApiErrorCode::HTTP_GONE)
        );
        assert_eq!(
            FileError::ServiceUnavailable,
            gdata_to_file_error(ApiErrorCode::HTTP_INTERNAL_SERVER_ERROR)
        );
        assert_eq!(
            FileError::InvalidOperation,
            gdata_to_file_error(ApiErrorCode::HTTP_NOT_IMPLEMENTED)
        );
        assert_eq!(
            FileError::Abort,
            gdata_to_file_error(ApiErrorCode::CANCELLED)
        );
        assert_eq!(
            FileError::NoConnection,
            gdata_to_file_error(ApiErrorCode::NO_CONNECTION)
        );
        assert_eq!(
            FileError::NoServerSpace,
            gdata_to_file_error(ApiErrorCode::DRIVE_NO_SPACE)
        );
        assert_eq!(
            FileError::Failed,
            gdata_to_file_error(ApiErrorCode::HTTP_BAD_REQUEST)
        );
    }
}
