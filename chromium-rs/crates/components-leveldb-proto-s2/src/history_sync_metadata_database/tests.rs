// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`HistorySyncMetadataDatabase`], run against a stand-in database.
//!
//! The C++ tests open an in-memory `sql::Database`. This module has no SQLite
//! engine, so [`FakeDb`] stands in for it. It knows the SQL statements of the
//! `history_sync_metadata` table and of the `meta` table (the statements of
//! `sql::MetaTable`), and the literal `INSERT` that the corrupt-data tests run.
//! Any other SQL does not prepare, so the caller gets an invalid statement.
//!
//! The rules it keeps: a `storage_key INTEGER PRIMARY KEY NOT NULL` column
//! is the rowid, so rows come back in key order and `INSERT OR REPLACE`
//! replaces a row with the same key. `NOT NULL` fails. A `SELECT` takes its
//! rows at the first step. Transactions are not modeled: begin and commit
//! return true, and rollback does nothing.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::sync::protocol::data_type_state::{
    DataTypeState, DataTypeState_InitialSyncState,
};
use chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata;
use chromium_proto::wire::Message;
use components_sync_base_2::DataType;
use sql_s1::sqlite_result_code_values::SqliteErrorCode;
use sql_s1::statement_id::StatementId;
use sql_s2::database::{
    DatabaseHost, SqliteStatement, StatementRef, SQLITE_BLOB, SQLITE_FLOAT, SQLITE_INTEGER,
    SQLITE_NULL, SQLITE_OK, SQLITE_TEXT,
};
use sql_s2::meta_table::MetaTable;
use sql_s2::statement::Statement;

use super::{
    storage_key_from_micros_since_windows_epoch, storage_key_from_visit_time,
    storage_key_to_visit_time, HistorySyncMetadataDatabase,
};

/// `SQLITE_ERROR`.
const SQLITE_ERROR: i32 = 1;
/// `SQLITE_CONSTRAINT`.
const SQLITE_CONSTRAINT: i32 = 19;
/// `SQLITE_RANGE`: a parameter index that the statement does not have.
const SQLITE_RANGE: i32 = 25;
/// `SQLITE_ROW`.
const SQLITE_ROW: i32 = 100;
/// `SQLITE_DONE`.
const SQLITE_DONE: i32 = 101;

// The two visit times of `history_sync_metadata_database_unittest.cc`.
fn visit_time1() -> Time {
    Time::from_origin(TimeDelta::from_micros(13_297_523_045_341_512))
}

fn visit_time2() -> Time {
    Time::from_origin(TimeDelta::from_micros(13_297_523_047_664_774))
}

/// A stored or bound SQLite value.
#[derive(Clone, Debug, PartialEq)]
enum Value {
    Null,
    Int(i64),
    Real(f64),
    Text(Vec<u8>),
    Blob(Vec<u8>),
}

impl Value {
    fn sqlite_type(&self) -> i32 {
        match self {
            Value::Null => SQLITE_NULL,
            Value::Int(_) => SQLITE_INTEGER,
            Value::Real(_) => SQLITE_FLOAT,
            Value::Text(_) => SQLITE_TEXT,
            Value::Blob(_) => SQLITE_BLOB,
        }
    }

    /// `sqlite3_column_int64`: text is parsed, anything else is 0.
    fn as_int64(&self) -> i64 {
        match self {
            Value::Int(value) => *value,
            Value::Real(value) => *value as i64,
            Value::Text(text) | Value::Blob(text) => std::str::from_utf8(text)
                .ok()
                .and_then(|text| text.trim().parse().ok())
                .unwrap_or(0),
            Value::Null => 0,
        }
    }

    /// `sqlite3_column_double`.
    fn as_double(&self) -> f64 {
        match self {
            Value::Int(value) => *value as f64,
            Value::Real(value) => *value,
            Value::Text(text) | Value::Blob(text) => std::str::from_utf8(text)
                .ok()
                .and_then(|text| text.trim().parse().ok())
                .unwrap_or(0.0),
            Value::Null => 0.0,
        }
    }

    /// `sqlite3_column_text` and `sqlite3_column_blob`: the bytes of the value.
    fn as_bytes(&self) -> Vec<u8> {
        match self {
            Value::Null => Vec::new(),
            Value::Int(value) => value.to_string().into_bytes(),
            Value::Real(value) => value.to_string().into_bytes(),
            Value::Text(bytes) | Value::Blob(bytes) => bytes.clone(),
        }
    }
}

/// The tables of the stand-in database.
#[derive(Default)]
struct Store {
    /// The names of the tables that exist.
    tables: BTreeSet<String>,
    /// `history_sync_metadata`: the rows by storage key.
    history: BTreeMap<i64, Value>,
    /// `meta`: the value of each key.
    meta: BTreeMap<Vec<u8>, Value>,
}

/// A stand-in for `sql::Database`, which keeps its tables in a [`Store`].
#[derive(Default)]
struct FakeDb {
    store: Rc<RefCell<Store>>,
}

impl FakeDb {
    /// Prepares `sql`. An invalid statement comes back when the text is not
    /// one of the forms this model knows.
    fn prepare(&self, sql: &str) -> StatementRef {
        match FakeStatement::prepare(sql, Rc::clone(&self.store)) {
            Some(statement) => StatementRef::new(None, Some(Box::new(statement)), true),
            None => StatementRef::new(None, None, false),
        }
    }
}

impl DatabaseHost for FakeDb {
    fn is_open(&self) -> bool {
        true
    }

    fn get_cached_statement(&self, _id: StatementId, sql: &str) -> StatementRef {
        self.prepare(sql)
    }

    fn get_unique_statement(&self, sql: &str) -> StatementRef {
        self.prepare(sql)
    }

    fn execute(&self, sql: &str) -> bool {
        let statement = self.prepare(sql);
        if !statement.is_valid() {
            return false;
        }
        Statement::from_ref(statement).run()
    }

    fn does_table_exist(&self, name: &str) -> bool {
        self.store.borrow().tables.contains(name)
    }

    fn raze(&self) -> bool {
        *self.store.borrow_mut() = Store::default();
        true
    }

    fn begin_transaction(&self) -> bool {
        true
    }

    fn commit_transaction(&self) -> bool {
        true
    }

    fn rollback_transaction(&self) {}

    fn on_sqlite_error(&self, _error_code: SqliteErrorCode, _statement: Option<&str>) {}

    fn release_cache_memory_if_needed(&self, _implicit_change_performed: bool) {}

    fn histogram_tag(&self) -> &str {
        ""
    }

    fn record_timing_histogram(&self, _name_prefix: &str, _elapsed: TimeDelta) {}

    fn uma_histogram_counts_10000(&self, _name: &str, _sample: i32) {}
}

/// One value of an `INSERT`: a parameter, numbered from 0, or a literal.
#[derive(Clone)]
enum Slot {
    Param(usize),
    Literal(Value),
}

/// The statements that the model runs.
#[derive(Clone)]
enum Op {
    CreateTable(&'static str),
    DeleteAllHistory,
    DeleteHistoryKey,
    SelectHistory,
    InsertHistory(Vec<Slot>),
    SelectMetaValue,
    InsertMeta(Vec<Slot>),
    DeleteMetaKey,
}

/// A prepared statement of the model.
struct FakeStatement {
    store: Rc<RefCell<Store>>,
    sql: String,
    op: Op,
    column_count: i32,
    /// The bound parameters. Parameter `i` is SQLite's parameter `i + 1`.
    params: Vec<Value>,
    /// Whether the statement has run, for a write, or read its rows, for a
    /// select. Cleared by `reset`.
    executed: bool,
    /// The error of the run, if it failed.
    error: Option<i32>,
    /// The rows that the select returned.
    rows: Vec<Vec<Value>>,
    /// The index of the next row to return.
    next_row: usize,
    /// The row that the last `step` returned.
    current: Option<Vec<Value>>,
}

/// Reads the values of an `INSERT ... VALUES(...)` list: `?`, an integer, or a
/// single-quoted text literal. Returns `None` for anything else.
fn parse_values(list: &str) -> Option<Vec<Slot>> {
    let mut slots = Vec::new();
    let mut next_param = 0;
    for item in list.split(',') {
        let item = item.trim();
        if item == "?" {
            slots.push(Slot::Param(next_param));
            next_param += 1;
        } else if let Some(text) = item.strip_prefix('\'').and_then(|t| t.strip_suffix('\'')) {
            slots.push(Slot::Literal(Value::Text(text.as_bytes().to_vec())));
        } else {
            slots.push(Slot::Literal(Value::Int(item.parse().ok()?)));
        }
    }
    Some(slots)
}

fn count_params(slots: &[Slot]) -> usize {
    slots
        .iter()
        .filter(|slot| matches!(slot, Slot::Param(_)))
        .count()
}

/// The prefixes of the two inserts that the model runs, up to `VALUES(`.
const HISTORY_INSERT: &str =
    "INSERT OR REPLACE INTO history_sync_metadata (storage_key, value) VALUES(";
const META_INSERT: &str = "INSERT OR REPLACE INTO meta(key,value) VALUES(";

impl FakeStatement {
    fn prepare(sql: &str, store: Rc<RefCell<Store>>) -> Option<Self> {
        let (op, column_count, param_count) = match sql {
            "CREATE TABLE history_sync_metadata (storage_key INTEGER PRIMARY KEY NOT NULL, value BLOB)" => {
                (Op::CreateTable("history_sync_metadata"), 0, 0)
            }
            "CREATE TABLE meta(key LONGVARCHAR NOT NULL UNIQUE PRIMARY KEY, value LONGVARCHAR)" => {
                (Op::CreateTable("meta"), 0, 0)
            }
            "DELETE FROM history_sync_metadata" => (Op::DeleteAllHistory, 0, 0),
            "DELETE FROM history_sync_metadata WHERE storage_key=?" => {
                (Op::DeleteHistoryKey, 0, 1)
            }
            "SELECT storage_key, value FROM history_sync_metadata" => (Op::SelectHistory, 2, 0),
            "SELECT value FROM meta WHERE key=?" => (Op::SelectMetaValue, 1, 1),
            "DELETE FROM meta WHERE key=?" => (Op::DeleteMetaKey, 0, 1),
            _ => {
                let history = sql
                    .strip_prefix(HISTORY_INSERT)
                    .and_then(|rest| rest.strip_suffix(')'));
                let meta = sql
                    .strip_prefix(META_INSERT)
                    .and_then(|rest| rest.strip_suffix(')'));
                let (values, is_history) = match (history, meta) {
                    (Some(values), _) => (values, true),
                    (None, Some(values)) => (values, false),
                    (None, None) => return None,
                };
                let slots = parse_values(values)?;
                if slots.len() != 2 {
                    return None;
                }
                let param_count = count_params(&slots);
                let op = if is_history {
                    Op::InsertHistory(slots)
                } else {
                    Op::InsertMeta(slots)
                };
                (op, 0, param_count)
            }
        };
        Some(Self {
            store,
            sql: sql.to_string(),
            op,
            column_count,
            params: vec![Value::Null; param_count],
            executed: false,
            error: None,
            rows: Vec::new(),
            next_row: 0,
            current: None,
        })
    }

    /// The values of an insert, with the parameters filled in.
    fn resolve(&self, slots: &[Slot]) -> Vec<Value> {
        slots
            .iter()
            .map(|slot| match slot {
                Slot::Param(index) => self.params.get(*index).cloned().unwrap_or(Value::Null),
                Slot::Literal(value) => value.clone(),
            })
            .collect()
    }

    /// Runs the statement. The rows of a select are returned; a write returns
    /// no rows. An error is the SQLite result code.
    fn run_statement(&self) -> Result<Vec<Vec<Value>>, i32> {
        let mut store = self.store.borrow_mut();
        match &self.op {
            Op::CreateTable(name) => {
                if store.tables.insert((*name).to_string()) {
                    Ok(Vec::new())
                } else {
                    Err(SQLITE_ERROR)
                }
            }
            Op::DeleteAllHistory => {
                store.history.clear();
                Ok(Vec::new())
            }
            Op::DeleteHistoryKey => {
                if let Some(Value::Int(key)) = self.params.first() {
                    store.history.remove(key);
                }
                Ok(Vec::new())
            }
            Op::SelectHistory => Ok(store
                .history
                .iter()
                .map(|(key, value)| vec![Value::Int(*key), value.clone()])
                .collect()),
            Op::InsertHistory(slots) => match self.resolve(slots).as_slice() {
                [Value::Int(key), value] => {
                    store.history.insert(*key, value.clone());
                    Ok(Vec::new())
                }
                [Value::Null, _] => Err(SQLITE_CONSTRAINT),
                _ => Err(SQLITE_ERROR),
            },
            Op::SelectMetaValue => {
                let key = self.params.first().map(Value::as_bytes).unwrap_or_default();
                Ok(store
                    .meta
                    .get(&key)
                    .map(|value| vec![value.clone()])
                    .into_iter()
                    .collect())
            }
            Op::InsertMeta(slots) => match self.resolve(slots).as_slice() {
                [Value::Null, _] => Err(SQLITE_CONSTRAINT),
                [key, value] => {
                    store.meta.insert(key.as_bytes(), value.clone());
                    Ok(Vec::new())
                }
                _ => Err(SQLITE_ERROR),
            },
            Op::DeleteMetaKey => {
                let key = self.params.first().map(Value::as_bytes).unwrap_or_default();
                store.meta.remove(&key);
                Ok(Vec::new())
            }
        }
    }

    /// Stores `value` as parameter `index`, numbered from 1 as SQLite does.
    fn bind(&mut self, index: i32, value: Value) -> i32 {
        let slot = usize::try_from(index)
            .ok()
            .and_then(|index| index.checked_sub(1));
        match slot {
            Some(slot) if slot < self.params.len() => {
                self.params[slot] = value;
                SQLITE_OK
            }
            _ => SQLITE_RANGE,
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
        self.column_count
    }

    fn data_count(&self) -> i32 {
        self.current
            .as_ref()
            .map_or(0, |row| i32::try_from(row.len()).unwrap_or(i32::MAX))
    }

    fn bind_null(&mut self, index: i32) -> i32 {
        self.bind(index, Value::Null)
    }

    fn bind_int64(&mut self, index: i32, value: i64) -> i32 {
        self.bind(index, Value::Int(value))
    }

    fn bind_double(&mut self, index: i32, value: f64) -> i32 {
        self.bind(index, Value::Real(value))
    }

    fn bind_text(&mut self, index: i32, value: &[u8]) -> i32 {
        self.bind(index, Value::Text(value.to_vec()))
    }

    fn bind_blob(&mut self, index: i32, value: &[u8]) -> i32 {
        self.bind(index, Value::Blob(value.to_vec()))
    }

    fn bind_zeroblob(&mut self, index: i32, size: i32) -> i32 {
        let size = usize::try_from(size).unwrap_or(0);
        self.bind(index, Value::Blob(vec![0; size]))
    }

    fn step(&mut self) -> i32 {
        if !self.executed {
            self.executed = true;
            match self.run_statement() {
                Ok(rows) => self.rows = rows,
                Err(code) => self.error = Some(code),
            }
        }
        if let Some(code) = self.error {
            return code;
        }
        match self.rows.get(self.next_row) {
            Some(row) => {
                self.current = Some(row.clone());
                self.next_row += 1;
                SQLITE_ROW
            }
            None => {
                self.current = None;
                SQLITE_DONE
            }
        }
    }

    fn reset(&mut self) -> i32 {
        self.executed = false;
        self.error = None;
        self.rows.clear();
        self.next_row = 0;
        self.current = None;
        SQLITE_OK
    }

    fn clear_bindings(&mut self) -> i32 {
        self.params
            .iter_mut()
            .for_each(|param| *param = Value::Null);
        SQLITE_OK
    }

    fn column_type(&self, column: i32) -> i32 {
        usize::try_from(column)
            .ok()
            .and_then(|column| self.current.as_ref()?.get(column))
            .map_or(SQLITE_NULL, Value::sqlite_type)
    }

    fn column_int64(&self, column: i32) -> i64 {
        usize::try_from(column)
            .ok()
            .and_then(|column| self.current.as_ref()?.get(column))
            .map_or(0, Value::as_int64)
    }

    fn column_double(&self, column: i32) -> f64 {
        usize::try_from(column)
            .ok()
            .and_then(|column| self.current.as_ref()?.get(column))
            .map_or(0.0, Value::as_double)
    }

    fn column_text(&self, column: i32) -> Vec<u8> {
        usize::try_from(column)
            .ok()
            .and_then(|column| self.current.as_ref()?.get(column))
            .map_or_else(Vec::new, Value::as_bytes)
    }

    fn column_blob(&self, column: i32) -> Vec<u8> {
        self.column_text(column)
    }

    fn vm_steps(&mut self, _reset: bool) -> i32 {
        0
    }
}

/// The database and the meta table of one test, set up as the C++ `SetUp`.
struct Fixture {
    db: Rc<dyn DatabaseHost>,
    meta_table: MetaTable,
}

impl Fixture {
    /// `metadata_db_.Init()`, then `meta_table_.Init(&db_, 1, 1)`.
    fn new() -> Self {
        let db: Rc<dyn DatabaseHost> = Rc::new(FakeDb::default());
        let meta_table = MetaTable::new();
        assert!(HistorySyncMetadataDatabase::new(db.as_ref(), &meta_table).init());
        let mut meta_table = meta_table;
        assert!(meta_table.init(&db, 1, 1));
        Self { db, meta_table }
    }

    fn metadata_db(&self) -> HistorySyncMetadataDatabase<'_> {
        HistorySyncMetadataDatabase::new(self.db.as_ref(), &self.meta_table)
    }

    /// `sql_db()->GetUniqueStatement(sql)`, run with `Run()`.
    fn raw_statement(&self, sql: &str) -> Statement {
        Statement::from_ref(self.db.get_unique_statement(sql))
    }
}

/// The entity with `key` among the entities of a read.
fn entity_with_key<'a>(
    entities: &'a [(Vec<u8>, Box<EntityMetadata>)],
    key: &[u8],
) -> &'a EntityMetadata {
    entities
        .iter()
        .find(|(entity_key, _)| entity_key.as_slice() == key)
        .map(|(_, metadata)| metadata.as_ref())
        .expect("the entity is stored")
}

fn initial_sync_done() -> DataTypeState {
    DataTypeState {
        initial_sync_state: Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE),
        ..Default::default()
    }
}

/// `HistorySyncMetadataDatabaseTest.ConvertsBetweenStorageKeysAndTimestamps`.
#[test]
fn converts_between_storage_keys_and_timestamps() {
    assert_ne!(visit_time1(), visit_time2());
    let storage_key1 = storage_key_from_visit_time(visit_time1());
    let storage_key2 = storage_key_from_visit_time(visit_time2());

    // Different timestamps give different storage keys.
    assert_ne!(storage_key1, storage_key2);

    // The micros and the visit time give the same key.
    assert_eq!(
        storage_key1,
        storage_key_from_micros_since_windows_epoch(visit_time1().since_origin().in_micros() as u64)
    );
    assert_eq!(
        storage_key2,
        storage_key_from_micros_since_windows_epoch(visit_time2().since_origin().in_micros() as u64)
    );

    // The conversion back to a visit time is lossless.
    assert_eq!(visit_time1(), storage_key_to_visit_time(&storage_key1));
    assert_eq!(visit_time2(), storage_key_to_visit_time(&storage_key2));
}

/// `HistorySyncMetadataDatabaseTest.EmptyStateIsValid`.
#[test]
fn empty_state_is_valid() {
    let f = Fixture::new();
    let batch = f
        .metadata_db()
        .get_all_sync_metadata()
        .expect("an empty store reads");
    assert_eq!(batch.entities.len(), 0);
    assert_eq!(
        DataTypeState::default().encode(),
        batch.data_type_state.encode()
    );
}

/// `HistorySyncMetadataDatabaseTest.StoresAndReturnsMetadata`.
#[test]
fn stores_and_returns_metadata() {
    let f = Fixture::new();
    let db = f.metadata_db();
    let storage_key1 = storage_key_from_visit_time(visit_time1());
    let storage_key2 = storage_key_from_visit_time(visit_time2());

    // Store some data: both entity metadata and data type state.
    let mut metadata1 = EntityMetadata {
        sequence_number: Some(1),
        client_tag_hash: Some("client_hash1".to_string()),
        ..Default::default()
    };
    assert!(db.update_entity_metadata(DataType::History, &storage_key1, &metadata1));

    let mut data_type_state = initial_sync_done();
    assert!(db.update_data_type_state(DataType::History, &data_type_state));

    let metadata2 = EntityMetadata {
        sequence_number: Some(2),
        client_tag_hash: Some("client_hash2".to_string()),
        ..Default::default()
    };
    assert!(db.update_entity_metadata(DataType::History, &storage_key2, &metadata2));

    // Read the metadata and make sure it matches what was written.
    let batch = db.get_all_sync_metadata().expect("the store reads");
    assert_eq!(
        batch.data_type_state.initial_sync_state(),
        DataTypeState_InitialSyncState::INITIAL_SYNC_DONE
    );
    assert_eq!(batch.entities.len(), 2);
    let record1 = entity_with_key(&batch.entities, &storage_key1);
    assert_eq!(record1.sequence_number(), 1);
    assert_eq!(record1.client_tag_hash(), "client_hash1");
    let record2 = entity_with_key(&batch.entities, &storage_key2);
    assert_eq!(record2.sequence_number(), 2);
    assert_eq!(record2.client_tag_hash(), "client_hash2");

    // An entity update and a data type state update replace the old values.
    metadata1.sequence_number = Some(2);
    assert!(db.update_entity_metadata(DataType::History, &storage_key1, &metadata1));
    data_type_state.initial_sync_state =
        Some(DataTypeState_InitialSyncState::INITIAL_SYNC_STATE_UNSPECIFIED);
    assert!(db.update_data_type_state(DataType::History, &data_type_state));

    let batch2 = db.get_all_sync_metadata().expect("the store reads");
    assert_eq!(
        batch2.data_type_state.initial_sync_state(),
        DataTypeState_InitialSyncState::INITIAL_SYNC_STATE_UNSPECIFIED
    );
    assert_eq!(batch2.entities.len(), 2);
    assert_eq!(
        entity_with_key(&batch2.entities, &storage_key1).sequence_number(),
        2
    );
}

/// `HistorySyncMetadataDatabaseTest.DeletesSyncMetadata`.
#[test]
fn deletes_sync_metadata() {
    let f = Fixture::new();
    let db = f.metadata_db();
    let storage_key = storage_key_from_visit_time(visit_time1());

    // Write some data into the store.
    assert!(db.update_data_type_state(DataType::History, &initial_sync_done()));
    let metadata = EntityMetadata {
        client_tag_hash: Some("client_hash".to_string()),
        ..Default::default()
    };
    assert!(db.update_entity_metadata(DataType::History, &storage_key, &metadata));

    // Delete the data just written.
    assert!(db.clear_entity_metadata(DataType::History, &storage_key));

    // It is not there anymore.
    let batch = db.get_all_sync_metadata().expect("the store reads");
    assert_eq!(batch.entities.len(), 0);

    // Now delete the data type state and make sure it is gone.
    assert_ne!(
        DataTypeState::default().encode(),
        batch.data_type_state.encode()
    );
    assert!(db.clear_data_type_state(DataType::History));
    let batch = db.get_all_sync_metadata().expect("the store reads");
    assert_eq!(
        DataTypeState::default().encode(),
        batch.data_type_state.encode()
    );
}

/// `HistorySyncMetadataDatabaseTest.FailsToReadCorruptSyncMetadata`.
#[test]
fn fails_to_read_corrupt_sync_metadata() {
    let f = Fixture::new();
    // Manually insert some corrupt data into the underlying database.
    let mut s = f.raw_statement(
        "INSERT OR REPLACE INTO history_sync_metadata (storage_key, value) \
         VALUES(1, 'unparseable')",
    );
    assert!(s.run());

    assert!(f.metadata_db().get_all_sync_metadata().is_none());
}

/// `HistorySyncMetadataDatabaseTest.FailsToReadCorruptDataTypeState`.
#[test]
fn fails_to_read_corrupt_data_type_state() {
    let f = Fixture::new();
    // Insert some corrupt data into the meta table.
    assert!(f
        .meta_table
        .set_value("history_model_type_state", b"unparseable".to_vec()));

    assert!(f.metadata_db().get_all_sync_metadata().is_none());
}

/// `GetAllEntityMetadata` returns each row, in the order of the storage keys,
/// with the key bytes.
#[test]
fn get_all_entity_metadata_returns_rows_in_key_order() {
    let f = Fixture::new();
    let db = f.metadata_db();
    let storage_key1 = storage_key_from_visit_time(visit_time1());
    let storage_key2 = storage_key_from_visit_time(visit_time2());

    // Write the later visit first, so that the order comes from the keys.
    let metadata2 = EntityMetadata {
        sequence_number: Some(2),
        ..Default::default()
    };
    assert!(db.update_entity_metadata(DataType::History, &storage_key2, &metadata2));
    let metadata1 = EntityMetadata {
        sequence_number: Some(1),
        ..Default::default()
    };
    assert!(db.update_entity_metadata(DataType::History, &storage_key1, &metadata1));

    let entities = db.get_all_entity_metadata().expect("the rows read");
    let keys: Vec<&[u8]> = entities.iter().map(|(key, _)| key.as_slice()).collect();
    assert_eq!(keys, vec![storage_key1.as_slice(), storage_key2.as_slice()]);
    assert_eq!(entities[0].1.sequence_number(), 1);
    assert_eq!(entities[1].1.sequence_number(), 2);
}

/// `GetAllEntityMetadata` of an empty table returns no rows.
#[test]
fn get_all_entity_metadata_of_empty_table_is_empty() {
    let f = Fixture::new();
    let entities = f
        .metadata_db()
        .get_all_entity_metadata()
        .expect("an empty table reads");
    assert!(entities.is_empty());
}

/// `GetAllEntityMetadata` fails on a row that does not parse. The port returns
/// no rows then, where C++ returns false with the rows before the bad one.
#[test]
fn get_all_entity_metadata_fails_on_corrupt_row() {
    let f = Fixture::new();
    let db = f.metadata_db();
    let storage_key1 = storage_key_from_visit_time(visit_time1());
    let metadata1 = EntityMetadata {
        sequence_number: Some(1),
        ..Default::default()
    };
    assert!(db.update_entity_metadata(DataType::History, &storage_key1, &metadata1));
    // A key after the valid row, so the valid row is read first.
    let mut s = f.raw_statement(
        "INSERT OR REPLACE INTO history_sync_metadata (storage_key, value) \
         VALUES(9223372036854775807, 'unparseable')",
    );
    assert!(s.run());

    assert!(db.get_all_entity_metadata().is_none());
}

/// `GetAllSyncMetadata` returns the stored entities and the state together.
#[test]
fn get_all_sync_metadata_returns_entities_and_state() {
    let f = Fixture::new();
    let db = f.metadata_db();
    let storage_key = storage_key_from_visit_time(visit_time2());
    let metadata = EntityMetadata {
        client_tag_hash: Some("client_hash".to_string()),
        ..Default::default()
    };
    assert!(db.update_entity_metadata(DataType::History, &storage_key, &metadata));
    assert!(db.update_data_type_state(DataType::History, &initial_sync_done()));

    let batch = db.get_all_sync_metadata().expect("the store reads");
    assert_eq!(batch.entities.len(), 1);
    assert_eq!(batch.entities[0].0, storage_key);
    assert_eq!(batch.entities[0].1.client_tag_hash(), "client_hash");
    assert_eq!(
        batch.data_type_state.initial_sync_state(),
        DataTypeState_InitialSyncState::INITIAL_SYNC_DONE
    );
}

/// `ClearAllEntityMetadata` removes the entities and leaves the data type state.
#[test]
fn clear_all_entity_metadata_keeps_data_type_state() {
    let f = Fixture::new();
    let db = f.metadata_db();
    let storage_key1 = storage_key_from_visit_time(visit_time1());
    let storage_key2 = storage_key_from_visit_time(visit_time2());
    let metadata = EntityMetadata::default();
    assert!(db.update_entity_metadata(DataType::History, &storage_key1, &metadata));
    assert!(db.update_entity_metadata(DataType::History, &storage_key2, &metadata));
    assert!(db.update_data_type_state(DataType::History, &initial_sync_done()));

    assert!(db.clear_all_entity_metadata());

    let batch = db.get_all_sync_metadata().expect("the store reads");
    assert_eq!(batch.entities.len(), 0);
    assert_eq!(
        batch.data_type_state.initial_sync_state(),
        DataTypeState_InitialSyncState::INITIAL_SYNC_DONE
    );
}
