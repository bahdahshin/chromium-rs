// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The status of an IndexedDB backing store operation.
//!
//! Port of `content/browser/indexed_db/status.{h,cc}`.
//!
//! The LevelDB status class and the LevelDB environment helpers are not in the
//! source tree that this crate is ported from, so they are the
//! [`LevelDbStatus`] trait. The `sql::Database` error accessors are the
//! [`SqlDatabaseErrors`] trait.

use std::fmt;
use std::rc::Rc;

use sql_s1::error_delegate_util::is_error_catastrophic;
use sql_s1::sqlite_result_code::to_sqlite_result_code;
use sql_s1::sqlite_result_code_values::SqliteResultCode;

use crate::histograms::histograms;

/// The values of `leveldb_env::LevelDBStatusValue`. The C++ header is not in
/// the source tree, so the numbers are not compared with it. They are only
/// used as histogram samples.
pub mod leveldb_env {
    pub const LEVELDB_STATUS_OK: i64 = 0;
    pub const LEVELDB_STATUS_NOT_FOUND: i64 = 1;
    pub const LEVELDB_STATUS_CORRUPTION: i64 = 2;
    pub const LEVELDB_STATUS_INVALID_ARGUMENT: i64 = 3;
    pub const LEVELDB_STATUS_IO_ERROR: i64 = 4;
    pub const LEVELDB_STATUS_MAX: i64 = 100;
}

/// `leveldb::Status`, and the `leveldb_env` helpers for a status.
pub trait LevelDbStatus {
    /// `leveldb::Status::ok()`.
    fn ok(&self) -> bool;
    /// `leveldb::Status::IsNotFound()`.
    fn is_not_found(&self) -> bool;
    /// `leveldb::Status::IsCorruption()`.
    fn is_corruption(&self) -> bool;
    /// `leveldb::Status::IsIOError()`.
    fn is_io_error(&self) -> bool;
    /// `leveldb::Status::ToString()`.
    fn to_string_repr(&self) -> String;
    /// `leveldb_env::IndicatesDiskFull`.
    fn indicates_disk_full(&self) -> bool;
    /// `leveldb_env::GetLevelDBStatusUMAValue`.
    fn uma_value(&self) -> i64;
}

/// `sql::Database`: the error that the last operation left.
pub trait SqlDatabaseErrors {
    /// `GetErrorCode()`: the SQLite error code.
    fn get_error_code(&self) -> i32;
    /// `GetErrorMessage()`.
    fn get_error_message(&self) -> String;
}

/// `content::indexed_db::Status::Type`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StatusType {
    Ok = 0,
    NotFound = 1,
    Corruption = 2,
    InvalidArgument = 3,
    IoError = 4,
    DatabaseEngine = 5,
}

/// `content::indexed_db::Status`: a backing store status code and optionally
/// an error message.
#[derive(Clone)]
pub struct Status {
    type_: StatusType,
    leveldb_status: Option<Rc<dyn LevelDbStatus>>,
    sqlite_code: Option<SqliteResultCode>,
    msg: String,
}

impl Default for Status {
    /// The OK status.
    fn default() -> Self {
        Self {
            type_: StatusType::Ok,
            leveldb_status: None,
            sqlite_code: None,
            msg: "OK".to_owned(),
        }
    }
}

impl Status {
    /// Wraps the LevelDB status.
    pub fn from_leveldb_status(status: Rc<dyn LevelDbStatus>) -> Self {
        Self {
            type_: if status.ok() {
                StatusType::Ok
            } else {
                StatusType::DatabaseEngine
            },
            leveldb_status: Some(status),
            sqlite_code: None,
            msg: String::new(),
        }
    }

    /// Wraps the SQLite error code and message of the last operation on `db`.
    pub fn from_sql_database(db: &dyn SqlDatabaseErrors) -> Self {
        Self {
            type_: StatusType::DatabaseEngine,
            leveldb_status: None,
            sqlite_code: Some(to_sqlite_result_code(db.get_error_code())),
            msg: db.get_error_message(),
        }
    }

    fn new(type_: StatusType, msg: &str) -> Self {
        assert!(!msg.is_empty(), "a status needs a message");
        Self {
            type_,
            leveldb_status: None,
            sqlite_code: None,
            msg: msg.to_owned(),
        }
    }

    /// `Status::OK()`.
    pub fn ok_status() -> Self {
        Self::default()
    }

    /// `Status::InvalidArgument(msg)`.
    ///
    /// # Panics
    ///
    /// Panics if `msg` is empty, as the C++ `CHECK` does.
    pub fn invalid_argument(msg: &str) -> Self {
        Self::new(StatusType::InvalidArgument, msg)
    }

    /// `Status::NotFound(msg)`.
    ///
    /// # Panics
    ///
    /// Panics if `msg` is empty, as the C++ `CHECK` does.
    pub fn not_found(msg: &str) -> Self {
        Self::new(StatusType::NotFound, msg)
    }

    /// `Status::IOError(msg)`. The C++ default for `msg` is empty, which its
    /// `CHECK` rejects, so every call needs a message.
    ///
    /// # Panics
    ///
    /// Panics if `msg` is empty, as the C++ `CHECK` does.
    pub fn io_error(msg: &str) -> Self {
        Self::new(StatusType::IoError, msg)
    }

    /// `Status::Corruption(msg)`.
    ///
    /// # Panics
    ///
    /// Panics if `msg` is empty, as the C++ `CHECK` does.
    pub fn corruption(msg: &str) -> Self {
        Self::new(StatusType::Corruption, msg)
    }

    /// `ok()`: whether the status is a success.
    pub fn ok(&self) -> bool {
        self.type_ == StatusType::Ok
            || self
                .leveldb_status
                .as_ref()
                .is_some_and(|status| status.ok())
    }

    /// `IsNotFound()`.
    pub fn is_not_found(&self) -> bool {
        self.type_ == StatusType::NotFound
            || self
                .leveldb_status
                .as_ref()
                .is_some_and(|status| status.is_not_found())
    }

    /// `IsCorruption()`: also true for a catastrophic SQLite error.
    pub fn is_corruption(&self) -> bool {
        self.type_ == StatusType::Corruption
            || self
                .leveldb_status
                .as_ref()
                .is_some_and(|status| status.is_corruption())
            || self
                .sqlite_code
                .is_some_and(|code| is_error_catastrophic(code.0))
    }

    /// `IsIOError()`: also true for the SQLite I/O and generic errors.
    pub fn is_io_error(&self) -> bool {
        self.type_ == StatusType::IoError
            || self
                .leveldb_status
                .as_ref()
                .is_some_and(|status| status.is_io_error())
            || self.sqlite_code == Some(SqliteResultCode::IO)
            || self.sqlite_code == Some(SqliteResultCode::ERROR)
    }

    /// `IsInvalidArgument()`.
    pub fn is_invalid_argument(&self) -> bool {
        self.type_ == StatusType::InvalidArgument
    }

    /// `Log(histogram_name)`: records the type.
    pub fn log(&self, histogram_name: &str) {
        histograms().record(histogram_name, self.type_ as i64);
    }

    /// `IndicatesDiskFull()`.
    pub fn indicates_disk_full(&self) -> bool {
        self.leveldb_status
            .as_ref()
            .is_some_and(|status| status.indicates_disk_full())
            || self.sqlite_code == Some(SqliteResultCode::FULL_DISK)
    }

    /// `LogLevelDbStatus(histogram_name)`: records the LevelDB status value.
    ///
    /// # Panics
    ///
    /// Panics for a database engine status without a LevelDB status.
    pub fn log_level_db_status(&self, histogram_name: &str) {
        use leveldb_env::*;
        let value = match self.type_ {
            StatusType::Ok => LEVELDB_STATUS_OK,
            StatusType::NotFound => LEVELDB_STATUS_NOT_FOUND,
            StatusType::Corruption => LEVELDB_STATUS_CORRUPTION,
            StatusType::InvalidArgument => LEVELDB_STATUS_INVALID_ARGUMENT,
            StatusType::IoError => LEVELDB_STATUS_IO_ERROR,
            StatusType::DatabaseEngine => {
                let Some(status) = self.leveldb_status.as_ref() else {
                    unreachable!("a database engine status has a LevelDB status");
                };
                status.uma_value()
            }
        };
        histograms().record(histogram_name, value);
    }
}

impl fmt::Display for Status {
    /// `ToString()`: the LevelDB text if there is one, else the message. The
    /// OK status prints as "OK".
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.leveldb_status.as_ref() {
            Some(status) => f.write_str(&status.to_string_repr()),
            None => f.write_str(&self.msg),
        }
    }
}

/// `Status::leveldb_status()`: the LevelDB status, if there is one.
impl Status {
    pub fn leveldb_status(&self) -> Option<&dyn LevelDbStatus> {
        self.leveldb_status.as_deref()
    }

    /// `Status::sqlite_code()`: the SQLite result code, if there is one.
    pub fn sqlite_code(&self) -> Option<SqliteResultCode> {
        self.sqlite_code
    }
}

/// `StatusOr<T>`: a value, or the status that explains why there is none.
pub type StatusOr<T> = Result<T, Status>;

/// `IDB_RETURN_IF_ERROR_AND_DO`: returns the status if `expr` is an error,
/// after running `on_error`.
#[macro_export]
macro_rules! idb_return_if_error_and_do {
    ($expr:expr, $on_error:expr) => {{
        let status: $crate::status::Status = $expr;
        if !status.ok() {
            $on_error;
            return status;
        }
    }};
}

/// `IDB_RETURN_IF_ERROR`: returns the status if `expr` is an error.
#[macro_export]
macro_rules! idb_return_if_error {
    ($expr:expr) => {
        $crate::idb_return_if_error_and_do!($expr, {})
    };
}
