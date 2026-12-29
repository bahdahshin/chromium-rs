// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `proto_database_selector`. The C++ source tree has no unit test
//! file for this class. The tests below were written from
//! `proto_database_selector.cc`: each one checks the result that the C++ code
//! gives for the same state. The shared client, the shared database and its
//! provider are fakes. The unique databases are real `UniqueProtoDatabase`
//! objects on the in-memory environment.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use components_history_s1::proto_database::InitStatus;
use components_leveldb_proto_s1::leveldb::{MemoryEnv, Options, ReadOptions};
use components_leveldb_proto_s1::leveldb_database::{
    DbContext, KeyValueVector, KeyVector, LevelDb, SharedLevelDb,
};
use components_leveldb_proto_s1::unique_proto_database::UniqueProtoDatabase;
use components_trusted_vault_s2::shared_proto_database_client_list::ProtoDbType;

use super::*;

/// The migration status of a client that has not been migrated.
const NOT_ATTEMPTED: MigrationStatus = MigrationStatus::MIGRATION_NOT_ATTEMPTED;

fn context(env: Rc<MemoryEnv>) -> DbContext {
    DbContext {
        env,
        features: FeatureList::default(),
    }
}

fn create_options() -> Options {
    Options {
        create_if_missing: true,
        ..Options::default()
    }
}

/// Opens (or creates) the unique database in `dir` and returns it.
fn open_unique(queue: &TaskQueue, env: &Rc<MemoryEnv>, dir: &str) -> UniqueProtoDatabase {
    let mut db = UniqueProtoDatabase::with_directory(
        dir.into(),
        create_options(),
        queue.clone(),
        context(env.clone()),
    );
    let opened = Rc::new(Cell::new(InitStatus::NotInitialized));
    let flag = opened.clone();
    db.init(
        "Test",
        Box::new(move |status| {
            flag.set(status);
        }),
    );
    queue.run_until_idle();
    assert_eq!(opened.get(), InitStatus::Ok);
    db
}

/// Stores `entries` in `db` and waits for the write.
fn put(queue: &TaskQueue, db: &UniqueProtoDatabase, entries: &[(&str, &str)]) {
    let saved = Rc::new(Cell::new(false));
    let flag = saved.clone();
    let entries: KeyValueVector = entries
        .iter()
        .map(|(key, value)| (key.as_bytes().to_vec(), value.as_bytes().to_vec()))
        .collect();
    db.update_entries(entries, KeyVector::new(), Box::new(move |ok| flag.set(ok)));
    queue.run_until_idle();
    assert!(saved.get());
}

/// A client of the shared database. It is a unique database with a migration
/// state that the test can read.
struct FakeClient {
    db: RefCell<UniqueProtoDatabase>,
    status: Cell<MigrationStatus>,
}

impl FakeClient {
    fn new(db: UniqueProtoDatabase, status: MigrationStatus) -> Rc<Self> {
        Rc::new(Self {
            db: RefCell::new(db),
            status: Cell::new(status),
        })
    }
}

impl SelectedDatabase for FakeClient {
    fn update_entries(
        &self,
        entries_to_save: KeyValueVector,
        keys_to_remove: KeyVector,
        callback: UpdateCallback,
    ) {
        SelectedDatabase::update_entries(&self.db, entries_to_save, keys_to_remove, callback);
    }

    fn update_entries_with_remove_filter(
        &self,
        entries_to_save: KeyValueVector,
        delete_key_filter: Option<KeyFilter>,
        callback: UpdateCallback,
    ) {
        SelectedDatabase::update_entries_with_remove_filter(
            &self.db,
            entries_to_save,
            delete_key_filter,
            callback,
        );
    }

    fn load_entries(&self, callback: LoadCallback) {
        SelectedDatabase::load_entries(&self.db, callback);
    }

    fn load_entries_with_filter(
        &self,
        key_filter: Option<KeyFilter>,
        options: ReadOptions,
        target_prefix: &[u8],
        callback: LoadCallback,
    ) {
        SelectedDatabase::load_entries_with_filter(
            &self.db,
            key_filter,
            options,
            target_prefix,
            callback,
        );
    }

    fn load_keys_and_entries(&self, callback: LoadKeysAndEntriesCallback) {
        SelectedDatabase::load_keys_and_entries(&self.db, callback);
    }

    fn load_keys_and_entries_with_filter(
        &self,
        filter: Option<KeyFilter>,
        options: ReadOptions,
        target_prefix: &[u8],
        callback: LoadKeysAndEntriesCallback,
    ) {
        SelectedDatabase::load_keys_and_entries_with_filter(
            &self.db,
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
        SelectedDatabase::load_keys_and_entries_in_range(&self.db, start, end, callback);
    }

    fn load_keys_and_entries_while(
        &self,
        start: &[u8],
        controller: KeyIteratorController,
        callback: LoadKeysAndEntriesCallback,
    ) {
        SelectedDatabase::load_keys_and_entries_while(&self.db, start, controller, callback);
    }

    fn load_keys(&self, callback: LoadKeysCallback) {
        SelectedDatabase::load_keys(&self.db, callback);
    }

    fn get_entry(&self, key: &[u8], callback: GetCallback) {
        SelectedDatabase::get_entry(&self.db, key, callback);
    }

    fn destroy(&self, callback: DestroyCallback) {
        SelectedDatabase::destroy(&self.db, callback);
    }

    fn remove_keys_for_testing(
        &self,
        key_filter: Option<KeyFilter>,
        target_prefix: &[u8],
        callback: UpdateCallback,
    ) {
        SelectedDatabase::remove_keys_for_testing(&self.db, key_filter, target_prefix, callback);
    }
}

impl SharedClient for FakeClient {
    fn migration_status(&self) -> MigrationStatus {
        self.status.get()
    }

    fn update_client_init_metadata(&self, migration_status: MigrationStatus) {
        self.status.set(migration_status);
    }
}

/// The shared database. It gives `client`, or no client and `error`.
struct FakeShared {
    client: Option<Rc<FakeClient>>,
    error: InitStatus,
    queue: TaskQueue,
}

impl SharedDatabase for FakeShared {
    fn get_client_async(
        &self,
        _db_type: ProtoDbType,
        _use_shared_db: bool,
        callback: Box<dyn FnOnce(Option<Rc<dyn SharedClient>>, InitStatus)>,
    ) {
        let client = self.client.clone();
        let error = self.error;
        self.queue.post(move || {
            callback(client.map(|c| c as Rc<dyn SharedClient>), error);
        });
    }
}

/// The provider. It gives `shared` when it is asked, or nothing.
struct FakeProvider {
    shared: Option<Rc<FakeShared>>,
}

impl SharedDatabaseProvider for FakeProvider {
    fn get_db_instance(
        &self,
        callback: Box<dyn FnOnce(Option<Rc<dyn SharedDatabase>>)>,
        callback_queue: TaskQueue,
    ) {
        let shared = self.shared.clone().map(|s| s as Rc<dyn SharedDatabase>);
        callback_queue.post(move || callback(shared));
    }
}

/// An init callback that stores the status it gets.
fn recorder() -> (InitStatusCallback, Rc<Cell<Option<InitStatus>>>) {
    let status = Rc::new(Cell::new(None));
    let flag = status.clone();
    (Box::new(move |s| flag.set(Some(s))), status)
}

/// Loads every entry through the selector, as a transaction. Returns the
/// result of the load and the values, in key order.
fn load_values(queue: &TaskQueue, selector: &ProtoDatabaseSelector) -> (bool, Vec<Vec<u8>>) {
    let loaded = Rc::new(RefCell::new(None));
    let slot = loaded.clone();
    selector.load_entries(Box::new(move |ok, values| {
        *slot.borrow_mut() = Some((ok, values.unwrap_or_default()));
    }));
    queue.run_until_idle();
    let result = loaded.borrow_mut().take();
    result.unwrap_or((false, Vec::new()))
}

/// A selector on `queue` with the given provider.
fn selector(
    queue: &TaskQueue,
    env: &Rc<MemoryEnv>,
    provider: Option<Box<dyn SharedDatabaseProvider>>,
) -> Rc<ProtoDatabaseSelector> {
    ProtoDatabaseSelector::new(
        ProtoDbType::TestDatabase0,
        queue.clone(),
        provider,
        context(env.clone()),
        Histograms::default(),
    )
}

#[test]
fn without_provider_the_unique_database_is_opened_and_used() {
    let queue = TaskQueue::default();
    let env = Rc::new(MemoryEnv::default());
    let selector = selector(&queue, &env, None);
    let (callback, status) = recorder();

    selector.init_unique_or_shared(
        "Test",
        "/unique".into(),
        &create_options(),
        false,
        queue.clone(),
        callback,
    );
    queue.run_until_idle();

    assert_eq!(status.get(), Some(InitStatus::Ok));
    assert!(selector.db_for_testing().is_some());

    let saved = Rc::new(Cell::new(false));
    let flag = saved.clone();
    selector.update_entries(
        vec![(b"k".to_vec(), b"v".to_vec())],
        KeyVector::new(),
        Box::new(move |ok| flag.set(ok)),
    );
    queue.run_until_idle();
    assert!(saved.get());
    assert_eq!(load_values(&queue, &selector), (true, vec![b"v".to_vec()]));
}

#[test]
fn shared_database_requested_without_a_client_fails() {
    let queue = TaskQueue::default();
    let env = Rc::new(MemoryEnv::default());
    let provider = FakeProvider {
        shared: Some(Rc::new(FakeShared {
            client: None,
            error: InitStatus::Error,
            queue: queue.clone(),
        })),
    };
    let selector = selector(&queue, &env, Some(Box::new(provider)));
    let (callback, status) = recorder();

    selector.init_unique_or_shared(
        "Test",
        "/unique".into(),
        &create_options(),
        true,
        queue.clone(),
        callback,
    );
    queue.run_until_idle();

    assert_eq!(status.get(), Some(InitStatus::Error));
    assert!(selector.db_for_testing().is_none());
}

#[test]
fn missing_shared_database_returns_the_unique_database() {
    let queue = TaskQueue::default();
    let env = Rc::new(MemoryEnv::default());
    let provider = FakeProvider {
        shared: Some(Rc::new(FakeShared {
            client: None,
            error: InitStatus::InvalidOperation,
            queue: queue.clone(),
        })),
    };
    let selector = selector(&queue, &env, Some(Box::new(provider)));
    let (callback, status) = recorder();

    selector.init_unique_or_shared(
        "Test",
        "/unique".into(),
        &create_options(),
        false,
        queue.clone(),
        callback,
    );
    queue.run_until_idle();

    assert_eq!(status.get(), Some(InitStatus::Ok));
    assert!(selector.db_for_testing().is_some());
}

#[test]
fn shared_client_entries_migrate_to_the_unique_database() {
    let queue = TaskQueue::default();
    let env = Rc::new(MemoryEnv::default());
    let client_db = open_unique(&queue, &env, "/client");
    put(&queue, &client_db, &[("a", "1"), ("b", "2")]);
    let client = FakeClient::new(client_db, NOT_ATTEMPTED);
    let provider = FakeProvider {
        shared: Some(Rc::new(FakeShared {
            client: Some(client.clone()),
            error: InitStatus::Ok,
            queue: queue.clone(),
        })),
    };
    let selector = selector(&queue, &env, Some(Box::new(provider)));
    let (callback, status) = recorder();

    selector.init_unique_or_shared(
        "Test",
        "/unique".into(),
        &create_options(),
        false,
        queue.clone(),
        callback,
    );
    queue.run_until_idle();

    assert_eq!(status.get(), Some(InitStatus::Ok));
    assert_eq!(
        client.migration_status(),
        MigrationStatus::MIGRATE_TO_UNIQUE_SUCCESSFUL
    );
    assert_eq!(
        load_values(&queue, &selector),
        (true, vec![b"1".to_vec(), b"2".to_vec()])
    );
}

#[test]
fn unique_entries_migrate_to_the_shared_client() {
    let queue = TaskQueue::default();
    let env = Rc::new(MemoryEnv::default());
    put(&queue, &open_unique(&queue, &env, "/unique"), &[("x", "9")]);
    let client_db = open_unique(&queue, &env, "/client");
    let client = FakeClient::new(client_db, NOT_ATTEMPTED);
    let provider = FakeProvider {
        shared: Some(Rc::new(FakeShared {
            client: Some(client.clone()),
            error: InitStatus::Ok,
            queue: queue.clone(),
        })),
    };
    let selector = selector(&queue, &env, Some(Box::new(provider)));
    let (callback, status) = recorder();

    selector.init_unique_or_shared(
        "Test",
        "/unique".into(),
        &create_options(),
        true,
        queue.clone(),
        callback,
    );
    queue.run_until_idle();

    assert_eq!(status.get(), Some(InitStatus::Ok));
    assert_eq!(
        client.migration_status(),
        MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL
    );
    assert_eq!(load_values(&queue, &selector), (true, vec![b"9".to_vec()]));
}

#[test]
fn a_migrated_shared_client_is_used_without_migrating_again() {
    let queue = TaskQueue::default();
    let env = Rc::new(MemoryEnv::default());
    let client_db = open_unique(&queue, &env, "/client");
    put(&queue, &client_db, &[("s", "7")]);
    let client = FakeClient::new(client_db, MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL);
    let provider = FakeProvider {
        shared: Some(Rc::new(FakeShared {
            client: Some(client.clone()),
            error: InitStatus::Ok,
            queue: queue.clone(),
        })),
    };
    let selector = selector(&queue, &env, Some(Box::new(provider)));
    let (callback, status) = recorder();

    selector.init_unique_or_shared(
        "Test",
        "/unique".into(),
        &create_options(),
        true,
        queue.clone(),
        callback,
    );
    queue.run_until_idle();

    assert_eq!(status.get(), Some(InitStatus::Ok));
    assert_eq!(
        client.migration_status(),
        MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL
    );
    assert_eq!(load_values(&queue, &selector), (true, vec![b"7".to_vec()]));
}

#[test]
fn transactions_wait_for_the_initialization_in_order() {
    let queue = TaskQueue::default();
    let env = Rc::new(MemoryEnv::default());
    let selector = selector(&queue, &env, None);
    let (callback, status) = recorder();
    let order = Rc::new(RefCell::new(Vec::new()));

    selector.init_unique_or_shared(
        "Test",
        "/unique".into(),
        &create_options(),
        false,
        queue.clone(),
        callback,
    );
    // The open runs on the queue, so the selector is still in progress here.
    let first = order.clone();
    selector.add_transaction(Box::new(move || first.borrow_mut().push("first")));
    let second = order.clone();
    selector.add_transaction(Box::new(move || second.borrow_mut().push("second")));
    assert!(order.borrow().is_empty());

    queue.run_until_idle();

    assert_eq!(status.get(), Some(InitStatus::Ok));
    assert_eq!(*order.borrow(), vec!["first", "second"]);
}

#[test]
fn a_transaction_runs_at_once_after_the_initialization() {
    let queue = TaskQueue::default();
    let env = Rc::new(MemoryEnv::default());
    let selector = selector(&queue, &env, None);
    let (callback, _status) = recorder();
    selector.init_unique_or_shared(
        "Test",
        "/unique".into(),
        &create_options(),
        false,
        queue.clone(),
        callback,
    );
    queue.run_until_idle();

    let ran = Rc::new(Cell::new(false));
    let flag = ran.clone();
    selector.add_transaction(Box::new(move || flag.set(true)));
    assert!(ran.get());
}

#[test]
fn the_oldest_transaction_runs_when_more_than_ten_wait() {
    let queue = TaskQueue::default();
    let env = Rc::new(MemoryEnv::default());
    let selector = selector(&queue, &env, None);
    let (callback, _status) = recorder();
    selector.init_unique_or_shared(
        "Test",
        "/unique".into(),
        &create_options(),
        false,
        queue.clone(),
        callback,
    );

    let ran = Rc::new(RefCell::new(Vec::new()));
    for index in 0..12 {
        let slot = ran.clone();
        selector.add_transaction(Box::new(move || slot.borrow_mut().push(index)));
        // The 12th transaction finds 11 waiting, so the first one runs at once.
        if index < 11 {
            assert!(ran.borrow().is_empty());
        }
    }
    assert_eq!(*ran.borrow(), vec![0]);

    queue.run_until_idle();
    assert_eq!(*ran.borrow(), (0..12).collect::<Vec<_>>());
}

#[test]
fn init_with_database_opens_the_given_database() {
    let queue = TaskQueue::default();
    let env = Rc::new(MemoryEnv::default());
    let selector = selector(&queue, &env, None);
    let database: SharedLevelDb = Rc::new(RefCell::new(LevelDb::new("Test", context(env.clone()))));
    let (callback, status) = recorder();

    selector.init_with_database(
        database,
        Path::new("/legacy"),
        &create_options(),
        queue.clone(),
        callback,
    );
    queue.run_until_idle();

    assert_eq!(status.get(), Some(InitStatus::Ok));
    assert!(selector.db_for_testing().is_some());
}
