// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sql/sqlite_result_code_values.h` and `.cc`.
//!
//! The C++ enums are `enum class ... : int`, and C++ accepts any `int` in them.
//! So [`SqliteResultCode`] and [`SqliteErrorCode`] are newtypes over `i32`, with
//! one associated constant per enumerator. [`SqliteLoggedResultCode`] has only
//! the values in the header, so it is a Rust enum.
//!
//! The `static_assert`s in the `.cc` file compare each value with `sqlite3.h`,
//! which is not in this crate. The values here are the ones in the header.

use std::fmt;

/// `sql::SqliteResultCode`: a SQLite result code, primary or extended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SqliteResultCode(pub i32);

impl SqliteResultCode {
    /// `kOk`: `SQLITE_OK`.
    pub const OK: SqliteResultCode = SqliteResultCode(0);
    /// `kError`: `SQLITE_ERROR`.
    pub const ERROR: SqliteResultCode = SqliteResultCode(1);
    /// `kInternal`: `SQLITE_INTERNAL`.
    pub const INTERNAL: SqliteResultCode = SqliteResultCode(2);
    /// `kPermission`: `SQLITE_PERM`.
    pub const PERMISSION: SqliteResultCode = SqliteResultCode(3);
    /// `kAbort`: `SQLITE_ABORT`.
    pub const ABORT: SqliteResultCode = SqliteResultCode(4);
    /// `kBusy`: `SQLITE_BUSY`.
    pub const BUSY: SqliteResultCode = SqliteResultCode(5);
    /// `kLocked`: `SQLITE_LOCKED`.
    pub const LOCKED: SqliteResultCode = SqliteResultCode(6);
    /// `kNoMemory`: `SQLITE_NOMEM`.
    pub const NO_MEMORY: SqliteResultCode = SqliteResultCode(7);
    /// `kReadOnly`: `SQLITE_READONLY`.
    pub const READ_ONLY: SqliteResultCode = SqliteResultCode(8);
    /// `kInterrupt`: `SQLITE_INTERRUPT`.
    pub const INTERRUPT: SqliteResultCode = SqliteResultCode(9);
    /// `kIo`: `SQLITE_IOERR`.
    pub const IO: SqliteResultCode = SqliteResultCode(10);
    /// `kCorrupt`: `SQLITE_CORRUPT`.
    pub const CORRUPT: SqliteResultCode = SqliteResultCode(11);
    /// `kNotFound`: `SQLITE_NOTFOUND`.
    pub const NOT_FOUND: SqliteResultCode = SqliteResultCode(12);
    /// `kFullDisk`: `SQLITE_FULL`.
    pub const FULL_DISK: SqliteResultCode = SqliteResultCode(13);
    /// `kCantOpen`: `SQLITE_CANTOPEN`.
    pub const CANT_OPEN: SqliteResultCode = SqliteResultCode(14);
    /// `kLockingProtocol`: `SQLITE_PROTOCOL`.
    pub const LOCKING_PROTOCOL: SqliteResultCode = SqliteResultCode(15);
    /// `kEmpty`: `SQLITE_EMPTY`.
    pub const EMPTY: SqliteResultCode = SqliteResultCode(16);
    /// `kSchemaChanged`: `SQLITE_SCHEMA`.
    pub const SCHEMA_CHANGED: SqliteResultCode = SqliteResultCode(17);
    /// `kTooBig`: `SQLITE_TOOBIG`.
    pub const TOO_BIG: SqliteResultCode = SqliteResultCode(18);
    /// `kConstraint`: `SQLITE_CONSTRAINT`.
    pub const CONSTRAINT: SqliteResultCode = SqliteResultCode(19);
    /// `kTypeMismatch`: `SQLITE_MISMATCH`.
    pub const TYPE_MISMATCH: SqliteResultCode = SqliteResultCode(20);
    /// `kApiMisuse`: `SQLITE_MISUSE`.
    pub const API_MISUSE: SqliteResultCode = SqliteResultCode(21);
    /// `kNoLargeFileSupport`: `SQLITE_NOLFS`.
    pub const NO_LARGE_FILE_SUPPORT: SqliteResultCode = SqliteResultCode(22);
    /// `kUnauthorized`: `SQLITE_AUTH`.
    pub const UNAUTHORIZED: SqliteResultCode = SqliteResultCode(23);
    /// `kFormat`: `SQLITE_FORMAT`.
    pub const FORMAT: SqliteResultCode = SqliteResultCode(24);
    /// `kIndexRange`: `SQLITE_RANGE`.
    pub const INDEX_RANGE: SqliteResultCode = SqliteResultCode(25);
    /// `kNotADatabase`: `SQLITE_NOTADB`.
    pub const NOT_A_DATABASE: SqliteResultCode = SqliteResultCode(26);
    /// `kLoggingNotice`: `SQLITE_NOTICE`.
    pub const LOGGING_NOTICE: SqliteResultCode = SqliteResultCode(27);
    /// `kLoggingWarning`: `SQLITE_WARNING`.
    pub const LOGGING_WARNING: SqliteResultCode = SqliteResultCode(28);
    /// `kMoved`: `SQLITE_MOVED`.
    pub const MOVED: SqliteResultCode = SqliteResultCode(29);
    /// `kRow`: `SQLITE_ROW`.
    pub const ROW: SqliteResultCode = SqliteResultCode(100);
    /// `kDone`: `SQLITE_DONE`.
    pub const DONE: SqliteResultCode = SqliteResultCode(101);
    /// `kLoadPermanently`: `SQLITE_OK_LOAD_PERMANENTLY`.
    pub const LOAD_PERMANENTLY: SqliteResultCode = SqliteResultCode(256);
    /// `kMissingCollatingSequence`: `SQLITE_ERROR_MISSING_COLLSEQ`.
    pub const MISSING_COLLATING_SEQUENCE: SqliteResultCode = SqliteResultCode(257);
    /// `kBusyRecovery`: `SQLITE_BUSY_RECOVERY`.
    pub const BUSY_RECOVERY: SqliteResultCode = SqliteResultCode(261);
    /// `kLockedSharedCache`: `SQLITE_LOCKED_SHAREDCACHE`.
    pub const LOCKED_SHARED_CACHE: SqliteResultCode = SqliteResultCode(262);
    /// `kReadOnlyRecovery`: `SQLITE_READONLY_RECOVERY`.
    pub const READ_ONLY_RECOVERY: SqliteResultCode = SqliteResultCode(264);
    /// `kIoRead`: `SQLITE_IOERR_READ`.
    pub const IO_READ: SqliteResultCode = SqliteResultCode(266);
    /// `kCorruptVirtualTable`: `SQLITE_CORRUPT_VTAB`.
    pub const CORRUPT_VIRTUAL_TABLE: SqliteResultCode = SqliteResultCode(267);
    /// `kCantOpenNoTemporaryDirectory`: `SQLITE_CANTOPEN_NOTEMPDIR`.
    pub const CANT_OPEN_NO_TEMPORARY_DIRECTORY: SqliteResultCode = SqliteResultCode(270);
    /// `kConstraintCheck`: `SQLITE_CONSTRAINT_CHECK`.
    pub const CONSTRAINT_CHECK: SqliteResultCode = SqliteResultCode(275);
    /// `kUnauthorizedUser`: `SQLITE_AUTH_USER`.
    pub const UNAUTHORIZED_USER: SqliteResultCode = SqliteResultCode(279);
    /// `kLoggingNoticeRecoverWal`: `SQLITE_NOTICE_RECOVER_WAL`.
    pub const LOGGING_NOTICE_RECOVER_WAL: SqliteResultCode = SqliteResultCode(283);
    /// `kLoggingWarningAutoIndex`: `SQLITE_WARNING_AUTOINDEX`.
    pub const LOGGING_WARNING_AUTO_INDEX: SqliteResultCode = SqliteResultCode(284);
    /// `kOkSymlink`: `SQLITE_OK_SYMLINK`.
    pub const OK_SYMLINK: SqliteResultCode = SqliteResultCode(512);
    /// `kRetryPreparedStatement`: `SQLITE_ERROR_RETRY`.
    pub const RETRY_PREPARED_STATEMENT: SqliteResultCode = SqliteResultCode(513);
    /// `kAbortRollback`: `SQLITE_ABORT_ROLLBACK`.
    pub const ABORT_ROLLBACK: SqliteResultCode = SqliteResultCode(516);
    /// `kBusySnapshot`: `SQLITE_BUSY_SNAPSHOT`.
    pub const BUSY_SNAPSHOT: SqliteResultCode = SqliteResultCode(517);
    /// `kLockedVirtualTable`: `SQLITE_LOCKED_VTAB`.
    pub const LOCKED_VIRTUAL_TABLE: SqliteResultCode = SqliteResultCode(518);
    /// `kReadOnlyCantLock`: `SQLITE_READONLY_CANTLOCK`.
    pub const READ_ONLY_CANT_LOCK: SqliteResultCode = SqliteResultCode(520);
    /// `kIoShortRead`: `SQLITE_IOERR_SHORT_READ`.
    pub const IO_SHORT_READ: SqliteResultCode = SqliteResultCode(522);
    /// `kCorruptSequence`: `SQLITE_CORRUPT_SEQUENCE`.
    pub const CORRUPT_SEQUENCE: SqliteResultCode = SqliteResultCode(523);
    /// `kCantOpenIsDir`: `SQLITE_CANTOPEN_ISDIR`.
    pub const CANT_OPEN_IS_DIR: SqliteResultCode = SqliteResultCode(526);
    /// `kConstraintCommitHook`: `SQLITE_CONSTRAINT_COMMITHOOK`.
    pub const CONSTRAINT_COMMIT_HOOK: SqliteResultCode = SqliteResultCode(531);
    /// `kLoggingNoticeRecoverRollback`: `SQLITE_NOTICE_RECOVER_ROLLBACK`.
    pub const LOGGING_NOTICE_RECOVER_ROLLBACK: SqliteResultCode = SqliteResultCode(539);
    /// `kErrorSnapshot`: `SQLITE_ERROR_SNAPSHOT`.
    pub const ERROR_SNAPSHOT: SqliteResultCode = SqliteResultCode(769);
    /// `kBusyTimeout`: `SQLITE_BUSY_TIMEOUT`.
    pub const BUSY_TIMEOUT: SqliteResultCode = SqliteResultCode(773);
    /// `kReadOnlyRollback`: `SQLITE_READONLY_ROLLBACK`.
    pub const READ_ONLY_ROLLBACK: SqliteResultCode = SqliteResultCode(776);
    /// `kIoWrite`: `SQLITE_IOERR_WRITE`.
    pub const IO_WRITE: SqliteResultCode = SqliteResultCode(778);
    /// `kCorruptIndex`: `SQLITE_CORRUPT_INDEX`.
    pub const CORRUPT_INDEX: SqliteResultCode = SqliteResultCode(779);
    /// `kCantOpenFullPath`: `SQLITE_CANTOPEN_FULLPATH`.
    pub const CANT_OPEN_FULL_PATH: SqliteResultCode = SqliteResultCode(782);
    /// `kConstraintForeignKey`: `SQLITE_CONSTRAINT_FOREIGNKEY`.
    pub const CONSTRAINT_FOREIGN_KEY: SqliteResultCode = SqliteResultCode(787);
    /// `kLoggingNoticeResumableBulkUpdate`: `SQLITE_NOTICE_RBU`.
    pub const LOGGING_NOTICE_RESUMABLE_BULK_UPDATE: SqliteResultCode = SqliteResultCode(795);
    /// `kErrorReservesize`: `SQLITE_ERROR_RESERVESIZE`.
    pub const ERROR_RESERVESIZE: SqliteResultCode = SqliteResultCode(1025);
    /// `kReadOnlyDbMoved`: `SQLITE_READONLY_DBMOVED`.
    pub const READ_ONLY_DB_MOVED: SqliteResultCode = SqliteResultCode(1032);
    /// `kIoFsync`: `SQLITE_IOERR_FSYNC`.
    pub const IO_FSYNC: SqliteResultCode = SqliteResultCode(1034);
    /// `kCantOpenConvertPath`: `SQLITE_CANTOPEN_CONVPATH`.
    pub const CANT_OPEN_CONVERT_PATH: SqliteResultCode = SqliteResultCode(1038);
    /// `kConstraintFunction`: `SQLITE_CONSTRAINT_FUNCTION`.
    pub const CONSTRAINT_FUNCTION: SqliteResultCode = SqliteResultCode(1043);
    /// `kErrorKey`: `SQLITE_ERROR_KEY`.
    pub const ERROR_KEY: SqliteResultCode = SqliteResultCode(1281);
    /// `kReadOnlyCantInit`: `SQLITE_READONLY_CANTINIT`.
    pub const READ_ONLY_CANT_INIT: SqliteResultCode = SqliteResultCode(1288);
    /// `kIoDirFsync`: `SQLITE_IOERR_DIR_FSYNC`.
    pub const IO_DIR_FSYNC: SqliteResultCode = SqliteResultCode(1290);
    /// `kCantOpenDirtyWal`: `SQLITE_CANTOPEN_DIRTYWAL`.
    pub const CANT_OPEN_DIRTY_WAL: SqliteResultCode = SqliteResultCode(1294);
    /// `kConstraintNotNull`: `SQLITE_CONSTRAINT_NOTNULL`.
    pub const CONSTRAINT_NOT_NULL: SqliteResultCode = SqliteResultCode(1299);
    /// `kErrorUnable`: `SQLITE_ERROR_UNABLE`.
    pub const ERROR_UNABLE: SqliteResultCode = SqliteResultCode(1537);
    /// `kReadOnlyDirectory`: `SQLITE_READONLY_DIRECTORY`.
    pub const READ_ONLY_DIRECTORY: SqliteResultCode = SqliteResultCode(1544);
    /// `kIoTruncate`: `SQLITE_IOERR_TRUNCATE`.
    pub const IO_TRUNCATE: SqliteResultCode = SqliteResultCode(1546);
    /// `kCantOpenSymlink`: `SQLITE_CANTOPEN_SYMLINK`.
    pub const CANT_OPEN_SYMLINK: SqliteResultCode = SqliteResultCode(1550);
    /// `kConstraintPrimaryKey`: `SQLITE_CONSTRAINT_PRIMARYKEY`.
    pub const CONSTRAINT_PRIMARY_KEY: SqliteResultCode = SqliteResultCode(1555);
    /// `kIoFstat`: `SQLITE_IOERR_FSTAT`.
    pub const IO_FSTAT: SqliteResultCode = SqliteResultCode(1802);
    /// `kConstraintTrigger`: `SQLITE_CONSTRAINT_TRIGGER`.
    pub const CONSTRAINT_TRIGGER: SqliteResultCode = SqliteResultCode(1811);
    /// `kIoUnlock`: `SQLITE_IOERR_UNLOCK`.
    pub const IO_UNLOCK: SqliteResultCode = SqliteResultCode(2058);
    /// `kConstraintUnique`: `SQLITE_CONSTRAINT_UNIQUE`.
    pub const CONSTRAINT_UNIQUE: SqliteResultCode = SqliteResultCode(2067);
    /// `kIoReadLock`: `SQLITE_IOERR_RDLOCK`.
    pub const IO_READ_LOCK: SqliteResultCode = SqliteResultCode(2314);
    /// `kConstraintVirtualTable`: `SQLITE_CONSTRAINT_VTAB`.
    pub const CONSTRAINT_VIRTUAL_TABLE: SqliteResultCode = SqliteResultCode(2323);
    /// `kIoDelete`: `SQLITE_IOERR_DELETE`.
    pub const IO_DELETE: SqliteResultCode = SqliteResultCode(2570);
    /// `kConstraintRowId`: `SQLITE_CONSTRAINT_ROWID`.
    pub const CONSTRAINT_ROW_ID: SqliteResultCode = SqliteResultCode(2579);
    /// `kIoBlocked`: `SQLITE_IOERR_BLOCKED`.
    pub const IO_BLOCKED: SqliteResultCode = SqliteResultCode(2826);
    /// `kConstraintPinned`: `SQLITE_CONSTRAINT_PINNED`.
    pub const CONSTRAINT_PINNED: SqliteResultCode = SqliteResultCode(2835);
    /// `kIoNoMemory`: `SQLITE_IOERR_NOMEM`.
    pub const IO_NO_MEMORY: SqliteResultCode = SqliteResultCode(3082);
    /// `kConstraintDataType`: `SQLITE_CONSTRAINT_DATATYPE`.
    pub const CONSTRAINT_DATA_TYPE: SqliteResultCode = SqliteResultCode(3091);
    /// `kIoAccess`: `SQLITE_IOERR_ACCESS`.
    pub const IO_ACCESS: SqliteResultCode = SqliteResultCode(3338);
    /// `kIoCheckReservedLock`: `SQLITE_IOERR_CHECKRESERVEDLOCK`.
    pub const IO_CHECK_RESERVED_LOCK: SqliteResultCode = SqliteResultCode(3594);
    /// `kIoLock`: `SQLITE_IOERR_LOCK`.
    pub const IO_LOCK: SqliteResultCode = SqliteResultCode(3850);
    /// `kIoClose`: `SQLITE_IOERR_CLOSE`.
    pub const IO_CLOSE: SqliteResultCode = SqliteResultCode(4106);
    /// `kIoDirClose`: `SQLITE_IOERR_DIR_CLOSE`.
    pub const IO_DIR_CLOSE: SqliteResultCode = SqliteResultCode(4362);
    /// `kIoSharedMemoryOpen`: `SQLITE_IOERR_SHMOPEN`.
    pub const IO_SHARED_MEMORY_OPEN: SqliteResultCode = SqliteResultCode(4618);
    /// `kIoSharedMemorySize`: `SQLITE_IOERR_SHMSIZE`.
    pub const IO_SHARED_MEMORY_SIZE: SqliteResultCode = SqliteResultCode(4874);
    /// `kIoSharedMemoryLock`: `SQLITE_IOERR_SHMLOCK`.
    pub const IO_SHARED_MEMORY_LOCK: SqliteResultCode = SqliteResultCode(5130);
    /// `kIoSharedMemoryMap`: `SQLITE_IOERR_SHMMAP`.
    pub const IO_SHARED_MEMORY_MAP: SqliteResultCode = SqliteResultCode(5386);
    /// `kIoSeek`: `SQLITE_IOERR_SEEK`.
    pub const IO_SEEK: SqliteResultCode = SqliteResultCode(5642);
    /// `kIoDeleteNoEntry`: `SQLITE_IOERR_DELETE_NOENT`.
    pub const IO_DELETE_NO_ENTRY: SqliteResultCode = SqliteResultCode(5898);
    /// `kIoMemoryMapping`: `SQLITE_IOERR_MMAP`.
    pub const IO_MEMORY_MAPPING: SqliteResultCode = SqliteResultCode(6154);
    /// `kIoGetTemporaryPath`: `SQLITE_IOERR_GETTEMPPATH`.
    pub const IO_GET_TEMPORARY_PATH: SqliteResultCode = SqliteResultCode(6410);
    /// `kIoConvertPath`: `SQLITE_IOERR_CONVPATH`.
    pub const IO_CONVERT_PATH: SqliteResultCode = SqliteResultCode(6666);
    /// `kIoVfsNode`: `SQLITE_IOERR_VNODE`.
    pub const IO_VFS_NODE: SqliteResultCode = SqliteResultCode(6922);
    /// `kIoUnauthorized`: `SQLITE_IOERR_AUTH`.
    pub const IO_UNAUTHORIZED: SqliteResultCode = SqliteResultCode(7178);
    /// `kIoBeginAtomic`: `SQLITE_IOERR_BEGIN_ATOMIC`.
    pub const IO_BEGIN_ATOMIC: SqliteResultCode = SqliteResultCode(7434);
    /// `kIoCommitAtomic`: `SQLITE_IOERR_COMMIT_ATOMIC`.
    pub const IO_COMMIT_ATOMIC: SqliteResultCode = SqliteResultCode(7690);
    /// `kIoRollbackAtomic`: `SQLITE_IOERR_ROLLBACK_ATOMIC`.
    pub const IO_ROLLBACK_ATOMIC: SqliteResultCode = SqliteResultCode(7946);
    /// `kIoData`: `SQLITE_IOERR_DATA`.
    pub const IO_DATA: SqliteResultCode = SqliteResultCode(8202);
    /// `kIoCorruptFileSystem`: `SQLITE_IOERR_CORRUPTFS`.
    pub const IO_CORRUPT_FILE_SYSTEM: SqliteResultCode = SqliteResultCode(8458);
    /// `kIoInPage`: `SQLITE_IOERR_IN_PAGE`.
    pub const IO_IN_PAGE: SqliteResultCode = SqliteResultCode(8714);
    /// `kIoBadKey`: `SQLITE_IOERR_BADKEY`.
    pub const IO_BAD_KEY: SqliteResultCode = SqliteResultCode(8970);
    /// `kIoCodec`: `SQLITE_IOERR_CODEC`.
    pub const IO_CODEC: SqliteResultCode = SqliteResultCode(9226);
}

/// `sql::SqliteErrorCode`: a SQLite result code that is an error. Its values
/// are a subset of the values of [`SqliteResultCode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SqliteErrorCode(pub i32);

impl SqliteErrorCode {
    /// `kError`.
    pub const ERROR: SqliteErrorCode = SqliteErrorCode(1);
    /// `kInternal`.
    pub const INTERNAL: SqliteErrorCode = SqliteErrorCode(2);
    /// `kPermission`.
    pub const PERMISSION: SqliteErrorCode = SqliteErrorCode(3);
    /// `kAbort`.
    pub const ABORT: SqliteErrorCode = SqliteErrorCode(4);
    /// `kBusy`.
    pub const BUSY: SqliteErrorCode = SqliteErrorCode(5);
    /// `kLocked`.
    pub const LOCKED: SqliteErrorCode = SqliteErrorCode(6);
    /// `kNoMemory`.
    pub const NO_MEMORY: SqliteErrorCode = SqliteErrorCode(7);
    /// `kReadOnly`.
    pub const READ_ONLY: SqliteErrorCode = SqliteErrorCode(8);
    /// `kInterrupt`.
    pub const INTERRUPT: SqliteErrorCode = SqliteErrorCode(9);
    /// `kIo`.
    pub const IO: SqliteErrorCode = SqliteErrorCode(10);
    /// `kCorrupt`.
    pub const CORRUPT: SqliteErrorCode = SqliteErrorCode(11);
    /// `kNotFound`.
    pub const NOT_FOUND: SqliteErrorCode = SqliteErrorCode(12);
    /// `kFullDisk`.
    pub const FULL_DISK: SqliteErrorCode = SqliteErrorCode(13);
    /// `kCantOpen`.
    pub const CANT_OPEN: SqliteErrorCode = SqliteErrorCode(14);
    /// `kLockingProtocol`.
    pub const LOCKING_PROTOCOL: SqliteErrorCode = SqliteErrorCode(15);
    /// `kEmpty`.
    pub const EMPTY: SqliteErrorCode = SqliteErrorCode(16);
    /// `kSchemaChanged`.
    pub const SCHEMA_CHANGED: SqliteErrorCode = SqliteErrorCode(17);
    /// `kTooBig`.
    pub const TOO_BIG: SqliteErrorCode = SqliteErrorCode(18);
    /// `kConstraint`.
    pub const CONSTRAINT: SqliteErrorCode = SqliteErrorCode(19);
    /// `kTypeMismatch`.
    pub const TYPE_MISMATCH: SqliteErrorCode = SqliteErrorCode(20);
    /// `kApiMisuse`.
    pub const API_MISUSE: SqliteErrorCode = SqliteErrorCode(21);
    /// `kNoLargeFileSupport`.
    pub const NO_LARGE_FILE_SUPPORT: SqliteErrorCode = SqliteErrorCode(22);
    /// `kUnauthorized`.
    pub const UNAUTHORIZED: SqliteErrorCode = SqliteErrorCode(23);
    /// `kFormat`.
    pub const FORMAT: SqliteErrorCode = SqliteErrorCode(24);
    /// `kIndexRange`.
    pub const INDEX_RANGE: SqliteErrorCode = SqliteErrorCode(25);
    /// `kNotADatabase`.
    pub const NOT_A_DATABASE: SqliteErrorCode = SqliteErrorCode(26);
    /// `kLoggingNotice`.
    pub const LOGGING_NOTICE: SqliteErrorCode = SqliteErrorCode(27);
    /// `kLoggingWarning`.
    pub const LOGGING_WARNING: SqliteErrorCode = SqliteErrorCode(28);
    /// `kMoved`.
    pub const MOVED: SqliteErrorCode = SqliteErrorCode(29);
    /// `kMissingCollatingSequence`.
    pub const MISSING_COLLATING_SEQUENCE: SqliteErrorCode = SqliteErrorCode(257);
    /// `kBusyRecovery`.
    pub const BUSY_RECOVERY: SqliteErrorCode = SqliteErrorCode(261);
    /// `kLockedSharedCache`.
    pub const LOCKED_SHARED_CACHE: SqliteErrorCode = SqliteErrorCode(262);
    /// `kReadOnlyRecovery`.
    pub const READ_ONLY_RECOVERY: SqliteErrorCode = SqliteErrorCode(264);
    /// `kIoRead`.
    pub const IO_READ: SqliteErrorCode = SqliteErrorCode(266);
    /// `kCorruptVirtualTable`.
    pub const CORRUPT_VIRTUAL_TABLE: SqliteErrorCode = SqliteErrorCode(267);
    /// `kCantOpenNoTemporaryDirectory`.
    pub const CANT_OPEN_NO_TEMPORARY_DIRECTORY: SqliteErrorCode = SqliteErrorCode(270);
    /// `kConstraintCheck`.
    pub const CONSTRAINT_CHECK: SqliteErrorCode = SqliteErrorCode(275);
    /// `kUnauthorizedUser`.
    pub const UNAUTHORIZED_USER: SqliteErrorCode = SqliteErrorCode(279);
    /// `kLoggingNoticeRecoverWal`.
    pub const LOGGING_NOTICE_RECOVER_WAL: SqliteErrorCode = SqliteErrorCode(283);
    /// `kLoggingWarningAutoIndex`.
    pub const LOGGING_WARNING_AUTO_INDEX: SqliteErrorCode = SqliteErrorCode(284);
    /// `kRetryPreparedStatement`.
    pub const RETRY_PREPARED_STATEMENT: SqliteErrorCode = SqliteErrorCode(513);
    /// `kAbortRollback`.
    pub const ABORT_ROLLBACK: SqliteErrorCode = SqliteErrorCode(516);
    /// `kBusySnapshot`.
    pub const BUSY_SNAPSHOT: SqliteErrorCode = SqliteErrorCode(517);
    /// `kLockedVirtualTable`.
    pub const LOCKED_VIRTUAL_TABLE: SqliteErrorCode = SqliteErrorCode(518);
    /// `kReadOnlyCantLock`.
    pub const READ_ONLY_CANT_LOCK: SqliteErrorCode = SqliteErrorCode(520);
    /// `kIoShortRead`.
    pub const IO_SHORT_READ: SqliteErrorCode = SqliteErrorCode(522);
    /// `kCorruptSequence`.
    pub const CORRUPT_SEQUENCE: SqliteErrorCode = SqliteErrorCode(523);
    /// `kCantOpenIsDir`.
    pub const CANT_OPEN_IS_DIR: SqliteErrorCode = SqliteErrorCode(526);
    /// `kConstraintCommitHook`.
    pub const CONSTRAINT_COMMIT_HOOK: SqliteErrorCode = SqliteErrorCode(531);
    /// `kLoggingNoticeRecoverRollback`.
    pub const LOGGING_NOTICE_RECOVER_ROLLBACK: SqliteErrorCode = SqliteErrorCode(539);
    /// `kErrorSnapshot`.
    pub const ERROR_SNAPSHOT: SqliteErrorCode = SqliteErrorCode(769);
    /// `kBusyTimeout`.
    pub const BUSY_TIMEOUT: SqliteErrorCode = SqliteErrorCode(773);
    /// `kReadOnlyRollback`.
    pub const READ_ONLY_ROLLBACK: SqliteErrorCode = SqliteErrorCode(776);
    /// `kIoWrite`.
    pub const IO_WRITE: SqliteErrorCode = SqliteErrorCode(778);
    /// `kCorruptIndex`.
    pub const CORRUPT_INDEX: SqliteErrorCode = SqliteErrorCode(779);
    /// `kCantOpenFullPath`.
    pub const CANT_OPEN_FULL_PATH: SqliteErrorCode = SqliteErrorCode(782);
    /// `kConstraintForeignKey`.
    pub const CONSTRAINT_FOREIGN_KEY: SqliteErrorCode = SqliteErrorCode(787);
    /// `kLoggingNoticeResumableBulkUpdate`.
    pub const LOGGING_NOTICE_RESUMABLE_BULK_UPDATE: SqliteErrorCode = SqliteErrorCode(795);
    /// `kErrorReservesize`.
    pub const ERROR_RESERVESIZE: SqliteErrorCode = SqliteErrorCode(1025);
    /// `kReadOnlyDbMoved`.
    pub const READ_ONLY_DB_MOVED: SqliteErrorCode = SqliteErrorCode(1032);
    /// `kIoFsync`.
    pub const IO_FSYNC: SqliteErrorCode = SqliteErrorCode(1034);
    /// `kCantOpenConvertPath`.
    pub const CANT_OPEN_CONVERT_PATH: SqliteErrorCode = SqliteErrorCode(1038);
    /// `kConstraintFunction`.
    pub const CONSTRAINT_FUNCTION: SqliteErrorCode = SqliteErrorCode(1043);
    /// `kErrorKey`.
    pub const ERROR_KEY: SqliteErrorCode = SqliteErrorCode(1281);
    /// `kReadOnlyCantInit`.
    pub const READ_ONLY_CANT_INIT: SqliteErrorCode = SqliteErrorCode(1288);
    /// `kIoDirFsync`.
    pub const IO_DIR_FSYNC: SqliteErrorCode = SqliteErrorCode(1290);
    /// `kCantOpenDirtyWal`.
    pub const CANT_OPEN_DIRTY_WAL: SqliteErrorCode = SqliteErrorCode(1294);
    /// `kConstraintNotNull`.
    pub const CONSTRAINT_NOT_NULL: SqliteErrorCode = SqliteErrorCode(1299);
    /// `kErrorUnable`.
    pub const ERROR_UNABLE: SqliteErrorCode = SqliteErrorCode(1537);
    /// `kReadOnlyDirectory`.
    pub const READ_ONLY_DIRECTORY: SqliteErrorCode = SqliteErrorCode(1544);
    /// `kIoTruncate`.
    pub const IO_TRUNCATE: SqliteErrorCode = SqliteErrorCode(1546);
    /// `kCantOpenSymlink`.
    pub const CANT_OPEN_SYMLINK: SqliteErrorCode = SqliteErrorCode(1550);
    /// `kConstraintPrimaryKey`.
    pub const CONSTRAINT_PRIMARY_KEY: SqliteErrorCode = SqliteErrorCode(1555);
    /// `kIoFstat`.
    pub const IO_FSTAT: SqliteErrorCode = SqliteErrorCode(1802);
    /// `kConstraintTrigger`.
    pub const CONSTRAINT_TRIGGER: SqliteErrorCode = SqliteErrorCode(1811);
    /// `kIoUnlock`.
    pub const IO_UNLOCK: SqliteErrorCode = SqliteErrorCode(2058);
    /// `kConstraintUnique`.
    pub const CONSTRAINT_UNIQUE: SqliteErrorCode = SqliteErrorCode(2067);
    /// `kIoReadLock`.
    pub const IO_READ_LOCK: SqliteErrorCode = SqliteErrorCode(2314);
    /// `kConstraintVirtualTable`.
    pub const CONSTRAINT_VIRTUAL_TABLE: SqliteErrorCode = SqliteErrorCode(2323);
    /// `kIoDelete`.
    pub const IO_DELETE: SqliteErrorCode = SqliteErrorCode(2570);
    /// `kConstraintRowId`.
    pub const CONSTRAINT_ROW_ID: SqliteErrorCode = SqliteErrorCode(2579);
    /// `kIoBlocked`.
    pub const IO_BLOCKED: SqliteErrorCode = SqliteErrorCode(2826);
    /// `kConstraintPinned`.
    pub const CONSTRAINT_PINNED: SqliteErrorCode = SqliteErrorCode(2835);
    /// `kIoNoMemory`.
    pub const IO_NO_MEMORY: SqliteErrorCode = SqliteErrorCode(3082);
    /// `kConstraintDataType`.
    pub const CONSTRAINT_DATA_TYPE: SqliteErrorCode = SqliteErrorCode(3091);
    /// `kIoAccess`.
    pub const IO_ACCESS: SqliteErrorCode = SqliteErrorCode(3338);
    /// `kIoCheckReservedLock`.
    pub const IO_CHECK_RESERVED_LOCK: SqliteErrorCode = SqliteErrorCode(3594);
    /// `kIoLock`.
    pub const IO_LOCK: SqliteErrorCode = SqliteErrorCode(3850);
    /// `kIoClose`.
    pub const IO_CLOSE: SqliteErrorCode = SqliteErrorCode(4106);
    /// `kIoDirClose`.
    pub const IO_DIR_CLOSE: SqliteErrorCode = SqliteErrorCode(4362);
    /// `kIoSharedMemoryOpen`.
    pub const IO_SHARED_MEMORY_OPEN: SqliteErrorCode = SqliteErrorCode(4618);
    /// `kIoSharedMemorySize`.
    pub const IO_SHARED_MEMORY_SIZE: SqliteErrorCode = SqliteErrorCode(4874);
    /// `kIoSharedMemoryLock`.
    pub const IO_SHARED_MEMORY_LOCK: SqliteErrorCode = SqliteErrorCode(5130);
    /// `kIoSharedMemoryMap`.
    pub const IO_SHARED_MEMORY_MAP: SqliteErrorCode = SqliteErrorCode(5386);
    /// `kIoSeek`.
    pub const IO_SEEK: SqliteErrorCode = SqliteErrorCode(5642);
    /// `kIoDeleteNoEntry`.
    pub const IO_DELETE_NO_ENTRY: SqliteErrorCode = SqliteErrorCode(5898);
    /// `kIoMemoryMapping`.
    pub const IO_MEMORY_MAPPING: SqliteErrorCode = SqliteErrorCode(6154);
    /// `kIoGetTemporaryPath`.
    pub const IO_GET_TEMPORARY_PATH: SqliteErrorCode = SqliteErrorCode(6410);
    /// `kIoConvertPath`.
    pub const IO_CONVERT_PATH: SqliteErrorCode = SqliteErrorCode(6666);
    /// `kIoVfsNode`.
    pub const IO_VFS_NODE: SqliteErrorCode = SqliteErrorCode(6922);
    /// `kIoUnauthorized`.
    pub const IO_UNAUTHORIZED: SqliteErrorCode = SqliteErrorCode(7178);
    /// `kIoBeginAtomic`.
    pub const IO_BEGIN_ATOMIC: SqliteErrorCode = SqliteErrorCode(7434);
    /// `kIoCommitAtomic`.
    pub const IO_COMMIT_ATOMIC: SqliteErrorCode = SqliteErrorCode(7690);
    /// `kIoRollbackAtomic`.
    pub const IO_ROLLBACK_ATOMIC: SqliteErrorCode = SqliteErrorCode(7946);
    /// `kIoData`.
    pub const IO_DATA: SqliteErrorCode = SqliteErrorCode(8202);
    /// `kIoCorruptFileSystem`.
    pub const IO_CORRUPT_FILE_SYSTEM: SqliteErrorCode = SqliteErrorCode(8458);
    /// `kIoInPage`.
    pub const IO_IN_PAGE: SqliteErrorCode = SqliteErrorCode(8714);
    /// `kIoBadKey`.
    pub const IO_BAD_KEY: SqliteErrorCode = SqliteErrorCode(8970);
    /// `kIoCodec`.
    pub const IO_CODEC: SqliteErrorCode = SqliteErrorCode(9226);
}

/// `sql::SqliteLoggedResultCode`: the codes that are logged. These values are
/// persisted in logs, so they must not be renumbered or reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SqliteLoggedResultCode {
    NoError = 0,
    UnusedSqlite = 1,
    UnusedChrome = 2,
    Generic = 3,
    Permission = 4,
    Abort = 5,
    Busy = 6,
    ReadOnly = 7,
    Io = 8,
    Corrupt = 9,
    FullDisk = 10,
    CantOpen = 11,
    LockingProtocol = 12,
    SchemaChanged = 13,
    TooBig = 14,
    Constraint = 15,
    TypeMismatch = 16,
    NoLargeFileSupport = 17,
    NotADatabase = 18,
    BusyRecovery = 19,
    ReadOnlyRecovery = 20,
    IoRead = 21,
    ConstraintCheck = 22,
    AbortRollback = 23,
    BusySnapshot = 24,
    ReadOnlyCantLock = 25,
    IoShortRead = 26,
    CorruptSequence = 27,
    CantOpenIsDir = 28,
    ReadOnlyRollback = 29,
    IoWrite = 30,
    CorruptIndex = 31,
    ConstraintForeignKey = 32,
    ReadOnlyDbMoved = 33,
    IoFsync = 34,
    IoDirFsync = 35,
    ConstraintNotNull = 36,
    ReadOnlyDirectory = 37,
    IoTruncate = 38,
    ConstraintPrimaryKey = 39,
    IoFstat = 40,
    IoUnlock = 41,
    ConstraintUnique = 42,
    IoReadLock = 43,
    IoDelete = 44,
    ConstraintRowId = 45,
    ConstraintDataType = 46,
    IoAccess = 47,
    IoCheckReservedLock = 48,
    IoLock = 49,
    IoClose = 50,
    IoSeek = 51,
    IoDeleteNoEntry = 52,
    IoMemoryMapping = 53,
    IoGetTemporaryPath = 54,
    IoBeginAtomic = 55,
    IoCommitAtomic = 56,
    IoRollbackAtomic = 57,
    IoCorruptFileSystem = 58,
    IoInPage = 59,
    IoShmOpen = 60,
    IoShmSize = 61,
    IoShmLock = 62,
    IoShmMap = 63,
    Locked = 64,
}

impl fmt::Display for SqliteResultCode {
    /// `operator<<`: the number.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl fmt::Display for SqliteErrorCode {
    /// `operator<<`: the number, as the result code it is.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}
