// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/components/drivefs/drivefs_mojom_traits.h` and `.cc`.
//!
//! The C++ is a `mojo::EnumTraits` specialization. Rust has no such trait in this
//! tree, so the two conversions are plain functions.

use chromium_mojom::chromeos::ash::components::drivefs::mojom::drivefs::FileError as MojomFileError;
use components_compose_s1::file_errors::FileError;

/// `EnumTraits<drivefs::mojom::FileError, drive::FileError>::ToMojom`.
pub fn to_mojom(input: FileError) -> MojomFileError {
    match input {
        FileError::Ok => MojomFileError::kOk,
        FileError::Failed => MojomFileError::kFailed,
        FileError::InUse => MojomFileError::kInUse,
        FileError::Exists => MojomFileError::kExists,
        FileError::NotFound => MojomFileError::kNotFound,
        FileError::AccessDenied => MojomFileError::kAccessDenied,
        FileError::TooManyOpened => MojomFileError::kTooManyOpened,
        FileError::NoMemory => MojomFileError::kNoMemory,
        FileError::NoServerSpace => MojomFileError::kNoServerSpace,
        FileError::NotADirectory => MojomFileError::kNotADirectory,
        FileError::InvalidOperation => MojomFileError::kInvalidOperation,
        FileError::Security => MojomFileError::kSecurity,
        FileError::Abort => MojomFileError::kAbort,
        FileError::NotAFile => MojomFileError::kNotAFile,
        FileError::NotEmpty => MojomFileError::kNotEmpty,
        FileError::InvalidUrl => MojomFileError::kInvalidUrl,
        FileError::NoConnection => MojomFileError::kNoConnection,
        FileError::NoLocalSpace => MojomFileError::kNoLocalSpace,
        FileError::ServiceUnavailable => MojomFileError::kServiceUnavailable,
        FileError::OkWithMoreResults => MojomFileError::kOkWithMoreResults,
    }
}

/// `EnumTraits<drivefs::mojom::FileError, drive::FileError>::FromMojom`.
pub fn from_mojom(input: MojomFileError) -> FileError {
    match input {
        MojomFileError::kOk => FileError::Ok,
        MojomFileError::kFailed => FileError::Failed,
        MojomFileError::kInUse => FileError::InUse,
        MojomFileError::kExists => FileError::Exists,
        MojomFileError::kNotFound => FileError::NotFound,
        MojomFileError::kAccessDenied => FileError::AccessDenied,
        MojomFileError::kTooManyOpened => FileError::TooManyOpened,
        MojomFileError::kNoMemory => FileError::NoMemory,
        MojomFileError::kNoServerSpace => FileError::NoServerSpace,
        MojomFileError::kNotADirectory => FileError::NotADirectory,
        MojomFileError::kInvalidOperation => FileError::InvalidOperation,
        MojomFileError::kSecurity => FileError::Security,
        MojomFileError::kAbort => FileError::Abort,
        MojomFileError::kNotAFile => FileError::NotAFile,
        MojomFileError::kNotEmpty => FileError::NotEmpty,
        MojomFileError::kInvalidUrl => FileError::InvalidUrl,
        MojomFileError::kNoConnection => FileError::NoConnection,
        MojomFileError::kNoLocalSpace => FileError::NoLocalSpace,
        MojomFileError::kServiceUnavailable => FileError::ServiceUnavailable,
        MojomFileError::kOkWithMoreResults => FileError::OkWithMoreResults,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_error() {
        let errors = [
            FileError::Ok,
            FileError::Failed,
            FileError::InUse,
            FileError::Exists,
            FileError::NotFound,
            FileError::AccessDenied,
            FileError::TooManyOpened,
            FileError::NoMemory,
            FileError::NoServerSpace,
            FileError::NotADirectory,
            FileError::InvalidOperation,
            FileError::Security,
            FileError::Abort,
            FileError::NotAFile,
            FileError::NotEmpty,
            FileError::InvalidUrl,
            FileError::NoConnection,
            FileError::NoLocalSpace,
            FileError::ServiceUnavailable,
            FileError::OkWithMoreResults,
        ];
        for error in errors {
            assert_eq!(from_mojom(to_mojom(error)), error);
        }
    }

    #[test]
    fn maps_the_first_and_last_values() {
        assert_eq!(to_mojom(FileError::Ok), MojomFileError::kOk);
        assert_eq!(
            to_mojom(FileError::OkWithMoreResults),
            MojomFileError::kOkWithMoreResults
        );
        assert_eq!(
            from_mojom(MojomFileError::kNoServerSpace),
            FileError::NoServerSpace
        );
    }
}
