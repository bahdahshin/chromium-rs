// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `journeys_sync_metadata_database.cc`.
//!
//! The C++ tests run against a `sql::Database` in memory. This crate has no
//! SQLite, so [`ModelDb`] runs the statements of the class and of
//! `sql::MetaTable`. It knows those statements by their text, and it implements
//! the rules of the statements that the tests depend on: a table keyed by its
//! first column, `INSERT OR REPLACE`, deletes by key, and `SELECT` in key order.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_proto::components::sync::protocol::data_type_state::{
    DataTypeState, DataTypeState_InitialSyncState,
};
use chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata;
use chromium_proto::wire::Message;
use components_sync_base_2::DataType;
use components_sync_s2::model::metadata_batch::{EntityMetadataMap, MetadataBatch};
use components_sync_s2::model::sync_metadata_store::SyncMetadataStore;
use sql_s1::statement_id::StatementId;
use sql_s2::database::{DatabaseHost, SqliteStatement, StatementRef};
use sql_s2::meta_table::MetaTable;
use sql_s2::statement::Statement;

use super::JourneysSyncMetadataDatabase;

const TEST_STORAGE_KEY_1: &str = "test_guid_1";
const TEST_STORAGE_KEY_2: &str = "test_guid_2";

const SQLITE_OK: i32 = 0;
const SQLITE_ERROR: i32 = 1;
const SQLITE_INTEGER: i32 = 1;
const SQLITE_BLOB: i32 = 4;
const SQLITE_NULL: i32 = 5;
const SQLITE_ROW: i32 = 100;
const SQLITE_DONE: i32 = 101;

/// A value of a column or a parameter.
#[derive(Clone, Debug, PartialEq)]
enum Value {
    Null,
    Int(i64),
    Bytes(Vec<u8>),
}

impl Value {
    fn as_bytes(&self) -> Vec<u8> {
        match self {
            Value::Null => Vec::new(),
            Value::Int(value) => value.to_string().into_bytes(),
            Value::Bytes(bytes) => bytes.clone(),
        }
    }

    fn sqlite_type(&self) -> i32 {
        match self {
            Value::Null => SQLITE_NULL,
            Value::Int(_) => SQLITE_INTEGER,
            Value::Bytes(_) => SQLITE_BLOB,
        }
    }
}

/// The tables of the database. Each table is keyed by its first column.
#[derive(Default)]
struct ModelState {
    tables: BTreeMap<String, BTreeMap<Vec<u8>, Value>>,
}

/// Collapses the whitespace of a statement, and writes `x = ?` as `x=?`.
fn canonical(sql: &str) -> String {
    sql.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" = ", "=")
        .replace(" =", "=")
        .replace("= ", "=")
        .replace(", ", ",")
}

/// The table name after `prefix`, which ends at a space or an opening bracket.
fn table_after(prefix: &str, sql: &str) -> Option<String> {
    let rest = sql.strip_prefix(prefix)?;
    let end = rest.find([' ', '(']).unwrap_or(rest.len());
    Some(rest[..end].to_string())
}

/// The result of running one statement: its rows, and the number of result
/// columns.
struct Outcome {
    rows: Vec<Vec<Value>>,
}

/// Runs one statement with `params`. Returns `None` for a statement that this
/// model does not know, and an error code for one that fails.
fn run(state: &mut ModelState, sql: &str, params: &[Value]) -> Option<Result<Outcome, i32>> {
    let sql = canonical(sql);
    let param = |index: usize| params.get(index).cloned().unwrap_or(Value::Null);

    if let Some(name) = table_after("CREATE TABLE ", &sql) {
        if state.tables.contains_key(&name) {
            return Some(Err(SQLITE_ERROR));
        }
        state.tables.insert(name, BTreeMap::new());
        return Some(Ok(Outcome { rows: Vec::new() }));
    }
    if let Some(name) = sql.strip_prefix("DROP TABLE IF EXISTS ") {
        state.tables.remove(name);
        return Some(Ok(Outcome { rows: Vec::new() }));
    }
    if let Some(name) = table_after("DELETE FROM ", &sql) {
        let table = state.tables.entry(name.clone()).or_default();
        if sql.contains(" WHERE ") {
            // `WHERE <key column>=?` deletes the row whose key is the parameter.
            table.remove(&param(0).as_bytes());
        } else {
            table.clear();
        }
        return Some(Ok(Outcome { rows: Vec::new() }));
    }
    if let Some(name) = table_after("INSERT OR REPLACE INTO ", &sql) {
        let table = state.tables.entry(name).or_default();
        if sql.ends_with("VALUES(?,?)") {
            table.insert(param(0).as_bytes(), param(1));
            return Some(Ok(Outcome { rows: Vec::new() }));
        }
        // The literal form: `VALUES('key','value')`, which the test uses.
        let values = sql.split_once("VALUES(")?.1.strip_suffix(')')?;
        let (key, value) = values
            .strip_prefix('\'')?
            .strip_suffix('\'')?
            .split_once("','")?;
        table.insert(
            key.as_bytes().to_vec(),
            Value::Bytes(value.as_bytes().to_vec()),
        );
        return Some(Ok(Outcome { rows: Vec::new() }));
    }
    if sql == "SELECT value FROM meta WHERE key=?" {
        let key = param(0).as_bytes();
        let rows = state
            .tables
            .get("meta")
            .and_then(|table| table.get(&key))
            .map(|value| vec![vec![value.clone()]])
            .unwrap_or_default();
        return Some(Ok(Outcome { rows }));
    }
    if sql == "SELECT storage_key,value FROM journey_sync_metadata" {
        let rows = state
            .tables
            .get("journey_sync_metadata")
            .map(|table| {
                table
                    .iter()
                    .map(|(key, value)| vec![Value::Bytes(key.clone()), value.clone()])
                    .collect()
            })
            .unwrap_or_default();
        return Some(Ok(Outcome { rows }));
    }
    None
}

/// `sqlite3_stmt`: one statement with its parameters, which runs when it steps.
struct ModelStatement {
    state: Rc<RefCell<ModelState>>,
    sql: String,
    params: Vec<Value>,
    rows: Vec<Vec<Value>>,
    /// The index of the current row, when the statement has run.
    cursor: Option<usize>,
    executed: bool,
    error: i32,
}

impl ModelStatement {
    fn new(state: Rc<RefCell<ModelState>>, sql: &str) -> Self {
        let parameters = sql.matches('?').count();
        Self {
            state,
            sql: sql.to_string(),
            params: vec![Value::Null; parameters],
            rows: Vec::new(),
            cursor: None,
            executed: false,
            error: SQLITE_OK,
        }
    }

    fn set_param(&mut self, index: i32, value: Value) -> i32 {
        let Ok(index) = usize::try_from(index - 1) else {
            return SQLITE_ERROR;
        };
        if index >= self.params.len() {
            return SQLITE_ERROR;
        }
        self.params[index] = value;
        SQLITE_OK
    }

    fn current_row(&self) -> Option<&Vec<Value>> {
        self.cursor.and_then(|index| self.rows.get(index))
    }
}

impl SqliteStatement for ModelStatement {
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
        i32::try_from(self.rows.first().map_or(0, Vec::len)).unwrap_or(0)
    }

    fn data_count(&self) -> i32 {
        i32::try_from(self.current_row().map_or(0, Vec::len)).unwrap_or(0)
    }

    fn bind_null(&mut self, index: i32) -> i32 {
        self.set_param(index, Value::Null)
    }

    fn bind_int64(&mut self, index: i32, value: i64) -> i32 {
        self.set_param(index, Value::Int(value))
    }

    fn bind_double(&mut self, index: i32, value: f64) -> i32 {
        self.set_param(index, Value::Bytes(value.to_string().into_bytes()))
    }

    fn bind_text(&mut self, index: i32, value: &[u8]) -> i32 {
        self.set_param(index, Value::Bytes(value.to_vec()))
    }

    fn bind_blob(&mut self, index: i32, value: &[u8]) -> i32 {
        self.set_param(index, Value::Bytes(value.to_vec()))
    }

    fn bind_zeroblob(&mut self, index: i32, size: i32) -> i32 {
        self.set_param(
            index,
            Value::Bytes(vec![0; usize::try_from(size).unwrap_or(0)]),
        )
    }

    fn step(&mut self) -> i32 {
        if !self.executed {
            self.executed = true;
            let outcome = run(&mut self.state.borrow_mut(), &self.sql, &self.params);
            match outcome {
                Some(Ok(outcome)) => self.rows = outcome.rows,
                Some(Err(code)) => {
                    self.error = code;
                    return code;
                }
                None => {
                    self.error = SQLITE_ERROR;
                    return SQLITE_ERROR;
                }
            }
            // A statement without a result row is done after one step.
            self.cursor = None;
            if self.rows.is_empty() {
                return SQLITE_DONE;
            }
        }
        let next = self.cursor.map_or(0, |index| index + 1);
        if next < self.rows.len() {
            self.cursor = Some(next);
            SQLITE_ROW
        } else {
            self.cursor = None;
            SQLITE_DONE
        }
    }

    fn reset(&mut self) -> i32 {
        let code = self.error;
        self.executed = false;
        self.rows.clear();
        self.cursor = None;
        self.error = SQLITE_OK;
        code
    }

    fn clear_bindings(&mut self) -> i32 {
        self.params
            .iter_mut()
            .for_each(|param| *param = Value::Null);
        SQLITE_OK
    }

    fn column_type(&self, column: i32) -> i32 {
        let Ok(column) = usize::try_from(column) else {
            return SQLITE_NULL;
        };
        self.current_row()
            .and_then(|row| row.get(column))
            .map_or(SQLITE_NULL, Value::sqlite_type)
    }

    fn column_int64(&self, column: i32) -> i64 {
        let Ok(column) = usize::try_from(column) else {
            return 0;
        };
        match self.current_row().and_then(|row| row.get(column)) {
            Some(Value::Int(value)) => *value,
            Some(Value::Bytes(bytes)) => std::str::from_utf8(bytes)
                .ok()
                .and_then(|text| text.parse().ok())
                .unwrap_or(0),
            _ => 0,
        }
    }

    fn column_double(&self, _column: i32) -> f64 {
        0.0
    }

    fn column_text(&self, column: i32) -> Vec<u8> {
        usize::try_from(column)
            .ok()
            .and_then(|column| self.current_row()?.get(column).map(Value::as_bytes))
            .unwrap_or_default()
    }

    fn column_blob(&self, column: i32) -> Vec<u8> {
        self.column_text(column)
    }

    fn vm_steps(&mut self, _reset: bool) -> i32 {
        0
    }
}

/// `sql::Database` with the statements that the classes make.
struct ModelDb {
    state: Rc<RefCell<ModelState>>,
}

impl ModelDb {
    fn new() -> Self {
        Self {
            state: Rc::new(RefCell::new(ModelState::default())),
        }
    }

    fn statement(&self, sql: &str) -> StatementRef {
        let stmt: Box<dyn SqliteStatement> = Box::new(ModelStatement::new(self.state.clone(), sql));
        let database: Option<Weak<dyn DatabaseHost>> = None;
        StatementRef::new(database, Some(stmt), true)
    }
}

impl DatabaseHost for ModelDb {
    fn is_open(&self) -> bool {
        true
    }

    fn get_cached_statement(&self, _id: StatementId, sql: &str) -> StatementRef {
        self.statement(sql)
    }

    fn get_unique_statement(&self, sql: &str) -> StatementRef {
        self.statement(sql)
    }

    fn execute(&self, sql: &str) -> bool {
        let mut stmt = Statement::from_ref(self.statement(sql));
        stmt.run()
    }

    fn does_table_exist(&self, name: &str) -> bool {
        self.state.borrow().tables.contains_key(name)
    }

    fn raze(&self) -> bool {
        self.state.borrow_mut().tables.clear();
        true
    }

    fn begin_transaction(&self) -> bool {
        true
    }

    fn commit_transaction(&self) -> bool {
        true
    }

    fn rollback_transaction(&self) {}

    fn on_sqlite_error(
        &self,
        _error_code: sql_s1::sqlite_result_code_values::SqliteErrorCode,
        _statement: Option<&str>,
    ) {
    }

    fn release_cache_memory_if_needed(&self, _implicit_change_performed: bool) {}

    fn histogram_tag(&self) -> &str {
        ""
    }

    fn record_timing_histogram(
        &self,
        _name_prefix: &str,
        _elapsed: chromium_base::time::TimeDelta,
    ) {
    }

    fn uma_histogram_counts_10000(&self, _name: &str, _sample: i32) {}
}

/// The fixture of the C++ test: an in-memory database, a meta table with
/// version 1, and the metadata database over them.
struct Fixture {
    db: Rc<dyn DatabaseHost>,
    meta_table: Rc<MetaTable>,
    metadata_db: JourneysSyncMetadataDatabase,
}

impl Fixture {
    fn new() -> Self {
        let db: Rc<dyn DatabaseHost> = Rc::new(ModelDb::new());
        let mut meta_table = MetaTable::new();
        assert!(meta_table.init(&db, 1, 1));
        let meta_table = Rc::new(meta_table);
        let mut metadata_db = JourneysSyncMetadataDatabase::new(db.clone(), meta_table.clone());
        assert!(metadata_db.init());
        Self {
            db,
            meta_table,
            metadata_db,
        }
    }

    fn read_batch(&mut self) -> Option<MetadataBatch> {
        let mut batch = MetadataBatch::default();
        self.metadata_db
            .get_all_sync_metadata(&mut batch)
            .then_some(batch)
    }
}

fn entity(sequence_number: i64, client_tag_hash: &str) -> EntityMetadata {
    EntityMetadata {
        sequence_number: Some(sequence_number),
        client_tag_hash: Some(client_tag_hash.to_string()),
        ..Default::default()
    }
}

fn done_state() -> DataTypeState {
    DataTypeState {
        initial_sync_state: Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE),
        ..Default::default()
    }
}

#[test]
fn empty_state_is_valid() {
    let mut f = Fixture::new();
    let mut metadata_batch = MetadataBatch::default();
    assert!(f.metadata_db.get_all_sync_metadata(&mut metadata_batch));
    assert_eq!(metadata_batch.take_all_metadata().len(), 0);
    assert_eq!(
        metadata_batch.get_data_type_state().encode(),
        DataTypeState::default().encode()
    );
}

#[test]
fn stores_and_returns_metadata() {
    let mut f = Fixture::new();
    // Store the entity metadata and the data type state.
    let mut metadata1 = entity(1, "client_hash1");
    assert!(f.metadata_db.update_entity_metadata(
        DataType::Journey,
        TEST_STORAGE_KEY_1,
        &metadata1
    ));

    let mut data_type_state = done_state();
    assert!(f
        .metadata_db
        .update_data_type_state(DataType::Journey, &data_type_state));

    let metadata2 = entity(2, "client_hash2");
    assert!(f.metadata_db.update_entity_metadata(
        DataType::Journey,
        TEST_STORAGE_KEY_2,
        &metadata2
    ));

    // The stored metadata is what was written.
    let mut metadata_batch = f.read_batch().expect("a batch");
    assert_eq!(
        metadata_batch.get_data_type_state().initial_sync_state,
        Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE)
    );

    let metadata_records: EntityMetadataMap = metadata_batch.take_all_metadata();
    assert_eq!(metadata_records.len(), 2);
    assert_eq!(metadata_records[TEST_STORAGE_KEY_1].sequence_number(), 1);
    assert_eq!(
        metadata_records[TEST_STORAGE_KEY_1].client_tag_hash(),
        "client_hash1"
    );
    assert_eq!(metadata_records[TEST_STORAGE_KEY_2].sequence_number(), 2);
    assert_eq!(
        metadata_records[TEST_STORAGE_KEY_2].client_tag_hash(),
        "client_hash2"
    );

    // An entity update and a data type state update replace the old values.
    metadata1.sequence_number = Some(2);
    assert!(f.metadata_db.update_entity_metadata(
        DataType::Journey,
        TEST_STORAGE_KEY_1,
        &metadata1
    ));
    data_type_state.initial_sync_state =
        Some(DataTypeState_InitialSyncState::INITIAL_SYNC_STATE_UNSPECIFIED);
    assert!(f
        .metadata_db
        .update_data_type_state(DataType::Journey, &data_type_state));

    let mut metadata_batch2 = f.read_batch().expect("a batch");
    assert_eq!(
        metadata_batch2.get_data_type_state().initial_sync_state,
        Some(DataTypeState_InitialSyncState::INITIAL_SYNC_STATE_UNSPECIFIED)
    );

    let metadata_records2 = metadata_batch2.take_all_metadata();
    assert_eq!(metadata_records2.len(), 2);
    assert_eq!(metadata_records2[TEST_STORAGE_KEY_1].sequence_number(), 2);
}

#[test]
fn deletes_sync_metadata() {
    let mut f = Fixture::new();
    // Write some data.
    assert!(f
        .metadata_db
        .update_data_type_state(DataType::Journey, &done_state()));

    let metadata = entity(0, "client_hash");
    assert!(f
        .metadata_db
        .update_entity_metadata(DataType::Journey, TEST_STORAGE_KEY_1, &metadata));

    // Delete the entity metadata that was written.
    assert!(f
        .metadata_db
        .clear_entity_metadata(DataType::Journey, TEST_STORAGE_KEY_1));

    // It is gone.
    let mut metadata_batch = f.read_batch().expect("a batch");
    assert_eq!(metadata_batch.get_all_metadata().len(), 0);

    // The data type state is still there, and is deleted next.
    assert_ne!(
        metadata_batch.get_data_type_state().encode(),
        DataTypeState::default().encode()
    );
    assert!(f.metadata_db.clear_data_type_state(DataType::Journey));
    metadata_batch = f.read_batch().expect("a batch");
    assert_eq!(
        metadata_batch.get_data_type_state().encode(),
        DataTypeState::default().encode()
    );
}

#[test]
fn clear_all_entity_metadata() {
    let mut f = Fixture::new();
    let metadata = entity(0, "client_hash");
    assert!(f
        .metadata_db
        .update_entity_metadata(DataType::Journey, TEST_STORAGE_KEY_1, &metadata));
    assert!(f
        .metadata_db
        .update_entity_metadata(DataType::Journey, TEST_STORAGE_KEY_2, &metadata));

    assert!(f.metadata_db.clear_all_entity_metadata());

    let metadata_batch = f.read_batch().expect("a batch");
    assert_eq!(metadata_batch.get_all_metadata().len(), 0);
}

#[test]
fn fails_to_read_corrupt_sync_metadata() {
    let mut f = Fixture::new();
    // Insert corrupt data into the table, behind the class.
    let mut statement = Statement::from_ref(f.db.get_unique_statement(
        "INSERT OR REPLACE INTO journey_sync_metadata (storage_key, value) \
         VALUES('guid', 'unparseable')",
    ));
    assert!(statement.run());

    assert!(f.read_batch().is_none());
}

#[test]
fn fails_to_read_corrupt_data_type_state() {
    let mut f = Fixture::new();
    // Insert corrupt data into the meta table.
    assert!(f
        .meta_table
        .set_value("journey_data_type_state", b"unparseable".to_vec()));

    assert!(f.read_batch().is_none());
}
