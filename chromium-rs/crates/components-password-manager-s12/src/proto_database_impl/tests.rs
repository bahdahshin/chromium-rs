// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`ProtoDatabaseImpl`], ported from
//! `components/leveldb_proto/internal/proto_database_impl_unittest.cc`.
//!
//! The C++ fixture uses a real shared database, which the migration logic
//! reads and writes, and real temporary directories. Here the unique and the
//! shared database are both in one in-memory environment, [`MemoryEnv`], and
//! the directories are paths in that environment. The shared database is a
//! [`SharedStore`] that the [`SharedHandle`] of each test gives out, as the
//! C++ `SharedProtoDatabase` objects of one directory do. The C++ `TYPED_TEST`
//! cases run once with [`TestProto`] and once with [`ClientStruct`].

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_proto::components::leveldb_proto::internal::proto::shared_db_metadata::SharedDBMetadataProto_MigrationStatus as MigrationStatus;
use chromium_proto::wire::{self, Message};
use components_history_s1::proto_database::{
    create_simple_options, DestroyCallback, GetCallback, InitStatus, KeyFilter,
    KeyIteratorController, LoadCallback, LoadKeysAndEntriesCallback, LoadKeysCallback,
    ProtoDatabase, SimpleOptions, UpdateCallback,
};
use components_leveldb_proto_s1::leveldb::{
    Db as LevelDbHandle, DbEnv, MemoryEnv, Options, ReadOptions, Status,
};
use components_leveldb_proto_s1::leveldb_database::{DbContext, KeyValueVector, KeyVector};
use components_leveldb_proto_s1::unique_proto_database::UniqueProtoDatabase;
use components_leveldb_proto_s3::proto_database_selector::{
    Client, GetClientCallback, GetDbInstanceCallback, ProtoDatabaseSelector, SelectedDatabase,
    SharedClient, SharedDatabase, SharedDatabaseProvider,
};
use components_trusted_vault_s2::shared_proto_database_client_list::{
    ProtoDbType, PROTO_DB_SHARED_MIGRATION,
};

use crate::proto_database_impl::{ProtoConvert, ProtoDatabaseImpl};

const CLIENT_NAME: &str = "client";
const UNIQUE_DIR: &str = "/profile/unique";
const SHARED_DIR: &str = "/profile/shared";

/// `leveldb_proto::TestProto` of `components/leveldb_proto/testing/proto/test_db.proto`.
///
/// The generated code of `chromium-proto` has no such message, so it is
/// written here. Its fields are `optional string id = 1` and `optional string
/// data = 2`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TestProto {
    id: Option<String>,
    data: Option<String>,
    unknown_fields: Vec<u8>,
}

impl TestProto {
    fn id(&self) -> &str {
        self.id.as_deref().unwrap_or("")
    }

    fn data(&self) -> &str {
        self.data.as_deref().unwrap_or("")
    }

    fn set_id(&mut self, id: String) {
        self.id = Some(id);
    }

    fn set_data(&mut self, data: String) {
        self.data = Some(data);
    }
}

impl Message for TestProto {
    fn merge_field(
        &mut self,
        number: u32,
        wire_type: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => {
                wire::get_opt::<wire::Str>(&mut self.id, 1, wire_type, r, &mut self.unknown_fields)
            }
            2 => wire::get_opt::<wire::Str>(
                &mut self.data,
                2,
                wire_type,
                r,
                &mut self.unknown_fields,
            ),
            _ => Ok(false),
        }
    }

    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }

    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Str>(w, 1, &self.id);
        wire::put_opt::<wire::Str>(w, 2, &self.data);
        w.extend_from_slice(&self.unknown_fields);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: OnceLock<TestProto> = OnceLock::new();
        DEFAULT.get_or_init(TestProto::default)
    }
}

/// `ClientStruct` of the C++ test: a client type that is not a proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClientStruct {
    id: String,
    data: String,
}

impl ProtoConvert<TestProto> for ClientStruct {
    fn to_proto(&self) -> TestProto {
        let mut proto = TestProto::default();
        proto.set_id(self.id.clone());
        proto.set_data(self.data.clone());
        proto
    }

    fn from_proto(proto: &TestProto) -> Self {
        Self {
            id: proto.id().to_string(),
            data: proto.data().to_string(),
        }
    }
}

/// The two client types of the typed tests, with `CreateData` and the
/// accessors of the C++ test.
pub trait TestData: ProtoConvert<TestProto> + 'static {
    /// `CreateData(key, key, &data)`: the id is `key` twice, the data is `key`
    /// three times.
    fn create(key: &str) -> Self;
    fn id(&self) -> String;
    fn data(&self) -> String;
}

impl TestData for TestProto {
    fn create(key: &str) -> Self {
        let mut proto = TestProto::default();
        proto.set_id(format!("{key}{key}"));
        proto.set_data(format!("{key}{key}{key}"));
        proto
    }

    fn id(&self) -> String {
        TestProto::id(self).to_string()
    }

    fn data(&self) -> String {
        TestProto::data(self).to_string()
    }
}

impl TestData for ClientStruct {
    fn create(key: &str) -> Self {
        Self {
            id: format!("{key}{key}"),
            data: format!("{key}{key}{key}"),
        }
    }

    fn id(&self) -> String {
        self.id.clone()
    }

    fn data(&self) -> String {
        self.data.clone()
    }
}

/// A `DbEnv` whose [`MemoryEnv`] can be made to fail to open a database with
/// an IO error. That is what `Enums::kError` stands for in the C++ tests.
#[derive(Default)]
struct TestEnv {
    mem: MemoryEnv,
    fail_open: Cell<bool>,
}

impl DbEnv for TestEnv {
    fn open(&self, path: &Path, options: &Options) -> Result<Box<dyn LevelDbHandle>, Status> {
        if self.fail_open.get() {
            return Err(Status::io_error("injected IO error"));
        }
        DbEnv::open(&self.mem, path, options)
    }

    fn destroy(&self, path: &Path, options: &Options) -> Status {
        DbEnv::destroy(&self.mem, path, options)
    }
}

/// The data of the shared database: its one client's entries, and the
/// migration status in the shared database's metadata.
struct SharedStore {
    storage: Rc<RefCell<UniqueProtoDatabase>>,
    migration: Cell<MigrationStatus>,
}

/// One `SharedProtoDatabase` object over a [`SharedStore`]. When `no_client`
/// is set, it gives no client, with that status, as the C++ `Init` of the
/// test subclass does.
#[derive(Clone)]
struct SharedHandle {
    store: Rc<SharedStore>,
    no_client: Option<InitStatus>,
}

impl SharedDatabase for SharedHandle {
    fn get_client_async(
        &self,
        _db_type: ProtoDbType,
        _use_shared_db: bool,
        callback: GetClientCallback,
    ) {
        match self.no_client {
            Some(status) => callback(None, status),
            None => {
                let client: Client = Rc::new(FakeClient {
                    store: Rc::clone(&self.store),
                });
                callback(Some(client), InitStatus::Ok);
            }
        }
    }
}

/// `TestProtoDatabaseProvider` and `TestSharedProtoDatabaseProvider`: gives
/// the shared database on the queue of the caller.
struct FakeProvider(SharedHandle);

impl SharedDatabaseProvider for FakeProvider {
    fn get_db_instance(&self, callback: GetDbInstanceCallback, callback_queue: TaskQueue) {
        let db: Rc<dyn SharedDatabase> = Rc::new(self.0.clone());
        callback_queue.post(move || callback(Some(db)));
    }
}

/// The client of the shared database. It stores its entries in the shared
/// store, and its migration status is the store's.
struct FakeClient {
    store: Rc<SharedStore>,
}

impl SelectedDatabase for FakeClient {
    fn update_entries(
        &self,
        entries_to_save: KeyValueVector,
        keys_to_remove: KeyVector,
        callback: UpdateCallback,
    ) {
        SelectedDatabase::update_entries(
            &*self.store.storage,
            entries_to_save,
            keys_to_remove,
            callback,
        );
    }

    fn update_entries_with_remove_filter(
        &self,
        entries_to_save: KeyValueVector,
        delete_key_filter: Option<KeyFilter>,
        callback: UpdateCallback,
    ) {
        SelectedDatabase::update_entries_with_remove_filter(
            &*self.store.storage,
            entries_to_save,
            delete_key_filter,
            callback,
        );
    }

    fn load_entries(&self, callback: LoadCallback) {
        SelectedDatabase::load_entries(&*self.store.storage, callback);
    }

    fn load_entries_with_filter(
        &self,
        key_filter: Option<KeyFilter>,
        options: ReadOptions,
        target_prefix: &[u8],
        callback: LoadCallback,
    ) {
        SelectedDatabase::load_entries_with_filter(
            &*self.store.storage,
            key_filter,
            options,
            target_prefix,
            callback,
        );
    }

    fn load_keys_and_entries(&self, callback: LoadKeysAndEntriesCallback) {
        SelectedDatabase::load_keys_and_entries(&*self.store.storage, callback);
    }

    fn load_keys_and_entries_with_filter(
        &self,
        filter: Option<KeyFilter>,
        options: ReadOptions,
        target_prefix: &[u8],
        callback: LoadKeysAndEntriesCallback,
    ) {
        SelectedDatabase::load_keys_and_entries_with_filter(
            &*self.store.storage,
            filter,
            options,
            target_prefix,
            callback,
        );
    }

    fn load_keys_and_entries_in_range(
        &self,
        start: &[u8],
        end: &[u8],
        callback: LoadKeysAndEntriesCallback,
    ) {
        SelectedDatabase::load_keys_and_entries_in_range(
            &*self.store.storage,
            start,
            end,
            callback,
        );
    }

    fn load_keys_and_entries_while(
        &self,
        start: &[u8],
        controller: KeyIteratorController,
        callback: LoadKeysAndEntriesCallback,
    ) {
        SelectedDatabase::load_keys_and_entries_while(
            &*self.store.storage,
            start,
            controller,
            callback,
        );
    }

    fn load_keys(&self, callback: LoadKeysCallback) {
        SelectedDatabase::load_keys(&*self.store.storage, callback);
    }

    fn get_entry(&self, key: &[u8], callback: GetCallback) {
        SelectedDatabase::get_entry(&*self.store.storage, key, callback);
    }

    fn destroy(&self, callback: DestroyCallback) {
        SelectedDatabase::destroy(&*self.store.storage, callback);
    }

    fn remove_keys_for_testing(
        &self,
        key_filter: Option<KeyFilter>,
        target_prefix: &[u8],
        callback: UpdateCallback,
    ) {
        SelectedDatabase::remove_keys_for_testing(
            &*self.store.storage,
            key_filter,
            target_prefix,
            callback,
        );
    }
}

impl SharedClient for FakeClient {
    fn migration_status(&self) -> MigrationStatus {
        self.store.migration.get()
    }

    fn update_client_init_metadata(&self, migration_status: MigrationStatus) {
        self.store.migration.set(migration_status);
    }
}

type Impl<T> = ProtoDatabaseImpl<TestProto, T>;

/// What a load of keys and entries gives: the success flag and the entries.
type Loaded<T> = Option<(bool, Option<BTreeMap<Vec<u8>, T>>)>;

/// The fixture of `ProtoDatabaseImplTest`.
struct Fixture {
    queue: TaskQueue,
    env: Rc<TestEnv>,
    context: DbContext,
    store: Rc<SharedStore>,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let env = Rc::new(TestEnv::default());
        let context = DbContext {
            env: env.clone(),
            features: FeatureList::default(),
        };
        let storage = Rc::new(RefCell::new(UniqueProtoDatabase::with_directory(
            PathBuf::from(SHARED_DIR),
            Options::from(create_simple_options(false)),
            queue.clone(),
            context.clone(),
        )));
        storage.borrow_mut().init(CLIENT_NAME, Box::new(|_| {}));
        queue.run_until_idle();
        let store = Rc::new(SharedStore {
            storage,
            migration: Cell::new(MigrationStatus::MIGRATION_NOT_ATTEMPTED),
        });
        Self {
            queue,
            env,
            context,
            store,
        }
    }

    /// Runs the tasks that are waiting, as the C++ `RunLoop` waits do.
    fn settle(&self) {
        self.queue.run_until_idle();
    }

    /// A provider whose shared database gives no client, with `no_client`, or
    /// a client when `no_client` is `None`.
    fn provider(&self, no_client: Option<InitStatus>) -> FakeProvider {
        FakeProvider(SharedHandle {
            store: Rc::clone(&self.store),
            no_client,
        })
    }

    fn migration_status(&self) -> MigrationStatus {
        self.store.migration.get()
    }

    /// `UpdateClientMetadata`.
    fn update_client_metadata(&self, migration_status: MigrationStatus) {
        self.store.migration.set(migration_status);
    }

    /// `CreateDBImpl`.
    fn create_db_impl<T: TestData>(&self, dir: &str, provider: FakeProvider) -> Impl<T> {
        ProtoDatabaseImpl::new_with_shared(
            ProtoDbType::TestDatabase1,
            Path::new(dir),
            self.queue.clone(),
            Box::new(provider),
            self.context.clone(),
        )
    }

    /// `InitDBImplAndWait`: `InitInternal` with `CreateSimpleOptions()`, which
    /// bypasses the check of the feature list.
    fn init_db_impl<T: TestData>(&self, db: &Impl<T>, use_shared_db: bool, expect: InitStatus) {
        let status = Rc::new(Cell::new(None));
        let status_for_callback = Rc::clone(&status);
        db.init_internal(
            CLIENT_NAME,
            &Options::from(create_simple_options(false)),
            use_shared_db,
            Box::new(move |s| status_for_callback.set(Some(s))),
        );
        self.settle();
        assert_eq!(status.get(), Some(expect));
    }

    /// `AddDataToDBImpl`: each entry's key fills in the fields of `T`.
    fn add_data_to_db_impl<T: TestData>(&self, db: &mut Impl<T>, keys: &[&str]) {
        let entries: Vec<(Vec<u8>, T)> = keys
            .iter()
            .map(|key| (key.as_bytes().to_vec(), T::create(key)))
            .collect();
        let success = Rc::new(Cell::new(None));
        let success_for_callback = Rc::clone(&success);
        db.update_entries(
            entries,
            Vec::new(),
            Box::new(move |ok| success_for_callback.set(Some(ok))),
        );
        self.settle();
        assert_eq!(success.get(), Some(true));
    }

    /// `VerifyDataInDBImpl`: the database holds exactly the entries `keys`.
    fn verify_data_in_db_impl<T: TestData>(&self, db: &mut Impl<T>, keys: &[&str]) {
        let loaded: Rc<RefCell<Loaded<T>>> = Rc::new(RefCell::new(None));
        let loaded_for_callback = Rc::clone(&loaded);
        db.load_keys_and_entries(Box::new(move |ok, entries| {
            *loaded_for_callback.borrow_mut() = Some((ok, entries));
        }));
        self.settle();
        let loaded = loaded.borrow_mut().take();
        let Some((ok, Some(entries))) = loaded else {
            panic!("the load did not return entries");
        };
        assert!(ok);
        assert_eq!(keys.len(), entries.len());
        for key in keys {
            let entry = entries.get(key.as_bytes());
            let Some(entry) = entry else {
                panic!("the key {key} is missing");
            };
            // CreateData above uses double key as id and triple key as data.
            assert_eq!(format!("{key}{key}"), entry.id());
            assert_eq!(format!("{key}{key}{key}"), entry.data());
        }
    }

    /// `CallOnGetSharedDBClientAndWait`: runs the selector on a unique database
    /// with status `unique_status`, which is `Ok` for a database that exists,
    /// `InvalidOperation` for one that does not, and `Error` for one that fails
    /// to open. The shared client is given with `shared_migration` when it is
    /// `Some`, and otherwise the shared database gives `shared_status`.
    fn call_on_get_shared_db_client_and_wait(
        &self,
        unique_status: InitStatus,
        use_shared_db: bool,
        shared_migration: Option<MigrationStatus>,
        shared_status: InitStatus,
        expect: InitStatus,
    ) {
        self.env.fail_open.set(unique_status == InitStatus::Error);
        if unique_status == InitStatus::Ok {
            let mut options = Options::from(create_simple_options(false));
            options.create_if_missing = true;
            let db = DbEnv::open(&*self.env, Path::new(UNIQUE_DIR), &options);
            assert!(db.is_ok());
        }
        let mut options = Options::from(create_simple_options(false));
        options.create_if_missing = unique_status != InitStatus::InvalidOperation;
        if let Some(migration) = shared_migration {
            self.update_client_metadata(migration);
        }
        let handle = SharedHandle {
            store: Rc::clone(&self.store),
            no_client: if shared_migration.is_some() {
                None
            } else {
                Some(shared_status)
            },
        };
        let selector = ProtoDatabaseSelector::new(
            ProtoDbType::TestDatabase1,
            self.queue.clone(),
            Some(Box::new(FakeProvider(handle))),
            self.context.clone(),
            Histograms::default(),
        );
        let status = Rc::new(Cell::new(None));
        let status_for_callback = Rc::clone(&status);
        selector.init_unique_or_shared(
            CLIENT_NAME,
            PathBuf::from(UNIQUE_DIR),
            &options,
            use_shared_db,
            self.queue.clone(),
            Box::new(move |s| status_for_callback.set(Some(s))),
        );
        self.settle();
        self.env.fail_open.set(false);
        assert_eq!(status.get(), Some(expect));
        if expect == InitStatus::Ok {
            assert!(selector.db_for_testing().is_some());
        }
    }
}

// Tests of the initialization with a shared database. Each one runs the
// selector on a unique database and a shared client that the test sets up.

fn fails_both_databases<T: TestData>() {
    let f = Fixture::new();
    let db = f.create_db_impl::<T>(UNIQUE_DIR, f.provider(Some(InitStatus::InvalidOperation)));
    f.init_db_impl(&db, true, InitStatus::Error);
}

#[test]
fn fails_both_databases_test_proto() {
    fails_both_databases::<TestProto>();
}

#[test]
fn fails_both_databases_client_struct() {
    fails_both_databases::<ClientStruct>();
}

fn fails_use_shared_no_shared_db() {
    let f = Fixture::new();
    // If a shared DB is requested, and it fails to open for any reason then we
    // return a failure.
    f.call_on_get_shared_db_client_and_wait(
        InitStatus::Ok,
        true,
        None,
        InitStatus::Error,
        InitStatus::Error,
    );
    f.call_on_get_shared_db_client_and_wait(
        InitStatus::Ok,
        true,
        None,
        InitStatus::InvalidOperation,
        InitStatus::Error,
    );
}

#[test]
fn fails_use_shared_no_shared_db_test_proto() {
    fails_use_shared_no_shared_db();
}

#[test]
fn fails_use_shared_no_shared_db_client_struct() {
    fails_use_shared_no_shared_db();
}

fn succeeds_with_shared_use_shared_unique_not_found() {
    let f = Fixture::new();
    // The unique DB does not exist, and a migration has not been attempted, so
    // the shared DB is returned and its migration status becomes migrated to
    // shared.
    f.call_on_get_shared_db_client_and_wait(
        InitStatus::InvalidOperation,
        true,
        Some(MigrationStatus::MIGRATION_NOT_ATTEMPTED),
        InitStatus::Ok,
        InitStatus::Ok,
    );
}

#[test]
fn succeeds_with_shared_use_shared_unique_not_found_test_proto() {
    succeeds_with_shared_use_shared_unique_not_found();
}

#[test]
fn succeeds_with_shared_use_shared_unique_not_found_client_struct() {
    succeeds_with_shared_use_shared_unique_not_found();
}

fn fails_use_shared_unique_had_io_error() {
    let f = Fixture::new();
    // The unique DB had an IO error and a migration has not been attempted, so
    // we throw an error, as the unique DB could contain data yet to be migrated.
    f.call_on_get_shared_db_client_and_wait(
        InitStatus::Error,
        true,
        Some(MigrationStatus::MIGRATION_NOT_ATTEMPTED),
        InitStatus::Ok,
        InitStatus::Error,
    );
}

#[test]
fn fails_use_shared_unique_had_io_error_test_proto() {
    fails_use_shared_unique_had_io_error();
}

#[test]
fn fails_use_shared_unique_had_io_error_client_struct() {
    fails_use_shared_unique_had_io_error();
}

fn succeeds_with_shared_use_shared_data_was_migrated_to_shared() {
    let f = Fixture::new();
    // If the data has been migrated to shared and the unique DB does not open,
    // we can return the shared DB safely.
    f.call_on_get_shared_db_client_and_wait(
        InitStatus::InvalidOperation,
        true,
        Some(MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL),
        InitStatus::Ok,
        InitStatus::Ok,
    );
    // The unique DB is marked to be deleted and it fails to open, we should
    // also return the shared DB without throwing an error.
    f.call_on_get_shared_db_client_and_wait(
        InitStatus::Error,
        true,
        Some(MigrationStatus::MIGRATE_TO_SHARED_UNIQUE_TO_BE_DELETED),
        InitStatus::Ok,
        InitStatus::Ok,
    );
}

#[test]
fn succeeds_with_shared_use_shared_data_was_migrated_to_shared_test_proto() {
    succeeds_with_shared_use_shared_data_was_migrated_to_shared();
}

#[test]
fn succeeds_with_shared_use_shared_data_was_migrated_to_shared_client_struct() {
    succeeds_with_shared_use_shared_data_was_migrated_to_shared();
}

fn succeeds_with_shared_use_shared_migrated_unique_was_deleted() {
    let f = Fixture::new();
    f.call_on_get_shared_db_client_and_wait(
        InitStatus::InvalidOperation,
        true,
        Some(MigrationStatus::MIGRATE_TO_UNIQUE_SUCCESSFUL),
        InitStatus::Ok,
        InitStatus::Ok,
    );
    // The shared DB still contains data that should be removed. We should still
    // clear it and return it.
    f.call_on_get_shared_db_client_and_wait(
        InitStatus::InvalidOperation,
        true,
        Some(MigrationStatus::MIGRATE_TO_UNIQUE_SHARED_TO_BE_DELETED),
        InitStatus::Ok,
        InitStatus::Ok,
    );
}

#[test]
fn succeeds_with_shared_use_shared_migrated_unique_was_deleted_test_proto() {
    succeeds_with_shared_use_shared_migrated_unique_was_deleted();
}

#[test]
fn succeeds_with_shared_use_shared_migrated_unique_was_deleted_client_struct() {
    succeeds_with_shared_use_shared_migrated_unique_was_deleted();
}

fn fails_use_shared_data_was_migrated_to_unique() {
    let f = Fixture::new();
    // The data has been migrated to unique and the unique DB fails, so we throw
    // an error, as the unique database may contain data.
    f.call_on_get_shared_db_client_and_wait(
        InitStatus::Error,
        true,
        Some(MigrationStatus::MIGRATE_TO_UNIQUE_SUCCESSFUL),
        InitStatus::Ok,
        InitStatus::Error,
    );
    // The shared DB still contains data, we should still throw an error.
    f.call_on_get_shared_db_client_and_wait(
        InitStatus::Error,
        true,
        Some(MigrationStatus::MIGRATE_TO_UNIQUE_SHARED_TO_BE_DELETED),
        InitStatus::Ok,
        InitStatus::Error,
    );
}

#[test]
fn fails_use_shared_data_was_migrated_to_unique_test_proto() {
    fails_use_shared_data_was_migrated_to_unique();
}

#[test]
fn fails_use_shared_data_was_migrated_to_unique_client_struct() {
    fails_use_shared_data_was_migrated_to_unique();
}

fn succeeds_with_shared_dont_use_shared_data_was_migrated_to_shared() {
    let f = Fixture::new();
    // If we request a unique DB, the unique DB fails to open for any reason and
    // the data has been migrated to the shared DB then we use the shared DB.
    f.call_on_get_shared_db_client_and_wait(
        InitStatus::InvalidOperation,
        false,
        Some(MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL),
        InitStatus::Ok,
        InitStatus::Ok,
    );
    // The unique database is marked to be deleted, we should still use the
    // shared DB.
    f.call_on_get_shared_db_client_and_wait(
        InitStatus::Error,
        true,
        Some(MigrationStatus::MIGRATE_TO_SHARED_UNIQUE_TO_BE_DELETED),
        InitStatus::Ok,
        InitStatus::Ok,
    );
}

#[test]
fn succeeds_with_shared_dont_use_shared_data_was_migrated_to_shared_test_proto() {
    succeeds_with_shared_dont_use_shared_data_was_migrated_to_shared();
}

#[test]
fn succeeds_with_shared_dont_use_shared_data_was_migrated_to_shared_client_struct() {
    succeeds_with_shared_dont_use_shared_data_was_migrated_to_shared();
}

fn succeeds_with_unique_dont_use_shared_shared_db_not_found() {
    let f = Fixture::new();
    // The shared DB client does not exist, so the unique DB is returned.
    f.call_on_get_shared_db_client_and_wait(
        InitStatus::Ok,
        false,
        None,
        InitStatus::InvalidOperation,
        InitStatus::Ok,
    );
}

#[test]
fn succeeds_with_unique_dont_use_shared_shared_db_not_found_test_proto() {
    succeeds_with_unique_dont_use_shared_shared_db_not_found();
}

#[test]
fn succeeds_with_unique_dont_use_shared_shared_db_not_found_client_struct() {
    succeeds_with_unique_dont_use_shared_shared_db_not_found();
}

fn fails_dont_use_shared_shared_db_failed() {
    let f = Fixture::new();
    // The shared DB had an IO error, so we don't return a database, as the
    // shared DB could contain data not yet migrated.
    f.call_on_get_shared_db_client_and_wait(
        InitStatus::Ok,
        false,
        None,
        InitStatus::Error,
        InitStatus::Error,
    );
}

#[test]
fn fails_dont_use_shared_shared_db_failed_test_proto() {
    fails_dont_use_shared_shared_db_failed();
}

#[test]
fn fails_dont_use_shared_shared_db_failed_client_struct() {
    fails_dont_use_shared_shared_db_failed();
}

fn fails_use_shared_no_shared_db_no_unique_db<T: TestData>() {
    let f = Fixture::new();
    let db = f.create_db_impl::<T>(UNIQUE_DIR, f.provider(Some(InitStatus::InvalidOperation)));
    f.init_db_impl(&db, true, InitStatus::Error);
}

#[test]
fn fails_use_shared_no_shared_db_no_unique_db_test_proto() {
    fails_use_shared_no_shared_db_no_unique_db::<TestProto>();
}

#[test]
fn fails_use_shared_no_shared_db_no_unique_db_client_struct() {
    fails_use_shared_no_shared_db_no_unique_db::<ClientStruct>();
}

// Migration tests. The C++ fixture runs the whole ProtoDatabaseImpl: the
// unique database is created by one impl, then the shared one or the other
// way round, and the migration status is checked after each step.

fn migration_empty_dbs_unique_to_shared<T: TestData>() {
    let f = Fixture::new();
    // First we create a unique DB so our second pass has a unique DB available.
    let unique_db_impl =
        f.create_db_impl::<T>(UNIQUE_DIR, f.provider(Some(InitStatus::InvalidOperation)));
    f.init_db_impl(&unique_db_impl, false, InitStatus::Ok);
    // Kill the DB impl so it doesn't have a lock on the DB anymore.
    drop(unique_db_impl);
    f.settle();

    let shared_db_impl = f.create_db_impl::<T>(UNIQUE_DIR, f.provider(None));
    f.init_db_impl(&shared_db_impl, true, InitStatus::Ok);
    assert_eq!(
        MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL,
        f.migration_status()
    );
}

#[test]
fn migration_empty_dbs_unique_to_shared_test_proto() {
    migration_empty_dbs_unique_to_shared::<TestProto>();
}

#[test]
fn migration_empty_dbs_unique_to_shared_client_struct() {
    migration_empty_dbs_unique_to_shared::<ClientStruct>();
}

fn migration_empty_dbs_shared_to_unique<T: TestData>() {
    let f = Fixture::new();
    // First we create a shared DB so our second pass has a shared DB available.
    let shared_db_impl = f.create_db_impl::<T>(UNIQUE_DIR, f.provider(None));
    f.init_db_impl(&shared_db_impl, true, InitStatus::Ok);

    // As the unique DB doesn't exist then the DB impl sets the migration status
    // to migrated to shared.
    assert_eq!(
        MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL,
        f.migration_status()
    );

    // The same impl now opens the unique DB, which migrates the empty shared DB.
    f.init_db_impl(&shared_db_impl, false, InitStatus::Ok);
    assert_eq!(
        MigrationStatus::MIGRATE_TO_UNIQUE_SUCCESSFUL,
        f.migration_status()
    );
}

#[test]
fn migration_empty_dbs_shared_to_unique_test_proto() {
    migration_empty_dbs_shared_to_unique::<TestProto>();
}

#[test]
fn migration_empty_dbs_shared_to_unique_client_struct() {
    migration_empty_dbs_shared_to_unique::<ClientStruct>();
}

const ENTRY_KEYS: [&str; 3] = ["entry1", "entry2", "entry3"];

fn migration_unique_to_shared<T: TestData>() {
    let f = Fixture::new();
    // First we create a unique DB so our second pass has a unique DB available.
    let mut unique_db_impl =
        f.create_db_impl::<T>(UNIQUE_DIR, f.provider(Some(InitStatus::InvalidOperation)));
    f.init_db_impl(&unique_db_impl, false, InitStatus::Ok);
    f.add_data_to_db_impl(&mut unique_db_impl, &ENTRY_KEYS);
    // Kill the DB impl so it doesn't have a lock on the DB anymore.
    drop(unique_db_impl);
    f.settle();

    let mut shared_db_impl = f.create_db_impl::<T>(UNIQUE_DIR, f.provider(None));
    f.init_db_impl(&shared_db_impl, true, InitStatus::Ok);
    f.verify_data_in_db_impl(&mut shared_db_impl, &ENTRY_KEYS);

    assert_eq!(
        MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL,
        f.migration_status()
    );
}

#[test]
fn migration_unique_to_shared_test_proto() {
    migration_unique_to_shared::<TestProto>();
}

#[test]
fn migration_unique_to_shared_client_struct() {
    migration_unique_to_shared::<ClientStruct>();
}

fn migration_shared_to_unique<T: TestData>() {
    let f = Fixture::new();
    // First we create a shared DB so our second pass has a shared DB available.
    let mut shared_db_impl = f.create_db_impl::<T>(UNIQUE_DIR, f.provider(None));
    f.init_db_impl(&shared_db_impl, true, InitStatus::Ok);
    f.add_data_to_db_impl(&mut shared_db_impl, &ENTRY_KEYS);

    // As the unique DB doesn't exist then the DB impl sets the migration status
    // to migrated to shared.
    assert_eq!(
        MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL,
        f.migration_status()
    );

    let mut unique_db_impl = f.create_db_impl::<T>(UNIQUE_DIR, f.provider(None));
    f.init_db_impl(&unique_db_impl, false, InitStatus::Ok);
    f.verify_data_in_db_impl(&mut unique_db_impl, &ENTRY_KEYS);
    assert_eq!(
        MigrationStatus::MIGRATE_TO_UNIQUE_SUCCESSFUL,
        f.migration_status()
    );
}

#[test]
fn migration_shared_to_unique_test_proto() {
    migration_shared_to_unique::<TestProto>();
}

#[test]
fn migration_shared_to_unique_client_struct() {
    migration_shared_to_unique::<ClientStruct>();
}

fn migration_unique_to_shared_unique_obsolete<T: TestData>() {
    let f = Fixture::new();
    // First we create a unique DB so our second pass has a unique DB available.
    let mut unique_db_impl =
        f.create_db_impl::<T>(UNIQUE_DIR, f.provider(Some(InitStatus::InvalidOperation)));
    f.init_db_impl(&unique_db_impl, false, InitStatus::Ok);
    f.add_data_to_db_impl(&mut unique_db_impl, &ENTRY_KEYS);
    // Kill the DB impl so it doesn't have a lock on the DB anymore.
    drop(unique_db_impl);

    f.update_client_metadata(MigrationStatus::MIGRATE_TO_SHARED_UNIQUE_TO_BE_DELETED);

    let mut shared_db_impl = f.create_db_impl::<T>(UNIQUE_DIR, f.provider(None));
    f.init_db_impl(&shared_db_impl, true, InitStatus::Ok);

    // Unique DB should be deleted in migration. So, shared DB should be clean.
    f.verify_data_in_db_impl(&mut shared_db_impl, &[]);
    assert_eq!(
        MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL,
        f.migration_status()
    );
}

#[test]
fn migration_unique_to_shared_unique_obsolete_test_proto() {
    migration_unique_to_shared_unique_obsolete::<TestProto>();
}

#[test]
fn migration_unique_to_shared_unique_obsolete_client_struct() {
    migration_unique_to_shared_unique_obsolete::<ClientStruct>();
}

fn migration_unique_to_shared_shared_obsolete<T: TestData>() {
    let f = Fixture::new();
    // First we create a shared DB so our second pass has a shared DB available.
    let mut shared_db_impl = f.create_db_impl::<T>(UNIQUE_DIR, f.provider(None));
    f.init_db_impl(&shared_db_impl, true, InitStatus::Ok);
    f.add_data_to_db_impl(&mut shared_db_impl, &ENTRY_KEYS);

    // As there's no unique DB, the DB impl is going to set the state to migrated
    // to shared.
    assert_eq!(
        MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL,
        f.migration_status()
    );

    // Force create an unique DB, which was deleted by migration.
    let unique_db_impl =
        f.create_db_impl::<T>(UNIQUE_DIR, f.provider(Some(InitStatus::InvalidOperation)));
    f.init_db_impl(&unique_db_impl, false, InitStatus::Ok);
    drop(unique_db_impl);

    f.update_client_metadata(MigrationStatus::MIGRATE_TO_UNIQUE_SHARED_TO_BE_DELETED);

    drop(shared_db_impl);
    let mut shared_db_impl1 = f.create_db_impl::<T>(UNIQUE_DIR, f.provider(None));
    f.init_db_impl(&shared_db_impl1, true, InitStatus::Ok);

    // Shared DB should be deleted in migration. So, shared DB should be clean.
    f.verify_data_in_db_impl(&mut shared_db_impl1, &[]);
    assert_eq!(
        MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL,
        f.migration_status()
    );
}

#[test]
fn migration_unique_to_shared_shared_obsolete_test_proto() {
    migration_unique_to_shared_shared_obsolete::<TestProto>();
}

#[test]
fn migration_unique_to_shared_shared_obsolete_client_struct() {
    migration_unique_to_shared_shared_obsolete::<ClientStruct>();
}

fn migration_shared_to_unique_shared_obsolete<T: TestData>() {
    let f = Fixture::new();
    // First we create a shared DB so our second pass has a shared DB available.
    let mut shared_db_impl = f.create_db_impl::<T>(UNIQUE_DIR, f.provider(None));
    f.init_db_impl(&shared_db_impl, true, InitStatus::Ok);
    f.add_data_to_db_impl(&mut shared_db_impl, &ENTRY_KEYS);

    // As there's no Unique DB, the DB impl changes the migration status to
    // migrated to shared.
    assert_eq!(
        MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL,
        f.migration_status()
    );

    f.update_client_metadata(MigrationStatus::MIGRATE_TO_UNIQUE_SHARED_TO_BE_DELETED);

    let mut unique_db_impl = f.create_db_impl::<T>(UNIQUE_DIR, f.provider(None));
    f.init_db_impl(&unique_db_impl, false, InitStatus::Ok);

    // Shared DB should be deleted in migration. So, unique DB should be clean.
    f.verify_data_in_db_impl(&mut unique_db_impl, &[]);
    assert_eq!(
        MigrationStatus::MIGRATE_TO_UNIQUE_SUCCESSFUL,
        f.migration_status()
    );
}

#[test]
fn migration_shared_to_unique_shared_obsolete_test_proto() {
    migration_shared_to_unique_shared_obsolete::<TestProto>();
}

#[test]
fn migration_shared_to_unique_shared_obsolete_client_struct() {
    migration_shared_to_unique_shared_obsolete::<ClientStruct>();
}

fn migration_shared_to_unique_unique_obsolete<T: TestData>() {
    let f = Fixture::new();
    // First we create a unique DB so our second pass has a unique DB available.
    let mut unique_db_impl =
        f.create_db_impl::<T>(UNIQUE_DIR, f.provider(Some(InitStatus::InvalidOperation)));
    f.init_db_impl(&unique_db_impl, false, InitStatus::Ok);
    f.add_data_to_db_impl(&mut unique_db_impl, &ENTRY_KEYS);

    f.update_client_metadata(MigrationStatus::MIGRATE_TO_SHARED_UNIQUE_TO_BE_DELETED);

    drop(unique_db_impl);

    let mut shared_db_impl = f.create_db_impl::<T>(UNIQUE_DIR, f.provider(None));
    f.init_db_impl(&shared_db_impl, false, InitStatus::Ok);

    // Unique DB should be deleted in migration. So, unique DB should be clean.
    f.verify_data_in_db_impl(&mut shared_db_impl, &[]);
    assert_eq!(
        MigrationStatus::MIGRATE_TO_UNIQUE_SUCCESSFUL,
        f.migration_status()
    );
}

#[test]
fn migration_shared_to_unique_unique_obsolete_test_proto() {
    migration_shared_to_unique_unique_obsolete::<TestProto>();
}

#[test]
fn migration_shared_to_unique_unique_obsolete_client_struct() {
    migration_shared_to_unique_unique_obsolete::<ClientStruct>();
}

fn in_memory_database_does_no_migration<T: TestData>() {
    let f = Fixture::new();
    // First we create a shared DB so our second pass has a shared DB available.
    let mut shared_db_impl = f.create_db_impl::<T>(UNIQUE_DIR, f.provider(None));
    f.init_db_impl(&shared_db_impl, true, InitStatus::Ok);
    f.add_data_to_db_impl(&mut shared_db_impl, &ENTRY_KEYS);

    assert_eq!(
        MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL,
        f.migration_status()
    );
    drop(shared_db_impl);

    // Open in memory database (unique db). This should not migrate the data from
    // shared db.
    let mut unique_db_impl = f.create_db_impl::<T>("", f.provider(None));
    f.init_db_impl(&unique_db_impl, false, InitStatus::Ok);
    f.verify_data_in_db_impl(&mut unique_db_impl, &[]);
    drop(unique_db_impl);

    // Open shared db again to check the old data is present.
    let mut shared_db_impl = f.create_db_impl::<T>(UNIQUE_DIR, f.provider(None));
    f.init_db_impl(&shared_db_impl, true, InitStatus::Ok);
    f.verify_data_in_db_impl(&mut shared_db_impl, &ENTRY_KEYS);
    assert_eq!(
        MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL,
        f.migration_status()
    );
}

#[test]
fn in_memory_database_does_no_migration_test_proto() {
    in_memory_database_does_no_migration::<TestProto>();
}

#[test]
fn in_memory_database_does_no_migration_client_struct() {
    in_memory_database_does_no_migration::<ClientStruct>();
}

// Tests of Destroy and Init with options.

const OPTIONS_DIR: &str = "/profile/options";

fn destroy_should_work_when_unique_init_failed<T: TestData>() {
    let f = Fixture::new();
    let mut db_impl =
        f.create_db_impl::<T>(OPTIONS_DIR, f.provider(Some(InitStatus::InvalidOperation)));

    // Try to initialize a db and fail.
    f.init_db_impl(&db_impl, true, InitStatus::Error);

    // Call destroy on the db, it should destroy the db directory.
    let destroyed = Rc::new(Cell::new(None));
    let destroyed_for_callback = Rc::clone(&destroyed);
    db_impl.destroy(Box::new(move |ok| destroyed_for_callback.set(Some(ok))));
    f.settle();
    assert_eq!(destroyed.get(), Some(true));

    // Verify the db is actually destroyed.
    assert!(!f.env.mem.exists(Path::new(OPTIONS_DIR)));
}

#[test]
fn destroy_should_work_when_unique_init_failed_test_proto() {
    destroy_should_work_when_unique_init_failed::<TestProto>();
}

#[test]
fn destroy_should_work_when_unique_init_failed_client_struct() {
    destroy_should_work_when_unique_init_failed::<ClientStruct>();
}

fn init_with_options<T: TestData>() {
    let f = Fixture::new();
    assert!(!f.env.mem.exists(Path::new(OPTIONS_DIR)));

    let mut db_impl =
        f.create_db_impl::<T>(OPTIONS_DIR, f.provider(Some(InitStatus::InvalidOperation)));

    let mut options = create_simple_options(false);
    options.create_if_missing = false;

    // Initialize database with unique DB arguments, it should fail because we
    // specified create_if_missing = false and there's no shared DB.
    let status = Rc::new(Cell::new(None));
    let status_for_callback = Rc::clone(&status);
    db_impl.init_with_options(
        &options,
        Box::new(move |s| status_for_callback.set(Some(s))),
    );
    f.settle();
    assert_eq!(status.get(), Some(InitStatus::Error));
}

#[test]
fn init_with_options_test_proto() {
    init_with_options::<TestProto>();
}

#[test]
fn init_with_options_client_struct() {
    init_with_options::<ClientStruct>();
}

// The four `TYPED_TEST` cases that open two databases through a
// `ProtoDatabaseProvider`. They need `GetDB`, which gives the database with the
// shared provider, and the profile's shared database.

/// `SharedProtoDatabase` client name of `proto_database_provider.cc`.
const SHARED_PROTO_DATABASE_CLIENT_NAME: &str = "SharedProtoDB";
/// Directory of the profile's shared database, `kSharedProtoDatabaseDirectory`.
const SHARED_PROTO_DATABASE_DIRECTORY: &str = "shared_proto_db";
/// The profile directory of the `ProtoDatabaseProvider` in these tests.
const PROFILE_DIR: &str = "/profile";

/// `ProtoDatabaseProvider` of `public/proto_database_provider.cc`, for the
/// tests of this file. Its `get_db` is the C++ `GetDB`: the database gets the
/// shared provider, and the profile's shared database is created on the first
/// call, in `profile_dir/shared_proto_db`, as `GetSharedDBInstance` does.
///
/// It is written here because the `ProtoDatabaseProvider` of
/// `components-segmentation-platform-s6` gives a `SharedProtoDatabase` that has
/// no `get_client_async`, and the selector of this crate needs that method.
struct ProviderForTests {
    profile_dir: PathBuf,
    queue: TaskQueue,
    context: DbContext,
    shared: RefCell<Option<Rc<SharedStore>>>,
}

impl ProviderForTests {
    fn new(profile_dir: PathBuf, queue: TaskQueue, context: DbContext) -> Self {
        Self {
            profile_dir,
            queue,
            context,
            shared: RefCell::new(None),
        }
    }

    /// `GetSharedDBInstance`: the profile's shared database, created once.
    fn shared_store(&self) -> Rc<SharedStore> {
        let mut shared = self.shared.borrow_mut();
        let store = shared.get_or_insert_with(|| {
            let dir = self.profile_dir.join(SHARED_PROTO_DATABASE_DIRECTORY);
            let storage = Rc::new(RefCell::new(UniqueProtoDatabase::with_directory(
                dir,
                Options::from(create_simple_options(false)),
                self.queue.clone(),
                self.context.clone(),
            )));
            storage
                .borrow_mut()
                .init(SHARED_PROTO_DATABASE_CLIENT_NAME, Box::new(|_| {}));
            Rc::new(SharedStore {
                storage,
                migration: Cell::new(MigrationStatus::MIGRATION_NOT_ATTEMPTED),
            })
        });
        Rc::clone(store)
    }

    /// `GetDB<P, T>(db_type, unique_db_dir, task_runner)` of the provider that
    /// is not in memory. The database runs on the queue of the provider.
    fn get_db<T: TestData>(
        &self,
        db_type: ProtoDbType,
        unique_db_dir: &Path,
    ) -> Box<dyn ProtoDatabase<TestProto, T, ReadOptions = ReadOptions, DbOptions = SimpleOptions>>
    {
        let handle = SharedHandle {
            store: self.shared_store(),
            no_client: None,
        };
        Box::new(ProtoDatabaseImpl::<TestProto, T>::new_with_shared(
            db_type,
            unique_db_dir,
            self.queue.clone(),
            Box::new(FakeProvider(handle)),
            self.context.clone(),
        ))
    }
}

/// The feature list of `SetUpExperimentParams`: the shared migration is
/// enabled with the parameters `migrate_TestDatabase1` and
/// `migrate_TestDatabase2`.
fn experiment_features(migrate_1: &str, migrate_2: &str) -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&PROTO_DB_SHARED_MIGRATION, true);
    features.set_param(
        &PROTO_DB_SHARED_MIGRATION,
        "migrate_TestDatabase1",
        migrate_1,
    );
    features.set_param(
        &PROTO_DB_SHARED_MIGRATION,
        "migrate_TestDatabase2",
        migrate_2,
    );
    features
}

/// `GetDbAndWait`: opens a database of `db_type` in `unique_db_dir`, expects
/// its init to give OK, and then destroys the database.
fn get_db_and_wait<T: TestData>(
    provider: &ProviderForTests,
    db_type: ProtoDbType,
    unique_db_dir: &str,
) {
    let mut db = provider.get_db::<T>(db_type, Path::new(unique_db_dir));
    let status = Rc::new(Cell::new(None));
    let status_for_callback = Rc::clone(&status);
    db.init(Box::new(move |s| status_for_callback.set(Some(s))));
    provider.queue.run_until_idle();
    assert_eq!(status.get(), Some(InitStatus::Ok));

    // Destroy the db and run all tasks, as the C++ test does before the
    // directory is cleaned up.
    drop(db);
    provider.queue.run_until_idle();
}

/// Runs the body of the four cases: two databases of the provider, one after
/// the other, each with its own directory.
fn open_two_databases<T: TestData>(migrate_1: &str, migrate_2: &str) {
    let env = Rc::new(TestEnv::default());
    let context = DbContext {
        env,
        features: experiment_features(migrate_1, migrate_2),
    };
    let queue = TaskQueue::default();
    let provider = ProviderForTests::new(PathBuf::from(PROFILE_DIR), queue.clone(), context);

    get_db_and_wait::<T>(&provider, ProtoDbType::TestDatabase1, "/unique-1");
    get_db_and_wait::<T>(&provider, ProtoDbType::TestDatabase2, "/unique-2");

    // Destroy the db provider and run all tasks, as the C++ test does before
    // the profile directory is cleaned up.
    drop(provider);
    queue.run_until_idle();
}

/// `InitUniqueTwiceShouldSucceed`. Both migration parameters are `false`.
fn init_unique_twice_should_succeed<T: TestData>() {
    open_two_databases::<T>("false", "false");
}

#[test]
fn init_unique_twice_should_succeed_test_proto() {
    init_unique_twice_should_succeed::<TestProto>();
}

#[test]
fn init_unique_twice_should_succeed_client_struct() {
    init_unique_twice_should_succeed::<ClientStruct>();
}

/// `InitUniqueThenSharedShouldSucceed`. The first parameter is `false` and the
/// second is `true`.
fn init_unique_then_shared_should_succeed<T: TestData>() {
    open_two_databases::<T>("false", "true");
}

#[test]
fn init_unique_then_shared_should_succeed_test_proto() {
    init_unique_then_shared_should_succeed::<TestProto>();
}

#[test]
fn init_unique_then_shared_should_succeed_client_struct() {
    init_unique_then_shared_should_succeed::<ClientStruct>();
}

/// `InitSharedThenUniqueShouldSucceed`. The first parameter is `true` and the
/// second is `false`.
fn init_shared_then_unique_should_succeed<T: TestData>() {
    open_two_databases::<T>("true", "false");
}

#[test]
fn init_shared_then_unique_should_succeed_test_proto() {
    init_shared_then_unique_should_succeed::<TestProto>();
}

#[test]
fn init_shared_then_unique_should_succeed_client_struct() {
    init_shared_then_unique_should_succeed::<ClientStruct>();
}

/// `InitSharedTwiceShouldSucceed`. Both migration parameters are `true`.
fn init_shared_twice_should_succeed<T: TestData>() {
    open_two_databases::<T>("true", "true");
}

#[test]
fn init_shared_twice_should_succeed_test_proto() {
    init_shared_twice_should_succeed::<TestProto>();
}

#[test]
fn init_shared_twice_should_succeed_client_struct() {
    init_shared_twice_should_succeed::<ClientStruct>();
}
