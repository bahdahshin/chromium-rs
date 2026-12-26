// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sql/statement.{h,cc}`.
//!
//! A [`Statement`] wraps a [`StatementRef`], which holds the `sqlite3_stmt` through
//! the [`SqliteStatement`] trait. The DCHECKs of C++ are `debug_assert!`s, and its
//! CHECKs are `assert!`s.

use std::time::Instant;

use chromium_base::time::{Time, TimeDelta};
use sql_s1::sqlite_result_code::{
    is_sqlite_success_code, to_sqlite_error_code, to_sqlite_result_code,
};
use sql_s1::sqlite_result_code_values::SqliteResultCode;

use crate::database::{
    SqliteStatement, StatementRef, SQLITE_BLOB, SQLITE_FLOAT, SQLITE_INTEGER, SQLITE_NULL,
    SQLITE_OK, SQLITE_TEXT,
};

/// `sql::ColumnType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColumnType {
    Integer = 1,
    Float = 2,
    Text = 3,
    Blob = 4,
    Null = 5,
}

impl ColumnType {
    /// Maps the value of `sqlite3_column_type`. SQLite only returns 1 to 5.
    fn from_sqlite(code: i32) -> Self {
        match code {
            SQLITE_INTEGER => Self::Integer,
            SQLITE_FLOAT => Self::Float,
            SQLITE_TEXT => Self::Text,
            SQLITE_BLOB => Self::Blob,
            _ => Self::Null,
        }
    }
}

/// `sql::EscapeForLike(std::string_view)`: puts a `\` before each `\`, `%` and
/// `_`, for use with `LIKE ... ESCAPE '\'`.
pub fn escape_for_like(str: &str) -> String {
    let mut escaped = String::with_capacity(str.len());
    for c in str.chars() {
        if c == '\\' || c == '%' || c == '_' {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

/// `sql::EscapeForLike(std::u16string_view)`.
pub fn escape_for_like_utf16(str: &[u16]) -> Vec<u16> {
    escape_for_like_internal(str)
}

fn escape_for_like_internal<T: Copy + PartialEq + From<u8>>(str: &[T]) -> Vec<T> {
    let mut escaped = Vec::with_capacity(str.len());
    for &c in str {
        if c == T::from(b'\\') || c == T::from(b'%') || c == T::from(b'_') {
            escaped.push(T::from(b'\\'));
        }
        escaped.push(c);
    }
    escaped
}

/// `Statement::TimeToSqlValue`: the microseconds since the Windows epoch.
pub fn time_to_sql_value(time: Time) -> i64 {
    time.since_origin().in_micros()
}

/// `GetSqlStatementStringForTracing`. Tracing is not ported; the function is
/// kept so that its text is available. Chromium is built with
/// `SQLITE_OMIT_TRACE`, where the C++ returns `sqlite3_sql`, the text without
/// the bound values, so this returns `sql()` too.
pub fn get_sql_statement_string_for_tracing(stmt: &dyn SqliteStatement) -> String {
    stmt.sql()
}

/// `sql::Statement`: a statement that is bound, run and read.
///
/// The statement may become invalid in the middle of a command, when the
/// database has an error. The methods then return failure or a default value.
pub struct Statement {
    /// `ref_`: the statement, which may be shared with the database's cache.
    ref_: StatementRef,
    /// `last_sqlite_result_code_`: the result of the last `Run` or `Step`.
    last_sqlite_result_code: Option<SqliteResultCode>,
    /// `run_called_` and `step_called_`: used to check the order of the calls.
    run_called: bool,
    step_called: bool,
    /// `time_spent_stepping_`.
    time_spent_stepping: Option<TimeDelta>,
}

impl Default for Statement {
    fn default() -> Self {
        Self::new()
    }
}

impl Statement {
    /// `Statement()`: an uninitialized statement. It is invalid until
    /// [`Statement::assign`] is called.
    pub fn new() -> Self {
        Self::from_ref(StatementRef::new(None, None, false))
    }

    /// `Statement(scoped_refptr<StatementRef>)`.
    pub fn from_ref(ref_: StatementRef) -> Self {
        Self {
            ref_,
            last_sqlite_result_code: None,
            run_called: false,
            step_called: false,
            time_spent_stepping: None,
        }
    }

    /// `Assign`: resets this statement, then uses `ref_`.
    pub fn assign(&mut self, ref_: StatementRef) {
        self.reset(true);
        self.ref_ = ref_;
    }

    /// `Clear`: releases the statement, and makes it uninitialized.
    pub fn clear(&mut self) {
        self.assign(StatementRef::new(None, None, false));
        self.last_sqlite_result_code = None;
    }

    /// `is_valid`: whether the statement can be executed.
    pub fn is_valid(&self) -> bool {
        self.ref_.is_valid()
    }

    /// `CheckValid`: DLOG_IF(FATAL) when the statement was not valid to begin
    /// with, then returns `is_valid()`.
    fn check_valid(&self) -> bool {
        debug_assert!(
            self.ref_.was_valid(),
            "Cannot call mutating statements on an invalid statement."
        );
        self.is_valid()
    }

    /// `CheckCanReadColumn`: crashes unless the last `Step` succeeded with a
    /// row, and `column_index` is one of the columns of that row.
    fn check_can_read_column(&self, column_index: i32) {
        assert!(self.is_valid());
        assert!(self.last_sqlite_result_code.is_some());
        assert_eq!(self.last_sqlite_result_code, Some(SqliteResultCode::ROW));
        assert!(column_index >= 0);
        let data_count = self.ref_.with_stmt(|stmt| stmt.data_count());
        assert!(data_count.is_some_and(|count| column_index < count));
    }

    /// `StepInternal`: calls `sqlite3_step` and checks its result.
    fn step_internal(&mut self) -> SqliteResultCode {
        if !self.check_valid() {
            return SqliteResultCode::ERROR;
        }

        let start = Instant::now();
        if self.time_spent_stepping.is_none() {
            self.time_spent_stepping = Some(TimeDelta::ZERO);
        }

        let code = self.ref_.with_stmt(|stmt| stmt.step()).unwrap_or(SQLITE_OK);
        let sqlite_result_code = to_sqlite_result_code(code);

        let elapsed = start.elapsed();
        let elapsed =
            TimeDelta::from_micros(i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX));
        let spent = self.time_spent_stepping.unwrap_or(TimeDelta::ZERO);
        self.time_spent_stepping = Some(spent + elapsed);

        self.check_sqlite_result_code(sqlite_result_code)
    }

    /// `ReportQueryExecutionMetrics`: records the VM steps and the time spent
    /// stepping. The trace events are not ported.
    fn report_query_execution_metrics(&mut self) {
        const RESET_VM_STEPS_TO_ZERO: bool = true;
        let vm_steps = self
            .ref_
            .with_stmt(|stmt| stmt.vm_steps(RESET_VM_STEPS_TO_ZERO))
            .unwrap_or(0);
        let database = self.ref_.database();
        if let Some(database) = &database {
            if vm_steps > 0 && !database.histogram_tag().is_empty() {
                let histogram_name = format!("Sql.Statement.{}.VMSteps", database.histogram_tag());
                database.uma_histogram_counts_10000(&histogram_name, vm_steps);
            }
        }

        if let Some(time_spent) = self.time_spent_stepping {
            if let Some(database) = &database {
                database.record_timing_histogram("Sql.Statement.ExecutionTime.", time_spent);
            }
        }
    }

    /// `Run`: executes the statement. Returns true when it is done, with no row.
    pub fn run(&mut self) -> bool {
        debug_assert!(!self.run_called, "Run() must be called exactly once");
        self.run_called = true;
        debug_assert!(!self.step_called, "Run() must not be mixed with Step()");
        self.step_internal() == SqliteResultCode::DONE
    }

    /// `Step`: returns true if there is a row of data. Call it until it returns
    /// false, then [`Statement::succeeded`] tells whether it ended without an error.
    pub fn step(&mut self) -> bool {
        debug_assert!(!self.run_called, "Run() must not be mixed with Step()");
        self.step_called = true;
        self.step_internal() == SqliteResultCode::ROW
    }

    /// `Reset(clear_bound_vars)`: resets the statement. The bound parameters are
    /// dropped too if `clear_bound_vars` is true.
    pub fn reset(&mut self, clear_bound_vars: bool) {
        if self.is_valid() {
            self.report_query_execution_metrics();
            self.ref_.reset(clear_bound_vars);
        }

        if let Some(database) = self.ref_.database() {
            database.release_cache_memory_if_needed(false);
        }

        self.last_sqlite_result_code = None;
        self.run_called = false;
        self.step_called = false;
        self.time_spent_stepping = None;
    }

    /// `Succeeded`: whether the last `Run` or `Step` succeeded.
    pub fn succeeded(&self) -> bool {
        self.is_valid()
            && self
                .last_sqlite_result_code
                .is_some_and(is_sqlite_success_code)
    }

    /// Checks that the parameter is one of the statement's parameters, and that
    /// binding is still allowed. This is `WillBindParameter` with the DCHECKs
    /// of the `Bind*` methods.
    fn will_bind_parameter(&self, param_index: i32) {
        debug_assert!(param_index >= 0);
        let count = self.ref_.with_stmt(|stmt| stmt.bind_parameter_count());
        debug_assert!(
            count.is_some_and(|count| param_index < count),
            "Invalid parameter index"
        );
    }

    /// Checks that no `Bind*` method is called after `Run` or `Step`.
    fn check_binding_allowed(&self, name: &str) {
        debug_assert!(!self.run_called, "{name} must not be called after Run()");
        debug_assert!(!self.step_called, "{name} must not be called after Step()");
    }

    /// Binds one parameter with `bind`, which gets the 1-based index. Does
    /// nothing when the statement is not valid.
    fn bind_with(
        &self,
        name: &str,
        param_index: i32,
        bind: impl FnOnce(&mut dyn SqliteStatement, i32) -> i32,
    ) {
        self.check_binding_allowed(name);
        if !self.is_valid() {
            return;
        }
        self.will_bind_parameter(param_index);
        let index = param_index.saturating_add(1);
        if let Some(code) = self.ref_.with_stmt(|stmt| bind(stmt, index)) {
            debug_assert_eq!(code, SQLITE_OK);
        }
    }

    /// `BindNull`.
    pub fn bind_null(&mut self, param_index: i32) {
        self.bind_with("BindNull", param_index, |stmt, index| stmt.bind_null(index));
    }

    /// `BindBool`.
    pub fn bind_bool(&mut self, param_index: i32, val: bool) {
        self.bind_int64(param_index, if val { 1 } else { 0 });
    }

    /// `BindInt`. SQLite stores the value as an integer, as `bind_int64` does.
    pub fn bind_int(&mut self, param_index: i32, val: i32) {
        self.bind_with("BindInt", param_index, |stmt, index| {
            stmt.bind_int64(index, i64::from(val))
        });
    }

    /// `BindInt64`.
    pub fn bind_int64(&mut self, param_index: i32, val: i64) {
        self.bind_with("BindInt64", param_index, |stmt, index| {
            stmt.bind_int64(index, val)
        });
    }

    /// `BindDouble`.
    pub fn bind_double(&mut self, param_index: i32, val: f64) {
        self.bind_with("BindDouble", param_index, |stmt, index| {
            stmt.bind_double(index, val)
        });
    }

    /// `BindTime`: binds the microseconds since the Windows epoch.
    pub fn bind_time(&mut self, param_index: i32, val: Time) {
        let int_value = time_to_sql_value(val);
        self.bind_with("BindTime", param_index, |stmt, index| {
            stmt.bind_int64(index, int_value)
        });
    }

    /// `BindTimeDelta`: binds the number of microseconds.
    pub fn bind_time_delta(&mut self, param_index: i32, delta: TimeDelta) {
        let int_value = delta.in_micros();
        self.bind_with("BindTimeDelta", param_index, |stmt, index| {
            stmt.bind_int64(index, int_value)
        });
    }

    /// `BindCString`: the text up to the first NUL byte, as `sqlite3_bind_text`
    /// with length -1 reads it.
    pub fn bind_c_string(&mut self, param_index: i32, val: &[u8]) {
        let text = val.split(|&byte| byte == 0).next().unwrap_or(&[]);
        self.bind_with("BindCString", param_index, |stmt, index| {
            stmt.bind_text(index, text)
        });
    }

    /// `BindString`. The bytes are copied, and are not checked for UTF-8.
    pub fn bind_string(&mut self, param_index: i32, value: &[u8]) {
        self.bind_with("BindString", param_index, |stmt, index| {
            stmt.bind_text(index, value)
        });
    }

    /// `BindString16`: binds the UTF-8 form of `value`. Unpaired surrogates
    /// become U+FFFD.
    pub fn bind_string16(&mut self, param_index: i32, value: &[u16]) {
        let utf8 = String::from_utf16_lossy(value);
        self.bind_string(param_index, utf8.as_bytes());
    }

    /// `BindBlob` with bytes. The C++ overloads for strings, vectors and spans
    /// all come here.
    pub fn bind_blob(&mut self, param_index: i32, blob: &[u8]) {
        self.bind_with("BindBlob", param_index, |stmt, index| {
            stmt.bind_blob(index, blob)
        });
    }

    /// `BindBlob(std::u16string)`: the native-endian bytes of the UTF-16 units.
    pub fn bind_blob_utf16(&mut self, param_index: i32, blob: &[u16]) {
        let bytes: Vec<u8> = blob.iter().flat_map(|unit| unit.to_ne_bytes()).collect();
        self.bind_blob(param_index, &bytes);
    }

    /// `BindBlobForStreaming`: reserves `size` bytes. Crashes if `size` does not
    /// fit in an `int`.
    pub fn bind_blob_for_streaming(&mut self, param_index: i32, size: u64) {
        if !self.is_valid() {
            return;
        }
        let size = i32::try_from(size).unwrap_or_else(|_| {
            panic!("checked_cast<int>({size}) does not fit in an int");
        });
        let code = self
            .ref_
            .with_stmt(|stmt| stmt.bind_zeroblob(param_index.saturating_add(1), size))
            .unwrap_or(SQLITE_OK);
        assert_eq!(SQLITE_OK, code);
    }

    /// `ColumnCount`: the number of output columns.
    pub fn column_count(&self) -> i32 {
        if !self.is_valid() {
            return 0;
        }
        self.ref_.with_stmt(|stmt| stmt.column_count()).unwrap_or(0)
    }

    /// `GetColumnType`.
    pub fn get_column_type(&mut self, col: i32) -> ColumnType {
        self.check_can_read_column(col);
        let code = self
            .ref_
            .with_stmt(|stmt| stmt.column_type(col))
            .unwrap_or(SQLITE_NULL);
        ColumnType::from_sqlite(code)
    }

    /// `ColumnBool`: `ColumnInt64` != 0.
    pub fn column_bool(&mut self, column_index: i32) -> bool {
        self.column_int64(column_index) != 0
    }

    /// `ColumnInt`: the low 32 bits of the value, as `sqlite3_column_int`.
    pub fn column_int(&mut self, column_index: i32) -> i32 {
        self.check_can_read_column(column_index);
        self.ref_
            .with_stmt(|stmt| stmt.column_int64(column_index))
            .unwrap_or(0) as i32
    }

    /// `ColumnInt64`.
    pub fn column_int64(&mut self, column_index: i32) -> i64 {
        self.check_can_read_column(column_index);
        self.ref_
            .with_stmt(|stmt| stmt.column_int64(column_index))
            .unwrap_or(0)
    }

    /// `ColumnDouble`.
    pub fn column_double(&mut self, column_index: i32) -> f64 {
        self.check_can_read_column(column_index);
        self.ref_
            .with_stmt(|stmt| stmt.column_double(column_index))
            .unwrap_or(0.0)
    }

    /// `ColumnTime`: the time from the microseconds since the Windows epoch.
    pub fn column_time(&mut self, column_index: i32) -> Time {
        let int_value = self.column_int64(column_index);
        Time::from_origin(TimeDelta::from_micros(int_value))
    }

    /// `ColumnTimeDelta`.
    pub fn column_time_delta(&mut self, column_index: i32) -> TimeDelta {
        let int_value = self.column_int64(column_index);
        TimeDelta::from_micros(int_value)
    }

    /// `ColumnStringView`: the bytes of the text. Empty for NULL.
    pub fn column_string_view(&mut self, column_index: i32) -> Vec<u8> {
        self.check_can_read_column(column_index);
        self.ref_
            .with_stmt(|stmt| stmt.column_text(column_index))
            .unwrap_or_default()
    }

    /// `ColumnString`. The bytes are not checked for UTF-8.
    pub fn column_string(&mut self, column_index: i32) -> Vec<u8> {
        self.column_string_view(column_index)
    }

    /// `ColumnString16`: the UTF-16 form of the text. Invalid UTF-8 becomes
    /// U+FFFD.
    pub fn column_string16(&mut self, column_index: i32) -> Vec<u16> {
        let bytes = self.column_string_view(column_index);
        String::from_utf8_lossy(&bytes).encode_utf16().collect()
    }

    /// `ColumnBlob`: the bytes of the blob. Empty for NULL.
    pub fn column_blob(&mut self, column_index: i32) -> Vec<u8> {
        self.check_can_read_column(column_index);
        self.ref_
            .with_stmt(|stmt| stmt.column_blob(column_index))
            .unwrap_or_default()
    }

    /// `ColumnBlobAsString`.
    pub fn column_blob_as_string(&mut self, column_index: i32) -> Vec<u8> {
        self.column_blob(column_index)
    }

    /// `ColumnBlobAsString16`: the blob as native-endian UTF-16 units. `None`
    /// when the blob has an odd number of bytes.
    pub fn column_blob_as_string16(&mut self, column_index: i32) -> Option<Vec<u16>> {
        let bytes = self.column_blob(column_index);
        if bytes.len() % 2 == 1 {
            return None;
        }
        Some(
            bytes
                .chunks_exact(2)
                .map(|pair| u16::from_ne_bytes([pair[0], pair[1]]))
                .collect(),
        )
    }

    /// `ColumnBlobAsVector`.
    pub fn column_blob_as_vector(&mut self, column_index: i32) -> Vec<u8> {
        self.column_blob(column_index)
    }

    /// `GetSQLStatement`: the statement text, without the bound values.
    pub fn get_sql_statement(&self) -> String {
        self.ref_.with_stmt(|stmt| stmt.sql()).unwrap_or_default()
    }

    /// `CheckSqliteResultCode`: remembers the result, and reports an error to the
    /// database. Returns `sqlite_result_code`.
    fn check_sqlite_result_code(
        &mut self,
        sqlite_result_code: SqliteResultCode,
    ) -> SqliteResultCode {
        self.last_sqlite_result_code = Some(sqlite_result_code);

        if !is_sqlite_success_code(sqlite_result_code) {
            if let Some(database) = self.ref_.database() {
                let sql = self.is_valid().then(|| self.get_sql_statement());
                let error_code = to_sqlite_error_code(sqlite_result_code);
                database.on_sqlite_error(error_code, sql.as_deref());
            }
        }
        sqlite_result_code
    }
}

impl Drop for Statement {
    /// The destructor calls `Reset(true)`.
    fn drop(&mut self) {
        self.reset(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_for_like_escapes_wildcards_and_backslash() {
        assert_eq!(escape_for_like("a_b%c\\d"), "a\\_b\\%c\\\\d");
        assert_eq!(escape_for_like(""), "");
        assert_eq!(escape_for_like("plain"), "plain");
    }

    #[test]
    fn escape_for_like_utf16_escapes_the_same_characters() {
        let input: Vec<u16> = "x%_\\".encode_utf16().collect();
        let expected: Vec<u16> = "x\\%\\_\\\\".encode_utf16().collect();
        assert_eq!(escape_for_like_utf16(&input), expected);
    }

    #[test]
    fn tracing_text_is_the_sql_without_bound_values() {
        let fake = crate::fake_database::FakeDatabase::new();
        let host: std::rc::Rc<dyn crate::database::DatabaseHost> = fake.clone();
        let mut select =
            Statement::from_ref(host.get_unique_statement("SELECT value FROM meta WHERE key=?"));
        select.bind_string(0, b"secret");
        let text = select
            .ref_
            .with_stmt(|stmt| get_sql_statement_string_for_tracing(stmt))
            .unwrap_or_default();
        assert_eq!(text, "SELECT value FROM meta WHERE key=?");
        assert!(!text.contains("secret"));
    }

    #[test]
    fn time_is_stored_as_microseconds_since_windows_epoch() {
        let time = Time::from_origin(TimeDelta::from_micros(1234));
        assert_eq!(time_to_sql_value(time), 1234);
    }
}
