// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sqlite_proto/key_value_table_unittest.cc`.
//!
//! The C++ test uses a real SQLite database in memory. Here the database is a
//! scripted one. It understands only the SQL of `KeyValueTable` and the
//! `CREATE TABLE` of the test, and any other text is invalid. A statement on a
//! table that does not exist is invalid when it is prepared, as in SQLite.
//!
//! `TestProto` stands in for `components/sqlite_proto/test_proto.proto`, which
//! has one int32 field, `value`, with number 1.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use chromium_proto::wire::{self, Message, Reader};
use sql_s1::sqlite_result_code_values::SqliteErrorCode;
use sql_s1::statement_id::StatementId;
use sql_s2::database::{
    DatabaseHost, SqliteStatement, StatementRef, SQLITE_BLOB, SQLITE_NULL, SQLITE_OK, SQLITE_TEXT,
};

use super::KeyValueTable;

/// `SQLITE_ERROR`.
const SQLITE_ERROR: i32 = 1;
/// `SQLITE_MISUSE`: the statement was stepped again without a reset.
const SQLITE_MISUSE: i32 = 21;
/// `SQLITE_RANGE`: a parameter index that the statement does not have.
const SQLITE_RANGE: i32 = 25;
/// `SQLITE_ROW`.
const SQLITE_ROW: i32 = 100;
/// `SQLITE_DONE`.
const SQLITE_DONE: i32 = 101;

/// `sqlite_proto::TestProto`: one int32 field, `value`, with number 1.
#[derive(Clone, Debug, Default, PartialEq)]
struct TestProto {
    value: Option<i32>,
    /// Fields that this version does not know, as they were read.
    unknown_fields: Vec<u8>,
}

impl Message for TestProto {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => {
                wire::get_opt::<wire::Int32>(&mut self.value, 1, wire, r, &mut self.unknown_fields)
            }
            _ => Ok(false),
        }
    }
    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }
    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Int32>(w, 1, &self.value);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<TestProto> =
            std::sync::LazyLock::new(<TestProto as Default>::default);
        &DEFAULT
    }
}

/// A TestProto with `value` set.
fn proto(value: i32) -> TestProto {
    TestProto {
        value: Some(value),
        unknown_fields: Vec::new(),
    }
}

/// One row of a table: the key and the serialized message, in rowid order.
type Row = (Vec<u8>, Vec<u8>);

/// The tables of the database, by name.
type Tables = BTreeMap<String, Vec<Row>>;

/// The statements of `KeyValueTable`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    SelectAll,
    Replace,
    DeleteKey,
    DeleteAll,
}

/// A statement that the scripted database understands.
#[derive(Clone, Debug, PartialEq)]
struct Op {
    kind: Kind,
    table: String,
}

/// Returns `text` if it is a table name: letters, digits and underscores.
fn table_name(text: &str) -> Option<&str> {
    let valid = !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid.then_some(text)
}

impl Op {
    /// Parses the four statements of `KeyValueTable`, with the texts of the C++
    /// `Get...Sql` functions. Any other text is not understood.
    fn parse(sql: &str) -> Option<Self> {
        let op = |kind: Kind, table: &str| {
            Some(Op {
                kind,
                table: table.to_string(),
            })
        };
        if let Some(rest) = sql.strip_prefix("SELECT * FROM ") {
            return op(Kind::SelectAll, table_name(rest)?);
        }
        if let Some(rest) = sql.strip_prefix("REPLACE INTO ") {
            let table = rest.strip_suffix(" (key, proto) VALUES (?,?)")?;
            return op(Kind::Replace, table_name(table)?);
        }
        if let Some(rest) = sql.strip_prefix("DELETE FROM ") {
            if let Some(table) = rest.strip_suffix(" WHERE key=?") {
                return op(Kind::DeleteKey, table_name(table)?);
            }
            return op(Kind::DeleteAll, table_name(rest)?);
        }
        None
    }

    /// `sqlite3_bind_parameter_count`.
    fn param_count(&self) -> i32 {
        match self.kind {
            Kind::Replace => 2,
            Kind::DeleteKey => 1,
            Kind::SelectAll | Kind::DeleteAll => 0,
        }
    }
}

/// The SQLite database of the test. It records the errors that it reports.
struct ScriptedDatabase {
    tables: Rc<RefCell<Tables>>,
    errors: RefCell<Vec<SqliteErrorCode>>,
}

impl ScriptedDatabase {
    /// `OpenInMemory`.
    fn new() -> Self {
        Self {
            tables: Rc::new(RefCell::new(Tables::new())),
            errors: RefCell::new(Vec::new()),
        }
    }

    /// The errors that were reported, in order.
    fn errors(&self) -> Vec<SqliteErrorCode> {
        self.errors.borrow().clone()
    }
}

impl DatabaseHost for ScriptedDatabase {
    fn is_open(&self) -> bool {
        true
    }

    fn get_cached_statement(&self, _id: StatementId, sql: &str) -> StatementRef {
        self.get_unique_statement(sql)
    }

    fn get_unique_statement(&self, sql: &str) -> StatementRef {
        let op = Op::parse(sql).filter(|op| self.tables.borrow().contains_key(&op.table));
        match op {
            Some(op) => StatementRef::new(
                None,
                Some(Box::new(ScriptedStatement::new(
                    sql,
                    op,
                    Rc::clone(&self.tables),
                ))),
                true,
            ),
            None => {
                self.on_sqlite_error(SqliteErrorCode::ERROR, Some(sql));
                StatementRef::new(None, None, false)
            }
        }
    }

    fn execute(&self, sql: &str) -> bool {
        // The only statement that `Execute` runs in these tests is the creation
        // of a table with the schema of `KeyValueTable`.
        let name = sql
            .strip_prefix("CREATE TABLE ")
            .and_then(|rest| rest.strip_suffix(" ( key TEXT, proto BLOB, PRIMARY KEY(key))"))
            .and_then(table_name);
        let Some(name) = name else {
            self.on_sqlite_error(SqliteErrorCode::ERROR, Some(sql));
            return false;
        };
        let mut tables = self.tables.borrow_mut();
        if tables.contains_key(name) {
            drop(tables);
            self.on_sqlite_error(SqliteErrorCode::ERROR, Some(sql));
            return false;
        }
        tables.insert(name.to_string(), Vec::new());
        true
    }

    fn does_table_exist(&self, name: &str) -> bool {
        self.tables.borrow().contains_key(name)
    }

    fn raze(&self) -> bool {
        self.tables.borrow_mut().clear();
        true
    }

    fn begin_transaction(&self) -> bool {
        panic!("transactions are not modeled by the scripted database")
    }

    fn commit_transaction(&self) -> bool {
        panic!("transactions are not modeled by the scripted database")
    }

    fn rollback_transaction(&self) {
        panic!("transactions are not modeled by the scripted database")
    }

    fn on_sqlite_error(&self, error_code: SqliteErrorCode, _statement: Option<&str>) {
        self.errors.borrow_mut().push(error_code);
    }

    fn release_cache_memory_if_needed(&self, _implicit_change_performed: bool) {
        // No statement cache is modeled, so there is no memory to release.
    }

    fn histogram_tag(&self) -> &str {
        ""
    }

    fn record_timing_histogram(&self, _name_prefix: &str, _elapsed: TimeDelta) {
        // Histograms are not modeled. The tests do not read them.
    }

    fn uma_histogram_counts_10000(&self, _name: &str, _sample: i32) {
        // Histograms are not modeled. The tests do not read them.
    }
}

/// A statement of the scripted database. Its parameters are numbered from 1, as
/// in SQLite. A `SELECT` takes its rows when it is first stepped. A write runs
/// when it is first stepped, and it must be reset before it can run again.
struct ScriptedStatement {
    sql: String,
    op: Op,
    tables: Rc<RefCell<Tables>>,
    /// The bound parameters 1 and 2: the key and the message.
    params: [Option<Vec<u8>>; 2],
    /// The rows of a `SELECT`, taken when it is first stepped.
    rows: Option<VecDeque<Row>>,
    /// The row that the last step returned.
    current: Option<Row>,
    /// Whether a write has run since the last reset.
    written: bool,
}

impl ScriptedStatement {
    fn new(sql: &str, op: Op, tables: Rc<RefCell<Tables>>) -> Self {
        Self {
            sql: sql.to_string(),
            op,
            tables,
            params: [None, None],
            rows: None,
            current: None,
            written: false,
        }
    }

    /// Binds parameter `index`, numbered from 1, if the statement has it.
    fn bind(&mut self, index: i32, value: &[u8]) -> i32 {
        if index < 1 || index > self.op.param_count() {
            return SQLITE_RANGE;
        }
        self.params[(index - 1) as usize] = Some(value.to_vec());
        SQLITE_OK
    }

    /// Runs a write statement. A parameter that is not bound is an error here,
    /// so that a missing binding cannot pass silently.
    fn write(&mut self) -> i32 {
        if self.written {
            return SQLITE_MISUSE;
        }
        let mut tables = self.tables.borrow_mut();
        let Some(rows) = tables.get_mut(&self.op.table) else {
            return SQLITE_ERROR;
        };
        match self.op.kind {
            Kind::Replace => {
                let (Some(key), Some(blob)) = (self.params[0].clone(), self.params[1].clone())
                else {
                    return SQLITE_ERROR;
                };
                // A replace deletes the old row, and the new row gets the next rowid.
                rows.retain(|(old_key, _)| *old_key != key);
                rows.push((key, blob));
            }
            Kind::DeleteKey => {
                let Some(key) = self.params[0].clone() else {
                    return SQLITE_ERROR;
                };
                rows.retain(|(old_key, _)| *old_key != key);
            }
            Kind::DeleteAll => rows.clear(),
            Kind::SelectAll => unreachable!("a SELECT is not run as a write"),
        }
        self.written = true;
        SQLITE_DONE
    }

    /// The bytes of column `column` of the current row.
    fn column_bytes(&self, column: i32) -> Vec<u8> {
        match (&self.current, column) {
            (Some((key, _)), 0) => key.clone(),
            (Some((_, blob)), 1) => blob.clone(),
            _ => Vec::new(),
        }
    }
}

impl SqliteStatement for ScriptedStatement {
    fn sql(&self) -> String {
        self.sql.clone()
    }

    fn expanded_sql(&self) -> String {
        self.sql.clone()
    }

    fn bind_parameter_count(&self) -> i32 {
        self.op.param_count()
    }

    fn column_count(&self) -> i32 {
        if self.op.kind == Kind::SelectAll {
            2
        } else {
            0
        }
    }

    fn data_count(&self) -> i32 {
        if self.current.is_some() {
            2
        } else {
            0
        }
    }

    fn bind_null(&mut self, _index: i32) -> i32 {
        // NULL parameters are not modeled, so binding one is an error.
        SQLITE_ERROR
    }

    fn bind_int64(&mut self, _index: i32, _value: i64) -> i32 {
        // Integer parameters are not modeled, so binding one is an error.
        SQLITE_ERROR
    }

    fn bind_double(&mut self, _index: i32, _value: f64) -> i32 {
        // Real parameters are not modeled, so binding one is an error.
        SQLITE_ERROR
    }

    fn bind_text(&mut self, index: i32, value: &[u8]) -> i32 {
        self.bind(index, value)
    }

    fn bind_blob(&mut self, index: i32, value: &[u8]) -> i32 {
        self.bind(index, value)
    }

    fn bind_zeroblob(&mut self, _index: i32, _size: i32) -> i32 {
        // Zero blobs are not modeled, so binding one is an error.
        SQLITE_ERROR
    }

    fn step(&mut self) -> i32 {
        match self.op.kind {
            Kind::SelectAll => {
                if self.rows.is_none() {
                    let tables = self.tables.borrow();
                    let Some(rows) = tables.get(&self.op.table) else {
                        return SQLITE_ERROR;
                    };
                    self.rows = Some(rows.iter().cloned().collect());
                }
                self.current = self.rows.as_mut().and_then(VecDeque::pop_front);
                if self.current.is_some() {
                    SQLITE_ROW
                } else {
                    SQLITE_DONE
                }
            }
            Kind::Replace | Kind::DeleteKey | Kind::DeleteAll => self.write(),
        }
    }

    fn reset(&mut self) -> i32 {
        self.rows = None;
        self.current = None;
        self.written = false;
        SQLITE_OK
    }

    fn clear_bindings(&mut self) -> i32 {
        self.params = [None, None];
        SQLITE_OK
    }

    fn column_type(&self, column: i32) -> i32 {
        match (&self.current, column) {
            (Some(_), 0) => SQLITE_TEXT,
            (Some(_), 1) => SQLITE_BLOB,
            _ => SQLITE_NULL,
        }
    }

    fn column_int64(&self, _column: i32) -> i64 {
        panic!("integer columns are not modeled by the scripted database")
    }

    fn column_double(&self, _column: i32) -> f64 {
        panic!("real columns are not modeled by the scripted database")
    }

    fn column_text(&self, column: i32) -> Vec<u8> {
        self.column_bytes(column)
    }

    fn column_blob(&self, column: i32) -> Vec<u8> {
        self.column_bytes(column)
    }

    fn vm_steps(&mut self, _reset: bool) -> i32 {
        0
    }
}

/// `CreateProtoTable`.
fn create_proto_table(db: &ScriptedDatabase) -> bool {
    db.execute("CREATE TABLE my_table ( key TEXT, proto BLOB, PRIMARY KEY(key))")
}

/// The fixture of `KeyValueTableTest`: a database with `my_table`.
struct Fixture {
    db: ScriptedDatabase,
    table: KeyValueTable<TestProto>,
}

impl Fixture {
    fn new() -> Self {
        let db = ScriptedDatabase::new();
        assert!(create_proto_table(&db));
        Self {
            db,
            table: KeyValueTable::new("my_table"),
        }
    }
}

/// A map with the given entries, in the order of their keys.
fn map_of(entries: &[(&str, TestProto)]) -> BTreeMap<Vec<u8>, TestProto> {
    entries
        .iter()
        .map(|(key, element)| (key.as_bytes().to_vec(), element.clone()))
        .collect()
}

#[test]
fn empty() {
    let f = Fixture::new();
    let mut my_data: BTreeMap<Vec<u8>, TestProto> = BTreeMap::new();
    assert!(f.table.get_all_data(&mut my_data, &f.db));
    assert!(my_data.is_empty());
}

#[test]
fn get_all_data_fails_without_table() {
    let f = Fixture::new();
    let missing_table: KeyValueTable<TestProto> = KeyValueTable::new("missing_table");
    let mut my_data: BTreeMap<Vec<u8>, TestProto> = BTreeMap::new();
    assert!(!missing_table.get_all_data(&mut my_data, &f.db));
    // The expecter of the C++ test expects exactly one error, of kError.
    assert_eq!(f.db.errors(), vec![SqliteErrorCode::ERROR]);
    assert!(my_data.is_empty());
}

#[test]
fn put_and_get() {
    let f = Fixture::new();
    f.table.update_data(b"a", &proto(1), &f.db);
    f.table.update_data(b"b", &proto(2), &f.db);

    let mut my_data: BTreeMap<Vec<u8>, TestProto> = BTreeMap::new();
    assert!(f.table.get_all_data(&mut my_data, &f.db));
    assert_eq!(my_data, map_of(&[("a", proto(1)), ("b", proto(2))]));
}

#[test]
fn update() {
    let f = Fixture::new();
    f.table.update_data(b"a", &proto(1), &f.db);
    f.table.update_data(b"a", &proto(2), &f.db);

    let mut my_data: BTreeMap<Vec<u8>, TestProto> = BTreeMap::new();
    f.table.get_all_data(&mut my_data, &f.db);
    assert_eq!(my_data, map_of(&[("a", proto(2))]));
}

#[test]
fn delete_nonexistent() {
    let f = Fixture::new();
    f.table.update_data(b"a", &proto(1), &f.db);

    // Deleting a nonexistent key should no-op.
    f.table.delete_data(&["b"], &f.db);

    let mut my_data: BTreeMap<Vec<u8>, TestProto> = BTreeMap::new();
    f.table.get_all_data(&mut my_data, &f.db);
    assert_eq!(my_data, map_of(&[("a", proto(1))]));
}

#[test]
fn delete() {
    let f = Fixture::new();
    f.table.update_data(b"a", &proto(1), &f.db);

    f.table.delete_data(&["a"], &f.db);

    let mut my_data: BTreeMap<Vec<u8>, TestProto> = BTreeMap::new();
    f.table.get_all_data(&mut my_data, &f.db);
    assert!(my_data.is_empty());
}

#[test]
fn delete_all() {
    let f = Fixture::new();
    f.table.update_data(b"a", &proto(1), &f.db);
    f.table.update_data(b"b", &proto(1), &f.db);

    f.table.delete_all_data(&f.db);

    let mut my_data: BTreeMap<Vec<u8>, TestProto> = BTreeMap::new();
    f.table.get_all_data(&mut my_data, &f.db);
    assert!(my_data.is_empty());
}

/// Storing an element with a default proto value (zero byte size) should work;
/// this can be useful since a default value can have different semantics from a
/// missing value.
#[test]
fn put_get_default_value() {
    let f = Fixture::new();
    let element = TestProto::default();
    f.table.update_data(b"a", &element, &f.db);
    assert_eq!(element.encode().len(), 0);

    let mut my_data: BTreeMap<Vec<u8>, TestProto> = BTreeMap::new();
    f.table.get_all_data(&mut my_data, &f.db);
    assert_eq!(my_data, map_of(&[("a", element)]));
}

#[test]
fn keys_are_bytes_and_values_round_trip_unknown_fields() {
    let f = Fixture::new();
    // A key that is not UTF-8 and a message with a field that is not known
    // to this version (number 7, varint 5) both keep their bytes.
    let key: &[u8] = &[0xff, 0x00, b'k'];
    let mut element = proto(3);
    element.unknown_fields = vec![0x38, 0x05];
    f.table.update_data(key, &element, &f.db);

    let mut my_data: BTreeMap<Vec<u8>, TestProto> = BTreeMap::new();
    assert!(f.table.get_all_data(&mut my_data, &f.db));
    assert_eq!(my_data.get(key), Some(&element));
}
