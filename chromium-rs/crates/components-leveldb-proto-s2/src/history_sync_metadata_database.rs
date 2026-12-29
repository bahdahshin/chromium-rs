// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/sync/history_sync_metadata_database.{h,cc}`.
//!
//! The store keeps the sync metadata of the HISTORY data type in two places:
//! the `history_sync_metadata` table, which has one row per visit, and the
//! meta table, which holds the data type state.
//!
//! The entity metadata rows are keyed by a storage key of 8 bytes, the
//! big-endian microseconds since the Windows epoch of the visit. Those bytes are
//! not UTF-8 in general. [`components_sync_s2`]'s `SyncMetadataStore` and
//! `MetadataBatch` take `&str` storage keys, so this port has no
//! `SyncMetadataStore` implementation. The whole-store read
//! (`GetAllSyncMetadata`) returns the keys as bytes in a
//! [`HistorySyncMetadata`] instead of a `MetadataBatch`. See the crate
//! documentation.

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::sync::protocol::data_type_state::DataTypeState;
use chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata;
use chromium_proto::wire::Message;
use components_sync_base_2::DataType;
use sql_s2::database::DatabaseHost;
use sql_s2::meta_table::MetaTable;
use sql_s2::statement::Statement;

/// The table of the entity metadata.
const TABLE_NAME: &str = "history_sync_metadata";

/// The key of the data type state in the meta table.
const HISTORY_DATA_TYPE_STATE_KEY: &str = "history_model_type_state";

/// `history::HistorySyncMetadataDatabase`. The database and the meta table must
/// outlive this object. Call [`HistorySyncMetadataDatabase::init`] before
/// anything else.
pub struct HistorySyncMetadataDatabase<'a> {
    /// `db_`.
    db: &'a dyn DatabaseHost,
    /// `meta_table_`.
    meta_table: &'a MetaTable,
}

impl<'a> HistorySyncMetadataDatabase<'a> {
    /// `HistorySyncMetadataDatabase(db, meta_table)`.
    pub fn new(db: &'a dyn DatabaseHost, meta_table: &'a MetaTable) -> Self {
        Self { db, meta_table }
    }

    /// `Init()`: makes sure the table exists.
    pub fn init(&self) -> bool {
        if !self.db.does_table_exist(TABLE_NAME)
            && !self.db.execute(
                "CREATE TABLE history_sync_metadata \
                 (storage_key INTEGER PRIMARY KEY NOT NULL, value BLOB)",
            )
        {
            return false;
        }
        true
    }

    /// `ClearAllEntityMetadata()`: deletes all entity metadata, and leaves the
    /// data type state alone.
    pub fn clear_all_entity_metadata(&self) -> bool {
        let mut s = Statement::from_ref(
            self.db
                .get_unique_statement("DELETE FROM history_sync_metadata"),
        );
        s.run()
    }

    /// `UpdateEntityMetadata(data_type, storage_key, metadata)`. Only the HISTORY
    /// data type is supported. The storage key is the 8 bytes of
    /// [`storage_key_from_micros_since_windows_epoch`].
    pub fn update_entity_metadata(
        &self,
        data_type: DataType,
        storage_key: &[u8],
        metadata: &EntityMetadata,
    ) -> bool {
        debug_assert_eq!(
            data_type,
            DataType::History,
            "Only the HISTORY data type is supported"
        );
        debug_assert!(!storage_key.is_empty());
        let mut s = Statement::from_ref(self.db.get_unique_statement(
            "INSERT OR REPLACE INTO history_sync_metadata (storage_key, value) VALUES(?, ?)",
        ));
        s.bind_int64(
            0,
            storage_key_to_micros_since_windows_epoch(storage_key) as i64,
        );
        s.bind_string(1, &metadata.encode());
        s.run()
    }

    /// `ClearEntityMetadata(data_type, storage_key)`. Only the HISTORY data type
    /// is supported.
    pub fn clear_entity_metadata(&self, data_type: DataType, storage_key: &[u8]) -> bool {
        debug_assert_eq!(
            data_type,
            DataType::History,
            "Only the HISTORY data type is supported"
        );
        debug_assert!(!storage_key.is_empty());
        let mut s = Statement::from_ref(
            self.db
                .get_unique_statement("DELETE FROM history_sync_metadata WHERE storage_key=?"),
        );
        s.bind_int64(
            0,
            storage_key_to_micros_since_windows_epoch(storage_key) as i64,
        );
        s.run()
    }

    /// `UpdateDataTypeState(data_type, data_type_state)`. Only the HISTORY data
    /// type is supported.
    pub fn update_data_type_state(
        &self,
        data_type: DataType,
        data_type_state: &DataTypeState,
    ) -> bool {
        debug_assert_eq!(
            data_type,
            DataType::History,
            "Only the HISTORY data type is supported"
        );
        debug_assert!(self.meta_table.get_version_number() > 0);
        let serialized_state = data_type_state.encode();
        self.meta_table
            .set_value(HISTORY_DATA_TYPE_STATE_KEY, serialized_state)
    }

    /// `ClearDataTypeState(data_type)`. Only the HISTORY data type is supported.
    pub fn clear_data_type_state(&self, data_type: DataType) -> bool {
        debug_assert_eq!(
            data_type,
            DataType::History,
            "Only the HISTORY data type is supported"
        );
        debug_assert!(self.meta_table.get_version_number() > 0);
        self.meta_table.delete_key(HISTORY_DATA_TYPE_STATE_KEY)
    }

    /// `GetDataTypeState(state)`: reads the data type state into `state`. With
    /// no stored state, `state` becomes the default state. A stored state that
    /// does not parse is a failure. In that case `state` is left as it was,
    /// where C++ may have partly filled it.
    pub fn get_data_type_state(&self, state: &mut DataTypeState) -> bool {
        debug_assert!(self.meta_table.get_version_number() > 0);
        match self
            .meta_table
            .get_value::<Vec<u8>>(HISTORY_DATA_TYPE_STATE_KEY)
        {
            None => {
                *state = DataTypeState::default();
                true
            }
            Some(serialized_state) => match DataTypeState::decode(&serialized_state) {
                Ok(parsed) => {
                    *state = parsed;
                    true
                }
                Err(_) => false,
            },
        }
    }

    /// `GetAllEntityMetadata(metadata_batch)`: reads every row of the entity
    /// metadata table, in the order of the rows.
    ///
    /// The C++ puts the rows into a `MetadataBatch`, which keys its entries by
    /// `std::string`. The keys here are the 8 bytes of the storage key, which
    /// are not UTF-8 in general, and `components-sync-s2` takes `&str` keys. So
    /// the rows are returned as a list of (key bytes, metadata) instead.
    ///
    /// Returns `None` when a stored value does not parse. C++ returns false at
    /// that row, with the rows before it already in the batch. This port returns
    /// no rows in that case.
    pub fn get_all_entity_metadata(&self) -> Option<Vec<(Vec<u8>, Box<EntityMetadata>)>> {
        let mut s = Statement::from_ref(
            self.db
                .get_unique_statement("SELECT storage_key, value FROM history_sync_metadata"),
        );
        let mut entries = Vec::new();
        while s.step() {
            let storage_key = storage_key_from_micros_since_windows_epoch(s.column_int64(0) as u64);
            let serialized_metadata = s.column_string_view(1);
            let entity_metadata = EntityMetadata::decode(&serialized_metadata).ok()?;
            entries.push((storage_key, Box::new(entity_metadata)));
        }
        Some(entries)
    }

    /// `GetAllSyncMetadata(metadata_batch)`: the entity metadata and the data
    /// type state. The batch of the C++ is the [`HistorySyncMetadata`] here, see
    /// [`HistorySyncMetadataDatabase::get_all_entity_metadata`].
    pub fn get_all_sync_metadata(&self) -> Option<HistorySyncMetadata> {
        let entities = self.get_all_entity_metadata()?;
        let mut data_type_state = DataTypeState::default();
        if !self.get_data_type_state(&mut data_type_state) {
            return None;
        }
        Some(HistorySyncMetadata {
            entities,
            data_type_state,
        })
    }
}

/// What `GetAllSyncMetadata` reads: the entity metadata of each storage key,
/// and the data type state.
pub struct HistorySyncMetadata {
    /// The entities, with the 8 bytes of each storage key.
    pub entities: Vec<(Vec<u8>, Box<EntityMetadata>)>,
    /// `MetadataBatch::GetDataTypeState()`.
    pub data_type_state: DataTypeState,
}

/// `StorageKeyToMicrosSinceWindowsEpoch(storage_key)`: the big-endian value of
/// the first 8 bytes of the key.
///
/// # Panics
///
/// Panics if the key has fewer than 8 bytes. The C++ `first<8>()` checks the
/// size as well. A key of 8 bytes is the only kind that the database writes.
pub fn storage_key_to_micros_since_windows_epoch(storage_key: &[u8]) -> u64 {
    debug_assert_eq!(storage_key.len(), std::mem::size_of::<u64>());
    let first: [u8; 8] = storage_key
        .get(..8)
        .and_then(|bytes| bytes.try_into().ok())
        .unwrap_or_else(|| panic!("a storage key must have 8 bytes"));
    u64::from_be_bytes(first)
}

/// `StorageKeyFromMicrosSinceWindowsEpoch(micros)`: the 8 big-endian bytes of
/// `micros`.
pub fn storage_key_from_micros_since_windows_epoch(micros: u64) -> Vec<u8> {
    micros.to_be_bytes().to_vec()
}

/// `StorageKeyToVisitTime(storage_key)`: the visit time of the key.
///
/// # Panics
///
/// Panics if the key is not 8 bytes long, as
/// [`storage_key_to_micros_since_windows_epoch`] does.
pub fn storage_key_to_visit_time(storage_key: &[u8]) -> Time {
    Time::from_origin(TimeDelta::from_micros(
        storage_key_to_micros_since_windows_epoch(storage_key) as i64,
    ))
}

/// `StorageKeyFromVisitTime(visit_time)`: the storage key of a visit.
pub fn storage_key_from_visit_time(visit_time: Time) -> Vec<u8> {
    storage_key_from_micros_since_windows_epoch(visit_time.since_origin().in_micros() as u64)
}

#[cfg(test)]
mod tests;
