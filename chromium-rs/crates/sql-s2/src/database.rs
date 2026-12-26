// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `sql/database.h` that [`crate::statement`], [`crate::transaction`]
//! and [`crate::meta_table`] use. `database.h` is not in this crate.
//!
//! [`SqliteStatement`] is the `sqlite3_stmt` API, and [`DatabaseHost`] is the
//! `sql::Database` API that the three classes call. The caller supplies both.
//! [`StatementRef`] is `sql::Database::StatementRef`, which this crate does port,
//! since [`crate::statement::Statement`] works on it.
//!
//! Return values of the `sqlite3_*` calls are SQLite result codes, as `i32`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use sql_s1::sqlite_result_code_values::SqliteErrorCode;
use sql_s1::statement_id::StatementId;

/// `SQLITE_OK`.
pub const SQLITE_OK: i32 = 0;
/// `SQLITE_INTEGER` in `sql::ColumnType`.
pub const SQLITE_INTEGER: i32 = 1;
/// `SQLITE_FLOAT` in `sql::ColumnType`.
pub const SQLITE_FLOAT: i32 = 2;
/// `SQLITE_TEXT` in `sql::ColumnType`.
pub const SQLITE_TEXT: i32 = 3;
/// `SQLITE_BLOB` in `sql::ColumnType`.
pub const SQLITE_BLOB: i32 = 4;
/// `SQLITE_NULL` in `sql::ColumnType`.
pub const SQLITE_NULL: i32 = 5;

/// The `sqlite3_stmt` calls that [`crate::statement::Statement`] makes. The
/// caller supplies an implementation. Parameters and columns are numbered as
/// SQLite numbers them: the parameters from 1, the columns from 0.
pub trait SqliteStatement {
    /// `sqlite3_sql`: the statement text with the parameters unbound.
    fn sql(&self) -> String;
    /// `sqlite3_expanded_sql`: the statement text with the bound values.
    fn expanded_sql(&self) -> String;
    /// `sqlite3_bind_parameter_count`.
    fn bind_parameter_count(&self) -> i32;
    /// `sqlite3_column_count`.
    fn column_count(&self) -> i32;
    /// `sqlite3_data_count`: the number of columns of the current row.
    fn data_count(&self) -> i32;
    /// `sqlite3_bind_null`.
    fn bind_null(&mut self, index: i32) -> i32;
    /// `sqlite3_bind_int64`. `sqlite3_bind_int` binds the same value.
    fn bind_int64(&mut self, index: i32, value: i64) -> i32;
    /// `sqlite3_bind_double`.
    fn bind_double(&mut self, index: i32, value: f64) -> i32;
    /// `sqlite3_bind_text` with `SQLITE_TRANSIENT`: the bytes are copied.
    fn bind_text(&mut self, index: i32, value: &[u8]) -> i32;
    /// `sqlite3_bind_blob` with `SQLITE_TRANSIENT`: the bytes are copied.
    fn bind_blob(&mut self, index: i32, value: &[u8]) -> i32;
    /// `sqlite3_bind_zeroblob`.
    fn bind_zeroblob(&mut self, index: i32, size: i32) -> i32;
    /// `sqlite3_step`.
    fn step(&mut self) -> i32;
    /// `sqlite3_reset`.
    fn reset(&mut self) -> i32;
    /// `sqlite3_clear_bindings`.
    fn clear_bindings(&mut self) -> i32;
    /// `sqlite3_column_type` of the current row.
    fn column_type(&self, column: i32) -> i32;
    /// `sqlite3_column_int64` of the current row.
    fn column_int64(&self, column: i32) -> i64;
    /// `sqlite3_column_double` of the current row.
    fn column_double(&self, column: i32) -> f64;
    /// `sqlite3_column_text` and `sqlite3_column_bytes` of the current row.
    fn column_text(&self, column: i32) -> Vec<u8>;
    /// `sqlite3_column_blob` and `sqlite3_column_bytes` of the current row.
    fn column_blob(&self, column: i32) -> Vec<u8>;
    /// `sqlite3_stmt_status(stmt, SQLITE_STMTSTATUS_VM_STEP, reset)`.
    fn vm_steps(&mut self, reset: bool) -> i32;
}

/// The `sql::Database` calls that the statement, transaction and meta table
/// classes make. Methods take `&self`, because the connection is shared.
pub trait DatabaseHost {
    /// `Database::is_open`.
    fn is_open(&self) -> bool;
    /// `Database::GetCachedStatement`: a statement that the database keeps.
    fn get_cached_statement(&self, id: StatementId, sql: &str) -> StatementRef;
    /// `Database::GetUniqueStatement`: a statement that is not kept.
    fn get_unique_statement(&self, sql: &str) -> StatementRef;
    /// `Database::Execute`: statements without parameters.
    fn execute(&self, sql: &str) -> bool;
    /// `Database::DoesTableExist`.
    fn does_table_exist(&self, name: &str) -> bool;
    /// `Database::Raze`.
    fn raze(&self) -> bool;
    /// `Database::BeginTransaction`.
    fn begin_transaction(&self) -> bool;
    /// `Database::CommitTransaction`.
    fn commit_transaction(&self) -> bool;
    /// `Database::RollbackTransaction`.
    fn rollback_transaction(&self);
    /// `Database::OnSqliteError`. `statement` is the text of the statement that
    /// failed, or `None` when the failing call was not a statement.
    fn on_sqlite_error(&self, error_code: SqliteErrorCode, statement: Option<&str>);
    /// `Database::ReleaseCacheMemoryIfNeeded`.
    fn release_cache_memory_if_needed(&self, implicit_change_performed: bool);
    /// `Database::histogram_tag`.
    fn histogram_tag(&self) -> &str;
    /// `Database::GetErrorCode`: the extended error code of the last call on
    /// the connection. The default is `SQLITE_ERROR`, which C++ returns when
    /// the database is not open. An implementation that does not track the
    /// last code keeps this default.
    fn get_error_code(&self) -> i32 {
        1
    }
    /// `Database::RecordTimingHistogram`: records `elapsed` in the histogram
    /// named `name_prefix` followed by the histogram tag.
    fn record_timing_histogram(&self, name_prefix: &str, elapsed: TimeDelta);
    /// `base::UmaHistogramCounts10000`: records `sample` in the histogram `name`.
    fn uma_histogram_counts_10000(&self, name: &str, sample: i32);
}

/// The state behind a [`StatementRef`].
struct StatementRefInner {
    /// `stmt_`: `None` when the statement is not valid.
    stmt: RefCell<Option<Box<dyn SqliteStatement>>>,
    /// `was_valid_`.
    was_valid: bool,
    /// `database_`. The database owns the cache that may hold this statement,
    /// so this is weak.
    database: Option<Weak<dyn DatabaseHost>>,
}

/// `sql::Database::StatementRef`: a compiled statement, which may be shared with
/// a database's cache. Clones share the statement.
///
/// Blob parameters are copied when they are bound, so the memory that C++ keeps
/// alive with `TakeBlobMemory` is not needed here.
#[derive(Clone)]
pub struct StatementRef(Rc<StatementRefInner>);

impl StatementRef {
    /// `StatementRef(Database*, sqlite3_stmt*, bool was_valid)`. Use `None` for
    /// `stmt` to make an invalid statement. `was_valid` can be true for a `None`
    /// statement when the database was closed by force.
    pub fn new(
        database: Option<Weak<dyn DatabaseHost>>,
        stmt: Option<Box<dyn SqliteStatement>>,
        was_valid: bool,
    ) -> Self {
        Self(Rc::new(StatementRefInner {
            stmt: RefCell::new(stmt),
            was_valid,
            database,
        }))
    }

    /// `is_valid`: whether the statement can be used.
    pub fn is_valid(&self) -> bool {
        self.0.stmt.borrow().is_some()
    }

    /// `was_valid`.
    pub fn was_valid(&self) -> bool {
        self.0.was_valid
    }

    /// `database()`: the database, or `None` when the statement is not linked to
    /// one or the database has been dropped.
    pub fn database(&self) -> Option<Rc<dyn DatabaseHost>> {
        self.0.database.as_ref().and_then(Weak::upgrade)
    }

    /// Runs `f` on the compiled statement, or returns `None` when it is not
    /// valid. The statement is not borrowed while `f` is not running.
    pub fn with_stmt<R>(&self, f: impl FnOnce(&mut dyn SqliteStatement) -> R) -> Option<R> {
        let mut slot = self.0.stmt.borrow_mut();
        slot.as_mut().map(|stmt| f(stmt.as_mut()))
    }

    /// `Reset(clear_bound_variables)`: resets the statement, and drops the
    /// parameter bindings if `clear_bound_variables` is true.
    pub fn reset(&self, clear_bound_variables: bool) {
        self.with_stmt(|stmt| {
            stmt.reset();
            if clear_bound_variables {
                stmt.clear_bindings();
            }
        });
    }

    /// `Close(forced)`: destroys the compiled statement. The statement is not
    /// valid afterwards. `forced` is only used by the C++ shutdown checks, so it
    /// has no effect here.
    pub fn close(&self, _forced: bool) {
        self.0.stmt.borrow_mut().take();
    }
}

impl std::fmt::Debug for StatementRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StatementRef")
            .field("is_valid", &self.is_valid())
            .field("was_valid", &self.was_valid())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_statement_is_not_valid() {
        let statement = StatementRef::new(None, None, false);
        assert!(!statement.is_valid());
        assert!(!statement.was_valid());
        assert!(statement.database().is_none());
        assert!(statement.with_stmt(|_| ()).is_none());
    }

    #[test]
    fn close_makes_statement_invalid_but_keeps_was_valid() {
        struct Nothing;
        impl SqliteStatement for Nothing {
            fn sql(&self) -> String {
                String::new()
            }
            fn expanded_sql(&self) -> String {
                String::new()
            }
            fn bind_parameter_count(&self) -> i32 {
                0
            }
            fn column_count(&self) -> i32 {
                0
            }
            fn data_count(&self) -> i32 {
                0
            }
            fn bind_null(&mut self, _: i32) -> i32 {
                SQLITE_OK
            }
            fn bind_int64(&mut self, _: i32, _: i64) -> i32 {
                SQLITE_OK
            }
            fn bind_double(&mut self, _: i32, _: f64) -> i32 {
                SQLITE_OK
            }
            fn bind_text(&mut self, _: i32, _: &[u8]) -> i32 {
                SQLITE_OK
            }
            fn bind_blob(&mut self, _: i32, _: &[u8]) -> i32 {
                SQLITE_OK
            }
            fn bind_zeroblob(&mut self, _: i32, _: i32) -> i32 {
                SQLITE_OK
            }
            fn step(&mut self) -> i32 {
                101
            }
            fn reset(&mut self) -> i32 {
                SQLITE_OK
            }
            fn clear_bindings(&mut self) -> i32 {
                SQLITE_OK
            }
            fn column_type(&self, _: i32) -> i32 {
                SQLITE_NULL
            }
            fn column_int64(&self, _: i32) -> i64 {
                0
            }
            fn column_double(&self, _: i32) -> f64 {
                0.0
            }
            fn column_text(&self, _: i32) -> Vec<u8> {
                Vec::new()
            }
            fn column_blob(&self, _: i32) -> Vec<u8> {
                Vec::new()
            }
            fn vm_steps(&mut self, _: bool) -> i32 {
                0
            }
        }
        let statement = StatementRef::new(None, Some(Box::new(Nothing)), true);
        assert!(statement.is_valid());
        let clone = statement.clone();
        clone.close(false);
        assert!(!statement.is_valid());
        assert!(statement.was_valid());
    }
}
