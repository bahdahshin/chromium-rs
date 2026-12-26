// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sql/sqlite_result_code.h` and `sql/sqlite_result_code.cc`.
//!
//! The C++ code checks each result code in debug builds, when `DCHECK_IS_ON()`
//! is set. This port does the same checks when `debug_assertions` is on. The
//! unsupported-code `CHECK` in `FindResultCode` is always on, as in C++.

use std::collections::BTreeSet;

use chromium_base::metrics::Histograms;

use crate::sqlite_result_code_values::{SqliteErrorCode, SqliteLoggedResultCode, SqliteResultCode};

/// The mapping from each SQLite result code to its logged code. The entries are
/// in the order of the SQLite result codes, as in the C++ table. There are 32
/// primary codes and 82 extended codes.
const RESULT_CODE_MAPPING: [(i32, SqliteLoggedResultCode); 114] = [
    (SqliteResultCode::OK.0, SqliteLoggedResultCode::NoError),
    (SqliteResultCode::ERROR.0, SqliteLoggedResultCode::Generic),
    (
        SqliteResultCode::INTERNAL.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
    (
        SqliteResultCode::PERMISSION.0,
        SqliteLoggedResultCode::Permission,
    ),
    (SqliteResultCode::ABORT.0, SqliteLoggedResultCode::Abort),
    (SqliteResultCode::BUSY.0, SqliteLoggedResultCode::Busy),
    (SqliteResultCode::LOCKED.0, SqliteLoggedResultCode::Locked),
    (
        SqliteResultCode::NO_MEMORY.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::READ_ONLY.0,
        SqliteLoggedResultCode::ReadOnly,
    ),
    (
        SqliteResultCode::INTERRUPT.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (SqliteResultCode::IO.0, SqliteLoggedResultCode::Io),
    (SqliteResultCode::CORRUPT.0, SqliteLoggedResultCode::Corrupt),
    (
        SqliteResultCode::NOT_FOUND.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::FULL_DISK.0,
        SqliteLoggedResultCode::FullDisk,
    ),
    (
        SqliteResultCode::CANT_OPEN.0,
        SqliteLoggedResultCode::CantOpen,
    ),
    (
        SqliteResultCode::LOCKING_PROTOCOL.0,
        SqliteLoggedResultCode::LockingProtocol,
    ),
    (
        SqliteResultCode::EMPTY.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
    (
        SqliteResultCode::SCHEMA_CHANGED.0,
        SqliteLoggedResultCode::SchemaChanged,
    ),
    (SqliteResultCode::TOO_BIG.0, SqliteLoggedResultCode::TooBig),
    (
        SqliteResultCode::CONSTRAINT.0,
        SqliteLoggedResultCode::Constraint,
    ),
    (
        SqliteResultCode::TYPE_MISMATCH.0,
        SqliteLoggedResultCode::TypeMismatch,
    ),
    (
        SqliteResultCode::API_MISUSE.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::NO_LARGE_FILE_SUPPORT.0,
        SqliteLoggedResultCode::NoLargeFileSupport,
    ),
    (
        SqliteResultCode::UNAUTHORIZED.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::FORMAT.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
    (
        SqliteResultCode::INDEX_RANGE.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::NOT_A_DATABASE.0,
        SqliteLoggedResultCode::NotADatabase,
    ),
    (
        SqliteResultCode::LOGGING_NOTICE.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
    (
        SqliteResultCode::LOGGING_WARNING.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
    (
        SqliteResultCode::MOVED.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
    (SqliteResultCode::ROW.0, SqliteLoggedResultCode::NoError),
    (SqliteResultCode::DONE.0, SqliteLoggedResultCode::NoError),
    (
        SqliteResultCode::LOAD_PERMANENTLY.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
    (
        SqliteResultCode::MISSING_COLLATING_SEQUENCE.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::BUSY_RECOVERY.0,
        SqliteLoggedResultCode::BusyRecovery,
    ),
    (
        SqliteResultCode::LOCKED_SHARED_CACHE.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::READ_ONLY_RECOVERY.0,
        SqliteLoggedResultCode::ReadOnlyRecovery,
    ),
    (SqliteResultCode::IO_READ.0, SqliteLoggedResultCode::IoRead),
    (
        SqliteResultCode::CORRUPT_VIRTUAL_TABLE.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::CANT_OPEN_NO_TEMPORARY_DIRECTORY.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
    (
        SqliteResultCode::CONSTRAINT_CHECK.0,
        SqliteLoggedResultCode::ConstraintCheck,
    ),
    (
        SqliteResultCode::UNAUTHORIZED_USER.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::LOGGING_NOTICE_RECOVER_WAL.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
    (
        SqliteResultCode::LOGGING_WARNING_AUTO_INDEX.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
    (
        SqliteResultCode::OK_SYMLINK.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
    (
        SqliteResultCode::RETRY_PREPARED_STATEMENT.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
    (
        SqliteResultCode::ABORT_ROLLBACK.0,
        SqliteLoggedResultCode::AbortRollback,
    ),
    (
        SqliteResultCode::BUSY_SNAPSHOT.0,
        SqliteLoggedResultCode::BusySnapshot,
    ),
    (
        SqliteResultCode::LOCKED_VIRTUAL_TABLE.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::READ_ONLY_CANT_LOCK.0,
        SqliteLoggedResultCode::ReadOnlyCantLock,
    ),
    (
        SqliteResultCode::IO_SHORT_READ.0,
        SqliteLoggedResultCode::IoShortRead,
    ),
    (
        SqliteResultCode::CORRUPT_SEQUENCE.0,
        SqliteLoggedResultCode::CorruptSequence,
    ),
    (
        SqliteResultCode::CANT_OPEN_IS_DIR.0,
        SqliteLoggedResultCode::CantOpenIsDir,
    ),
    (
        SqliteResultCode::CONSTRAINT_COMMIT_HOOK.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::LOGGING_NOTICE_RECOVER_ROLLBACK.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
    (
        SqliteResultCode::ERROR_SNAPSHOT.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::BUSY_TIMEOUT.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::READ_ONLY_ROLLBACK.0,
        SqliteLoggedResultCode::ReadOnlyRollback,
    ),
    (
        SqliteResultCode::IO_WRITE.0,
        SqliteLoggedResultCode::IoWrite,
    ),
    (
        SqliteResultCode::CORRUPT_INDEX.0,
        SqliteLoggedResultCode::CorruptIndex,
    ),
    (
        SqliteResultCode::CANT_OPEN_FULL_PATH.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::CONSTRAINT_FOREIGN_KEY.0,
        SqliteLoggedResultCode::ConstraintForeignKey,
    ),
    (
        SqliteResultCode::LOGGING_NOTICE_RESUMABLE_BULK_UPDATE.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
    (
        SqliteResultCode::ERROR_RESERVESIZE.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
    (
        SqliteResultCode::READ_ONLY_DB_MOVED.0,
        SqliteLoggedResultCode::ReadOnlyDbMoved,
    ),
    (
        SqliteResultCode::IO_FSYNC.0,
        SqliteLoggedResultCode::IoFsync,
    ),
    (
        SqliteResultCode::CANT_OPEN_CONVERT_PATH.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::CONSTRAINT_FUNCTION.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::ERROR_KEY.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
    (
        SqliteResultCode::READ_ONLY_CANT_INIT.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
    (
        SqliteResultCode::IO_DIR_FSYNC.0,
        SqliteLoggedResultCode::IoDirFsync,
    ),
    (
        SqliteResultCode::CANT_OPEN_DIRTY_WAL.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
    (
        SqliteResultCode::CONSTRAINT_NOT_NULL.0,
        SqliteLoggedResultCode::ConstraintNotNull,
    ),
    (
        SqliteResultCode::ERROR_UNABLE.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::READ_ONLY_DIRECTORY.0,
        SqliteLoggedResultCode::ReadOnlyDirectory,
    ),
    (
        SqliteResultCode::IO_TRUNCATE.0,
        SqliteLoggedResultCode::IoTruncate,
    ),
    (
        SqliteResultCode::CANT_OPEN_SYMLINK.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::CONSTRAINT_PRIMARY_KEY.0,
        SqliteLoggedResultCode::ConstraintPrimaryKey,
    ),
    (
        SqliteResultCode::IO_FSTAT.0,
        SqliteLoggedResultCode::IoFstat,
    ),
    (
        SqliteResultCode::CONSTRAINT_TRIGGER.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::IO_UNLOCK.0,
        SqliteLoggedResultCode::IoUnlock,
    ),
    (
        SqliteResultCode::CONSTRAINT_UNIQUE.0,
        SqliteLoggedResultCode::ConstraintUnique,
    ),
    (
        SqliteResultCode::IO_READ_LOCK.0,
        SqliteLoggedResultCode::IoReadLock,
    ),
    (
        SqliteResultCode::CONSTRAINT_VIRTUAL_TABLE.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::IO_DELETE.0,
        SqliteLoggedResultCode::IoDelete,
    ),
    (
        SqliteResultCode::CONSTRAINT_ROW_ID.0,
        SqliteLoggedResultCode::ConstraintRowId,
    ),
    (
        SqliteResultCode::IO_BLOCKED.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
    (
        SqliteResultCode::CONSTRAINT_PINNED.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::IO_NO_MEMORY.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::CONSTRAINT_DATA_TYPE.0,
        SqliteLoggedResultCode::ConstraintDataType,
    ),
    (
        SqliteResultCode::IO_ACCESS.0,
        SqliteLoggedResultCode::IoAccess,
    ),
    (
        SqliteResultCode::IO_CHECK_RESERVED_LOCK.0,
        SqliteLoggedResultCode::IoCheckReservedLock,
    ),
    (SqliteResultCode::IO_LOCK.0, SqliteLoggedResultCode::IoLock),
    (
        SqliteResultCode::IO_CLOSE.0,
        SqliteLoggedResultCode::IoClose,
    ),
    (
        SqliteResultCode::IO_DIR_CLOSE.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
    (
        SqliteResultCode::IO_SHARED_MEMORY_OPEN.0,
        SqliteLoggedResultCode::IoShmOpen,
    ),
    (
        SqliteResultCode::IO_SHARED_MEMORY_SIZE.0,
        SqliteLoggedResultCode::IoShmSize,
    ),
    (
        SqliteResultCode::IO_SHARED_MEMORY_LOCK.0,
        SqliteLoggedResultCode::IoShmLock,
    ),
    (
        SqliteResultCode::IO_SHARED_MEMORY_MAP.0,
        SqliteLoggedResultCode::IoShmMap,
    ),
    (SqliteResultCode::IO_SEEK.0, SqliteLoggedResultCode::IoSeek),
    (
        SqliteResultCode::IO_DELETE_NO_ENTRY.0,
        SqliteLoggedResultCode::IoDeleteNoEntry,
    ),
    (
        SqliteResultCode::IO_MEMORY_MAPPING.0,
        SqliteLoggedResultCode::IoMemoryMapping,
    ),
    (
        SqliteResultCode::IO_GET_TEMPORARY_PATH.0,
        SqliteLoggedResultCode::IoGetTemporaryPath,
    ),
    (
        SqliteResultCode::IO_CONVERT_PATH.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::IO_VFS_NODE.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::IO_UNAUTHORIZED.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::IO_BEGIN_ATOMIC.0,
        SqliteLoggedResultCode::IoBeginAtomic,
    ),
    (
        SqliteResultCode::IO_COMMIT_ATOMIC.0,
        SqliteLoggedResultCode::IoCommitAtomic,
    ),
    (
        SqliteResultCode::IO_ROLLBACK_ATOMIC.0,
        SqliteLoggedResultCode::IoRollbackAtomic,
    ),
    (
        SqliteResultCode::IO_DATA.0,
        SqliteLoggedResultCode::UnusedChrome,
    ),
    (
        SqliteResultCode::IO_CORRUPT_FILE_SYSTEM.0,
        SqliteLoggedResultCode::IoCorruptFileSystem,
    ),
    (
        SqliteResultCode::IO_IN_PAGE.0,
        SqliteLoggedResultCode::IoInPage,
    ),
    (
        SqliteResultCode::IO_BAD_KEY.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
    (
        SqliteResultCode::IO_CODEC.0,
        SqliteLoggedResultCode::UnusedSqlite,
    ),
];

/// `FindResultCode`: the logged code of `sqlite_result_code`.
///
/// # Panics
///
/// If `sqlite_result_code` is not in the table. This is a `CHECK` in C++.
fn find_result_code(sqlite_result_code: i32) -> SqliteLoggedResultCode {
    match RESULT_CODE_MAPPING
        .iter()
        .find(|(result_code, _)| *result_code == sqlite_result_code)
    {
        Some((_, logged_code)) => *logged_code,
        None => panic!("Unsupported SQLite result code: {sqlite_result_code}"),
    }
}

/// `ToSqliteResultCode`: makes a [`SqliteResultCode`] from the number that SQLite
/// returned.
///
/// In debug builds this checks the code against the table. It panics if the code
/// is not known, or if SQLite returned a code that is only for its own use or
/// that Chrome never gets.
pub fn to_sqlite_result_code(sqlite_result_code: i32) -> SqliteResultCode {
    if cfg!(debug_assertions) {
        let logged_code = find_result_code(sqlite_result_code);
        debug_assert_ne!(
            logged_code,
            SqliteLoggedResultCode::UnusedSqlite,
            "SQLite reported code marked for internal use: {sqlite_result_code}"
        );
        // C++ logs (DVLOG) the code that should not show up in Chrome. Logging
        // is left out.
    }
    SqliteResultCode(sqlite_result_code)
}

/// `ToSqliteErrorCode`: makes a [`SqliteErrorCode`] from a result code that is an
/// error.
///
/// In debug builds this checks the code against the table, and panics if it is
/// not an error.
pub fn to_sqlite_error_code(sqlite_error_code: SqliteResultCode) -> SqliteErrorCode {
    if cfg!(debug_assertions) {
        let logged_code = find_result_code(sqlite_error_code.0);
        debug_assert_ne!(
            logged_code,
            SqliteLoggedResultCode::UnusedSqlite,
            "SQLite reported code marked for internal use: {sqlite_error_code}"
        );
        debug_assert_ne!(
            logged_code,
            SqliteLoggedResultCode::NoError,
            "ToSqliteErrorCode called with non-error result code: {sqlite_error_code}"
        );
    }
    SqliteErrorCode(sqlite_error_code.0)
}

/// `ToPrimaryResultCode`: the primary code of an extended code.
pub fn to_primary_result_code(extended_result_code: SqliteResultCode) -> SqliteResultCode {
    to_sqlite_result_code(extended_result_code.0 & 0xFF)
}

/// `ToPrimaryErrorCode`: the primary code of an extended error code.
pub fn to_primary_error_code(sqlite_error_code: SqliteErrorCode) -> SqliteErrorCode {
    to_sqlite_error_code(to_sqlite_result_code(sqlite_error_code.0 & 0xFF))
}

/// `IsSqliteSuccessCode`: whether `sqlite_result_code` is OK, ROW or DONE.
///
/// In debug builds this checks the answer against the table. It panics if the
/// code is marked for SQLite's own use, or is one that Chrome never gets.
pub fn is_sqlite_success_code(sqlite_result_code: SqliteResultCode) -> bool {
    let is_success = sqlite_result_code == SqliteResultCode::OK
        || sqlite_result_code == SqliteResultCode::ROW
        || sqlite_result_code == SqliteResultCode::DONE;

    if cfg!(debug_assertions) {
        let logged_code = find_result_code(sqlite_result_code.0);
        debug_assert_eq!(
            is_success,
            logged_code == SqliteLoggedResultCode::NoError,
            "is_sqlite_success_code logic disagrees with the code mapping for {sqlite_result_code}"
        );
        debug_assert_ne!(
            logged_code,
            SqliteLoggedResultCode::UnusedSqlite,
            "SQLite reported code marked for internal use: {sqlite_result_code}"
        );
        debug_assert_ne!(
            logged_code,
            SqliteLoggedResultCode::UnusedChrome,
            "SQLite reported code that should never show up in Chrome: {sqlite_result_code}"
        );
    }
    is_success
}

/// `ToSqliteLoggedResultCode`: the logged code of a SQLite result code.
///
/// # Panics
///
/// If the code is not in the table. This check is always on, as in C++. In debug
/// builds it also panics if the code is marked for SQLite's own use, or is one
/// that Chrome never gets.
pub fn to_sqlite_logged_result_code(sqlite_result_code: i32) -> SqliteLoggedResultCode {
    let logged_code = find_result_code(sqlite_result_code);
    debug_assert_ne!(
        logged_code,
        SqliteLoggedResultCode::UnusedSqlite,
        "SQLite reported code marked for internal use: {sqlite_result_code}"
    );
    debug_assert_ne!(
        logged_code,
        SqliteLoggedResultCode::UnusedChrome,
        "SQLite reported code that should never show up in Chrome: {sqlite_result_code}"
    );
    logged_code
}

/// `UmaHistogramSqliteResult`: records the logged code of `sqlite_result_code` in
/// the histogram `histogram_name`, as an enumeration.
///
/// # Panics
///
/// As [`to_sqlite_logged_result_code`].
pub fn uma_histogram_sqlite_result(
    histograms: &Histograms,
    histogram_name: &str,
    sqlite_result_code: i32,
) {
    let logged_code = to_sqlite_logged_result_code(sqlite_result_code);
    histograms.record(histogram_name, logged_code as i64);
}

/// `CheckSqliteLoggedResultCodeForTesting`: checks that the table is ordered and
/// that every number from 0 to 256 that is not in it is an unknown error to SQLite.
///
/// `sqlite_errstr` stands in for `sqlite3_errstr`, which is not in this crate. It
/// gives the message for a result code.
///
/// # Panics
///
/// If the table is out of order, or if an unmapped code has a known message. The
/// checks are made in debug builds only, as the C++ `DCHECK`s are.
pub fn check_sqlite_logged_result_code_for_testing(sqlite_errstr: impl Fn(i32) -> String) {
    if !cfg!(debug_assertions) {
        return;
    }
    // Ensure that error codes are in order.
    if let Some([lhs, _]) = RESULT_CODE_MAPPING
        .windows(2)
        .find(|pair| matches!(pair, [lhs, rhs] if lhs.0 >= rhs.0))
    {
        panic!("Mapping ordering broken at {{{}, {}}}", lhs.0, lhs.1 as i64);
    }

    let sqlite_result_codes: BTreeSet<i32> =
        RESULT_CODE_MAPPING.iter().map(|(code, _)| *code).collect();

    // SQLite has no special messages for extended errors, so only the primary
    // codes can be checked for holes in the message table.
    for result_code in 0..=256 {
        if sqlite_result_codes.contains(&result_code) {
            continue;
        }
        let error_message = sqlite_errstr(result_code);
        assert_eq!(
            error_message, "unknown error",
            "Unmapped SQLite result code: {result_code} SQLite message: {error_message}"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_sqlite_result_code_success() {
        assert_eq!(to_sqlite_result_code(0), SqliteResultCode::OK);
        assert_eq!(to_sqlite_result_code(101), SqliteResultCode::DONE);
        assert_eq!(to_sqlite_result_code(100), SqliteResultCode::ROW);
    }

    #[test]
    fn to_sqlite_result_code_primary_error_codes() {
        assert_eq!(to_sqlite_result_code(10), SqliteResultCode::IO);
        assert_eq!(to_sqlite_result_code(11), SqliteResultCode::CORRUPT);
        assert_eq!(to_sqlite_result_code(19), SqliteResultCode::CONSTRAINT);
    }

    #[test]
    fn to_sqlite_result_code_extended_error_codes() {
        assert_eq!(to_sqlite_result_code(266), SqliteResultCode::IO_READ);
        assert_eq!(to_sqlite_result_code(778), SqliteResultCode::IO_WRITE);
        assert_eq!(to_sqlite_result_code(779), SqliteResultCode::CORRUPT_INDEX);
        assert_eq!(
            to_sqlite_result_code(2067),
            SqliteResultCode::CONSTRAINT_UNIQUE
        );
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "Unsupported SQLite result code: -65536")]
    fn to_sqlite_result_code_missing_low_value() {
        to_sqlite_result_code(-65536);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "Unsupported SQLite result code: 65536")]
    fn to_sqlite_result_code_missing_high_value() {
        to_sqlite_result_code(65536);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "SQLite reported code marked for internal use: 2")]
    fn to_sqlite_result_code_sqlite_internal_error() {
        to_sqlite_result_code(2);
    }

    #[test]
    #[cfg(not(debug_assertions))]
    fn to_sqlite_result_code_sqlite_internal_error() {
        assert_eq!(to_sqlite_result_code(2), SqliteResultCode::INTERNAL);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "ToSqliteErrorCode called with non-error result code: 0")]
    fn to_sqlite_error_code_success_ok() {
        to_sqlite_error_code(SqliteResultCode::OK);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "ToSqliteErrorCode called with non-error result code: 101")]
    fn to_sqlite_error_code_success_done() {
        to_sqlite_error_code(SqliteResultCode::DONE);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "ToSqliteErrorCode called with non-error result code: 100")]
    fn to_sqlite_error_code_success_row() {
        to_sqlite_error_code(SqliteResultCode::ROW);
    }

    #[test]
    fn to_sqlite_error_code_primary_error_codes() {
        assert_eq!(
            to_sqlite_error_code(SqliteResultCode::IO),
            SqliteErrorCode::IO
        );
        assert_eq!(
            to_sqlite_error_code(SqliteResultCode::CORRUPT),
            SqliteErrorCode::CORRUPT
        );
        assert_eq!(
            to_sqlite_error_code(SqliteResultCode::CONSTRAINT),
            SqliteErrorCode::CONSTRAINT
        );
    }

    #[test]
    fn to_sqlite_error_code_extended_error_codes() {
        assert_eq!(
            to_sqlite_error_code(SqliteResultCode::IO_READ),
            SqliteErrorCode::IO_READ
        );
        assert_eq!(
            to_sqlite_error_code(SqliteResultCode::IO_WRITE),
            SqliteErrorCode::IO_WRITE
        );
        assert_eq!(
            to_sqlite_error_code(SqliteResultCode::CORRUPT_INDEX),
            SqliteErrorCode::CORRUPT_INDEX
        );
        assert_eq!(
            to_sqlite_error_code(SqliteResultCode::CONSTRAINT_UNIQUE),
            SqliteErrorCode::CONSTRAINT_UNIQUE
        );
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "SQLite reported code marked for internal use: 2")]
    fn to_sqlite_error_code_sqlite_internal_error() {
        to_sqlite_error_code(SqliteResultCode::INTERNAL);
    }

    #[test]
    #[cfg(not(debug_assertions))]
    fn to_sqlite_error_code_sqlite_internal_error() {
        assert_eq!(
            to_sqlite_error_code(SqliteResultCode::INTERNAL),
            SqliteErrorCode::INTERNAL
        );
    }

    #[test]
    fn to_sqlite_error_code_success() {
        assert!(is_sqlite_success_code(SqliteResultCode::OK));
        assert!(is_sqlite_success_code(SqliteResultCode::DONE));
        assert!(is_sqlite_success_code(SqliteResultCode::ROW));
    }

    #[test]
    fn is_sqlite_success_code_primary_error_codes() {
        assert!(!is_sqlite_success_code(SqliteResultCode::IO));
        assert!(!is_sqlite_success_code(SqliteResultCode::CORRUPT));
        assert!(!is_sqlite_success_code(SqliteResultCode::CONSTRAINT));
    }

    #[test]
    fn is_sqlite_success_code_extended_error_codes() {
        assert!(!is_sqlite_success_code(SqliteResultCode::IO_READ));
        assert!(!is_sqlite_success_code(SqliteResultCode::IO_WRITE));
        assert!(!is_sqlite_success_code(SqliteResultCode::CORRUPT_INDEX));
        assert!(!is_sqlite_success_code(SqliteResultCode::CONSTRAINT_UNIQUE));
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "SQLite reported code marked for internal use: 2")]
    fn is_sqlite_success_code_sqlite_internal_error() {
        is_sqlite_success_code(SqliteResultCode::INTERNAL);
    }

    #[test]
    #[cfg(not(debug_assertions))]
    fn is_sqlite_success_code_sqlite_internal_error() {
        assert!(!is_sqlite_success_code(SqliteResultCode::INTERNAL));
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "SQLite reported code that should never show up in Chrome: 12")]
    fn is_sqlite_success_code_chrome_bug_error() {
        is_sqlite_success_code(SqliteResultCode::NOT_FOUND);
    }

    #[test]
    #[cfg(not(debug_assertions))]
    fn is_sqlite_success_code_chrome_bug_error() {
        assert!(!is_sqlite_success_code(SqliteResultCode::NOT_FOUND));
    }

    #[test]
    fn to_sqlite_logged_result_code_success() {
        assert_eq!(
            to_sqlite_logged_result_code(0),
            SqliteLoggedResultCode::NoError
        );
        assert_eq!(
            to_sqlite_logged_result_code(101),
            SqliteLoggedResultCode::NoError
        );
        assert_eq!(
            to_sqlite_logged_result_code(100),
            SqliteLoggedResultCode::NoError
        );
    }

    #[test]
    fn to_sqlite_logged_result_code_primary_error_codes() {
        assert_eq!(to_sqlite_logged_result_code(10), SqliteLoggedResultCode::Io);
        assert_eq!(
            to_sqlite_logged_result_code(11),
            SqliteLoggedResultCode::Corrupt
        );
        assert_eq!(
            to_sqlite_logged_result_code(19),
            SqliteLoggedResultCode::Constraint
        );
    }

    #[test]
    fn to_sqlite_logged_result_code_extended_error_codes() {
        assert_eq!(
            to_sqlite_logged_result_code(266),
            SqliteLoggedResultCode::IoRead
        );
        assert_eq!(
            to_sqlite_logged_result_code(778),
            SqliteLoggedResultCode::IoWrite
        );
        assert_eq!(
            to_sqlite_logged_result_code(779),
            SqliteLoggedResultCode::CorruptIndex
        );
        assert_eq!(
            to_sqlite_logged_result_code(2067),
            SqliteLoggedResultCode::ConstraintUnique
        );
    }

    #[test]
    #[should_panic(expected = "Unsupported SQLite result code: -65536")]
    fn to_sqlite_logged_result_code_missing_low_value() {
        to_sqlite_logged_result_code(-65536);
    }

    #[test]
    #[should_panic(expected = "Unsupported SQLite result code: 65536")]
    fn to_sqlite_logged_result_code_missing_high_value() {
        to_sqlite_logged_result_code(65536);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "SQLite reported code marked for internal use: 2")]
    fn to_sqlite_logged_result_code_sqlite_internal_error() {
        to_sqlite_logged_result_code(2);
    }

    #[test]
    #[cfg(not(debug_assertions))]
    fn to_sqlite_logged_result_code_sqlite_internal_error() {
        assert_eq!(
            to_sqlite_logged_result_code(2),
            SqliteLoggedResultCode::UnusedSqlite
        );
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "SQLite reported code that should never show up in Chrome: 12")]
    fn to_sqlite_logged_result_code_chrome_bug_error() {
        to_sqlite_logged_result_code(12);
    }

    #[test]
    #[cfg(not(debug_assertions))]
    fn to_sqlite_logged_result_code_chrome_bug_error() {
        assert_eq!(
            to_sqlite_logged_result_code(12),
            SqliteLoggedResultCode::UnusedChrome
        );
    }

    #[test]
    fn uma_histogram_sqlite_result_success() {
        let histograms = Histograms::default();
        uma_histogram_sqlite_result(&histograms, "Sql.ResultTest", 0);
        assert_eq!(histograms.total("Sql.ResultTest"), 1);
        assert_eq!(
            histograms.count("Sql.ResultTest", SqliteLoggedResultCode::NoError as i64),
            1
        );
    }

    #[test]
    fn uma_histogram_sqlite_result_primary_error_code() {
        let histograms = Histograms::default();
        uma_histogram_sqlite_result(&histograms, "Sql.ResultTest", 11);
        assert_eq!(histograms.total("Sql.ResultTest"), 1);
        assert_eq!(
            histograms.count("Sql.ResultTest", SqliteLoggedResultCode::Corrupt as i64),
            1
        );
    }

    #[test]
    fn uma_histogram_sqlite_result_extended_error_code() {
        let histograms = Histograms::default();
        uma_histogram_sqlite_result(&histograms, "Sql.ResultTest", 779);
        assert_eq!(histograms.total("Sql.ResultTest"), 1);
        assert_eq!(
            histograms.count(
                "Sql.ResultTest",
                SqliteLoggedResultCode::CorruptIndex as i64
            ),
            1
        );
    }

    #[test]
    fn check_mapping() {
        check_sqlite_logged_result_code_for_testing(|_| "unknown error".to_owned());
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "Unmapped SQLite result code")]
    fn check_mapping_rejects_known_message_for_unmapped_code() {
        check_sqlite_logged_result_code_for_testing(|_| "some message".to_owned());
    }

    #[test]
    fn primary_and_error_code_helpers() {
        assert_eq!(
            to_primary_result_code(SqliteResultCode::IO_WRITE),
            SqliteResultCode::IO
        );
        assert_eq!(
            to_primary_error_code(SqliteErrorCode::CONSTRAINT_UNIQUE),
            SqliteErrorCode::CONSTRAINT
        );
    }
}
