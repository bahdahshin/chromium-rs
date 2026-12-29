// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/webdata/autofill_sync_metadata_table.h`
//! and `.cc`: the table that stores the sync metadata of the Autofill data
//! types, as a `SyncMetadataStore` of the web database.
//!
//! The SQLite database is the [`third_party_api::sql::Database`] trait. The
//! statements are the SQL text that the C++ `sql::CachedInsertBuilder`,
//! `sql::DeleteBuilder`, `sql::SelectBuilder` and `sql::CreateTable` produce
//! for this table, and they are constants here. The protocol messages are the
//! `chromium_proto` types, which serialize with `wire::Message::encode` and
//! parse with `wire::Message::decode`.
//!
//! The C++ `sql::Transaction` of the migration is a `begin`, the steps, and a
//! `commit`, with a rollback when a step fails: the destructor of the C++
//! transaction does that rollback.

use std::any::{Any, TypeId};

use chromium_proto::components::sync::protocol::data_type_state::DataTypeState;
use chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata;
use chromium_proto::wire::Message;
use components_sync_base_2::{data_type_to_stable_identifier, DataType, DataTypeForHistograms};
use components_sync_device_info_s1::web_database::WebDatabase;
use components_sync_device_info_s1::web_database_table::{
    TypeKey, WebDatabaseTable, WebDatabaseTableBase,
};
use components_sync_s2::model::metadata_batch::MetadataBatch;
use components_sync_s2::model::sync_metadata_store::SyncMetadataStore;
use third_party_api::sql::{Database, Value};

/// `kAutofillSyncMetadataTable`.
const AUTOFILL_SYNC_METADATA_TABLE: &str = "autofill_sync_metadata";
/// `kModelType`.
/// `kStorageKey`.
/// `kValue`.
/// `kAutofillDataTypeStateTable`. The name is the legacy "model type state"
/// name, as in C++, so that no data migration is needed.
const AUTOFILL_DATA_TYPE_STATE_TABLE: &str = "autofill_model_type_state";

/// `kDeprecatedAutofillWalletOfferModelType`: the `kModelType` value that was
/// persisted for the removed `AUTOFILL_WALLET_OFFER` data type. It is
/// `DataTypeForHistograms::kDeprecatedAutofillWalletOffer` plus one.
const DEPRECATED_AUTOFILL_WALLET_OFFER_MODEL_TYPE: i32 =
    DataTypeForHistograms::DeprecatedAutofillWalletOffer as i32 + 1;

/// The `CREATE TABLE` of `InitAutofillSyncMetadataTable`.
const CREATE_AUTOFILL_SYNC_METADATA_TABLE: &str = "CREATE TABLE autofill_sync_metadata(\
model_type INTEGER NOT NULL,storage_key VARCHAR NOT NULL,value BLOB,\
PRIMARY KEY(model_type,storage_key))";
/// The `CREATE TABLE` of `InitDataTypeStateTable`.
const CREATE_AUTOFILL_DATA_TYPE_STATE_TABLE: &str = "CREATE TABLE autofill_model_type_state(\
model_type INTEGER NOT NULL PRIMARY KEY,value BLOB)";

/// `sql::CachedInsertBuilder` with `or_replace` on the metadata table.
const INSERT_OR_REPLACE_METADATA: &str =
    "INSERT OR REPLACE INTO autofill_sync_metadata (model_type,storage_key,value) VALUES(?,?,?)";
/// `sql::CachedInsertBuilder` with `or_replace` on the data type state table.
const INSERT_OR_REPLACE_DATA_TYPE_STATE: &str =
    "INSERT OR REPLACE INTO autofill_model_type_state (model_type,value) VALUES(?,?)";
/// `sql::DeleteWhereColumnEq` on the metadata table, by `model_type`.
const DELETE_METADATA_BY_TYPE: &str = "DELETE FROM autofill_sync_metadata WHERE model_type=?";
/// `sql::DeleteBuilder` with `model_type=? AND storage_key=?`.
const DELETE_METADATA_ENTRY: &str =
    "DELETE FROM autofill_sync_metadata WHERE model_type=? AND storage_key=?";
/// `sql::DeleteWhereColumnEq` on the data type state table, by `model_type`.
const DELETE_DATA_TYPE_STATE_BY_TYPE: &str =
    "DELETE FROM autofill_model_type_state WHERE model_type=?";
/// `sql::SelectBuilder` of the entities of one data type.
const SELECT_METADATA_BY_TYPE: &str =
    "SELECT storage_key,value FROM autofill_sync_metadata WHERE model_type=?";
/// `sql::SelectBuilder` of the state of one data type.
const SELECT_DATA_TYPE_STATE_BY_TYPE: &str =
    "SELECT value FROM autofill_model_type_state WHERE model_type=?";

/// `WebDatabaseTable::TypeKey` of this table: the `TypeId` of the struct.
fn get_key() -> TypeKey {
    TypeId::of::<AutofillSyncMetadataTable>()
}

/// `AutofillSyncMetadataTable::SupportsMetadataForDataType`.
pub fn supports_metadata_for_data_type(data_type: DataType) -> bool {
    matches!(
        data_type,
        DataType::Autofill
            | DataType::AutofillProfile
            | DataType::AutofillValuable
            | DataType::AutofillValuableMetadata
            | DataType::AutofillWalletCredential
            | DataType::AutofillWalletData
            | DataType::AutofillWalletMetadata
            | DataType::AutofillWalletUsage
            | DataType::ContactInfo
    )
}

/// `AutofillSyncMetadataTable::FromWebDatabase`: the table of `db`.
///
/// C++ casts the table to its type without a check. The type key is the
/// `TypeId` of the struct, so the cast here cannot fail for the found table.
///
/// # Panics
/// If `db` has no table of this type, as the C++ `GetTable` does.
pub fn from_web_database(db: &mut WebDatabase) -> &mut AutofillSyncMetadataTable {
    let table: &mut dyn Any = db.get_table(get_key());
    match table.downcast_mut() {
        Some(table) => table,
        None => panic!("the type key belongs to another table"),
    }
}

/// `AutofillSyncMetadataTable`: the sync metadata of the Autofill data types,
/// in two tables of the SQLite database.
#[derive(Default)]
pub struct AutofillSyncMetadataTable {
    base: WebDatabaseTableBase,
}

impl AutofillSyncMetadataTable {
    /// `AutofillSyncMetadataTable()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// The database of the table, which `Init` sets. The table gives `None` before `Init` and after `Shutdown`,
    /// and every method then returns false.
    fn db(&self) -> Option<&dyn Database> {
        self.base.db()
    }

    /// `GetKeyValueForDataType`: the stable identifier stored in `model_type`.
    fn get_key_value_for_data_type(data_type: DataType) -> i32 {
        data_type_to_stable_identifier(data_type)
    }

    /// `GetAllSyncMetadata`: reads the entities and the state of `data_type`
    /// into `metadata_batch`. Returns false when a stored value does not parse.
    ///
    /// # Panics
    /// In debug builds, if `data_type` has no metadata in this table.
    pub fn get_all_sync_metadata(
        &self,
        data_type: DataType,
        metadata_batch: &mut MetadataBatch,
    ) -> bool {
        debug_assert!(
            supports_metadata_for_data_type(data_type),
            "Data type {data_type:?} not supported for metadata"
        );
        if !self.get_all_sync_entity_metadata(data_type, metadata_batch) {
            return false;
        }
        let mut data_type_state = DataTypeState::default();
        if !self.get_data_type_state(data_type, &mut data_type_state) {
            return false;
        }
        metadata_batch.set_data_type_state(&data_type_state);
        true
    }

    /// `DeleteAllSyncMetadata`: deletes all metadata of `data_type`.
    pub fn delete_all_sync_metadata(&mut self, data_type: DataType) -> bool {
        let Some(db) = self.db() else {
            return false;
        };
        db.run(
            DELETE_METADATA_BY_TYPE,
            &[Value::Integer(i64::from(
                Self::get_key_value_for_data_type(data_type),
            ))],
        )
    }

    /// `GetAllSyncEntityMetadata`. The rows are read in order. A row that does
    /// not parse stops the read, and gives false.
    fn get_all_sync_entity_metadata(
        &self,
        data_type: DataType,
        metadata_batch: &mut MetadataBatch,
    ) -> bool {
        debug_assert!(
            supports_metadata_for_data_type(data_type),
            "Data type {data_type:?} not supported for metadata"
        );
        let Some(db) = self.db() else {
            return false;
        };
        let parameters = [Value::Integer(i64::from(
            Self::get_key_value_for_data_type(data_type),
        ))];
        let mut parse_failed = false;
        // C++ `while (s.Step())` ends at the first row that does not parse, and
        // so does the port. A step error is ignored too.
        let _ = db.query(SELECT_METADATA_BY_TYPE, &parameters, &mut |row| {
            let storage_key = match row.first() {
                Some(Value::Text(text)) => text.clone(),
                Some(Value::Blob(bytes)) => String::from_utf8_lossy(bytes).into_owned(),
                _ => String::new(),
            };
            let serialized_metadata = row.get(1).map_or(&[][..], Value::as_bytes);
            match EntityMetadata::decode(serialized_metadata) {
                Ok(entity_metadata) => {
                    metadata_batch.add_metadata(&storage_key, Box::new(entity_metadata));
                    true
                }
                Err(_) => {
                    parse_failed = true;
                    false
                }
            }
        });
        !parse_failed
    }

    /// `GetDataTypeState`. When there is no row, `state` is left as it is and
    /// the result is true.
    fn get_data_type_state(&self, data_type: DataType, state: &mut DataTypeState) -> bool {
        debug_assert!(
            supports_metadata_for_data_type(data_type),
            "Data type {data_type:?} not supported for metadata"
        );
        let Some(db) = self.db() else {
            return false;
        };
        let parameters = [Value::Integer(i64::from(
            Self::get_key_value_for_data_type(data_type),
        ))];
        // Only the first row is read, as in `if (!s.Step()) return true;`.
        let mut serialized_state: Option<Vec<u8>> = None;
        let _ = db.query(SELECT_DATA_TYPE_STATE_BY_TYPE, &parameters, &mut |row| {
            serialized_state = Some(row.first().map_or(&[][..], Value::as_bytes).to_vec());
            false
        });
        match serialized_state {
            None => true,
            Some(bytes) => match DataTypeState::decode(&bytes) {
                Ok(parsed) => {
                    *state = parsed;
                    true
                }
                Err(_) => false,
            },
        }
    }

    /// `InitAutofillSyncMetadataTable`.
    fn init_autofill_sync_metadata_table(&self) -> bool {
        self.create_table_if_not_exists(
            AUTOFILL_SYNC_METADATA_TABLE,
            CREATE_AUTOFILL_SYNC_METADATA_TABLE,
        )
    }

    /// `InitDataTypeStateTable`.
    fn init_data_type_state_table(&self) -> bool {
        self.create_table_if_not_exists(
            AUTOFILL_DATA_TYPE_STATE_TABLE,
            CREATE_AUTOFILL_DATA_TYPE_STATE_TABLE,
        )
    }

    /// `CreateTableIfNotExists`: creates the table unless it exists. Returns
    /// true if the table exists afterwards.
    fn create_table_if_not_exists(&self, table_name: &str, create_sql: &str) -> bool {
        let Some(db) = self.db() else {
            return false;
        };
        db.does_table_exist(table_name) || db.execute(create_sql)
    }

    /// `MigrateToVersion156ClearAutofillWalletOfferSyncMetadata`: removes the
    /// rows of the removed `AUTOFILL_WALLET_OFFER` data type in one transaction.
    fn migrate_to_version_156_clear_autofill_wallet_offer_sync_metadata(&self) -> bool {
        let Some(db) = self.db() else {
            return false;
        };
        let deprecated = [Value::Integer(i64::from(
            DEPRECATED_AUTOFILL_WALLET_OFFER_MODEL_TYPE,
        ))];
        if !db.begin_transaction() {
            return false;
        }
        let ok = (!db.does_table_exist(AUTOFILL_SYNC_METADATA_TABLE)
            || db.run(DELETE_METADATA_BY_TYPE, &deprecated))
            && (!db.does_table_exist(AUTOFILL_DATA_TYPE_STATE_TABLE)
                || db.run(DELETE_DATA_TYPE_STATE_BY_TYPE, &deprecated));
        if ok && db.commit_transaction() {
            return true;
        }
        // The C++ transaction is rolled back by its destructor when it is not
        // committed. A failed commit is rolled back too.
        db.rollback_transaction();
        false
    }
}

impl WebDatabaseTable for AutofillSyncMetadataTable {
    fn get_type_key(&self) -> TypeKey {
        get_key()
    }

    fn base(&self) -> &WebDatabaseTableBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut WebDatabaseTableBase {
        &mut self.base
    }

    /// `CreateTablesIfNecessary`.
    fn create_tables_if_necessary(&mut self) -> bool {
        self.init_autofill_sync_metadata_table() && self.init_data_type_state_table()
    }

    /// `MigrateToVersion`.
    fn migrate_to_version(&mut self, version: i32, update_compatible_version: &mut bool) -> bool {
        if !self.db().is_some_and(|db| db.is_open()) {
            return false;
        }
        if version == 156 {
            *update_compatible_version = false;
            return self.migrate_to_version_156_clear_autofill_wallet_offer_sync_metadata();
        }
        true
    }
}

impl SyncMetadataStore for AutofillSyncMetadataTable {
    fn update_entity_metadata(
        &mut self,
        data_type: DataType,
        storage_key: &str,
        metadata: &EntityMetadata,
    ) -> bool {
        debug_assert!(
            supports_metadata_for_data_type(data_type),
            "Data type {data_type:?} not supported for metadata"
        );
        let Some(db) = self.db() else {
            return false;
        };
        db.run(
            INSERT_OR_REPLACE_METADATA,
            &[
                Value::Integer(i64::from(Self::get_key_value_for_data_type(data_type))),
                Value::Text(storage_key.to_string()),
                Value::Blob(metadata.encode()),
            ],
        )
    }

    fn clear_entity_metadata(&mut self, data_type: DataType, storage_key: &str) -> bool {
        debug_assert!(
            supports_metadata_for_data_type(data_type),
            "Data type {data_type:?} not supported for metadata"
        );
        let Some(db) = self.db() else {
            return false;
        };
        db.run(
            DELETE_METADATA_ENTRY,
            &[
                Value::Integer(i64::from(Self::get_key_value_for_data_type(data_type))),
                Value::Text(storage_key.to_string()),
            ],
        )
    }

    fn update_data_type_state(
        &mut self,
        data_type: DataType,
        data_type_state: &DataTypeState,
    ) -> bool {
        debug_assert!(
            supports_metadata_for_data_type(data_type),
            "Data type {data_type:?} not supported for metadata"
        );
        let Some(db) = self.db() else {
            return false;
        };
        // The model type is the key, so this replaces the single entry.
        db.run(
            INSERT_OR_REPLACE_DATA_TYPE_STATE,
            &[
                Value::Integer(i64::from(Self::get_key_value_for_data_type(data_type))),
                Value::Blob(data_type_state.encode()),
            ],
        )
    }

    fn clear_data_type_state(&mut self, data_type: DataType) -> bool {
        debug_assert!(
            supports_metadata_for_data_type(data_type),
            "Data type {data_type:?} not supported for metadata"
        );
        let Some(db) = self.db() else {
            return false;
        };
        db.run(
            DELETE_DATA_TYPE_STATE_BY_TYPE,
            &[Value::Integer(i64::from(
                Self::get_key_value_for_data_type(data_type),
            ))],
        )
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::{BTreeMap, BTreeSet};
    use std::rc::Rc;

    use chromium_proto::components::sync::protocol::data_type_state::DataTypeState_InitialSyncState;
    use components_sync_base_2::DataTypeSet;

    use super::*;
    use components_sync_device_info_s1::web_database::{WebDatabaseOptions, WebSqlConnection};

    /// The database of the tests. It is not SQLite: it keeps the two tables of
    /// this file, and it runs only the statements of this file, with their
    /// parameters. Any other statement fails, as a statement on a table that
    /// does not exist fails in SQLite.
    #[derive(Default)]
    struct ModelState {
        tables: BTreeSet<String>,
        /// The rows of `autofill_sync_metadata`, by (`model_type`, `storage_key`).
        metadata: BTreeMap<(i64, String), Vec<u8>>,
        /// The rows of `autofill_model_type_state`, by `model_type`.
        states: BTreeMap<i64, Vec<u8>>,
        transaction_open: bool,
    }

    #[derive(Default)]
    struct ModelDatabase {
        state: RefCell<ModelState>,
    }

    /// The statements without white space, so that the spelling of a raw
    /// statement does not matter.
    fn same_statement(sql: &str, expected: &str) -> bool {
        let squeeze = |text: &str| {
            text.chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>()
        };
        squeeze(sql) == squeeze(expected)
    }

    fn integer_parameter(parameters: &[Value], index: usize) -> Option<i64> {
        match parameters.get(index) {
            Some(Value::Integer(value)) => Some(*value),
            _ => None,
        }
    }

    fn text_parameter(parameters: &[Value], index: usize) -> Option<String> {
        match parameters.get(index) {
            Some(Value::Text(value)) => Some(value.clone()),
            _ => None,
        }
    }

    impl Database for ModelDatabase {
        fn is_open(&self) -> bool {
            true
        }

        fn execute(&self, sql: &str) -> bool {
            let mut state = self.state.borrow_mut();
            if same_statement(sql, CREATE_AUTOFILL_SYNC_METADATA_TABLE) {
                return state
                    .tables
                    .insert(AUTOFILL_SYNC_METADATA_TABLE.to_string());
            }
            if same_statement(sql, CREATE_AUTOFILL_DATA_TYPE_STATE_TABLE) {
                return state
                    .tables
                    .insert(AUTOFILL_DATA_TYPE_STATE_TABLE.to_string());
            }
            false
        }

        fn is_valid(&self, sql: &str) -> bool {
            [
                INSERT_OR_REPLACE_METADATA,
                INSERT_OR_REPLACE_DATA_TYPE_STATE,
                DELETE_METADATA_BY_TYPE,
                DELETE_METADATA_ENTRY,
                DELETE_DATA_TYPE_STATE_BY_TYPE,
                SELECT_METADATA_BY_TYPE,
                SELECT_DATA_TYPE_STATE_BY_TYPE,
            ]
            .iter()
            .any(|known| same_statement(sql, known))
        }

        fn run(&self, sql: &str, parameters: &[Value]) -> bool {
            let mut state = self.state.borrow_mut();
            if same_statement(sql, INSERT_OR_REPLACE_METADATA) {
                if !state.tables.contains(AUTOFILL_SYNC_METADATA_TABLE) {
                    return false;
                }
                let (Some(model_type), Some(storage_key)) = (
                    integer_parameter(parameters, 0),
                    text_parameter(parameters, 1),
                ) else {
                    return false;
                };
                let value = parameters.get(2).map_or(&[][..], Value::as_bytes).to_vec();
                state.metadata.insert((model_type, storage_key), value);
                return true;
            }
            if same_statement(sql, INSERT_OR_REPLACE_DATA_TYPE_STATE) {
                if !state.tables.contains(AUTOFILL_DATA_TYPE_STATE_TABLE) {
                    return false;
                }
                let Some(model_type) = integer_parameter(parameters, 0) else {
                    return false;
                };
                let value = parameters.get(1).map_or(&[][..], Value::as_bytes).to_vec();
                state.states.insert(model_type, value);
                return true;
            }
            if same_statement(sql, DELETE_METADATA_BY_TYPE) {
                if !state.tables.contains(AUTOFILL_SYNC_METADATA_TABLE) {
                    return false;
                }
                let Some(model_type) = integer_parameter(parameters, 0) else {
                    return false;
                };
                state
                    .metadata
                    .retain(|(row_type, _), _| *row_type != model_type);
                return true;
            }
            if same_statement(sql, DELETE_METADATA_ENTRY) {
                if !state.tables.contains(AUTOFILL_SYNC_METADATA_TABLE) {
                    return false;
                }
                let (Some(model_type), Some(storage_key)) = (
                    integer_parameter(parameters, 0),
                    text_parameter(parameters, 1),
                ) else {
                    return false;
                };
                state.metadata.remove(&(model_type, storage_key));
                return true;
            }
            if same_statement(sql, DELETE_DATA_TYPE_STATE_BY_TYPE) {
                if !state.tables.contains(AUTOFILL_DATA_TYPE_STATE_TABLE) {
                    return false;
                }
                let Some(model_type) = integer_parameter(parameters, 0) else {
                    return false;
                };
                state.states.remove(&model_type);
                return true;
            }
            false
        }

        fn query(
            &self,
            sql: &str,
            parameters: &[Value],
            row: &mut dyn FnMut(&[Value]) -> bool,
        ) -> bool {
            let state = self.state.borrow();
            let Some(model_type) = integer_parameter(parameters, 0) else {
                return false;
            };
            if same_statement(sql, SELECT_METADATA_BY_TYPE) {
                if !state.tables.contains(AUTOFILL_SYNC_METADATA_TABLE) {
                    return false;
                }
                for ((row_type, storage_key), value) in &state.metadata {
                    if *row_type != model_type {
                        continue;
                    }
                    let columns = [Value::Text(storage_key.clone()), Value::Blob(value.clone())];
                    if !row(&columns) {
                        break;
                    }
                }
                return true;
            }
            if same_statement(sql, SELECT_DATA_TYPE_STATE_BY_TYPE) {
                if !state.tables.contains(AUTOFILL_DATA_TYPE_STATE_TABLE) {
                    return false;
                }
                if let Some(value) = state.states.get(&model_type) {
                    row(&[Value::Blob(value.clone())]);
                }
                return true;
            }
            false
        }

        fn does_table_exist(&self, name: &str) -> bool {
            self.state.borrow().tables.contains(name)
        }

        fn does_column_exist(&self, _table: &str, _column: &str) -> bool {
            false
        }

        fn last_change_count(&self) -> i64 {
            0
        }

        fn begin_transaction(&self) -> bool {
            let mut state = self.state.borrow_mut();
            if state.transaction_open {
                return false;
            }
            state.transaction_open = true;
            true
        }

        fn commit_transaction(&self) -> bool {
            let mut state = self.state.borrow_mut();
            if !state.transaction_open {
                return false;
            }
            state.transaction_open = false;
            true
        }

        fn rollback_transaction(&self) {
            self.state.borrow_mut().transaction_open = false;
        }

        fn raze_and_poison(&self) -> bool {
            false
        }

        fn close(&self) {}

        fn version_number(&self) -> i32 {
            0
        }

        fn set_version_number(&self, _version: i32) -> bool {
            false
        }

        fn compatible_version_number(&self) -> i32 {
            0
        }

        fn set_compatible_version_number(&self, _version: i32) -> bool {
            false
        }
    }

    /// The fixture's `SetUp`: a table on a new database, with its tables
    /// created. The database is returned too, so that a test can run raw SQL.
    fn set_up() -> (Rc<ModelDatabase>, AutofillSyncMetadataTable) {
        let db = Rc::new(ModelDatabase::default());
        let mut table = AutofillSyncMetadataTable::new();
        table.init(db.clone(), db.clone(), None);
        assert!(table.create_tables_if_necessary());
        (db, table)
    }

    /// The data types that `INSTANTIATE_TEST_SUITE_P` runs the tests on.
    fn supported_types() -> Vec<DataType> {
        DataTypeSet::all()
            .iter()
            .filter(|data_type| supports_metadata_for_data_type(*data_type))
            .collect()
    }

    fn model_type(data_type: DataType) -> Value {
        Value::Integer(i64::from(data_type_to_stable_identifier(data_type)))
    }

    #[test]
    fn supported_types_are_the_nine_autofill_types() {
        assert_eq!(supported_types().len(), 9);
        assert!(!supports_metadata_for_data_type(DataType::Bookmarks));
    }

    #[test]
    fn autofill_no_metadata() {
        for data_type in supported_types() {
            let (_db, table) = set_up();
            let mut metadata_batch = MetadataBatch::default();
            assert!(table.get_all_sync_metadata(data_type, &mut metadata_batch));
            assert!(metadata_batch.take_all_metadata().is_empty());
            assert_eq!(
                metadata_batch.get_data_type_state(),
                &DataTypeState::default()
            );
        }
    }

    #[test]
    fn autofill_get_all_sync_metadata() {
        for data_type in supported_types() {
            let (_db, mut table) = set_up();
            let storage_key = "storage_key";
            let storage_key2 = "storage_key2";
            let mut metadata = EntityMetadata {
                sequence_number: Some(1),
                ..EntityMetadata::default()
            };
            assert!(table.update_entity_metadata(data_type, storage_key, &metadata));

            let mut data_type_state = DataTypeState {
                initial_sync_state: Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE),
                ..DataTypeState::default()
            };
            assert!(table.update_data_type_state(data_type, &data_type_state));

            metadata.sequence_number = Some(2);
            assert!(table.update_entity_metadata(data_type, storage_key2, &metadata));

            let mut metadata_batch = MetadataBatch::default();
            assert!(table.get_all_sync_metadata(data_type, &mut metadata_batch));
            assert_eq!(
                metadata_batch.get_data_type_state().initial_sync_state,
                Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE)
            );
            let metadata_records = metadata_batch.take_all_metadata();
            assert_eq!(metadata_records.len(), 2);
            assert_eq!(metadata_records[storage_key].sequence_number(), 1);
            assert_eq!(metadata_records[storage_key2].sequence_number(), 2);

            // A data type state update replaces the old value.
            data_type_state.initial_sync_state =
                Some(DataTypeState_InitialSyncState::INITIAL_SYNC_STATE_UNSPECIFIED);
            assert!(table.update_data_type_state(data_type, &data_type_state));
            assert!(table.get_all_sync_metadata(data_type, &mut metadata_batch));
            assert_eq!(
                metadata_batch.get_data_type_state().initial_sync_state,
                Some(DataTypeState_InitialSyncState::INITIAL_SYNC_STATE_UNSPECIFIED)
            );
        }
    }

    #[test]
    fn autofill_write_then_delete_sync_metadata() {
        for data_type in supported_types() {
            let (_db, mut table) = set_up();
            let storage_key = "storage_key";
            let metadata = EntityMetadata {
                client_tag_hash: Some("client_hash".to_string()),
                ..EntityMetadata::default()
            };
            let data_type_state = DataTypeState {
                initial_sync_state: Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE),
                ..DataTypeState::default()
            };

            // Write the data into the store.
            assert!(table.update_entity_metadata(data_type, storage_key, &metadata));
            assert!(table.update_data_type_state(data_type, &data_type_state));

            // Delete the data just written.
            assert!(table.clear_entity_metadata(data_type, storage_key));

            // It should not be there any more.
            let mut metadata_batch = MetadataBatch::default();
            assert!(table.get_all_sync_metadata(data_type, &mut metadata_batch));
            assert_eq!(metadata_batch.take_all_metadata().len(), 0);

            // Now delete the data type state.
            assert!(table.clear_data_type_state(data_type));
            assert!(table.get_all_sync_metadata(data_type, &mut metadata_batch));
            assert_eq!(
                metadata_batch.get_data_type_state(),
                &DataTypeState::default()
            );
        }
    }

    #[test]
    fn autofill_corrupt_sync_metadata() {
        for data_type in supported_types() {
            let (db, table) = set_up();
            assert!(db.run(
                "INSERT OR REPLACE INTO autofill_sync_metadata \
                 (model_type, storage_key, value) VALUES(?, ?, ?)",
                &[
                    model_type(data_type),
                    Value::Text("storage_key".to_string()),
                    Value::Text("unparseable".to_string()),
                ],
            ));
            let mut metadata_batch = MetadataBatch::default();
            assert!(!table.get_all_sync_metadata(data_type, &mut metadata_batch));
        }
    }

    #[test]
    fn autofill_corrupt_data_type_state() {
        for data_type in supported_types() {
            let (db, table) = set_up();
            assert!(db.run(
                "INSERT OR REPLACE INTO autofill_model_type_state \
                 (model_type, value) VALUES(?, ?)",
                &[
                    model_type(data_type),
                    Value::Text("unparseable".to_string())
                ],
            ));
            let mut metadata_batch = MetadataBatch::default();
            assert!(!table.get_all_sync_metadata(data_type, &mut metadata_batch));
        }
    }

    #[test]
    fn migrate_to_version_156_removes_the_removed_data_type() {
        let (db, mut table) = set_up();
        let removed = Value::Integer(i64::from(DEPRECATED_AUTOFILL_WALLET_OFFER_MODEL_TYPE));
        assert!(db.run(
            INSERT_OR_REPLACE_METADATA,
            &[
                removed.clone(),
                Value::Text("key".to_string()),
                Value::Blob(vec![])
            ],
        ));
        assert!(db.run(
            INSERT_OR_REPLACE_DATA_TYPE_STATE,
            &[removed, Value::Blob(vec![])],
        ));
        let mut update_compatible_version = true;
        assert!(table.migrate_to_version(156, &mut update_compatible_version));
        assert!(!update_compatible_version);
        assert!(db.state.borrow().metadata.is_empty());
        assert!(db.state.borrow().states.is_empty());
    }

    /// Not a C++ test. The connection is only opened by `Init`, which this test
    /// does not call.
    #[test]
    fn from_web_database_gives_the_added_table() {
        struct Connection(ModelDatabase);
        impl Database for Connection {
            fn is_open(&self) -> bool {
                self.0.is_open()
            }
            fn execute(&self, sql: &str) -> bool {
                self.0.execute(sql)
            }
            fn is_valid(&self, sql: &str) -> bool {
                self.0.is_valid(sql)
            }
            fn run(&self, sql: &str, parameters: &[Value]) -> bool {
                self.0.run(sql, parameters)
            }
            fn query(
                &self,
                sql: &str,
                parameters: &[Value],
                row: &mut dyn FnMut(&[Value]) -> bool,
            ) -> bool {
                self.0.query(sql, parameters, row)
            }
            fn does_table_exist(&self, name: &str) -> bool {
                self.0.does_table_exist(name)
            }
            fn does_column_exist(&self, table: &str, column: &str) -> bool {
                self.0.does_column_exist(table, column)
            }
            fn last_change_count(&self) -> i64 {
                self.0.last_change_count()
            }
            fn begin_transaction(&self) -> bool {
                self.0.begin_transaction()
            }
            fn commit_transaction(&self) -> bool {
                self.0.commit_transaction()
            }
            fn rollback_transaction(&self) {
                self.0.rollback_transaction()
            }
            fn raze_and_poison(&self) -> bool {
                self.0.raze_and_poison()
            }
            fn close(&self) {
                self.0.close()
            }
            fn version_number(&self) -> i32 {
                self.0.version_number()
            }
            fn set_version_number(&self, version: i32) -> bool {
                self.0.set_version_number(version)
            }
            fn compatible_version_number(&self) -> i32 {
                self.0.compatible_version_number()
            }
            fn set_compatible_version_number(&self, version: i32) -> bool {
                self.0.set_compatible_version_number(version)
            }
        }
        impl WebSqlConnection for Connection {
            fn set_error_callback(&self, _callback: Rc<dyn Fn(i32)>) {}
            fn open(&self, _path: &std::path::Path) -> bool {
                true
            }
            fn open_in_memory(&self) -> bool {
                true
            }
            fn raze_if_incompatible(&self, _lowest: i32, _current: i32) -> bool {
                true
            }
            fn meta_table_init(&self, _version: i32, _compatible: i32) -> bool {
                true
            }
            fn get_diagnostic_info(&self, _error: i32, _statement: Option<&str>) -> String {
                String::new()
            }
            fn has_active_transactions(&self) -> bool {
                false
            }
        }
        let mut db = WebDatabase::new(
            Rc::new(Connection(ModelDatabase::default())),
            WebDatabaseOptions::default(),
            chromium_base::metrics::Histograms::default(),
        );
        let added = Box::new(AutofillSyncMetadataTable::new());
        let address: *const AutofillSyncMetadataTable = &*added;
        db.add_table(added);
        assert!(std::ptr::eq(address, from_web_database(&mut db)));
    }
}
