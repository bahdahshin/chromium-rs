// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/leveldb_proto/internal/shared_proto_database_client.{h,cc}`.
//!
//! `SharedProtoDatabaseClient` is a [`UniqueProtoDatabase`] that prefixes every
//! key with the database type (`"%d_"`) and strips the prefix from every key
//! that it reads. Many clients share one LevelDB through a
//! `SharedProtoDatabase`. The prefixed keys are binary, so they are kept as
//! `Vec<u8>`.
//!
//! The C++ class derives from `UniqueProtoDatabase`. Here the client holds a
//! `UniqueProtoDatabase` and forwards each call to it, after it has changed the
//! keys and the callbacks.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_proto::components::leveldb_proto::internal::proto::shared_db_metadata::SharedDBMetadataProto_MigrationStatus;
use components_history_s1::proto_database::{
    DestroyCallback, GetCallback, InitStatusCallback, KeyFilter, KeyIteratorAction,
    KeyIteratorController, LoadCallback, LoadKeysAndEntriesCallback, LoadKeysCallback,
    UpdateCallback,
};
use components_leveldb_proto_s1::leveldb::{Options, ReadOptions};
use components_leveldb_proto_s1::leveldb_database::{
    DbContext, KeyValueMap, KeyValueVector, KeyVector, SharedLevelDb,
};
use components_leveldb_proto_s1::proto_leveldb_wrapper::ProtoLevelDbWrapper;
use components_leveldb_proto_s1::unique_proto_database::UniqueProtoDatabase;
use components_leveldb_proto_s2::shared_proto_database::SharedProtoDatabase;
use components_leveldb_proto_s2::shared_proto_database_client::ObsoleteClientsCleaner;
use components_trusted_vault_s2::shared_proto_database_client_list::{
    ProtoDbType, OBSOLETE_SHARED_PROTO_DB_TYPE_CLIENTS,
};

/// `SharedDBMetadataProto::MIGRATION_NOT_ATTEMPTED`, the default migration
/// status of a client.
const MIGRATION_NOT_ATTEMPTED: SharedDBMetadataProto_MigrationStatus =
    SharedDBMetadataProto_MigrationStatus::MIGRATION_NOT_ATTEMPTED;

macro_rules! key_newtype {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(Vec<u8>);

        impl $name {
            /// Makes the key from its bytes.
            pub fn new(value: Vec<u8>) -> Self {
                Self(value)
            }

            /// The bytes of the key.
            pub fn value(&self) -> &[u8] {
                &self.0
            }

            /// Takes the bytes of the key.
            pub fn into_value(self) -> Vec<u8> {
                self.0
            }
        }
    };
}

key_newtype!(
    /// `KeyPrefix`: the prefix of a client, which is not visible to the client.
    KeyPrefix
);
key_newtype!(
    /// `LogicalKey`: a key as the client sees it.
    LogicalKey
);
key_newtype!(
    /// `PhysicalKey`: a key as it is stored in the shared LevelDB.
    PhysicalKey
);

thread_local! {
    /// `g_obsolete_client_list_for_testing`. The list is per thread, since the
    /// tests run on several threads. `None` is the default list.
    static OBSOLETE_CLIENT_LIST_FOR_TESTING: RefCell<Option<Vec<ProtoDbType>>> =
        const { RefCell::new(None) };
}

/// `MakePhysicalKey`: the prefix followed by the logical key.
fn make_physical_key(prefix: &KeyPrefix, key: &[u8]) -> PhysicalKey {
    let mut bytes = Vec::with_capacity(prefix.value().len() + key.len());
    bytes.extend_from_slice(prefix.value());
    bytes.extend_from_slice(key);
    PhysicalKey::new(bytes)
}

/// A filter that accepts every key: `base::BindRepeating([](const std::string&
/// key) { return true; })`.
fn accept_all() -> KeyFilter {
    Rc::new(|_key: &[u8]| true)
}

/// `ObsoleteClientsDbHolder`: holds the db wrapper alive and runs the callback
/// when the last reference is dropped. Each removal keeps a reference until it
/// has returned.
struct ObsoleteClientsDbHolder {
    /// `success_`: false once one removal has failed.
    success: Cell<bool>,
    /// `owned_db_wrapper_`.
    owned_db_wrapper: ProtoLevelDbWrapper,
    /// `callback_`. Taken when the holder is dropped.
    callback: Option<UpdateCallback>,
}

impl ObsoleteClientsDbHolder {
    /// `set_success(success)`: `success_ &= success`.
    fn set_success(&self, success: bool) {
        self.success.set(self.success.get() && success);
    }
}

impl Drop for ObsoleteClientsDbHolder {
    /// `~ObsoleteClientsDbHolder`: runs the callback with the combined result.
    fn drop(&mut self) {
        if let Some(callback) = self.callback.take() {
            callback(self.success.get());
        }
    }
}

/// `SharedProtoDatabaseClient`. Each method changes the keys of the call, so
/// that they are under the prefix of this client, and then calls the
/// [`UniqueProtoDatabase`] that does the work.
///
/// Create it on the queue of the shared database. It is not `Send`.
pub struct SharedProtoDatabaseClient {
    /// The part of `UniqueProtoDatabase` that the C++ class inherits.
    inner: UniqueProtoDatabase,
    /// `prefix_`, and `client_db_id()`, which is the same text.
    prefix: KeyPrefix,
    client_db_id: String,
    /// `migration_status_`.
    migration_status: SharedDBMetadataProto_MigrationStatus,
    /// `parent_db_`: the shared database that owns the data of this client.
    parent_db: Rc<SharedProtoDatabase>,
}

impl SharedProtoDatabaseClient {
    /// The constructor of `SharedProtoDatabaseClient(db_wrapper, db_type,
    /// parent_db)`. `context` is the environment of the database, as in
    /// [`UniqueProtoDatabase::with_wrapper`].
    pub fn new(
        db_wrapper: ProtoLevelDbWrapper,
        db_type: ProtoDbType,
        parent_db: Rc<SharedProtoDatabase>,
        context: DbContext,
    ) -> Self {
        let client_db_id = Self::prefix_text(db_type);
        Self {
            inner: UniqueProtoDatabase::with_wrapper(db_wrapper, context),
            prefix: KeyPrefix::new(client_db_id.as_bytes().to_vec()),
            client_db_id,
            migration_status: MIGRATION_NOT_ATTEMPTED,
            parent_db,
        }
    }

    /// The text of `PrefixForDatabase`: `"%d_"` of the database type.
    fn prefix_text(db_type: ProtoDbType) -> String {
        format!("{}_", db_type as i32)
    }

    /// `PrefixForDatabase(db_type)`.
    pub fn prefix_for_database(db_type: ProtoDbType) -> KeyPrefix {
        KeyPrefix::new(Self::prefix_text(db_type).into_bytes())
    }

    /// `HasPrefix(key, prefix)`: whether the key starts with the prefix.
    pub fn has_prefix(key: &PhysicalKey, prefix: &KeyPrefix) -> bool {
        key.value().starts_with(prefix.value())
    }

    /// `StripPrefix(key, prefix)`: the key without the prefix, or `None` when
    /// the key does not have the prefix.
    pub fn strip_prefix(key: &PhysicalKey, prefix: &KeyPrefix) -> Option<LogicalKey> {
        key.value()
            .strip_prefix(prefix.value())
            .map(|rest| LogicalKey::new(rest.to_vec()))
    }

    /// `PrefixStrings(strings, prefix)`: each string becomes its physical key.
    pub fn prefix_strings(strings: KeyVector, prefix: &KeyPrefix) -> KeyVector {
        strings
            .into_iter()
            .map(|key| make_physical_key(prefix, &key).into_value())
            .collect()
    }

    /// `KeyFilterStripPrefix(key_filter, prefix, key)`. A null filter accepts
    /// every key. Otherwise the key must have the prefix, and the filter sees
    /// the key without it.
    pub fn key_filter_strip_prefix(
        key_filter: &Option<KeyFilter>,
        prefix: &KeyPrefix,
        key: &PhysicalKey,
    ) -> bool {
        let Some(key_filter) = key_filter else {
            return true;
        };
        match Self::strip_prefix(key, prefix) {
            Some(stripped) => key_filter(stripped.value()),
            None => false,
        }
    }

    /// `KeyStringFilterStripPrefix`: [`Self::key_filter_strip_prefix`] for a key
    /// given as bytes.
    pub fn key_string_filter_strip_prefix(
        key_filter: &Option<KeyFilter>,
        prefix: &KeyPrefix,
        key: &[u8],
    ) -> bool {
        Self::key_filter_strip_prefix(key_filter, prefix, &PhysicalKey::new(key.to_vec()))
    }

    /// `KeyIteratorControllerStripPrefix(controller, prefix, key)`. A key
    /// without the prefix skips and stops the scan.
    pub fn key_iterator_controller_strip_prefix(
        controller: &KeyIteratorController,
        prefix: &KeyPrefix,
        key: &PhysicalKey,
    ) -> KeyIteratorAction {
        match Self::strip_prefix(key, prefix) {
            Some(stripped) => controller(stripped.value()),
            None => KeyIteratorAction::SkipAndStop,
        }
    }

    /// `KeyStringIteratorControllerStripPrefix`: [`Self::key_iterator_controller_strip_prefix`]
    /// for a key given as bytes.
    pub fn key_string_iterator_controller_strip_prefix(
        controller: &KeyIteratorController,
        prefix: &KeyPrefix,
        key: &[u8],
    ) -> KeyIteratorAction {
        Self::key_iterator_controller_strip_prefix(
            controller,
            prefix,
            &PhysicalKey::new(key.to_vec()),
        )
    }

    /// `GetSharedDatabaseInitStatusAsync(client_db_id, shared_db, callback)`.
    /// `calling_queue` is the queue of the caller, which gets `callback`. The C++
    /// uses the current sequence for that.
    pub fn get_shared_database_init_status_async(
        client_db_id: &str,
        shared_db: &Rc<SharedProtoDatabase>,
        callback: InitStatusCallback,
        calling_queue: TaskQueue,
    ) {
        shared_db.get_database_init_status_async(client_db_id, callback, calling_queue);
    }

    /// `UpdateClientMetadataAsync(shared_db, client_db_id, migration_status,
    /// callback)`.
    pub fn update_client_metadata_async(
        shared_db: &Rc<SharedProtoDatabase>,
        client_db_id: &str,
        migration_status: SharedDBMetadataProto_MigrationStatus,
        callback: UpdateCallback,
    ) {
        shared_db.update_client_metadata_async(client_db_id, migration_status, callback);
    }

    /// `DestroyObsoleteSharedProtoDatabaseClients(db_wrapper, callback)`.
    ///
    /// Removes the data of every client in the obsolete list, under each of its
    /// prefixes. `callback` runs once all the removals are done, with `false` if
    /// one of them failed. The list is the one that
    /// [`Self::set_obsolete_client_list_for_testing`] set, or the default list.
    pub fn destroy_obsolete_shared_proto_database_clients(
        db_wrapper: ProtoLevelDbWrapper,
        callback: UpdateCallback,
    ) {
        let list = OBSOLETE_CLIENT_LIST_FOR_TESTING
            .with(|list| list.borrow().clone())
            .unwrap_or_else(|| OBSOLETE_SHARED_PROTO_DB_TYPE_CLIENTS.to_vec());
        let holder = Rc::new(ObsoleteClientsDbHolder {
            success: Cell::new(true),
            owned_db_wrapper: db_wrapper,
            callback: Some(callback),
        });
        for db_type in list {
            // The callback keeps the holder alive until the removal is done.
            let holder_ref = Rc::clone(&holder);
            let callback_wrapper: UpdateCallback =
                Box::new(move |success: bool| holder_ref.set_success(success));
            // Remove all type prefixes for the client. Cleanup of the namespaces
            // of clients is not supported: this assumes the prefix contains the
            // client namespace at the beginning.
            holder.owned_db_wrapper.remove_keys(
                Some(accept_all()),
                Self::prefix_for_database(db_type).value(),
                callback_wrapper,
            );
        }
    }

    /// `SetObsoleteClientListForTesting(list)`. The C++ list ends with `LAST`,
    /// which is not in the Rust enum, so the slice has the entries only. `None`
    /// is the C++ `nullptr`, which selects the default list.
    pub fn set_obsolete_client_list_for_testing(list: Option<&[ProtoDbType]>) {
        OBSOLETE_CLIENT_LIST_FOR_TESTING
            .with(|stored| *stored.borrow_mut() = list.map(<[ProtoDbType]>::to_vec));
    }

    /// `Init(client_uma_name, callback)`.
    ///
    /// # Panics
    ///
    /// Always. The C++ `NOTREACHED()`: a client is never initialized on its
    /// own, it uses the database of its shared database.
    pub fn init(&self, _client_uma_name: &str, _callback: InitStatusCallback) {
        panic!("SharedProtoDatabaseClient::Init is not reached: the shared database initializes the client");
    }

    /// `InitWithDatabase(database, database_dir, options, destroy_on_corruption,
    /// callback)`.
    ///
    /// # Panics
    ///
    /// Always. The C++ `NOTREACHED()`.
    pub fn init_with_database(
        &self,
        _database: SharedLevelDb,
        _database_dir: &Path,
        _options: &Options,
        _destroy_on_corruption: bool,
        _callback: InitStatusCallback,
    ) {
        panic!("SharedProtoDatabaseClient::InitWithDatabase is not reached: the shared database initializes the client");
    }

    /// `UpdateEntries(entries_to_save, keys_to_remove, callback)`, with the
    /// keys under the prefix of this client.
    pub fn update_entries(
        &self,
        entries_to_save: KeyValueVector,
        keys_to_remove: KeyVector,
        callback: UpdateCallback,
    ) {
        self.inner.update_entries(
            Self::prefix_key_entry_vector(entries_to_save, &self.prefix),
            Self::prefix_strings(keys_to_remove, &self.prefix),
            callback,
        );
    }

    /// `UpdateEntriesWithRemoveFilter(entries_to_save, delete_key_filter,
    /// callback)`: the same as the version with a target prefix, with an empty
    /// target prefix.
    pub fn update_entries_with_remove_filter(
        &self,
        entries_to_save: KeyValueVector,
        delete_key_filter: Option<KeyFilter>,
        callback: UpdateCallback,
    ) {
        self.update_entries_with_remove_filter_and_target_prefix(
            entries_to_save,
            delete_key_filter,
            &[],
            callback,
        );
    }

    /// `UpdateEntriesWithRemoveFilter(entries_to_save, delete_key_filter,
    /// target_prefix, callback)`. The filter sees the logical keys, and only the
    /// keys under `target_prefix` are removed.
    pub fn update_entries_with_remove_filter_and_target_prefix(
        &self,
        entries_to_save: KeyValueVector,
        delete_key_filter: Option<KeyFilter>,
        target_prefix: &[u8],
        callback: UpdateCallback,
    ) {
        let prefix = self.prefix.clone();
        self.inner.update_entries_with_remove_filter_and_prefix(
            Self::prefix_key_entry_vector(entries_to_save, &self.prefix),
            Some(Rc::new(move |key: &[u8]| {
                Self::key_string_filter_strip_prefix(&delete_key_filter, &prefix, key)
            })),
            make_physical_key(&self.prefix, target_prefix).value(),
            callback,
        );
    }

    /// `LoadEntries(callback)`.
    pub fn load_entries(&self, callback: LoadCallback) {
        self.load_entries_with_filter(None, callback);
    }

    /// `LoadEntriesWithFilter(filter, callback)`.
    pub fn load_entries_with_filter(&self, filter: Option<KeyFilter>, callback: LoadCallback) {
        self.load_entries_with_filter_and_options(filter, ReadOptions::default(), &[], callback);
    }

    /// `LoadEntriesWithFilter(filter, options, target_prefix, callback)`.
    pub fn load_entries_with_filter_and_options(
        &self,
        filter: Option<KeyFilter>,
        options: ReadOptions,
        target_prefix: &[u8],
        callback: LoadCallback,
    ) {
        let prefix = self.prefix.clone();
        self.inner.load_entries_with_filter_and_options(
            Some(Rc::new(move |key: &[u8]| {
                Self::key_string_filter_strip_prefix(&filter, &prefix, key)
            })),
            options,
            make_physical_key(&self.prefix, target_prefix).value(),
            callback,
        );
    }

    /// `LoadKeys(callback)`.
    pub fn load_keys(&self, callback: LoadKeysCallback) {
        self.load_keys_with_target_prefix(&[], callback);
    }

    /// `LoadKeys(target_prefix, callback)`. The keys are returned without the
    /// prefix of this client.
    pub fn load_keys_with_target_prefix(&self, target_prefix: &[u8], callback: LoadKeysCallback) {
        self.inner.load_keys_with_prefix(
            make_physical_key(&self.prefix, target_prefix).value(),
            Self::strip_prefix_load_keys_callback(callback, self.prefix.clone()),
        );
    }

    /// `LoadKeysAndEntries(callback)`.
    pub fn load_keys_and_entries(&self, callback: LoadKeysAndEntriesCallback) {
        self.load_keys_and_entries_with_filter(None, callback);
    }

    /// `LoadKeysAndEntriesWithFilter(filter, callback)`.
    pub fn load_keys_and_entries_with_filter(
        &self,
        filter: Option<KeyFilter>,
        callback: LoadKeysAndEntriesCallback,
    ) {
        self.load_keys_and_entries_with_filter_and_options(
            filter,
            ReadOptions::default(),
            &[],
            callback,
        );
    }

    /// `LoadKeysAndEntriesWithFilter(filter, options, target_prefix, callback)`.
    pub fn load_keys_and_entries_with_filter_and_options(
        &self,
        filter: Option<KeyFilter>,
        options: ReadOptions,
        target_prefix: &[u8],
        callback: LoadKeysAndEntriesCallback,
    ) {
        let prefix = self.prefix.clone();
        self.inner.load_keys_and_entries_with_filter_and_options(
            Some(Rc::new(move |key: &[u8]| {
                Self::key_string_filter_strip_prefix(&filter, &prefix, key)
            })),
            options,
            make_physical_key(&self.prefix, target_prefix).value(),
            Self::strip_prefix_load_keys_and_entries_callback(callback, self.prefix.clone()),
        );
    }

    /// `LoadKeysAndEntriesInRange(start, end, callback)`.
    pub fn load_keys_and_entries_in_range(
        &self,
        start: &[u8],
        end: &[u8],
        callback: LoadKeysAndEntriesCallback,
    ) {
        self.inner.load_keys_and_entries_in_range(
            make_physical_key(&self.prefix, start).value(),
            make_physical_key(&self.prefix, end).value(),
            Self::strip_prefix_load_keys_and_entries_callback(callback, self.prefix.clone()),
        );
    }

    /// `LoadKeysAndEntriesWhile(start, controller, callback)`.
    pub fn load_keys_and_entries_while(
        &self,
        start: &[u8],
        controller: KeyIteratorController,
        callback: LoadKeysAndEntriesCallback,
    ) {
        let prefix = self.prefix.clone();
        self.inner.load_keys_and_entries_while(
            make_physical_key(&self.prefix, start).value(),
            Rc::new(move |key: &[u8]| {
                Self::key_string_iterator_controller_strip_prefix(&controller, &prefix, key)
            }),
            Self::strip_prefix_load_keys_and_entries_callback(callback, self.prefix.clone()),
        );
    }

    /// `GetEntry(key, callback)`.
    pub fn get_entry(&self, key: &[u8], callback: GetCallback) {
        self.inner
            .get_entry(make_physical_key(&self.prefix, key).value(), callback);
    }

    /// `Destroy(callback)`: removes every key of this client.
    pub fn destroy(&self, callback: DestroyCallback) {
        self.update_entries_with_remove_filter(KeyValueVector::new(), Some(accept_all()), callback);
    }

    /// `client_db_id()`: the prefix of this client as text.
    pub fn client_db_id(&self) -> &str {
        &self.client_db_id
    }

    /// `set_migration_status(migration_status)`.
    pub fn set_migration_status(
        &mut self,
        migration_status: SharedDBMetadataProto_MigrationStatus,
    ) {
        self.migration_status = migration_status;
    }

    /// `migration_status()`.
    pub fn migration_status(&self) -> SharedDBMetadataProto_MigrationStatus {
        self.migration_status
    }

    /// The shared database that owns the data of this client.
    pub fn parent_db(&self) -> &Rc<SharedProtoDatabase> {
        &self.parent_db
    }

    /// `UpdateClientInitMetadata(migration_status)`: sets the status, then tells
    /// the shared database, which records it for this client. The callback of
    /// that update does nothing, as in C++.
    pub fn update_client_init_metadata(
        &mut self,
        migration_status: SharedDBMetadataProto_MigrationStatus,
    ) {
        self.migration_status = migration_status;
        Self::update_client_metadata_async(
            &self.parent_db,
            &self.client_db_id,
            self.migration_status,
            Box::new(|_success: bool| {}),
        );
    }

    /// `StripPrefixLoadKeysCallback`: strips the prefix from each key, and
    /// leaves out the keys without it.
    fn strip_prefix_load_keys_callback(
        callback: LoadKeysCallback,
        prefix: KeyPrefix,
    ) -> LoadKeysCallback {
        Box::new(move |success: bool, keys: Option<KeyVector>| {
            let stripped = keys.map(|keys| {
                keys.into_iter()
                    .filter_map(|key| {
                        Self::strip_prefix(&PhysicalKey::new(key), &prefix)
                            .map(LogicalKey::into_value)
                    })
                    .collect::<KeyVector>()
            });
            callback(success, stripped);
        })
    }

    /// `StripPrefixLoadKeysAndEntriesCallback`: strips the prefix from each
    /// key, and leaves out the entries without it.
    fn strip_prefix_load_keys_and_entries_callback(
        callback: LoadKeysAndEntriesCallback,
        prefix: KeyPrefix,
    ) -> LoadKeysAndEntriesCallback {
        Box::new(move |success: bool, keys_entries: Option<KeyValueMap>| {
            let stripped = keys_entries.map(|keys_entries| {
                let mut stripped_map = KeyValueMap::new();
                for (key, value) in keys_entries {
                    if let Some(stripped_key) = Self::strip_prefix(&PhysicalKey::new(key), &prefix)
                    {
                        stripped_map
                            .entry(stripped_key.into_value())
                            .or_insert(value);
                    }
                }
                stripped_map
            });
            callback(success, stripped);
        })
    }

    /// `PrefixKeyEntryVector(kev, prefix)`: each key becomes its physical key.
    fn prefix_key_entry_vector(kev: KeyValueVector, prefix: &KeyPrefix) -> KeyValueVector {
        kev.into_iter()
            .map(|(key, value)| (make_physical_key(prefix, &key).into_value(), value))
            .collect()
    }
}

/// The removal of the obsolete clients, for the [`SharedProtoDatabase`] of
/// `components-leveldb-proto-s2`, which calls it when it removes the data of the
/// obsolete clients.
#[derive(Debug, Default)]
pub struct SharedClientsCleaner;

impl ObsoleteClientsCleaner for SharedClientsCleaner {
    fn destroy_obsolete_shared_proto_database_clients(
        &self,
        db_wrapper: ProtoLevelDbWrapper,
        done: UpdateCallback,
    ) {
        SharedProtoDatabaseClient::destroy_obsolete_shared_proto_database_clients(db_wrapper, done);
    }
}

#[cfg(test)]
mod tests;
