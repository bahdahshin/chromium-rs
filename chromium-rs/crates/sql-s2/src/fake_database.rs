// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A scripted stand-in for `sql::Database` and `sqlite3_stmt`, used only by
//! the tests of [`crate::transaction`] and [`crate::meta_table`].
//!
//! It is not SQLite. It understands exactly the SQL texts that those tests and
//! the crate send, and any other text fails (`execute` returns false, and an
//! unknown statement is invalid), so a test cannot pass on text that is not
//! modeled. The model has one connection, and no nested transactions:
//!
//! - `CREATE TABLE <name>(...)`, `DROP TABLE IF EXISTS <name>` and
//!   `INSERT INTO <name> ...` (which adds one row) through `execute`.
//! - `SELECT count(*) FROM <name>`, and the three meta table statements of
//!   [`crate::meta_table`], prepared by the cached or unique statement calls.
//! - `BEGIN` saves a copy of the tables; `ROLLBACK` restores it; `COMMIT`
//!   discards it. A second `BEGIN` fails, since nesting is not modeled.
//! - `Raze` fails with a pending transaction, and otherwise drops every table.
//!
//! The statement binds only `Null`, integers and text, and fails the other
//! binds. Whether a value is durable across a reopen is not modeled, since the
//! tests here do not reopen.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use sql_s1::sqlite_result_code_values::SqliteErrorCode;
use sql_s1::statement_id::StatementId;

use crate::database::{
    DatabaseHost, SqliteStatement, StatementRef, SQLITE_INTEGER, SQLITE_NULL, SQLITE_OK,
    SQLITE_TEXT,
};

/// `SQLITE_ROW`.
const SQLITE_ROW: i32 = 100;
/// `SQLITE_DONE`.
const SQLITE_DONE: i32 = 101;
/// `SQLITE_ERROR`.
const SQLITE_ERROR: i32 = 1;
/// `SQLITE_RANGE`: a parameter index that the statement does not have.
const SQLITE_RANGE: i32 = 25;

/// A stored SQLite value, for the kinds the model stores.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Int(i64),
    Text(Vec<u8>),
}

/// The tables of the database. Each row is a list of values.
#[derive(Clone, Default)]
struct Tables(BTreeMap<String, Vec<Vec<Value>>>);

#[derive(Default)]
struct State {
    open: bool,
    tables: Tables,
    /// The tables as they were at `BEGIN`, while a transaction is active.
    saved: Option<Tables>,
    /// The SQL texts that the database was asked to run, in order.
    log: Vec<String>,
}

/// The statements that the model runs.
#[derive(Clone, Debug, PartialEq)]
enum Kind {
    /// `SELECT count(*) FROM <table>`.
    CountRows(String),
    /// `SELECT value FROM meta WHERE key=?`.
    MetaSelect,
    /// `INSERT OR REPLACE INTO meta(key,value) VALUES(?,?)`.
    MetaUpsert,
    /// `DELETE FROM meta WHERE key=?`.
    MetaDelete,
}

fn parse_statement(sql: &str) -> Option<Kind> {
    match sql {
        "SELECT value FROM meta WHERE key=?" => Some(Kind::MetaSelect),
        "INSERT OR REPLACE INTO meta(key,value) VALUES(?,?)" => Some(Kind::MetaUpsert),
        "DELETE FROM meta WHERE key=?" => Some(Kind::MetaDelete),
        _ => sql
            .strip_prefix("SELECT count(*) FROM ")
            .filter(|name| !name.is_empty() && !name.contains(' '))
            .map(|name| Kind::CountRows(name.to_string())),
    }
}

/// The name in `CREATE TABLE <name>(...)`, `DROP TABLE IF EXISTS <name>` or
/// `INSERT INTO <name> ...`.
fn table_name(rest: &str) -> Option<&str> {
    let name = rest.split(|c: char| c == '(' || c.is_whitespace()).next()?;
    (!name.is_empty()).then_some(name)
}

/// The scripted database. Create one with [`FakeDatabase::new`].
pub struct FakeDatabase {
    me: Weak<FakeDatabase>,
    state: Rc<RefCell<State>>,
}

impl FakeDatabase {
    /// A database that is open and empty.
    pub fn new() -> Rc<FakeDatabase> {
        Rc::new_cyclic(|me| FakeDatabase {
            me: me.clone(),
            state: Rc::new(RefCell::new(State {
                open: true,
                ..State::default()
            })),
        })
    }

    /// `Database::Close`: the database is not open afterwards. The tables are
    /// kept in the model, but no call uses them until a new database is made.
    pub fn close(&self) {
        let mut state = self.state.borrow_mut();
        state.open = false;
        state.saved = None;
    }

    /// `Database::HasActiveTransactions`, for the model.
    pub fn has_active_transactions(&self) -> bool {
        self.state.borrow().saved.is_some()
    }

    /// The SQL texts that were run, in order.
    pub fn log(&self) -> Vec<String> {
        self.state.borrow().log.clone()
    }

    fn weak(&self) -> Option<Weak<dyn DatabaseHost>> {
        let weak: Weak<dyn DatabaseHost> = self.me.clone();
        Some(weak)
    }

    fn prepare(&self, sql: &str) -> StatementRef {
        let stmt = parse_statement(sql).map(|kind| {
            Box::new(FakeStatement::new(kind, sql, self.state.clone())) as Box<dyn SqliteStatement>
        });
        let was_valid = stmt.is_some();
        StatementRef::new(self.weak(), stmt, was_valid)
    }
}

impl DatabaseHost for FakeDatabase {
    fn is_open(&self) -> bool {
        self.state.borrow().open
    }

    fn get_cached_statement(&self, _id: StatementId, sql: &str) -> StatementRef {
        self.prepare(sql)
    }

    fn get_unique_statement(&self, sql: &str) -> StatementRef {
        self.prepare(sql)
    }

    fn execute(&self, sql: &str) -> bool {
        let mut state = self.state.borrow_mut();
        state.log.push(sql.to_string());
        if !state.open {
            return false;
        }
        if let Some(rest) = sql.strip_prefix("CREATE TABLE ") {
            let Some(name) = table_name(rest) else {
                return false;
            };
            if state.tables.0.contains_key(name) {
                return false;
            }
            let name = name.to_string();
            state.tables.0.insert(name, Vec::new());
            return true;
        }
        if let Some(rest) = sql.strip_prefix("DROP TABLE IF EXISTS ") {
            let Some(name) = table_name(rest) else {
                return false;
            };
            state.tables.0.remove(name);
            return true;
        }
        if let Some(rest) = sql.strip_prefix("INSERT INTO ") {
            let Some(name) = table_name(rest) else {
                return false;
            };
            return match state.tables.0.get_mut(name) {
                Some(rows) => {
                    rows.push(vec![Value::Null]);
                    true
                }
                None => false,
            };
        }
        false
    }

    fn does_table_exist(&self, name: &str) -> bool {
        self.state.borrow().tables.0.contains_key(name)
    }

    fn raze(&self) -> bool {
        let mut state = self.state.borrow_mut();
        if !state.open || state.saved.is_some() {
            return false;
        }
        state.tables = Tables::default();
        true
    }

    fn begin_transaction(&self) -> bool {
        let mut state = self.state.borrow_mut();
        state.log.push("BEGIN".to_string());
        if !state.open || state.saved.is_some() {
            return false;
        }
        state.saved = Some(state.tables.clone());
        true
    }

    fn commit_transaction(&self) -> bool {
        let mut state = self.state.borrow_mut();
        state.log.push("COMMIT".to_string());
        if !state.open || state.saved.is_none() {
            return false;
        }
        state.saved = None;
        true
    }

    fn rollback_transaction(&self) {
        let mut state = self.state.borrow_mut();
        state.log.push("ROLLBACK".to_string());
        if let Some(saved) = state.saved.take() {
            state.tables = saved;
        }
    }

    fn on_sqlite_error(&self, _error_code: SqliteErrorCode, _statement: Option<&str>) {}

    fn release_cache_memory_if_needed(&self, _implicit_change_performed: bool) {}

    fn histogram_tag(&self) -> &str {
        ""
    }

    fn record_timing_histogram(&self, _name_prefix: &str, _elapsed: TimeDelta) {}

    fn uma_histogram_counts_10000(&self, _name: &str, _sample: i32) {}
}

/// A statement of the model. Parameters are numbered from 1, as in SQLite.
struct FakeStatement {
    sql: String,
    kind: Kind,
    state: Rc<RefCell<State>>,
    params: Vec<Value>,
    /// The values of the current row, while one is available.
    row: Option<Vec<Value>>,
    /// Whether the statement has already returned its one row.
    stepped: bool,
}

impl FakeStatement {
    fn new(kind: Kind, sql: &str, state: Rc<RefCell<State>>) -> Self {
        let params = match kind {
            Kind::CountRows(_) => Vec::new(),
            Kind::MetaSelect | Kind::MetaDelete => vec![Value::Null],
            Kind::MetaUpsert => vec![Value::Null, Value::Null],
        };
        Self {
            sql: sql.to_string(),
            kind,
            state,
            params,
            row: None,
            stepped: false,
        }
    }

    fn bind(&mut self, index: i32, value: Value) -> i32 {
        let Some(slot) = usize::try_from(index.wrapping_sub(1))
            .ok()
            .and_then(|i| self.params.get_mut(i))
        else {
            return SQLITE_RANGE;
        };
        *slot = value;
        SQLITE_OK
    }

    fn key(&self) -> Value {
        self.params.first().cloned().unwrap_or(Value::Null)
    }

    fn step_inner(&mut self) -> i32 {
        if self.stepped {
            self.row = None;
            return SQLITE_DONE;
        }
        self.stepped = true;
        let key = self.key();
        let mut state = self.state.borrow_mut();
        if !state.open {
            return SQLITE_ERROR;
        }
        match &self.kind {
            Kind::CountRows(table) => match state.tables.0.get(table) {
                Some(rows) => {
                    let count = i64::try_from(rows.len()).unwrap_or(i64::MAX);
                    self.row = Some(vec![Value::Int(count)]);
                    SQLITE_ROW
                }
                None => SQLITE_ERROR,
            },
            Kind::MetaSelect => {
                let Some(rows) = state.tables.0.get("meta") else {
                    return SQLITE_ERROR;
                };
                match rows.iter().find(|row| row.first() == Some(&key)) {
                    Some(row) => {
                        self.row = Some(vec![row.get(1).cloned().unwrap_or(Value::Null)]);
                        SQLITE_ROW
                    }
                    None => SQLITE_DONE,
                }
            }
            Kind::MetaUpsert => {
                let value = self.params.get(1).cloned().unwrap_or(Value::Null);
                let Some(rows) = state.tables.0.get_mut("meta") else {
                    return SQLITE_ERROR;
                };
                rows.retain(|row| row.first() != Some(&key));
                rows.push(vec![key, value]);
                SQLITE_DONE
            }
            Kind::MetaDelete => {
                let Some(rows) = state.tables.0.get_mut("meta") else {
                    return SQLITE_ERROR;
                };
                rows.retain(|row| row.first() != Some(&key));
                SQLITE_DONE
            }
        }
    }
}

/// The leading integer of `text`, as SQLite reads a text value as an integer.
fn text_to_int(text: &[u8]) -> i64 {
    let s = String::from_utf8_lossy(text);
    let trimmed = s.trim_start();
    let end = trimmed
        .char_indices()
        .find(|(i, c)| !(c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+'))))
        .map_or(trimmed.len(), |(i, _)| i);
    trimmed[..end].parse().unwrap_or(0)
}

impl SqliteStatement for FakeStatement {
    fn sql(&self) -> String {
        self.sql.clone()
    }

    fn expanded_sql(&self) -> String {
        // The model does not expand SQL. It shows the bound values after the
        // text, so that the expanded text differs from `sql()`.
        let values: Vec<String> = self
            .params
            .iter()
            .map(|value| format!("{value:?}"))
            .collect();
        format!("{} [{}]", self.sql, values.join(", "))
    }

    fn bind_parameter_count(&self) -> i32 {
        i32::try_from(self.params.len()).unwrap_or(i32::MAX)
    }

    fn column_count(&self) -> i32 {
        match self.kind {
            Kind::CountRows(_) | Kind::MetaSelect => 1,
            Kind::MetaUpsert | Kind::MetaDelete => 0,
        }
    }

    fn data_count(&self) -> i32 {
        self.row
            .as_ref()
            .map_or(0, |row| i32::try_from(row.len()).unwrap_or(i32::MAX))
    }

    fn bind_null(&mut self, index: i32) -> i32 {
        self.bind(index, Value::Null)
    }

    fn bind_int64(&mut self, index: i32, value: i64) -> i32 {
        self.bind(index, Value::Int(value))
    }

    fn bind_double(&mut self, _index: i32, _value: f64) -> i32 {
        // Not modeled: the tests here bind no doubles.
        SQLITE_ERROR
    }

    fn bind_text(&mut self, index: i32, value: &[u8]) -> i32 {
        self.bind(index, Value::Text(value.to_vec()))
    }

    fn bind_blob(&mut self, _index: i32, _value: &[u8]) -> i32 {
        // Not modeled: the tests here bind no blobs.
        SQLITE_ERROR
    }

    fn bind_zeroblob(&mut self, _index: i32, _size: i32) -> i32 {
        SQLITE_ERROR
    }

    fn step(&mut self) -> i32 {
        self.step_inner()
    }

    fn reset(&mut self) -> i32 {
        self.row = None;
        self.stepped = false;
        SQLITE_OK
    }

    fn clear_bindings(&mut self) -> i32 {
        for param in &mut self.params {
            *param = Value::Null;
        }
        SQLITE_OK
    }

    fn column_type(&self, column: i32) -> i32 {
        match self.value_at(column) {
            Some(Value::Int(_)) => SQLITE_INTEGER,
            Some(Value::Text(_)) => SQLITE_TEXT,
            Some(Value::Null) | None => SQLITE_NULL,
        }
    }

    fn column_int64(&self, column: i32) -> i64 {
        match self.value_at(column) {
            Some(Value::Int(value)) => *value,
            Some(Value::Text(text)) => text_to_int(text),
            Some(Value::Null) | None => 0,
        }
    }

    fn column_double(&self, column: i32) -> f64 {
        // A double is read as its integer value: the model stores no doubles.
        self.column_int64(column) as f64
    }

    fn column_text(&self, column: i32) -> Vec<u8> {
        match self.value_at(column) {
            Some(Value::Text(text)) => text.clone(),
            Some(Value::Int(value)) => value.to_string().into_bytes(),
            Some(Value::Null) | None => Vec::new(),
        }
    }

    fn column_blob(&self, column: i32) -> Vec<u8> {
        // The model stores no blobs, so a blob column reads as its text.
        self.column_text(column)
    }

    fn vm_steps(&mut self, _reset: bool) -> i32 {
        0
    }
}

impl FakeStatement {
    fn value_at(&self, column: i32) -> Option<&Value> {
        let index = usize::try_from(column).ok()?;
        self.row.as_ref()?.get(index)
    }
}
