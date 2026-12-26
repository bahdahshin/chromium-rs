// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A scripted stand-in for `sql::Database` and `sqlite3_stmt`, used only by
//! the tests of [`crate::statement`], [`crate::transaction`] and
//! [`crate::meta_table`].
//!
//! It is not SQLite. It understands exactly the SQL forms that those tests
//! use, and any other text is invalid, so a test cannot pass on text that is
//! not modeled. The model keeps the rules of SQLite that the tests rely on:
//!
//! - Tables have columns. A column declared `INTEGER PRIMARY KEY` is the rowid
//!   alias: NULL gets the next rowid, an integer is the rowid, and any other
//!   value fails with `SQLITE_MISMATCH`. `NOT NULL` fails with
//!   `SQLITE_CONSTRAINT`. Rows come back in rowid order.
//! - A `SELECT` takes its rows when it is first stepped, and it is pending
//!   until it returns `SQLITE_DONE` or is reset. An `UPDATE ... RETURNING`
//!   also writes when it is first stepped, and it is a pending writer.
//! - Connections share one file. A transaction works on a private copy, and
//!   commit publishes that copy. A commit fails while the connection has a
//!   pending writer. A commit of changes also fails while another connection
//!   has a pending reader, as SQLite's exclusive lock would. Then the commit
//!   rolls the changes back, as `sql::Database` does on `SQLITE_BUSY`.
//! - `BEGIN` while a transaction is open fails, since nesting is not modeled.
//!
//! Parameters are bound by 1-based index in SQLite, and by 0-based index in
//! [`crate::statement::Statement`].

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use sql_s1::sqlite_result_code_values::SqliteErrorCode;
use sql_s1::statement_id::StatementId;

use crate::database::{
    DatabaseHost, SqliteStatement, StatementRef, SQLITE_BLOB, SQLITE_INTEGER, SQLITE_NULL,
    SQLITE_OK, SQLITE_TEXT,
};

/// `SQLITE_ERROR`.
const SQLITE_ERROR: i32 = 1;
/// `SQLITE_CONSTRAINT`.
const SQLITE_CONSTRAINT: i32 = 19;
/// `SQLITE_MISMATCH`.
const SQLITE_MISMATCH: i32 = 20;
/// `SQLITE_RANGE`: a parameter index that the statement does not have.
const SQLITE_RANGE: i32 = 25;
/// `SQLITE_ROW`.
const SQLITE_ROW: i32 = 100;
/// `SQLITE_DONE`.
const SQLITE_DONE: i32 = 101;

/// A stored SQLite value, for the kinds the model stores.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Int(i64),
    Text(Vec<u8>),
    Blob(Vec<u8>),
}

#[derive(Clone, Debug)]
struct Column {
    name: String,
    /// `INTEGER PRIMARY KEY`: the column is the rowid.
    rowid_alias: bool,
    /// `NOT NULL`.
    not_null: bool,
}

#[derive(Clone, Default)]
struct Table {
    columns: Vec<Column>,
    /// The rowid and the values of each row, in insertion order.
    rows: Vec<(i64, Vec<Value>)>,
}

impl Table {
    fn next_rowid(&self) -> i64 {
        self.rows
            .iter()
            .map(|(rowid, _)| *rowid)
            .max()
            .unwrap_or(0)
            .saturating_add(1)
    }

    fn column_index(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|column| column.name == name)
    }
}

#[derive(Clone, Default)]
struct Tables(BTreeMap<String, Table>);

/// One connection to the file.
#[derive(Default)]
struct Conn {
    open: bool,
    /// The private copy of the tables while a transaction is open.
    txn: Option<Tables>,
    /// Whether the transaction has changed the tables.
    dirty: bool,
    /// Pending statements that read, and pending statements that write.
    reading: usize,
    writing: usize,
    /// `sqlite3_extended_errcode`: the result of the last call.
    last_code: i32,
    /// The SQL texts that were run, in order.
    log: Vec<String>,
}

impl Conn {
    fn open() -> Self {
        Self {
            open: true,
            last_code: SQLITE_OK,
            ..Self::default()
        }
    }
}

/// The state of the file and of all its connections.
#[derive(Default)]
struct Shared {
    file: Tables,
    conns: Vec<Conn>,
    /// The error codes and statement texts that were reported to
    /// `on_sqlite_error`.
    errors: Vec<(i32, Option<String>)>,
    /// The samples of the histograms, by name.
    histograms: Vec<(String, i32)>,
}

impl Shared {
    /// The tables that a connection sees: its transaction, or the file.
    fn view(&self, conn: usize) -> &Tables {
        self.conns
            .get(conn)
            .and_then(|c| c.txn.as_ref())
            .unwrap_or(&self.file)
    }

    /// The tables that a connection writes. A write in a transaction marks it
    /// dirty.
    fn view_mut(&mut self, conn: usize) -> &mut Tables {
        match self.conns.get_mut(conn) {
            Some(c) => match c.txn.as_mut() {
                Some(txn) => {
                    c.dirty = true;
                    txn
                }
                None => &mut self.file,
            },
            None => &mut self.file,
        }
    }

    fn others_reading(&self, conn: usize) -> bool {
        self.conns
            .iter()
            .enumerate()
            .any(|(index, c)| index != conn && c.reading > 0)
    }
}

/// A value that a statement uses: a parameter, or a literal in the SQL text.
#[derive(Clone, Debug)]
enum Operand {
    Param(usize),
    Lit(Value),
}

/// The statements that the model runs.
#[derive(Clone, Debug)]
enum Kind {
    /// `SELECT count(*) FROM <table>`.
    CountRows(String),
    /// `SELECT value FROM meta WHERE key=?`.
    MetaSelect,
    /// `INSERT OR REPLACE INTO meta(key,value) VALUES(?,?)`.
    MetaUpsert,
    /// `DELETE FROM meta WHERE key=?`.
    MetaDelete,
    /// `CREATE TABLE <table>(<columns>)`.
    Create { table: String, columns: Vec<Column> },
    /// `DROP TABLE IF EXISTS <table>`.
    Drop(String),
    /// `INSERT INTO <table>[(<columns>)] VALUES(<values>)`. `targets` are the
    /// column indexes of the values.
    Insert {
        table: String,
        targets: Vec<usize>,
        values: Vec<Operand>,
    },
    /// `SELECT <columns> FROM <table>[ WHERE <column>=?][ ORDER BY id]`.
    /// `filter` is the column that the parameter is compared with.
    Select {
        table: String,
        columns: Vec<usize>,
        filter: Option<usize>,
    },
    /// `UPDATE <table> SET <column> = 2 * <column> RETURNING <column>`.
    DoubleUpdate { table: String, column: usize },
}

fn single_name(text: &str) -> Option<&str> {
    let invalid = |c: char| c.is_whitespace() || c == '(' || c == ')';
    (!text.is_empty() && !text.contains(invalid)).then_some(text)
}

fn parse_column_def(def: &str) -> Option<Column> {
    let tokens: Vec<&str> = def.split_whitespace().collect();
    let name = *tokens.first()?;
    let upper: Vec<String> = tokens.iter().map(|t| t.to_ascii_uppercase()).collect();
    let has_pair = |first: &str, second: &str| {
        upper
            .windows(2)
            .any(|pair| pair[0] == first && pair[1] == second)
    };
    let is_integer = upper.get(1).is_some_and(|ty| ty == "INTEGER");
    Some(Column {
        name: name.to_string(),
        rowid_alias: is_integer && has_pair("PRIMARY", "KEY"),
        not_null: has_pair("NOT", "NULL"),
    })
}

fn parse_create(rest: &str) -> Option<Kind> {
    let open = rest.find('(')?;
    let close = rest.rfind(')')?;
    let table = single_name(rest[..open].trim_end())?.to_string();
    let defs = rest.get(open + 1..close)?;
    let columns = defs
        .split(',')
        .map(parse_column_def)
        .collect::<Option<Vec<_>>>()?;
    Some(Kind::Create { table, columns })
}

fn parse_insert(rest: &str, tables: &Tables) -> Option<Kind> {
    let end = rest
        .find(|c: char| c == '(' || c.is_whitespace())
        .unwrap_or(rest.len());
    let table_name = single_name(&rest[..end])?;
    let table = tables.0.get(table_name)?;
    let mut tail = rest[end..].trim_start();
    let names: Option<Vec<&str>> = match tail.strip_prefix('(') {
        Some(list) => {
            let close = list.find(')')?;
            let names = list[..close].split(',').map(str::trim).collect();
            tail = list[close + 1..].trim_start();
            Some(names)
        }
        None => None,
    };
    let list = tail
        .strip_prefix("VALUES")?
        .trim_start()
        .strip_prefix('(')?
        .trim_end()
        .strip_suffix(')')?;
    let mut next_param = 0;
    let values = list
        .split(',')
        .map(|item| {
            let item = item.trim();
            if item == "?" {
                let param = next_param;
                next_param += 1;
                Some(Operand::Param(param))
            } else {
                item.parse::<i64>()
                    .ok()
                    .map(|value| Operand::Lit(Value::Int(value)))
            }
        })
        .collect::<Option<Vec<_>>>()?;
    let targets = match names {
        Some(names) => names
            .iter()
            .map(|name| table.column_index(name))
            .collect::<Option<Vec<_>>>()?,
        None => (0..table.columns.len()).collect(),
    };
    if targets.len() != values.len() {
        return None;
    }
    Some(Kind::Insert {
        table: table_name.to_string(),
        targets,
        values,
    })
}

fn parse_select(rest: &str, tables: &Tables) -> Option<Kind> {
    const FROM: &str = " FROM ";
    let from = rest.find(FROM)?;
    let columns_text = rest[..from].trim();
    let after = rest[from + FROM.len()..].trim_start();
    let end = after
        .find(|c: char| c == '(' || c.is_whitespace())
        .unwrap_or(after.len());
    let table_name = single_name(&after[..end])?;
    let table = tables.0.get(table_name)?;
    let tail = after[end..].trim();
    let columns = if columns_text == "*" {
        (0..table.columns.len()).collect()
    } else {
        columns_text
            .split(',')
            .map(|name| table.column_index(name.trim()))
            .collect::<Option<Vec<_>>>()?
    };
    let condition = tail.strip_suffix("ORDER BY id").unwrap_or(tail).trim_end();
    let filter = if condition.is_empty() {
        None
    } else {
        let condition = condition.strip_prefix("WHERE ")?.trim();
        let column = condition.strip_suffix("=?")?.trim();
        Some(table.column_index(column)?)
    };
    Some(Kind::Select {
        table: table_name.to_string(),
        columns,
        filter,
    })
}

fn parse_double_update(rest: &str, tables: &Tables) -> Option<Kind> {
    let tokens: Vec<&str> = rest.split_whitespace().collect();
    let (table_name, column) = match tokens.as_slice() {
        [table_name, "SET", column, "=", "2", "*", column2, "RETURNING", column3]
            if column == column2 && column == column3 =>
        {
            (*table_name, *column)
        }
        _ => return None,
    };
    let table = tables.0.get(table_name)?;
    let column = table.column_index(column)?;
    Some(Kind::DoubleUpdate {
        table: table_name.to_string(),
        column,
    })
}

/// Parses the SQL text against the tables that the connection sees now.
fn parse_statement(sql: &str, tables: &Tables) -> Option<Kind> {
    match sql {
        "SELECT value FROM meta WHERE key=?" => return Some(Kind::MetaSelect),
        "INSERT OR REPLACE INTO meta(key,value) VALUES(?,?)" => return Some(Kind::MetaUpsert),
        "DELETE FROM meta WHERE key=?" => return Some(Kind::MetaDelete),
        _ => {}
    }
    if let Some(rest) = sql.strip_prefix("SELECT count(*) FROM ") {
        return Some(Kind::CountRows(single_name(rest)?.to_string()));
    }
    if let Some(rest) = sql.strip_prefix("CREATE TABLE ") {
        return parse_create(rest);
    }
    if let Some(rest) = sql.strip_prefix("DROP TABLE IF EXISTS ") {
        return Some(Kind::Drop(single_name(rest)?.to_string()));
    }
    if let Some(rest) = sql.strip_prefix("INSERT INTO ") {
        return parse_insert(rest, tables);
    }
    if let Some(rest) = sql.strip_prefix("SELECT ") {
        return parse_select(rest, tables);
    }
    if let Some(rest) = sql.strip_prefix("UPDATE ") {
        return parse_double_update(rest, tables);
    }
    None
}

/// The number of parameters of a statement.
fn param_count(kind: &Kind) -> usize {
    match kind {
        Kind::MetaSelect | Kind::MetaDelete => 1,
        Kind::MetaUpsert => 2,
        Kind::Select { filter, .. } => usize::from(filter.is_some()),
        Kind::Insert { values, .. } => values
            .iter()
            .filter(|value| matches!(value, Operand::Param(_)))
            .count(),
        _ => 0,
    }
}

/// SQL equality: NULL never equals anything.
fn value_matches(stored: Option<&Value>, key: &Value) -> bool {
    match (stored, key) {
        (Some(Value::Null) | None, _) | (_, Value::Null) => false,
        (Some(stored), key) => stored == key,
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

/// The scripted database. Create one with [`FakeDatabase::new`], and open
/// another connection to the same file with [`FakeDatabase::open_connection`].
pub struct FakeDatabase {
    me: Weak<FakeDatabase>,
    shared: Rc<RefCell<Shared>>,
    conn: usize,
    tag: String,
}

impl FakeDatabase {
    /// A database that is open and empty, with no histogram tag.
    pub fn new() -> Rc<FakeDatabase> {
        Self::with_tag("")
    }

    /// A database that is open and empty, whose histograms are named with
    /// `tag`.
    pub fn with_tag(tag: &str) -> Rc<FakeDatabase> {
        let mut shared = Shared::default();
        shared.conns.push(Conn::open());
        let shared = Rc::new(RefCell::new(shared));
        let tag = tag.to_string();
        Rc::new_cyclic(|me| FakeDatabase {
            me: me.clone(),
            shared,
            conn: 0,
            tag,
        })
    }

    /// Opens another connection to the same file.
    pub fn open_connection(&self) -> Rc<FakeDatabase> {
        let conn = {
            let mut shared = self.shared.borrow_mut();
            shared.conns.push(Conn::open());
            shared.conns.len() - 1
        };
        let shared = Rc::clone(&self.shared);
        let tag = self.tag.clone();
        Rc::new_cyclic(|me| FakeDatabase {
            me: me.clone(),
            shared,
            conn,
            tag,
        })
    }

    /// `Database::Close`: the connection is not open afterwards, and an open
    /// transaction is rolled back. The file is kept.
    pub fn close(&self) {
        let mut shared = self.shared.borrow_mut();
        let conn = &mut shared.conns[self.conn];
        conn.open = false;
        conn.txn = None;
        conn.dirty = false;
    }

    /// `Database::HasActiveTransactions`, for the model.
    pub fn has_active_transactions(&self) -> bool {
        self.shared.borrow().conns[self.conn].txn.is_some()
    }

    /// The SQL texts that were run on this connection, in order.
    pub fn log(&self) -> Vec<String> {
        self.shared.borrow().conns[self.conn].log.clone()
    }

    /// The error codes and statement texts that `on_sqlite_error` received.
    pub fn errors(&self) -> Vec<(i32, Option<String>)> {
        self.shared.borrow().errors.clone()
    }

    /// The number of samples that were recorded in the histogram `name`.
    pub fn histogram_samples(&self, name: &str) -> usize {
        self.shared
            .borrow()
            .histograms
            .iter()
            .filter(|(histogram, _)| histogram == name)
            .count()
    }

    fn weak(&self) -> Option<Weak<dyn DatabaseHost>> {
        let weak: Weak<dyn DatabaseHost> = self.me.clone();
        Some(weak)
    }

    fn make_statement(&self, sql: &str) -> Option<FakeStatement> {
        let kind = {
            let shared = self.shared.borrow();
            parse_statement(sql, shared.view(self.conn))?
        };
        Some(FakeStatement::new(
            kind,
            sql,
            Rc::clone(&self.shared),
            self.conn,
        ))
    }

    fn prepare(&self, sql: &str) -> StatementRef {
        let stmt = self
            .make_statement(sql)
            .map(|stmt| Box::new(stmt) as Box<dyn SqliteStatement>);
        let was_valid = stmt.is_some();
        StatementRef::new(self.weak(), stmt, was_valid)
    }
}

impl DatabaseHost for FakeDatabase {
    fn is_open(&self) -> bool {
        self.shared.borrow().conns[self.conn].open
    }

    fn get_cached_statement(&self, _id: StatementId, sql: &str) -> StatementRef {
        self.prepare(sql)
    }

    fn get_unique_statement(&self, sql: &str) -> StatementRef {
        self.prepare(sql)
    }

    fn execute(&self, sql: &str) -> bool {
        self.shared.borrow_mut().conns[self.conn]
            .log
            .push(sql.to_string());
        if !self.is_open() {
            return false;
        }
        let Some(mut stmt) = self.make_statement(sql) else {
            return false;
        };
        let code = stmt.step();
        stmt.reset();
        code == SQLITE_DONE
    }

    fn does_table_exist(&self, name: &str) -> bool {
        self.shared.borrow().view(self.conn).0.contains_key(name)
    }

    fn raze(&self) -> bool {
        let mut shared = self.shared.borrow_mut();
        let conn = &shared.conns[self.conn];
        if !conn.open || conn.txn.is_some() {
            return false;
        }
        shared.file = Tables::default();
        true
    }

    fn begin_transaction(&self) -> bool {
        let mut shared = self.shared.borrow_mut();
        shared.conns[self.conn].log.push("BEGIN".to_string());
        let snapshot = shared.file.clone();
        let conn = &mut shared.conns[self.conn];
        if !conn.open || conn.txn.is_some() {
            return false;
        }
        conn.txn = Some(snapshot);
        conn.dirty = false;
        true
    }

    fn commit_transaction(&self) -> bool {
        let mut shared = self.shared.borrow_mut();
        shared.conns[self.conn].log.push("COMMIT".to_string());
        let conn = &shared.conns[self.conn];
        if !conn.open || conn.txn.is_none() || conn.writing > 0 {
            return false;
        }
        let dirty = conn.dirty;
        if dirty && shared.others_reading(self.conn) {
            // SQLITE_BUSY: the database rolls the transaction back.
            let conn = &mut shared.conns[self.conn];
            conn.txn = None;
            conn.dirty = false;
            return false;
        }
        let conn = &mut shared.conns[self.conn];
        let txn = conn.txn.take();
        conn.dirty = false;
        if let (true, Some(txn)) = (dirty, txn) {
            shared.file = txn;
        }
        true
    }

    fn rollback_transaction(&self) {
        let mut shared = self.shared.borrow_mut();
        shared.conns[self.conn].log.push("ROLLBACK".to_string());
        let conn = &mut shared.conns[self.conn];
        conn.txn = None;
        conn.dirty = false;
    }

    fn on_sqlite_error(&self, error_code: SqliteErrorCode, statement: Option<&str>) {
        self.shared
            .borrow_mut()
            .errors
            .push((error_code.0, statement.map(str::to_string)));
    }

    fn release_cache_memory_if_needed(&self, _implicit_change_performed: bool) {}

    fn histogram_tag(&self) -> &str {
        &self.tag
    }

    fn record_timing_histogram(&self, name_prefix: &str, _elapsed: TimeDelta) {
        self.shared
            .borrow_mut()
            .histograms
            .push((format!("{name_prefix}{}", self.tag), 0));
    }

    fn uma_histogram_counts_10000(&self, name: &str, sample: i32) {
        self.shared
            .borrow_mut()
            .histograms
            .push((name.to_string(), sample));
    }

    fn get_error_code(&self) -> i32 {
        self.shared.borrow().conns[self.conn].last_code
    }
}

/// A statement of the model. Parameters are numbered from 1, as in SQLite.
struct FakeStatement {
    sql: String,
    kind: Kind,
    shared: Rc<RefCell<Shared>>,
    conn: usize,
    params: Vec<Value>,
    /// The rows that a query produces, taken when it is first stepped.
    results: Option<Vec<Vec<Value>>>,
    cursor: usize,
    /// The values of the current row, while one is available.
    row: Option<Vec<Value>>,
    /// Whether a statement that writes has run.
    executed: bool,
    holds_reading: bool,
    holds_writing: bool,
    /// The number of steps since the last `vm_steps(true)`.
    vm_steps: i32,
}

impl FakeStatement {
    fn new(kind: Kind, sql: &str, shared: Rc<RefCell<Shared>>, conn: usize) -> Self {
        let params = vec![Value::Null; param_count(&kind)];
        Self {
            sql: sql.to_string(),
            kind,
            shared,
            conn,
            params,
            results: None,
            cursor: 0,
            row: None,
            executed: false,
            holds_reading: false,
            holds_writing: false,
            vm_steps: 0,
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

    fn value_at(&self, column: i32) -> Option<&Value> {
        let index = usize::try_from(column).ok()?;
        self.row.as_ref()?.get(index)
    }

    /// Whether the statement changes the tables when it is stepped, and then
    /// returns no rows.
    fn writes_only(&self) -> bool {
        matches!(
            self.kind,
            Kind::Create { .. }
                | Kind::Drop(_)
                | Kind::Insert { .. }
                | Kind::MetaUpsert
                | Kind::MetaDelete
        )
    }

    /// Marks this statement as pending: it holds a read lock, and a write
    /// lock when it is a pending writer.
    fn acquire(&mut self, shared: &mut Shared) {
        let conn = &mut shared.conns[self.conn];
        if !self.holds_reading {
            conn.reading += 1;
            self.holds_reading = true;
        }
        if matches!(self.kind, Kind::DoubleUpdate { .. }) && !self.holds_writing {
            conn.writing += 1;
            self.holds_writing = true;
        }
    }

    fn release(&mut self, shared: &mut Shared) {
        let conn = &mut shared.conns[self.conn];
        if self.holds_reading {
            conn.reading = conn.reading.saturating_sub(1);
            self.holds_reading = false;
        }
        if self.holds_writing {
            conn.writing = conn.writing.saturating_sub(1);
            self.holds_writing = false;
        }
    }

    /// Ends the statement's pending state, and its results.
    fn reset_state(&mut self) {
        let shared = Rc::clone(&self.shared);
        if let Ok(mut shared) = shared.try_borrow_mut() {
            self.release(&mut shared);
        }
        self.results = None;
        self.cursor = 0;
        self.row = None;
        self.executed = false;
    }

    /// Runs a statement that changes the tables.
    fn execute_write(&self, shared: &mut Shared) -> i32 {
        let conn = self.conn;
        match &self.kind {
            Kind::Create { table, columns } => {
                let tables = shared.view_mut(conn);
                if tables.0.contains_key(table) {
                    return SQLITE_ERROR;
                }
                let new_table = Table {
                    columns: columns.clone(),
                    rows: Vec::new(),
                };
                tables.0.insert(table.clone(), new_table);
                SQLITE_DONE
            }
            Kind::Drop(table) => {
                shared.view_mut(conn).0.remove(table);
                SQLITE_DONE
            }
            Kind::Insert {
                table,
                targets,
                values,
            } => self.insert_row(shared, table, targets, values),
            Kind::MetaUpsert => {
                let key = self.key();
                let value = self.params.get(1).cloned().unwrap_or(Value::Null);
                let Some(meta) = shared.view_mut(conn).0.get_mut("meta") else {
                    return SQLITE_ERROR;
                };
                meta.rows.retain(|(_, row)| row.first() != Some(&key));
                let rowid = meta.next_rowid();
                meta.rows.push((rowid, vec![key, value]));
                SQLITE_DONE
            }
            Kind::MetaDelete => {
                let key = self.key();
                let Some(meta) = shared.view_mut(conn).0.get_mut("meta") else {
                    return SQLITE_ERROR;
                };
                meta.rows.retain(|(_, row)| row.first() != Some(&key));
                SQLITE_DONE
            }
            _ => SQLITE_ERROR,
        }
    }

    fn insert_row(
        &self,
        shared: &mut Shared,
        table_name: &str,
        targets: &[usize],
        values: &[Operand],
    ) -> i32 {
        let Some(table) = shared.view_mut(self.conn).0.get_mut(table_name) else {
            return SQLITE_ERROR;
        };
        let mut row = vec![Value::Null; table.columns.len()];
        for (target, operand) in targets.iter().zip(values) {
            let value = match operand {
                Operand::Param(index) => self.params.get(*index).cloned().unwrap_or(Value::Null),
                Operand::Lit(value) => value.clone(),
            };
            if let Some(slot) = row.get_mut(*target) {
                *slot = value;
            }
        }
        let next = table.next_rowid();
        let alias = table.columns.iter().position(|column| column.rowid_alias);
        let rowid = match alias.and_then(|index| row.get_mut(index)) {
            Some(slot) => match *slot {
                Value::Null => {
                    *slot = Value::Int(next);
                    next
                }
                Value::Int(rowid) => rowid,
                _ => return SQLITE_MISMATCH,
            },
            None => next,
        };
        for (column, value) in table.columns.iter().zip(&row) {
            if column.not_null && !column.rowid_alias && *value == Value::Null {
                return SQLITE_CONSTRAINT;
            }
        }
        if table.rows.iter().any(|(existing, _)| *existing == rowid) {
            return SQLITE_CONSTRAINT;
        }
        table.rows.push((rowid, row));
        SQLITE_DONE
    }

    /// The rows of a query. `DoubleUpdate` also writes them.
    fn compute_rows(&self, shared: &mut Shared) -> Result<Vec<Vec<Value>>, i32> {
        let conn = self.conn;
        match &self.kind {
            Kind::CountRows(table) => {
                let count = shared.view(conn).0.get(table).ok_or(SQLITE_ERROR)?;
                let count = i64::try_from(count.rows.len()).unwrap_or(i64::MAX);
                Ok(vec![vec![Value::Int(count)]])
            }
            Kind::MetaSelect => {
                let key = self.key();
                let meta = shared.view(conn).0.get("meta").ok_or(SQLITE_ERROR)?;
                Ok(meta
                    .rows
                    .iter()
                    .find(|(_, row)| row.first() == Some(&key))
                    .map(|(_, row)| vec![vec![row.get(1).cloned().unwrap_or(Value::Null)]])
                    .unwrap_or_default())
            }
            Kind::Select {
                table,
                columns,
                filter,
            } => {
                let table = shared.view(conn).0.get(table).ok_or(SQLITE_ERROR)?;
                let key = self.key();
                let mut rows: Vec<&(i64, Vec<Value>)> = table.rows.iter().collect();
                rows.sort_by_key(|(rowid, _)| *rowid);
                Ok(rows
                    .into_iter()
                    .filter(|(_, row)| match filter {
                        Some(column) => value_matches(row.get(*column), &key),
                        None => true,
                    })
                    .map(|(_, row)| {
                        columns
                            .iter()
                            .map(|column| row.get(*column).cloned().unwrap_or(Value::Null))
                            .collect()
                    })
                    .collect())
            }
            Kind::DoubleUpdate { table, column } => {
                let table = shared.view_mut(conn).0.get_mut(table).ok_or(SQLITE_ERROR)?;
                let mut rows: Vec<&mut (i64, Vec<Value>)> = table.rows.iter_mut().collect();
                rows.sort_by_key(|(rowid, _)| *rowid);
                let mut returned = Vec::new();
                for (_, row) in rows {
                    if let Some(Value::Int(value)) = row.get_mut(*column) {
                        // The model saturates; SQLite would turn an overflow
                        // into a real number. The tests do not overflow.
                        *value = value.saturating_mul(2);
                    }
                    returned.push(vec![row.get(*column).cloned().unwrap_or(Value::Null)]);
                }
                Ok(returned)
            }
            _ => Err(SQLITE_ERROR),
        }
    }

    fn step_inner(&mut self) -> i32 {
        self.vm_steps = self.vm_steps.saturating_add(1);
        let shared = Rc::clone(&self.shared);
        let mut shared = shared.borrow_mut();
        if self.writes_only() {
            if self.executed {
                return SQLITE_DONE;
            }
            self.executed = true;
            return self.execute_write(&mut shared);
        }
        if self.results.is_none() {
            match self.compute_rows(&mut shared) {
                Ok(rows) => self.results = Some(rows),
                Err(code) => return code,
            }
        }
        let next = self
            .results
            .as_ref()
            .and_then(|rows| rows.get(self.cursor))
            .cloned();
        match next {
            Some(row) => {
                self.cursor += 1;
                self.row = Some(row);
                self.acquire(&mut shared);
                SQLITE_ROW
            }
            None => {
                self.row = None;
                self.release(&mut shared);
                SQLITE_DONE
            }
        }
    }
}

impl Drop for FakeStatement {
    fn drop(&mut self) {
        self.reset_state();
    }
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
        let count = match &self.kind {
            Kind::Select { columns, .. } => columns.len(),
            Kind::CountRows(_) | Kind::MetaSelect | Kind::DoubleUpdate { .. } => 1,
            _ => 0,
        };
        i32::try_from(count).unwrap_or(i32::MAX)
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

    fn bind_blob(&mut self, index: i32, value: &[u8]) -> i32 {
        self.bind(index, Value::Blob(value.to_vec()))
    }

    fn bind_zeroblob(&mut self, _index: i32, _size: i32) -> i32 {
        // Not modeled: the tests here bind no zero blobs.
        SQLITE_ERROR
    }

    fn step(&mut self) -> i32 {
        let code = self.step_inner();
        if let Ok(mut shared) = self.shared.try_borrow_mut() {
            shared.conns[self.conn].last_code = code;
        }
        code
    }

    fn reset(&mut self) -> i32 {
        self.reset_state();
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
            Some(Value::Blob(_)) => SQLITE_BLOB,
            Some(Value::Null) | None => SQLITE_NULL,
        }
    }

    fn column_int64(&self, column: i32) -> i64 {
        match self.value_at(column) {
            Some(Value::Int(value)) => *value,
            Some(Value::Text(text)) | Some(Value::Blob(text)) => text_to_int(text),
            Some(Value::Null) | None => 0,
        }
    }

    fn column_double(&self, column: i32) -> f64 {
        // A double is read as its integer value: the model stores no doubles.
        self.column_int64(column) as f64
    }

    fn column_text(&self, column: i32) -> Vec<u8> {
        match self.value_at(column) {
            Some(Value::Text(text)) | Some(Value::Blob(text)) => text.clone(),
            Some(Value::Int(value)) => value.to_string().into_bytes(),
            Some(Value::Null) | None => Vec::new(),
        }
    }

    fn column_blob(&self, column: i32) -> Vec<u8> {
        self.column_text(column)
    }

    fn vm_steps(&mut self, reset: bool) -> i32 {
        let steps = self.vm_steps;
        if reset {
            self.vm_steps = 0;
        }
        steps
    }
}
