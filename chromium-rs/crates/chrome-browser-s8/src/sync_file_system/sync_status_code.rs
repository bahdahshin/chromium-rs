// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/sync_file_system/sync_status_code.{h,cc}`.

/// `base::File::Error`, as an integer. The values are those of
/// `base::File::Error`, which `chromium_mojom`'s `FileError` mirrors. Unlike
/// that enum, this type keeps any integer, because the C++ conversions pass
/// unknown values through unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileErrorCode(pub i32);

impl FileErrorCode {
    pub const FILE_OK: Self = Self(0);
    pub const FILE_ERROR_FAILED: Self = Self(-1);
    pub const FILE_ERROR_IN_USE: Self = Self(-2);
    pub const FILE_ERROR_EXISTS: Self = Self(-3);
    pub const FILE_ERROR_NOT_FOUND: Self = Self(-4);
    pub const FILE_ERROR_ACCESS_DENIED: Self = Self(-5);
    pub const FILE_ERROR_TOO_MANY_OPENED: Self = Self(-6);
    pub const FILE_ERROR_NO_MEMORY: Self = Self(-7);
    pub const FILE_ERROR_NO_SPACE: Self = Self(-8);
    pub const FILE_ERROR_NOT_A_DIRECTORY: Self = Self(-9);
    pub const FILE_ERROR_INVALID_OPERATION: Self = Self(-10);
    pub const FILE_ERROR_SECURITY: Self = Self(-11);
    pub const FILE_ERROR_ABORT: Self = Self(-12);
    pub const FILE_ERROR_NOT_A_FILE: Self = Self(-13);
    pub const FILE_ERROR_NOT_EMPTY: Self = Self(-14);
    pub const FILE_ERROR_INVALID_URL: Self = Self(-15);
    pub const FILE_ERROR_IO: Self = Self(-16);
    /// `base::File::FILE_ERROR_MAX`. It is not a file error.
    pub const FILE_ERROR_MAX: Self = Self(-17);
}

/// `sync_file_system::SyncStatusCode`. The C++ enum is converted to and from
/// `int` in several places, so this keeps the integer, and any value that is
/// not listed is kept as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SyncStatusCode(pub i32);

impl SyncStatusCode {
    pub const SYNC_STATUS_OK: Self = Self(0);
    pub const SYNC_STATUS_UNKNOWN: Self = Self(-1000);
    /// Generic error code which is not specifically related to a specific
    /// submodule error code (yet).
    pub const SYNC_STATUS_FAILED: Self = Self(-1001);
    // Basic ones that could be directly mapped to File::Error.
    pub const SYNC_FILE_ERROR_FAILED: Self = Self(-1);
    pub const SYNC_FILE_ERROR_IN_USE: Self = Self(-2);
    pub const SYNC_FILE_ERROR_EXISTS: Self = Self(-3);
    pub const SYNC_FILE_ERROR_NOT_FOUND: Self = Self(-4);
    pub const SYNC_FILE_ERROR_ACCESS_DENIED: Self = Self(-5);
    pub const SYNC_FILE_ERROR_TOO_MANY_OPENED: Self = Self(-6);
    pub const SYNC_FILE_ERROR_NO_MEMORY: Self = Self(-7);
    pub const SYNC_FILE_ERROR_NO_SPACE: Self = Self(-8);
    pub const SYNC_FILE_ERROR_NOT_A_DIRECTORY: Self = Self(-9);
    pub const SYNC_FILE_ERROR_INVALID_OPERATION: Self = Self(-10);
    pub const SYNC_FILE_ERROR_SECURITY: Self = Self(-11);
    pub const SYNC_FILE_ERROR_ABORT: Self = Self(-12);
    pub const SYNC_FILE_ERROR_NOT_A_FILE: Self = Self(-13);
    pub const SYNC_FILE_ERROR_NOT_EMPTY: Self = Self(-14);
    pub const SYNC_FILE_ERROR_INVALID_URL: Self = Self(-15);
    pub const SYNC_FILE_ERROR_IO: Self = Self(-16);
    // Database related errors.
    pub const SYNC_DATABASE_ERROR_NOT_FOUND: Self = Self(-50);
    pub const SYNC_DATABASE_ERROR_CORRUPTION: Self = Self(-51);
    pub const SYNC_DATABASE_ERROR_IO_ERROR: Self = Self(-52);
    pub const SYNC_DATABASE_ERROR_FAILED: Self = Self(-53);
    // Sync specific status code.
    pub const SYNC_STATUS_FILE_BUSY: Self = Self(-100);
    pub const SYNC_STATUS_HAS_CONFLICT: Self = Self(-101);
    pub const SYNC_STATUS_NO_CONFLICT: Self = Self(-102);
    pub const SYNC_STATUS_ABORT: Self = Self(-103);
    pub const SYNC_STATUS_NO_CHANGE_TO_SYNC: Self = Self(-104);
    pub const SYNC_STATUS_SERVICE_TEMPORARILY_UNAVAILABLE: Self = Self(-105);
    pub const SYNC_STATUS_NETWORK_ERROR: Self = Self(-106);
    pub const SYNC_STATUS_AUTHENTICATION_FAILED: Self = Self(-107);
    pub const SYNC_STATUS_UNKNOWN_ORIGIN: Self = Self(-108);
    pub const SYNC_STATUS_NOT_MODIFIED: Self = Self(-109);
    pub const SYNC_STATUS_SYNC_DISABLED: Self = Self(-110);
    pub const SYNC_STATUS_ACCESS_FORBIDDEN: Self = Self(-111);
    pub const SYNC_STATUS_RETRY: Self = Self(-112);
}

/// The parts of `leveldb::Status` that the conversion reads.
pub trait LevelDbStatus {
    fn ok(&self) -> bool;
    fn is_not_found(&self) -> bool;
    fn is_corruption(&self) -> bool;
    fn is_io_error(&self) -> bool;
}

/// `SyncStatusCodeToString`.
///
/// # Panics
///
/// Panics on a value that is not a listed status, as `NOTREACHED()` does.
pub fn sync_status_code_to_string(status: SyncStatusCode) -> &'static str {
    match status {
        SyncStatusCode::SYNC_STATUS_OK => "OK.",
        SyncStatusCode::SYNC_STATUS_UNKNOWN => "Unknown sync status.",
        SyncStatusCode::SYNC_STATUS_FAILED => "Failed.",
        // PlatformFile related errors.
        SyncStatusCode::SYNC_FILE_ERROR_FAILED => "File operation failed.",
        SyncStatusCode::SYNC_FILE_ERROR_IN_USE => "File currently in use.",
        SyncStatusCode::SYNC_FILE_ERROR_EXISTS => "File already exists.",
        SyncStatusCode::SYNC_FILE_ERROR_NOT_FOUND => "File not found.",
        SyncStatusCode::SYNC_FILE_ERROR_ACCESS_DENIED => "File access denied.",
        SyncStatusCode::SYNC_FILE_ERROR_TOO_MANY_OPENED => "Too many files open.",
        SyncStatusCode::SYNC_FILE_ERROR_NO_MEMORY => "Out of memory.",
        SyncStatusCode::SYNC_FILE_ERROR_NO_SPACE => "No space left on disk.",
        SyncStatusCode::SYNC_FILE_ERROR_NOT_A_DIRECTORY => "Not a directory.",
        SyncStatusCode::SYNC_FILE_ERROR_INVALID_OPERATION => "Invalid file operation.",
        SyncStatusCode::SYNC_FILE_ERROR_SECURITY => "Security error.",
        SyncStatusCode::SYNC_FILE_ERROR_ABORT => "File operation aborted.",
        SyncStatusCode::SYNC_FILE_ERROR_NOT_A_FILE => "Not a file.",
        SyncStatusCode::SYNC_FILE_ERROR_NOT_EMPTY => "File not empty.",
        SyncStatusCode::SYNC_FILE_ERROR_INVALID_URL => "Invalid URL.",
        SyncStatusCode::SYNC_FILE_ERROR_IO => "OS or hardware error.",
        // Database related errors.
        SyncStatusCode::SYNC_DATABASE_ERROR_NOT_FOUND => "Database not found.",
        SyncStatusCode::SYNC_DATABASE_ERROR_CORRUPTION => "Database was corrupted.",
        SyncStatusCode::SYNC_DATABASE_ERROR_IO_ERROR => "Database I/O error.",
        SyncStatusCode::SYNC_DATABASE_ERROR_FAILED => "Database operation failed.",
        // Sync specific status code.
        SyncStatusCode::SYNC_STATUS_FILE_BUSY => "Sync: file is busy.",
        SyncStatusCode::SYNC_STATUS_HAS_CONFLICT => "Sync: file has conflict.",
        SyncStatusCode::SYNC_STATUS_NO_CONFLICT => "Sync: file has no conflict.",
        SyncStatusCode::SYNC_STATUS_ABORT => "Sync: operation aborted.",
        SyncStatusCode::SYNC_STATUS_NO_CHANGE_TO_SYNC => "Sync: no change to synchronize.",
        SyncStatusCode::SYNC_STATUS_SERVICE_TEMPORARILY_UNAVAILABLE => {
            "Sync: service is temporarily unavailable."
        }
        SyncStatusCode::SYNC_STATUS_NETWORK_ERROR => "Sync: network error.",
        SyncStatusCode::SYNC_STATUS_AUTHENTICATION_FAILED => "Sync: authentication failed.",
        SyncStatusCode::SYNC_STATUS_UNKNOWN_ORIGIN => "Sync: unknown origin.",
        SyncStatusCode::SYNC_STATUS_NOT_MODIFIED => "Sync: file not modified.",
        SyncStatusCode::SYNC_STATUS_SYNC_DISABLED => "Sync: sync is disabled.",
        SyncStatusCode::SYNC_STATUS_ACCESS_FORBIDDEN => "Sync: service access forbidden.",
        SyncStatusCode::SYNC_STATUS_RETRY => "Sync: retry the operation.",
        _ => panic!("NOTREACHED: unknown SyncStatusCode {}", status.0),
    }
}

/// `LevelDBStatusToSyncStatusCode`.
pub fn level_db_status_to_sync_status_code(status: &dyn LevelDbStatus) -> SyncStatusCode {
    if status.ok() {
        SyncStatusCode::SYNC_STATUS_OK
    } else if status.is_not_found() {
        SyncStatusCode::SYNC_DATABASE_ERROR_NOT_FOUND
    } else if status.is_corruption() {
        SyncStatusCode::SYNC_DATABASE_ERROR_CORRUPTION
    } else if status.is_io_error() {
        SyncStatusCode::SYNC_DATABASE_ERROR_IO_ERROR
    } else {
        SyncStatusCode::SYNC_DATABASE_ERROR_FAILED
    }
}

/// `FileErrorToSyncStatusCode`. Each file error keeps its number, so the
/// value is returned as it is, which lets `sync_status_code_to_file_error`
/// restore it.
///
/// # Panics
///
/// Panics on `FILE_ERROR_MAX`, as `NOTREACHED()` does.
pub fn file_error_to_sync_status_code(file_error: FileErrorCode) -> SyncStatusCode {
    if file_error == FileErrorCode::FILE_ERROR_MAX {
        panic!("NOTREACHED: FILE_ERROR_MAX is not a file error");
    }
    // Return the value as is, so the value converted by
    // SyncStatusCodeToFileError could be restored.
    SyncStatusCode(file_error.0)
}

/// `SyncStatusCodeToFileError`. Values that are not file errors are returned
/// as they are, so that the caller can restore the information.
pub fn sync_status_code_to_file_error(status: SyncStatusCode) -> FileErrorCode {
    FileErrorCode(status.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Status {
        kind: u8,
    }

    impl LevelDbStatus for Status {
        fn ok(&self) -> bool {
            self.kind == 0
        }
        fn is_not_found(&self) -> bool {
            self.kind == 1
        }
        fn is_corruption(&self) -> bool {
            self.kind == 2
        }
        fn is_io_error(&self) -> bool {
            self.kind == 3
        }
    }

    #[test]
    fn to_string_matches_cpp() {
        assert_eq!(
            sync_status_code_to_string(SyncStatusCode::SYNC_STATUS_OK),
            "OK."
        );
        assert_eq!(
            sync_status_code_to_string(SyncStatusCode::SYNC_FILE_ERROR_IO),
            "OS or hardware error."
        );
        assert_eq!(
            sync_status_code_to_string(SyncStatusCode::SYNC_STATUS_RETRY),
            "Sync: retry the operation."
        );
    }

    #[test]
    fn leveldb_status_maps_each_kind() {
        let map = |kind| level_db_status_to_sync_status_code(&Status { kind });
        assert_eq!(map(0), SyncStatusCode::SYNC_STATUS_OK);
        assert_eq!(map(1), SyncStatusCode::SYNC_DATABASE_ERROR_NOT_FOUND);
        assert_eq!(map(2), SyncStatusCode::SYNC_DATABASE_ERROR_CORRUPTION);
        assert_eq!(map(3), SyncStatusCode::SYNC_DATABASE_ERROR_IO_ERROR);
        assert_eq!(map(4), SyncStatusCode::SYNC_DATABASE_ERROR_FAILED);
    }

    #[test]
    fn file_errors_round_trip_including_unknown_values() {
        assert_eq!(
            file_error_to_sync_status_code(FileErrorCode::FILE_OK),
            SyncStatusCode::SYNC_STATUS_OK
        );
        assert_eq!(
            file_error_to_sync_status_code(FileErrorCode::FILE_ERROR_NO_SPACE),
            SyncStatusCode::SYNC_FILE_ERROR_NO_SPACE
        );
        assert_eq!(
            sync_status_code_to_file_error(SyncStatusCode::SYNC_FILE_ERROR_NOT_EMPTY),
            FileErrorCode::FILE_ERROR_NOT_EMPTY
        );
        // A value that is not a file error keeps its number both ways.
        let unknown = SyncStatusCode::SYNC_STATUS_FAILED;
        assert_eq!(
            sync_status_code_to_file_error(unknown),
            FileErrorCode(-1001)
        );
        assert_eq!(
            file_error_to_sync_status_code(FileErrorCode(-1001)),
            unknown
        );
    }

    #[test]
    #[should_panic]
    fn file_error_max_is_not_a_file_error() {
        let _ = file_error_to_sync_status_code(FileErrorCode::FILE_ERROR_MAX);
    }
}
