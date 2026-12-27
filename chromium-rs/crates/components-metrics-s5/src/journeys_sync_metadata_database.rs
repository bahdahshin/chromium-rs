// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/history/core/browser/journeys/journeys_sync_metadata_database.{h,cc}`.
//!
//! `sql::Database` is the [`DatabaseHost`] trait of `sql-s2`, and `sql::MetaTable`
//! and `sql::Statement` are the types of that crate. The C++ raw pointers to the
//! database and the meta table are `Rc`s here.

use std::rc::Rc;

use chromium_proto::components::sync::protocol::data_type_state::DataTypeState;
use chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata;
use chromium_proto::wire::Message;
use components_sync_base_2::DataType;
use components_sync_s2::model::metadata_batch::MetadataBatch;
use components_sync_s2::model::sync_metadata_store::SyncMetadataStore;
use sql_s1::sql_from_here;
use sql_s2::database::DatabaseHost;
use sql_s2::meta_table::MetaTable;
use sql_s2::statement::Statement;

/// Key of the `DataTypeState` of JOURNEY in the meta table.
///
/// This is a global, data-type level table, which keeps the `DataTypeState`
/// of each synced data type. The value is the serialized `DataTypeState`.
const JOURNEY_DATA_TYPE_STATE_KEY: &str = "journey_data_type_state";

/// Table of the entity metadata of each synced journey entity: `storage_key`
/// is the id of the journey, and `value` is the serialized `EntityMetadata`.
/// This table is not the meta table, which keeps the `DataTypeState`.
const SYNC_METADATA_TABLE_NAME: &str = "journey_sync_metadata";

/// `history::journeys::JourneysSyncMetadataDatabase`: the sync metadata of the
/// journeys, stored in the history database.
pub struct JourneysSyncMetadataDatabase {
    db: Rc<dyn DatabaseHost>,
    meta_table: Rc<MetaTable>,
}

impl JourneysSyncMetadataDatabase {
    /// `JourneysSyncMetadataDatabase(db, meta_table)`. The database and the
    /// meta table are owned by the caller, and must outlive this object.
    pub fn new(db: Rc<dyn DatabaseHost>, meta_table: Rc<MetaTable>) -> Self {
        Self { db, meta_table }
    }

    /// `Init`: makes sure the table exists. Must be called before anything else.
    #[must_use]
    pub fn init(&mut self) -> bool {
        if !self.db.does_table_exist(SYNC_METADATA_TABLE_NAME) {
            const INIT_SQL: &str = "CREATE TABLE journey_sync_metadata \
                (storage_key TEXT PRIMARY KEY NOT NULL, value BLOB NOT NULL)";
            if !self.db.execute(INIT_SQL) {
                return false;
            }
        }
        true
    }

    /// `GetAllSyncMetadata`: reads the entity metadata and the `DataTypeState`
    /// into `metadata_batch`. Called by `JourneysSyncBridge`.
    #[must_use]
    pub fn get_all_sync_metadata(&mut self, metadata_batch: &mut MetadataBatch) -> bool {
        if !self.get_all_entity_metadata(metadata_batch) {
            return false;
        }

        let mut data_type_state = DataTypeState::default();
        if !self.get_data_type_state(&mut data_type_state) {
            return false;
        }

        metadata_batch.set_data_type_state(&data_type_state);
        true
    }

    /// `ClearAllEntityMetadata`: removes the metadata of every entity.
    #[must_use]
    pub fn clear_all_entity_metadata(&mut self) -> bool {
        const SQL: &str = "DELETE FROM journey_sync_metadata";
        self.db.execute(SQL)
    }

    fn get_all_entity_metadata(&mut self, metadata_batch: &mut MetadataBatch) -> bool {
        const SQL: &str = "SELECT storage_key, value FROM journey_sync_metadata";
        let mut statement =
            Statement::from_ref(self.db.get_cached_statement(sql_from_here!(), SQL));

        while statement.step() {
            // The storage keys are ids that the store wrote from `&str` keys, so
            // a key that is not UTF-8 is damaged data. It is reported as a failed
            // read, since `MetadataBatch` takes `&str` keys.
            let Ok(storage_key) = String::from_utf8(statement.column_string(0)) else {
                return false;
            };
            let blob = statement.column_blob(1);
            let Ok(entity_metadata) = EntityMetadata::decode(&blob) else {
                // DLOG(WARNING): the log is not ported. The failure is the result.
                return false;
            };
            metadata_batch.add_metadata(&storage_key, Box::new(entity_metadata));
        }
        true
    }

    fn get_data_type_state(&self, state: &mut DataTypeState) -> bool {
        debug_assert!(self.meta_table.get_version_number() > 0);
        let Some(serialized_state) = self
            .meta_table
            .get_value::<Vec<u8>>(JOURNEY_DATA_TYPE_STATE_KEY)
        else {
            *state = DataTypeState::default();
            return true;
        };

        match DataTypeState::decode(&serialized_state) {
            Ok(parsed) => {
                *state = parsed;
                true
            }
            Err(_) => false,
        }
    }
}

impl SyncMetadataStore for JourneysSyncMetadataDatabase {
    fn update_entity_metadata(
        &mut self,
        data_type: DataType,
        storage_key: &str,
        metadata: &EntityMetadata,
    ) -> bool {
        debug_assert_eq!(
            data_type,
            DataType::Journey,
            "Only the JOURNEY data type is supported"
        );
        debug_assert!(!storage_key.is_empty());

        const SQL: &str = "INSERT OR REPLACE INTO journey_sync_metadata \
            (storage_key, value) VALUES(?, ?)";
        let mut statement =
            Statement::from_ref(self.db.get_cached_statement(sql_from_here!(), SQL));
        statement.bind_string(0, storage_key.as_bytes());
        statement.bind_blob(1, &metadata.encode());

        statement.run()
    }

    fn clear_entity_metadata(&mut self, data_type: DataType, storage_key: &str) -> bool {
        debug_assert_eq!(
            data_type,
            DataType::Journey,
            "Only the JOURNEY data type is supported"
        );
        debug_assert!(!storage_key.is_empty());

        const SQL: &str = "DELETE FROM journey_sync_metadata WHERE storage_key = ?";
        let mut statement =
            Statement::from_ref(self.db.get_cached_statement(sql_from_here!(), SQL));
        statement.bind_string(0, storage_key.as_bytes());

        statement.run()
    }

    fn update_data_type_state(
        &mut self,
        data_type: DataType,
        data_type_state: &DataTypeState,
    ) -> bool {
        debug_assert_eq!(
            data_type,
            DataType::Journey,
            "Only the JOURNEY data type is supported"
        );
        debug_assert!(self.meta_table.get_version_number() > 0);

        self.meta_table
            .set_value(JOURNEY_DATA_TYPE_STATE_KEY, data_type_state.encode())
    }

    fn clear_data_type_state(&mut self, data_type: DataType) -> bool {
        debug_assert_eq!(
            data_type,
            DataType::Journey,
            "Only the JOURNEY data type is supported"
        );
        debug_assert!(self.meta_table.get_version_number() > 0);

        self.meta_table.delete_key(JOURNEY_DATA_TYPE_STATE_KEY)
    }
}

#[cfg(test)]
mod tests;
