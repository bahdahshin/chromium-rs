// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `visited_link_database`, ported from
//! `visited_link_database_unittest.cc`, with the same inputs and expected
//! values.
//!
//! The C++ tests run SQL against a SQLite file. This module has a fake of the
//! connection, [`FakeVisitedLinkDatabase`], which implements exactly the
//! statements of `visited_link_database.rs`:
//!
//! - `CREATE TABLE visited_links` with `INTEGER PRIMARY KEY AUTOINCREMENT`,
//!   `CREATE INDEX` and `DROP TABLE`, through `execute`,
//! - `INSERT` with four bindings, `UPDATE visit_count` and `DELETE`,
//! - the two `SELECT`s by id and by link URL id, top level URL and frame URL,
//!   and the enumerating `SELECT`,
//! - `does_table_exist`.
//!
//! Any other text panics, so a test cannot pass on SQL that is not modeled.
//! The statement texts are written out here, not taken from the port, so a
//! typo in the port fails the test. The fake keeps the SQLite rules that these
//! statements rely on: AUTOINCREMENT never reuses an id, the last insert id is
//! the id of the last `INSERT`, and the change count is the number of rows that
//! the last `INSERT`, `UPDATE` or `DELETE` touched.
//!
//! The C++ fixture creates a row in the URL table with `AddURL`. The table has
//! no foreign key to the visited link table, so the tests use the
//! `link_url_id` value that the URL row would have had.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use components_history_s1::url_row::UrlId;
use components_history_s2::history_types::VisitedLinkRow;
use sql_s1::sqlite_result_code_values::SqliteErrorCode;
use sql_s1::statement_id::StatementId;
use sql_s2::database::{
    DatabaseHost, SqliteStatement, StatementRef, SQLITE_INTEGER, SQLITE_NULL, SQLITE_OK,
    SQLITE_TEXT,
};
use url_parse_s1::Url;
use url_s2::gurl::GURL;

use super::*;

/// `SQLITE_ERROR`.
const SQLITE_ERROR: i32 = 1;
/// `SQLITE_MISUSE`: the statement was run again without `reset`.
const SQLITE_MISUSE: i32 = 21;
/// `SQLITE_CONSTRAINT`: a NOT NULL column got no value.
const SQLITE_CONSTRAINT: i32 = 19;
/// `SQLITE_MISMATCH`: a value of the wrong type for an INTEGER column.
const SQLITE_MISMATCH: i32 = 20;
/// `SQLITE_RANGE`: a parameter index that the statement does not have.
const SQLITE_RANGE: i32 = 25;
/// `SQLITE_ROW`.
const SQLITE_ROW: i32 = 100;
/// `SQLITE_DONE`.
const SQLITE_DONE: i32 = 101;

/// The statements that the fake accepts, with their normalized text.
const STATEMENTS: &[(&str, Kind)] = &[
    (
        "SELECT visited_links.id, visited_links.link_url_id, visited_links.top_level_url, \
         visited_links.frame_url, visited_links.visit_count FROM visited_links",
        Kind::SelectAll,
    ),
    (
        "SELECT visited_links.id, visited_links.link_url_id, visited_links.top_level_url, \
         visited_links.frame_url, visited_links.visit_count FROM visited_links WHERE id=?",
        Kind::SelectById,
    ),
    (
        "SELECT visited_links.id, visited_links.link_url_id, visited_links.top_level_url, \
         visited_links.frame_url, visited_links.visit_count FROM visited_links WHERE \
         link_url_id=? AND top_level_url=? AND frame_url=?",
        Kind::SelectByKey,
    ),
    (
        "INSERT INTO visited_links (link_url_id, top_level_url, frame_url, visit_count) \
         VALUES (?,?,?,?)",
        Kind::Insert,
    ),
    (
        "UPDATE visited_links SET visit_count=? WHERE id=?",
        Kind::UpdateVisitCount,
    ),
    ("DELETE FROM visited_links WHERE id = ?", Kind::Delete),
];

/// The statements without parameters that `execute` accepts.
const CREATE_TABLE: &str = "CREATE TABLE visited_links(id INTEGER PRIMARY KEY AUTOINCREMENT,\
     link_url_id INTEGER NOT NULL,top_level_url LONGVARCHAR NOT NULL,\
     frame_url LONGVARCHAR NOT NULL,visit_count INTEGER DEFAULT 0 NOT NULL)";
const CREATE_INDEX: &str = "CREATE INDEX IF NOT EXISTS visited_links_index ON visited_links \
     (link_url_id, top_level_url, frame_url)";
const DROP_TABLE: &str = "DROP TABLE visited_links";

/// The table name that `does_table_exist` checks.
const TABLE_NAME: &str = "visited_links";

/// Collapses runs of white space, so that the statement texts compare as SQL.
fn normalize(sql: &str) -> String {
    sql.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The kinds of statement that the fake models.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    SelectAll,
    SelectById,
    SelectByKey,
    Insert,
    UpdateVisitCount,
    Delete,
}

impl Kind {
    /// `sqlite3_bind_parameter_count`.
    fn parameter_count(self) -> usize {
        match self {
            Kind::SelectAll => 0,
            Kind::SelectById | Kind::Delete => 1,
            Kind::SelectByKey => 3,
            Kind::Insert => 4,
            Kind::UpdateVisitCount => 2,
        }
    }

    /// `sqlite3_column_count`: the five visited link columns for a `SELECT`.
    fn column_count(self) -> i32 {
        match self {
            Kind::SelectAll | Kind::SelectById | Kind::SelectByKey => 5,
            Kind::Insert | Kind::UpdateVisitCount | Kind::Delete => 0,
        }
    }
}

/// A value that is bound to a parameter, or stored in a column.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Value {
    Int(i64),
    Text(Vec<u8>),
}

/// One row of `visited_links`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    id: i64,
    link_url_id: i64,
    top_level_url: Vec<u8>,
    frame_url: Vec<u8>,
    visit_count: i64,
}

impl Row {
    /// The value of one of the five columns, in the order of the `SELECT`.
    fn column(&self, column: i32) -> Value {
        match column {
            0 => Value::Int(self.id),
            1 => Value::Int(self.link_url_id),
            2 => Value::Text(self.top_level_url.clone()),
            3 => Value::Text(self.frame_url.clone()),
            _ => Value::Int(self.visit_count),
        }
    }
}

/// The state of the table, shared by the connection and its statements.
#[derive(Default)]
struct State {
    table_exists: bool,
    index_exists: bool,
    rows: BTreeMap<i64, Row>,
    /// The `sqlite_sequence` value of the AUTOINCREMENT column.
    sequence: i64,
    last_insert_row_id: i64,
    last_change_count: i32,
}

/// A compiled statement of the fake. It runs against the shared state when it
/// is first stepped.
struct FakeStatement {
    state: Rc<RefCell<State>>,
    kind: Kind,
    sql: String,
    /// The bound parameters, by 0-based index. `None` is unbound.
    params: Vec<Option<Value>>,
    /// The rows of a `SELECT`, taken when it is first stepped.
    matches: Option<Vec<Row>>,
    position: usize,
    current: Option<Row>,
    /// Whether a write statement has run since the last reset.
    executed: bool,
}

impl FakeStatement {
    fn new(state: Rc<RefCell<State>>, kind: Kind, sql: &str) -> Self {
        Self {
            state,
            kind,
            sql: sql.to_string(),
            params: vec![None; kind.parameter_count()],
            matches: None,
            position: 0,
            current: None,
            executed: false,
        }
    }

    /// The parameter with the 1-based SQLite `index`, if the statement has it.
    fn slot(&mut self, index: i32) -> Option<&mut Option<Value>> {
        let index = usize::try_from(index.checked_sub(1)?).ok()?;
        self.params.get_mut(index)
    }

    /// The bound integer at 0-based `index`, or the error code of SQLite.
    fn int_arg(&self, index: usize) -> Result<i64, i32> {
        match self.params.get(index) {
            Some(Some(Value::Int(value))) => Ok(*value),
            Some(Some(Value::Text(_))) => Err(SQLITE_MISMATCH),
            _ => Err(SQLITE_CONSTRAINT),
        }
    }

    /// The bound text at 0-based `index`, or the error code of SQLite.
    fn text_arg(&self, index: usize) -> Result<Vec<u8>, i32> {
        match self.params.get(index) {
            Some(Some(Value::Text(value))) => Ok(value.clone()),
            Some(Some(Value::Int(_))) => Err(SQLITE_MISMATCH),
            _ => Err(SQLITE_CONSTRAINT),
        }
    }

    /// The rows that a `SELECT` returns with the bound parameters. An unbound
    /// or mistyped key matches no row, as a comparison with NULL does.
    fn select_rows(&self) -> Vec<Row> {
        let state = self.state.borrow();
        match self.kind {
            Kind::SelectAll => state.rows.values().cloned().collect(),
            Kind::SelectById => match self.int_arg(0) {
                Ok(id) => state.rows.get(&id).cloned().into_iter().collect(),
                Err(_) => Vec::new(),
            },
            Kind::SelectByKey => {
                let link_url_id = self.int_arg(0).ok();
                let top_level_url = self.text_arg(1).ok();
                let frame_url = self.text_arg(2).ok();
                state
                    .rows
                    .values()
                    .filter(|row| {
                        link_url_id == Some(row.link_url_id)
                            && top_level_url.as_deref() == Some(row.top_level_url.as_slice())
                            && frame_url.as_deref() == Some(row.frame_url.as_slice())
                    })
                    .cloned()
                    .collect()
            }
            Kind::Insert | Kind::UpdateVisitCount | Kind::Delete => Vec::new(),
        }
    }

    /// Runs an `INSERT`, `UPDATE` or `DELETE`. Returns the result code.
    fn execute_write(&mut self) -> i32 {
        let mut state = self.state.borrow_mut();
        match self.kind {
            Kind::Insert => {
                let link_url_id = match self.int_arg(0) {
                    Ok(value) => value,
                    Err(code) => return code,
                };
                let top_level_url = match self.text_arg(1) {
                    Ok(value) => value,
                    Err(code) => return code,
                };
                let frame_url = match self.text_arg(2) {
                    Ok(value) => value,
                    Err(code) => return code,
                };
                let visit_count = match self.int_arg(3) {
                    Ok(value) => value,
                    Err(code) => return code,
                };
                let id = state.sequence + 1;
                state.sequence = id;
                state.rows.insert(
                    id,
                    Row {
                        id,
                        link_url_id,
                        top_level_url,
                        frame_url,
                        visit_count,
                    },
                );
                state.last_insert_row_id = id;
                state.last_change_count = 1;
                SQLITE_DONE
            }
            Kind::UpdateVisitCount => {
                let visit_count = match self.int_arg(0) {
                    Ok(value) => value,
                    Err(code) => return code,
                };
                let changed = match self.int_arg(1) {
                    Ok(id) => match state.rows.get_mut(&id) {
                        Some(row) => {
                            row.visit_count = visit_count;
                            1
                        }
                        None => 0,
                    },
                    Err(_) => 0,
                };
                state.last_change_count = changed;
                SQLITE_DONE
            }
            Kind::Delete => {
                let changed = match self.int_arg(0) {
                    Ok(id) => i32::from(state.rows.remove(&id).is_some()),
                    Err(_) => 0,
                };
                state.last_change_count = changed;
                SQLITE_DONE
            }
            Kind::SelectAll | Kind::SelectById | Kind::SelectByKey => SQLITE_ERROR,
        }
    }
}

impl SqliteStatement for FakeStatement {
    fn sql(&self) -> String {
        self.sql.clone()
    }

    fn expanded_sql(&self) -> String {
        self.sql.clone()
    }

    fn bind_parameter_count(&self) -> i32 {
        i32::try_from(self.params.len()).unwrap_or(i32::MAX)
    }

    fn column_count(&self) -> i32 {
        self.kind.column_count()
    }

    fn data_count(&self) -> i32 {
        if self.current.is_some() {
            self.kind.column_count()
        } else {
            0
        }
    }

    fn bind_null(&mut self, index: i32) -> i32 {
        let Some(slot) = self.slot(index) else {
            return SQLITE_RANGE;
        };
        *slot = None;
        SQLITE_OK
    }

    fn bind_int64(&mut self, index: i32, value: i64) -> i32 {
        let Some(slot) = self.slot(index) else {
            return SQLITE_RANGE;
        };
        *slot = Some(Value::Int(value));
        SQLITE_OK
    }

    fn bind_double(&mut self, _index: i32, _value: f64) -> i32 {
        panic!("bind_double is not modeled by the fake");
    }

    fn bind_text(&mut self, index: i32, value: &[u8]) -> i32 {
        let Some(slot) = self.slot(index) else {
            return SQLITE_RANGE;
        };
        *slot = Some(Value::Text(value.to_vec()));
        SQLITE_OK
    }

    fn bind_blob(&mut self, _index: i32, _value: &[u8]) -> i32 {
        panic!("bind_blob is not modeled by the fake");
    }

    fn bind_zeroblob(&mut self, _index: i32, _size: i32) -> i32 {
        panic!("bind_zeroblob is not modeled by the fake");
    }

    fn step(&mut self) -> i32 {
        self.current = None;
        if self.kind == Kind::Insert
            || self.kind == Kind::UpdateVisitCount
            || self.kind == Kind::Delete
        {
            if self.executed {
                return SQLITE_MISUSE;
            }
            self.executed = true;
            return self.execute_write();
        }

        if self.matches.is_none() {
            self.matches = Some(self.select_rows());
            self.position = 0;
        }
        let row = self
            .matches
            .as_ref()
            .and_then(|rows| rows.get(self.position))
            .cloned();
        match row {
            Some(row) => {
                self.position += 1;
                self.current = Some(row);
                SQLITE_ROW
            }
            None => SQLITE_DONE,
        }
    }

    fn reset(&mut self) -> i32 {
        self.matches = None;
        self.position = 0;
        self.current = None;
        self.executed = false;
        SQLITE_OK
    }

    fn clear_bindings(&mut self) -> i32 {
        for slot in &mut self.params {
            *slot = None;
        }
        SQLITE_OK
    }

    fn column_type(&self, column: i32) -> i32 {
        match self.current_column(column) {
            Some(Value::Int(_)) => SQLITE_INTEGER,
            Some(Value::Text(_)) => SQLITE_TEXT,
            None => SQLITE_NULL,
        }
    }

    fn column_int64(&self, column: i32) -> i64 {
        match self.current_column(column) {
            Some(Value::Int(value)) => value,
            _ => 0,
        }
    }

    fn column_double(&self, column: i32) -> f64 {
        match self.current_column(column) {
            Some(Value::Int(value)) => value as f64,
            _ => 0.0,
        }
    }

    fn column_text(&self, column: i32) -> Vec<u8> {
        match self.current_column(column) {
            Some(Value::Text(value)) => value,
            Some(Value::Int(value)) => value.to_string().into_bytes(),
            None => Vec::new(),
        }
    }

    fn column_blob(&self, column: i32) -> Vec<u8> {
        self.column_text(column)
    }

    fn vm_steps(&mut self, _reset: bool) -> i32 {
        0
    }
}

impl FakeStatement {
    /// The value of a column of the current row, if there is a current row.
    fn current_column(&self, column: i32) -> Option<Value> {
        let row = self.current.as_ref()?;
        Some(row.column(column))
    }
}

/// Compiles `sql` into a statement of the fake. Any text that is not modeled
/// panics.
fn compile(state: &Rc<RefCell<State>>, sql: &str) -> StatementRef {
    let normalized = normalize(sql);
    let Some((_, kind)) = STATEMENTS.iter().find(|(text, _)| *text == normalized) else {
        panic!("statement is not modeled by the fake: {sql}");
    };
    let statement = FakeStatement::new(Rc::clone(state), *kind, &normalized);
    StatementRef::new(None, Some(Box::new(statement)), true)
}

/// The connection of the fake. It implements the calls that
/// `visited_link_database.rs` makes on `sql::Database`.
pub struct FakeVisitedLinkDatabase {
    state: Rc<RefCell<State>>,
    deps: Url<'static>,
}

impl FakeVisitedLinkDatabase {
    /// A connection with no tables.
    fn new() -> Self {
        Self {
            state: Rc::new(RefCell::new(State::default())),
            deps: Url::default(),
        }
    }
}

impl DatabaseHost for FakeVisitedLinkDatabase {
    fn is_open(&self) -> bool {
        true
    }

    fn get_cached_statement(&self, _id: StatementId, sql: &str) -> StatementRef {
        compile(&self.state, sql)
    }

    fn get_unique_statement(&self, sql: &str) -> StatementRef {
        compile(&self.state, sql)
    }

    fn execute(&self, sql: &str) -> bool {
        let normalized = normalize(sql);
        let mut state = self.state.borrow_mut();
        if normalized == normalize(CREATE_TABLE) {
            if state.table_exists {
                return false;
            }
            state.table_exists = true;
            return true;
        }
        if normalized == normalize(CREATE_INDEX) {
            if !state.table_exists {
                return false;
            }
            state.index_exists = true;
            return true;
        }
        if normalized == normalize(DROP_TABLE) {
            if !state.table_exists {
                return false;
            }
            // DROP TABLE also removes the table's rows and its sequence entry.
            *state = State::default();
            return true;
        }
        panic!("statement is not modeled by the fake: {sql}");
    }

    fn does_table_exist(&self, name: &str) -> bool {
        name == TABLE_NAME && self.state.borrow().table_exists
    }

    fn raze(&self) -> bool {
        panic!("raze is not modeled by the fake");
    }

    fn begin_transaction(&self) -> bool {
        panic!("transactions are not modeled by the fake");
    }

    fn commit_transaction(&self) -> bool {
        panic!("transactions are not modeled by the fake");
    }

    fn rollback_transaction(&self) {
        panic!("transactions are not modeled by the fake");
    }

    fn on_sqlite_error(&self, _error_code: SqliteErrorCode, _statement: Option<&str>) {}

    fn release_cache_memory_if_needed(&self, _implicit_change_performed: bool) {}

    fn histogram_tag(&self) -> &str {
        "VisitedLinkTest"
    }

    fn record_timing_histogram(&self, _name_prefix: &str, _elapsed: TimeDelta) {}

    fn uma_histogram_counts_10000(&self, _name: &str, _sample: i32) {}
}

impl VisitedLinkDatabaseHost for FakeVisitedLinkDatabase {
    fn last_insert_row_id(&self) -> i64 {
        self.state.borrow().last_insert_row_id
    }

    fn last_change_count(&self) -> i32 {
        self.state.borrow().last_change_count
    }
}

impl VisitedLinkDatabase for FakeVisitedLinkDatabase {
    type Deps = Url<'static>;

    fn get_db(&self) -> &dyn VisitedLinkDatabaseHost {
        self
    }

    fn url_deps(&self) -> &Url<'static> {
        &self.deps
    }
}

/// The link URL id of the C++ fixture's URL row. The table has no foreign key,
/// so any id works; the tests only compare the ids they read back.
const LINK_URL_ID: UrlId = 1;

/// `SetUp` of `VisitedLinkDatabaseTest`: opens a connection, and creates the
/// visited link table. The C++ fixture also creates the URL table and a row in
/// it, which these tests do not read.
fn new_database() -> FakeVisitedLinkDatabase {
    let db = FakeVisitedLinkDatabase::new();
    assert!(db.create_visited_link_table());
    db
}

fn gurl(url: &str) -> GURL {
    GURL::from_bytes(&Url::default(), url.as_bytes())
}

fn empty_row() -> VisitedLinkRow {
    VisitedLinkRow {
        id: 0,
        link_url_id: 0,
        top_level_url: GURL::default(),
        frame_url: GURL::default(),
        visit_count: 0,
    }
}

/// `IsVisitedLinkRowEqual`: compares everything except the id.
fn is_visited_link_row_equal(a: &VisitedLinkRow, b: &VisitedLinkRow) -> bool {
    a.link_url_id == b.link_url_id
        && a.top_level_url == b.top_level_url
        && a.frame_url == b.frame_url
        && a.visit_count == b.visit_count
}

// Test add, update, and delete operations for the
// VisitedLinkDatabase.
#[test]
fn add_visited_link() {
    let db = new_database();

    // Add two rows to the VisitedLinkDatabase.
    let top_level_url1 = gurl("http://docs.google.com/");
    let frame_url1 = gurl("http://meet.google.com/");
    let row1_id = db.add_visited_link(LINK_URL_ID, &top_level_url1, &frame_url1, 1);
    assert_ne!(row1_id, 0);

    let top_level_url2 = gurl("http://mail.google.com/");
    let frame_url2 = gurl("http://mail.google.com/");
    let row2_id = db.add_visited_link(LINK_URL_ID, &top_level_url2, &frame_url2, 1024);
    assert_ne!(row2_id, 0);

    // Query both of them.
    let mut row_by_values = empty_row();
    let mut row_by_id = empty_row();
    assert_ne!(
        db.get_row_for_visited_link(
            LINK_URL_ID,
            &top_level_url1,
            &frame_url1,
            &mut row_by_values
        ),
        0
    );
    assert!(db.get_visited_link_row(row1_id, &mut row_by_id));
    assert!(is_visited_link_row_equal(&row_by_values, &row_by_id));
    assert_ne!(
        db.get_row_for_visited_link(
            LINK_URL_ID,
            &top_level_url2,
            &frame_url2,
            &mut row_by_values
        ),
        0
    );
    assert!(db.get_visited_link_row(row2_id, &mut row_by_id));
    assert!(is_visited_link_row_equal(&row_by_values, &row_by_id));

    // Delete the rows we added.
    assert!(db.delete_visited_link_row(row1_id));
    assert!(db.delete_visited_link_row(row2_id));

    // Ensure they were deleted.
    let mut returned_row = empty_row();
    assert!(!db.get_visited_link_row(row1_id, &mut returned_row));
    assert!(!db.get_visited_link_row(row2_id, &mut returned_row));
}

#[test]
fn update_visited_link() {
    let db = new_database();

    // Add a row to the VisitedLinkDatabase.
    let top_level_url = gurl("http://mail.google.com/");
    let frame_url = gurl("http://maps.google.com/");
    let row_id = db.add_visited_link(LINK_URL_ID, &top_level_url, &frame_url, 1);
    assert_ne!(row_id, 0);

    // Ensure updating a non-existing row has no effect.
    let nonexistent_id = row_id + 1024;
    assert!(!db.update_visited_link_row_visit_count(nonexistent_id, 100));
    let mut nonexistent_row = empty_row();
    assert!(!db.get_visited_link_row(nonexistent_id, &mut nonexistent_row));

    // Ensure we can update the visit count of an existing row.
    let new_visit_count = 35;
    assert!(db.update_visited_link_row_visit_count(row_id, new_visit_count));
    let mut updated_row = empty_row();
    assert!(db.get_visited_link_row(row_id, &mut updated_row));
    assert_eq!(updated_row.visit_count, new_visit_count);

    // Delete the row we added.
    assert!(db.delete_visited_link_row(row_id));
    assert!(!db.get_visited_link_row(row_id, &mut nonexistent_row));
}

#[test]
#[should_panic(expected = "statement is not modeled by the fake")]
fn fake_rejects_statements_that_are_not_modeled() {
    let db = FakeVisitedLinkDatabase::new();
    db.execute("DELETE FROM visited_links");
}
