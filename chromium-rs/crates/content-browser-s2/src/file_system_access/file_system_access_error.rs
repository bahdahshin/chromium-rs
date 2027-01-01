// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/file_system_access/file_system_access_error.{h,cc}`.

use chromium_mojom::mojo::public::mojom::base::file_error::FileError;
use chromium_mojom::third_party::blink::public::mojom::file_system_access::file_system_access_error::{
    FileSystemAccessError, FileSystemAccessStatus,
};

/// `file_system_access_error::Ok()`: a successful result.
pub fn ok() -> FileSystemAccessError {
    FileSystemAccessError {
        status: FileSystemAccessStatus::kOk,
        file_error: FileError::OK,
        message: String::new(),
    }
}

/// `file_system_access_error::FromFileError(result, message)`.
///
/// `FILE_OK` gives the same result as [`ok`], and the message is dropped.
pub fn from_file_error(result: FileError, message: &str) -> FileSystemAccessError {
    if result == FileError::OK {
        return ok();
    }
    FileSystemAccessError {
        status: FileSystemAccessStatus::kFileError,
        file_error: result,
        message: message.to_owned(),
    }
}

/// `file_system_access_error::FromStatus(status, message)`.
pub fn from_status(status: FileSystemAccessStatus, message: &str) -> FileSystemAccessError {
    FileSystemAccessError {
        status,
        file_error: FileError::OK,
        message: message.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ok_is_a_success_with_no_message() {
        let error = ok();
        assert_eq!(error.status, FileSystemAccessStatus::kOk);
        assert_eq!(error.file_error, FileError::OK);
        assert_eq!(error.message, "");
    }

    #[test]
    fn from_file_error_wraps_a_failure() {
        let error = from_file_error(FileError::FAILED, "disk");
        assert_eq!(error.status, FileSystemAccessStatus::kFileError);
        assert_eq!(error.file_error, FileError::FAILED);
        assert_eq!(error.message, "disk");
    }

    #[test]
    fn from_file_error_with_ok_is_ok() {
        assert_eq!(from_file_error(FileError::OK, "ignored"), ok());
    }

    #[test]
    fn from_status_keeps_the_message_and_has_no_file_error() {
        let error = from_status(FileSystemAccessStatus::kInvalidState, "closed");
        assert_eq!(error.status, FileSystemAccessStatus::kInvalidState);
        assert_eq!(error.file_error, FileError::OK);
        assert_eq!(error.message, "closed");
    }
}
