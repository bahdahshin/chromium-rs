// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/leveldb_proto/internal/proto_database_selector.{h,cc}`.
//!
//! [`ProtoDatabaseSelector`] holds one database, which is either a unique
//! database or a client of the shared database. It opens them, migrates the
//! data between them, and runs the calls that the callers make while the
//! initialization is still running.
//!
//! The C++ class is reference counted and its callbacks keep it alive. Here it
//! is held by an `Rc`, and each callback holds a clone of that `Rc`. The
//! mutable state is in a `RefCell`, which is never borrowed while a database
//! call or a callback runs.
//!
//! The databases and the shared database are the traits [`SelectedDatabase`],
//! [`SharedClient`], [`SharedDatabase`] and [`SharedDatabaseProvider`]. See the
//! crate documentation for why.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_proto::components::leveldb_proto::internal::proto::shared_db_metadata::SharedDBMetadataProto_MigrationStatus;
use components_history_s1::proto_database::{
    DestroyCallback, GetCallback, InitStatus, InitStatusCallback, KeyFilter, KeyIteratorController,
    LoadCallback, LoadKeysAndEntriesCallback, LoadKeysCallback, UpdateCallback,
};
use components_leveldb_proto_s1::leveldb::{Options, ReadOptions};
use components_leveldb_proto_s1::leveldb_database::{
    DbContext, KeyValueVector, KeyVector, SharedLevelDb,
};
use components_leveldb_proto_s1::proto_leveldb_wrapper::ProtoLevelDbWrapper;
use components_leveldb_proto_s1::unique_proto_database::UniqueProtoDatabase;
use components_leveldb_proto_s2::proto_database_selector as init_state;
pub use components_leveldb_proto_s2::proto_database_selector::ProtoDatabaseInitState;
use components_trusted_vault_s2::shared_proto_database_client_list::ProtoDbType;

/// The type of the state of a migration, as stored for each client.
pub type MigrationStatus = SharedDBMetadataProto_MigrationStatus;

/// A database that the selector holds: the `UniqueProtoDatabase` that the C++
/// class calls `db_`, and the shared client, which is a `UniqueProtoDatabase`
/// in C++ too.
pub trait SelectedDatabase {
    /// `UpdateEntries`.
    fn update_entries(
        &self,
        entries_to_save: KeyValueVector,
        keys_to_remove: KeyVector,
        callback: UpdateCallback,
    );
    /// `UpdateEntriesWithRemoveFilter`.
    fn update_entries_with_remove_filter(
        &self,
        entries_to_save: KeyValueVector,
        delete_key_filter: Option<KeyFilter>,
        callback: UpdateCallback,
    );
    /// `LoadEntries`.
    fn load_entries(&self, callback: LoadCallback);
    /// `LoadEntriesWithFilter`.
    fn load_entries_with_filter(
        &self,
        key_filter: Option<KeyFilter>,
        options: ReadOptions,
        target_prefix: &[u8],
        callback: LoadCallback,
    );
    /// `LoadKeysAndEntries`.
    fn load_keys_and_entries(&self, callback: LoadKeysAndEntriesCallback);
    /// `LoadKeysAndEntriesWithFilter`.
    fn load_keys_and_entries_with_filter(
        &self,
        filter: Option<KeyFilter>,
        options: ReadOptions,
        target_prefix: &[u8],
        callback: LoadKeysAndEntriesCallback,
    );
    /// `LoadKeysAndEntriesInRange`.
    fn load_keys_and_entries_in_range(
        &self,
        start: &[u8],
        end: &[u8],
        callback: LoadKeysAndEntriesCallback,
    );
    /// `LoadKeysAndEntriesWhile`.
    fn load_keys_and_entries_while(
        &self,
        start: &[u8],
        controller: KeyIteratorController,
        callback: LoadKeysAndEntriesCallback,
    );
    /// `LoadKeys`.
    fn load_keys(&self, callback: LoadKeysCallback);
    /// `GetEntry`.
    fn get_entry(&self, key: &[u8], callback: GetCallback);
    /// `Destroy`.
    fn destroy(&self, callback: DestroyCallback);
    /// `RemoveKeysForTesting`.
    fn remove_keys_for_testing(
        &self,
        key_filter: Option<KeyFilter>,
        target_prefix: &[u8],
        callback: UpdateCallback,
    );
}

/// A client of the shared database: the part of `SharedProtoDatabaseClient`
/// that the selector uses.
pub trait SharedClient: SelectedDatabase {
    /// `migration_status()`.
    fn migration_status(&self) -> MigrationStatus;
    /// `UpdateClientInitMetadata(migration_status)`: sets the state of the
    /// client, and stores it in the shared database.
    fn update_client_init_metadata(&self, migration_status: MigrationStatus);
}

/// The shared database, with the one call that the selector makes:
/// `SharedProtoDatabase::GetClientAsync`.
pub trait SharedDatabase {
    /// `GetClientAsync(db_type, use_shared_db, callback)`. The client is
    /// `None` when none could be made. The callback runs on the queue of the
    /// caller.
    fn get_client_async(
        &self,
        db_type: ProtoDbType,
        use_shared_db: bool,
        callback: GetClientCallback,
    );
}

/// `SharedProtoDatabaseProvider`: gives the shared database when it is asked
/// for.
pub trait SharedDatabaseProvider {
    /// `GetDBInstance(callback, task_runner)`: runs `callback` with the shared
    /// database, or with `None` if there is none, on `callback_queue`.
    fn get_db_instance(&self, callback: GetDbInstanceCallback, callback_queue: TaskQueue);
}

/// The callback of [`SharedDatabase::get_client_async`].
pub type GetClientCallback = Box<dyn FnOnce(Option<Client>, InitStatus)>;

/// The callback of [`SharedDatabaseProvider::get_db_instance`].
pub type GetDbInstanceCallback = Box<dyn FnOnce(Option<Rc<dyn SharedDatabase>>)>;

/// A database that the selector can hold.
pub type Db = Rc<dyn SelectedDatabase>;

/// A shared client that the selector can hold.
pub type Client = Rc<dyn SharedClient>;

impl SelectedDatabase for RefCell<UniqueProtoDatabase> {
    fn update_entries(
        &self,
        entries_to_save: KeyValueVector,
        keys_to_remove: KeyVector,
        callback: UpdateCallback,
    ) {
        self.borrow()
            .update_entries(entries_to_save, keys_to_remove, callback);
    }

    fn update_entries_with_remove_filter(
        &self,
        entries_to_save: KeyValueVector,
        delete_key_filter: Option<KeyFilter>,
        callback: UpdateCallback,
    ) {
        self.borrow().update_entries_with_remove_filter(
            entries_to_save,
            delete_key_filter,
            callback,
        );
    }

    fn load_entries(&self, callback: LoadCallback) {
        self.borrow().load_entries(callback);
    }

    fn load_entries_with_filter(
        &self,
        key_filter: Option<KeyFilter>,
        options: ReadOptions,
        target_prefix: &[u8],
        callback: LoadCallback,
    ) {
        self.borrow().load_entries_with_filter_and_options(
            key_filter,
            options,
            target_prefix,
            callback,
        );
    }

    fn load_keys_and_entries(&self, callback: LoadKeysAndEntriesCallback) {
        self.borrow().load_keys_and_entries(callback);
    }

    fn load_keys_and_entries_with_filter(
        &self,
        filter: Option<KeyFilter>,
        options: ReadOptions,
        target_prefix: &[u8],
        callback: LoadKeysAndEntriesCallback,
    ) {
        self.borrow().load_keys_and_entries_with_filter_and_options(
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
        self.borrow()
            .load_keys_and_entries_in_range(start, end, callback);
    }

    fn load_keys_and_entries_while(
        &self,
        start: &[u8],
        controller: KeyIteratorController,
        callback: LoadKeysAndEntriesCallback,
    ) {
        self.borrow()
            .load_keys_and_entries_while(start, controller, callback);
    }

    fn load_keys(&self, callback: LoadKeysCallback) {
        self.borrow().load_keys(callback);
    }

    fn get_entry(&self, key: &[u8], callback: GetCallback) {
        self.borrow().get_entry(key, callback);
    }

    fn destroy(&self, callback: DestroyCallback) {
        self.borrow().destroy(callback);
    }

    fn remove_keys_for_testing(
        &self,
        key_filter: Option<KeyFilter>,
        target_prefix: &[u8],
        callback: UpdateCallback,
    ) {
        self.borrow()
            .remove_keys_for_testing(key_filter, target_prefix, callback);
    }
}

/// `ProtoDatabaseSelector`.
///
/// The public methods that take an `&Rc<Self>` are the ones whose callbacks
/// keep the selector alive, as the C++ `this` does.
pub struct ProtoDatabaseSelector {
    db_type: ProtoDbType,
    task_runner: TaskQueue,
    /// `db_provider_`. `None` means that no shared database exists.
    db_provider: Option<Box<dyn SharedDatabaseProvider>>,
    /// Makes the unique databases of this selector, and gives them their
    /// environment and feature list.
    context: DbContext,
    /// Where [`ProtoDatabaseInitState`] values are recorded.
    histograms: Histograms,
    state: RefCell<SelectorState>,
}

/// The state that changes while the selector runs.
struct SelectorState {
    /// `init_status_`.
    status: SelectorStatus,
    /// `pending_tasks_`: the transactions that wait for the initialization.
    pending_tasks: VecDeque<Box<dyn FnOnce()>>,
    /// `db_`: the database in use, or `None` if the initialization failed.
    db: Option<Db>,
    /// `unique_database_dir_`.
    unique_database_dir: PathBuf,
}

/// `ProtoDatabaseSelector::InitStatus`, the state of the initialization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SelectorStatus {
    NotStarted,
    InProgress,
    /// Success or failure.
    Done,
}

impl ProtoDatabaseSelector {
    /// `ProtoDatabaseSelector(db_type, task_runner, db_provider)`. `db_provider`
    /// is `None` when the shared database is not used. `context` and
    /// `histograms` replace the global environment and the global UMA
    /// histograms of C++.
    pub fn new(
        db_type: ProtoDbType,
        task_runner: TaskQueue,
        db_provider: Option<Box<dyn SharedDatabaseProvider>>,
        context: DbContext,
        histograms: Histograms,
    ) -> Rc<Self> {
        Rc::new(Self {
            db_type,
            task_runner,
            db_provider,
            context,
            histograms,
            state: RefCell::new(SelectorState {
                status: SelectorStatus::NotStarted,
                pending_tasks: VecDeque::new(),
                db: None,
                unique_database_dir: PathBuf::new(),
            }),
        })
    }

    /// `ProtoDatabaseSelector::RecordInitState`: records `state` in the
    /// `ProtoDB.SharedDbInitStatus` histogram of `histograms`.
    pub fn record_init_state(histograms: &Histograms, state: ProtoDatabaseInitState) {
        init_state::record_init_state(histograms, state);
    }

    /// `InitWithDatabase(database, database_dir, options, callback_task_runner,
    /// callback)`. Opens `database` as the unique database. The C++ `db_` is
    /// created here if it is not set. Here a new unique database is always
    /// made and replaces the one in use.
    ///
    /// # Panics
    /// Never by itself. The `LevelDb` open is the one in
    /// [`UniqueProtoDatabase::init_with_database`].
    pub fn init_with_database(
        self: &Rc<Self>,
        database: SharedLevelDb,
        database_dir: &Path,
        options: &Options,
        callback_task_runner: TaskQueue,
        callback: InitStatusCallback,
    ) {
        let unique = Rc::new(RefCell::new(UniqueProtoDatabase::new(
            self.task_runner.clone(),
            self.context.clone(),
        )));
        self.state.borrow_mut().unique_database_dir = database_dir.to_path_buf();
        let db: Db = Rc::clone(&unique) as Db;
        self.set_db(Some(db));
        unique.borrow_mut().init_with_database(
            database,
            database_dir,
            options,
            false,
            Box::new(move |status| {
                run_init_callback_on_task_runner(callback, callback_task_runner, status)
            }),
        );
        self.on_init_done(ProtoDatabaseInitState::LegacyInitCalled);
    }

    /// `InitUniqueOrShared(client_name, db_dir, unique_db_options, use_shared_db,
    /// callback_task_runner, callback)`. Opens the unique database in `db_dir`.
    /// Then the shared database decides which of the two is used, and the
    /// data is migrated as needed.
    ///
    /// # Panics
    /// In a debug build, if `db_dir` is empty and `use_shared_db` is set, as
    /// the C++ `DCHECK` does. In a release build the shared database is not
    /// used in that case.
    pub fn init_unique_or_shared(
        self: &Rc<Self>,
        client_name: &str,
        db_dir: PathBuf,
        unique_db_options: &Options,
        mut use_shared_db: bool,
        callback_task_runner: TaskQueue,
        callback: InitStatusCallback,
    ) {
        self.record(ProtoDatabaseInitState::SharedDbInitAttempted);
        {
            let mut state = self.state.borrow_mut();
            state.status = SelectorStatus::InProgress;
            state.unique_database_dir = db_dir.clone();
        }

        if db_dir.as_os_str().is_empty() {
            debug_assert!(
                !use_shared_db,
                "Opening in memory shared db is not supported"
            );
            // In case we set up field trials by mistake, ignore the use shared
            // flag and return unique db.
            use_shared_db = false;
        }

        let mut unique_options = unique_db_options.clone();
        // There are two Init methods, one that receives Options for its unique
        // DB and another that uses CreateSimpleOptions() to open the unique DB.
        // In case a shared DB needs to be used then we don't need to create a
        // new unique DB if it doesn't exist. In case a unique DB needs to be
        // used then we don't change the create_if_missing parameter, because it
        // may have been set by a client.
        if use_shared_db {
            unique_options.create_if_missing = false;
        }

        let unique = Rc::new(RefCell::new(UniqueProtoDatabase::with_directory(
            db_dir,
            unique_options,
            self.task_runner.clone(),
            self.context.clone(),
        )));
        let this = Rc::clone(self);
        let unique_for_callback = Rc::clone(&unique);
        let on_init: InitStatusCallback = Box::new(move |status| {
            let db: Db = unique_for_callback;
            this.on_init_unique_db(
                db,
                use_shared_db,
                Box::new(move |status| {
                    run_init_callback_on_task_runner(callback, callback_task_runner, status)
                }),
                status,
            );
        });
        unique.borrow_mut().init(client_name, on_init);
    }

    /// `AddTransaction(task)`: runs `task` when the initialization is over. If
    /// the initialization has not finished, it waits in a queue of pending
    /// tasks. When that queue holds more than 10 tasks, the oldest one runs
    /// first, to bound the queue.
    ///
    /// The oldest task runs before it is removed from the queue, as in C++, but
    /// it is taken out of the queue first here, so that the state is not borrowed
    /// while it runs. A task that adds another transaction therefore sees a
    /// queue that is one task shorter.
    ///
    /// # Panics
    /// If the initialization has not been started, as the C++ `NOTREACHED`
    /// does.
    pub fn add_transaction(&self, task: Box<dyn FnOnce()>) {
        let status = self.state.borrow().status;
        match status {
            SelectorStatus::InProgress => {
                let oldest = {
                    let mut state = self.state.borrow_mut();
                    if state.pending_tasks.len() > 10 {
                        state.pending_tasks.pop_front()
                    } else {
                        None
                    }
                };
                if let Some(oldest) = oldest {
                    oldest();
                }
                self.state.borrow_mut().pending_tasks.push_back(task);
            }
            SelectorStatus::NotStarted => {
                panic!("AddTransaction called before the initialization started")
            }
            SelectorStatus::Done => task(),
        }
    }

    /// `UpdateEntries`. Call it only as a transaction of
    /// [`Self::add_transaction`].
    ///
    /// # Panics
    /// In a debug build, if the initialization is not done.
    pub fn update_entries(
        &self,
        entries_to_save: KeyValueVector,
        keys_to_remove: KeyVector,
        callback: UpdateCallback,
    ) {
        debug_assert_eq!(self.state.borrow().status, SelectorStatus::Done);
        match self.current_db() {
            None => callback(false),
            Some(db) => db.update_entries(entries_to_save, keys_to_remove, callback),
        }
    }

    /// `UpdateEntriesWithRemoveFilter`. Call it only as a transaction.
    pub fn update_entries_with_remove_filter(
        &self,
        entries_to_save: KeyValueVector,
        delete_key_filter: KeyFilter,
        callback: UpdateCallback,
    ) {
        match self.current_db() {
            None => callback(false),
            Some(db) => db.update_entries_with_remove_filter(
                entries_to_save,
                Some(delete_key_filter),
                callback,
            ),
        }
    }

    /// `LoadEntries`. Call it only as a transaction.
    pub fn load_entries(&self, callback: LoadCallback) {
        match self.current_db() {
            None => callback(false, None),
            Some(db) => db.load_entries(callback),
        }
    }

    /// `LoadEntriesWithFilter`. Call it only as a transaction.
    pub fn load_entries_with_filter(
        &self,
        key_filter: KeyFilter,
        options: ReadOptions,
        target_prefix: &[u8],
        callback: LoadCallback,
    ) {
        match self.current_db() {
            None => callback(false, None),
            Some(db) => {
                db.load_entries_with_filter(Some(key_filter), options, target_prefix, callback)
            }
        }
    }

    /// `LoadKeysAndEntries`. Call it only as a transaction.
    pub fn load_keys_and_entries(&self, callback: LoadKeysAndEntriesCallback) {
        match self.current_db() {
            None => callback(false, None),
            Some(db) => db.load_keys_and_entries(callback),
        }
    }

    /// `LoadKeysAndEntriesWithFilter`. Call it only as a transaction.
    pub fn load_keys_and_entries_with_filter(
        &self,
        filter: KeyFilter,
        options: ReadOptions,
        target_prefix: &[u8],
        callback: LoadKeysAndEntriesCallback,
    ) {
        match self.current_db() {
            None => callback(false, None),
            Some(db) => {
                db.load_keys_and_entries_with_filter(Some(filter), options, target_prefix, callback)
            }
        }
    }

    /// `LoadKeysAndEntriesInRange`. Call it only as a transaction.
    pub fn load_keys_and_entries_in_range(
        &self,
        start: &[u8],
        end: &[u8],
        callback: LoadKeysAndEntriesCallback,
    ) {
        match self.current_db() {
            None => callback(false, None),
            Some(db) => db.load_keys_and_entries_in_range(start, end, callback),
        }
    }

    /// `LoadKeysAndEntriesWhile`. Call it only as a transaction.
    pub fn load_keys_and_entries_while(
        &self,
        start: &[u8],
        controller: KeyIteratorController,
        callback: LoadKeysAndEntriesCallback,
    ) {
        match self.current_db() {
            None => callback(false, None),
            Some(db) => db.load_keys_and_entries_while(start, controller, callback),
        }
    }

    /// `LoadKeys`. Call it only as a transaction.
    pub fn load_keys(&self, callback: LoadKeysCallback) {
        match self.current_db() {
            None => callback(false, None),
            Some(db) => db.load_keys(callback),
        }
    }

    /// `GetEntry`. Call it only as a transaction.
    pub fn get_entry(&self, key: &[u8], callback: GetCallback) {
        match self.current_db() {
            None => callback(false, None),
            Some(db) => db.get_entry(key, callback),
        }
    }

    /// `Destroy`. If no database is in use, the database directory is destroyed
    /// as it is on disk. Call it only as a transaction.
    pub fn destroy(&self, callback: DestroyCallback) {
        match self.current_db() {
            Some(db) => db.destroy(callback),
            None => {
                let dir = self.state.borrow().unique_database_dir.clone();
                if !dir.as_os_str().is_empty() {
                    ProtoLevelDbWrapper::destroy_directory(
                        &dir,
                        &self.task_runner,
                        Rc::clone(&self.context.env),
                        callback,
                    );
                    return;
                }
                callback(false);
            }
        }
    }

    /// `RemoveKeysForTesting`. Call it only as a transaction.
    pub fn remove_keys_for_testing(
        &self,
        key_filter: KeyFilter,
        target_prefix: &[u8],
        callback: UpdateCallback,
    ) {
        match self.current_db() {
            None => callback(false),
            Some(db) => db.remove_keys_for_testing(Some(key_filter), target_prefix, callback),
        }
    }

    /// `db_for_testing()`: the database in use, or `None`.
    pub fn db_for_testing(&self) -> Option<Db> {
        self.current_db()
    }

    /// `ProtoDatabaseSelector::OnInitUniqueDB`.
    fn on_init_unique_db(
        self: &Rc<Self>,
        unique_db: Db,
        use_shared_db: bool,
        callback: InitStatusCallback,
        status: InitStatus,
    ) {
        // If the unique DB is corrupt, just return it early with the corruption
        // status to avoid silently migrating a corrupt database and giving no
        // errors back.
        if status == InitStatus::Corrupt {
            self.set_db(Some(unique_db));
            callback(InitStatus::Corrupt);
            self.on_init_done(ProtoDatabaseInitState::FailureUniqueDbCorrupted);
            return;
        }

        // Clear out the unique_db before sending an unusable DB into InitSharedDB,
        // a nullptr indicates opening a unique DB failed.
        let unique_db = if status == InitStatus::Ok {
            Some(unique_db)
        } else {
            None
        };

        // If no SharedProtoDatabaseProvider is set then we use the unique DB (if
        // it opened correctly). If in memory db is requested then do not try to
        // migrate data from shared db, which was the behavior when only unique db
        // existed.
        let unique_database_dir_empty = self
            .state
            .borrow()
            .unique_database_dir
            .as_os_str()
            .is_empty();
        let provider = match (&self.db_provider, unique_database_dir_empty) {
            (Some(provider), false) => provider,
            _ => {
                self.set_db(unique_db);
                callback(status);
                self.on_init_done(if status == InitStatus::Ok {
                    ProtoDatabaseInitState::SuccessNoSharedDbProviderUniqueSucceeded
                } else {
                    ProtoDatabaseInitState::FailureNoSharedDbProviderUniqueFailed
                });
                return;
            }
        };

        let this = Rc::clone(self);
        provider.get_db_instance(
            Box::new(move |shared_db| {
                this.on_init_shared_db(unique_db, status, use_shared_db, callback, shared_db)
            }),
            self.task_runner.clone(),
        );
    }

    /// `ProtoDatabaseSelector::OnInitSharedDB`.
    fn on_init_shared_db(
        self: &Rc<Self>,
        unique_db: Option<Db>,
        unique_db_status: InitStatus,
        use_shared_db: bool,
        callback: InitStatusCallback,
        shared_db: Option<Rc<dyn SharedDatabase>>,
    ) {
        match shared_db {
            Some(shared_db) => {
                // If we have a reference to the shared database, try to get a
                // client.
                let this = Rc::clone(self);
                shared_db.get_client_async(
                    self.db_type,
                    use_shared_db,
                    Box::new(move |client, shared_db_status| {
                        this.on_get_shared_db_client(
                            unique_db,
                            unique_db_status,
                            use_shared_db,
                            callback,
                            client,
                            shared_db_status,
                        )
                    }),
                );
            }
            // Otherwise, we just call the OnGetSharedDBClient function with a
            // nullptr client.
            None => self.on_get_shared_db_client(
                unique_db,
                unique_db_status,
                use_shared_db,
                callback,
                None,
                InitStatus::Error,
            ),
        }
    }

    /// `ProtoDatabaseSelector::OnGetSharedDBClient`.
    fn on_get_shared_db_client(
        self: &Rc<Self>,
        unique_db: Option<Db>,
        unique_db_status: InitStatus,
        use_shared_db: bool,
        callback: InitStatusCallback,
        client: Option<Client>,
        shared_db_status: InitStatus,
    ) {
        if unique_db.is_none() && client.is_none() {
            callback(InitStatus::Error);
            self.on_init_done(ProtoDatabaseInitState::BothUniqueAndSharedFailedOpen);
            return;
        }

        let Some(client) = client else {
            if use_shared_db {
                // If there's no shared client and one is requested we return an
                // error, because it should be created if missing.
                callback(InitStatus::Error);
                self.on_init_done(ProtoDatabaseInitState::SharedDbClientMissingInitFailed);
                return;
            }
            // ProtoLevelDBWrapper::InitWithDatabase() returns kInvalidOperation
            // when a database doesn't exist and create_if_missing is false.
            if shared_db_status == InitStatus::InvalidOperation {
                // If the shared DB doesn't exist and a unique DB is requested
                // then we return the unique DB.
                self.set_db(unique_db);
                callback(InitStatus::Ok);
                self.on_init_done(ProtoDatabaseInitState::SharedDbClientMissingUniqueReturned);
                return;
            }
            // If the shared DB failed to open and a unique DB is requested then
            // we throw an error, as the shared DB may contain unmigrated data.
            callback(InitStatus::Error);
            self.on_init_done(ProtoDatabaseInitState::SharedDbOpenFailed);
            return;
        };

        let Some(unique_db) = unique_db else {
            self.on_missing_unique_db(client, unique_db_status, callback);
            return;
        };

        // Both databases opened correctly. Migrate data and delete old DB if
        // needed.
        if use_shared_db {
            match client.migration_status() {
                MigrationStatus::MIGRATION_NOT_ATTEMPTED
                | MigrationStatus::MIGRATE_TO_UNIQUE_SUCCESSFUL => {
                    // Migrate from unique to shared.
                    self.record(ProtoDatabaseInitState::MigrateToSharedAttempted);
                    self.start_migration(
                        Rc::clone(&unique_db),
                        Rc::clone(&client) as Db,
                        unique_db,
                        client,
                        use_shared_db,
                        callback,
                    );
                }
                MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL => {
                    // Unique db was deleted in previous migration, so nothing to
                    // do here.
                    self.on_migration_cleanup_complete(
                        unique_db,
                        client,
                        use_shared_db,
                        callback,
                        true,
                    );
                }
                MigrationStatus::MIGRATE_TO_SHARED_UNIQUE_TO_BE_DELETED => {
                    // Migration transfer was completed, so just try deleting the
                    // unique db.
                    self.on_migration_transfer_complete(
                        unique_db,
                        client,
                        use_shared_db,
                        callback,
                        true,
                    );
                }
                MigrationStatus::MIGRATE_TO_UNIQUE_SHARED_TO_BE_DELETED => {
                    // Shared db was not deleted in last migration and we want to
                    // use shared db. So, delete stale data, and attempt migration.
                    self.delete_old_data_and_migrate(unique_db, client, use_shared_db, callback);
                }
                _ => self.on_unknown_migration_status(callback),
            }
        } else {
            match client.migration_status() {
                MigrationStatus::MIGRATION_NOT_ATTEMPTED
                | MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL => {
                    // Migrate from shared to unique.
                    self.record(ProtoDatabaseInitState::MigrateToUniqueAttempted);
                    self.start_migration(
                        Rc::clone(&client) as Db,
                        Rc::clone(&unique_db),
                        unique_db,
                        client,
                        use_shared_db,
                        callback,
                    );
                }
                MigrationStatus::MIGRATE_TO_SHARED_UNIQUE_TO_BE_DELETED => {
                    // Unique db was not deleted in last migration and we want to
                    // use unique db. So, delete stale data, and attempt migration.
                    self.delete_old_data_and_migrate(unique_db, client, use_shared_db, callback);
                }
                MigrationStatus::MIGRATE_TO_UNIQUE_SUCCESSFUL => {
                    // Shared db was deleted in previous migration, so nothing to
                    // do here.
                    self.on_migration_cleanup_complete(
                        unique_db,
                        client,
                        use_shared_db,
                        callback,
                        true,
                    );
                }
                MigrationStatus::MIGRATE_TO_UNIQUE_SHARED_TO_BE_DELETED => {
                    // Migration transfer was completed, so just try deleting the
                    // shared db.
                    self.on_migration_transfer_complete(
                        unique_db,
                        client,
                        use_shared_db,
                        callback,
                        true,
                    );
                }
                _ => self.on_unknown_migration_status(callback),
            }
        }
    }

    /// The branch of `OnGetSharedDBClient` where the unique database did not
    /// open and there is a client. The C++ code has the same switch here.
    fn on_missing_unique_db(
        self: &Rc<Self>,
        client: Client,
        unique_db_status: InitStatus,
        callback: InitStatusCallback,
    ) {
        match client.migration_status() {
            MigrationStatus::MIGRATION_NOT_ATTEMPTED => {
                // ProtoLevelDBWrapper::InitWithDatabase() returns kInvalidOperation
                // when a database doesn't exist and create_if_missing is false.
                if unique_db_status == InitStatus::InvalidOperation {
                    // If the unique DB doesn't exist and the migration status is
                    // not attempted then we set the status to migrated to shared
                    // and return the shared DB. We don't check use_shared_db
                    // because we should only get here when use_shared_db is
                    // true, otherwise the unique_db is opened using
                    // create_if_missing.
                    client
                        .update_client_init_metadata(MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL);
                    self.set_db(Some(client as Db));
                    callback(InitStatus::Ok);
                    self.on_init_done(ProtoDatabaseInitState::UniqueDbMissingSharedReturned);
                    return;
                }
                // If the unique DB failed to open and the migration status is not
                // attempted then we return an error, as we don't know if the
                // unique DB contains any data.
                callback(InitStatus::Error);
                self.on_init_done(ProtoDatabaseInitState::UniqueDbOpenFailed);
            }
            MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL
            | MigrationStatus::MIGRATE_TO_SHARED_UNIQUE_TO_BE_DELETED => {
                // If the unique DB failed to open, but the data is located in
                // shared then we use the shared DB. We do the same when the unique
                // DB is marked for deletion because there's no way to delete it.
                // use_shared_db is ignored because we know the data is in shared
                // DB, and there's no way to migrate.
                self.set_db(Some(client as Db));
                callback(InitStatus::Ok);
                self.on_init_done(ProtoDatabaseInitState::MigratedSharedDbOpened);
            }
            MigrationStatus::MIGRATE_TO_UNIQUE_SUCCESSFUL
            | MigrationStatus::MIGRATE_TO_UNIQUE_SHARED_TO_BE_DELETED => {
                if unique_db_status == InitStatus::InvalidOperation {
                    // If unique db does not exist and migration state expects it,
                    // reset the migration state since this is not recoverable, and
                    // return the shared db. Clear the shared db since it might
                    // contain stale data.
                    let this = Rc::clone(self);
                    let to_clear = Rc::clone(&client);
                    to_clear.update_entries_with_remove_filter(
                        KeyValueVector::new(),
                        Some(accept_all()),
                        Box::new(move |shared_cleared| {
                            this.invoke_init_unique_db_missing_shared_cleared(
                                client,
                                callback,
                                shared_cleared,
                            )
                        }),
                    );
                    return;
                }
                // If the unique DB failed to open, and the data is located on it
                // then we throw an error.
                callback(InitStatus::Error);
                self.on_init_done(ProtoDatabaseInitState::UniqueDbOpenFailed);
            }
            _ => self.on_unknown_migration_status(callback),
        }
    }

    /// `ProtoDatabaseSelector::DeleteOldDataAndMigrate`.
    fn delete_old_data_and_migrate(
        self: &Rc<Self>,
        unique_db: Db,
        client: Client,
        use_shared_db: bool,
        callback: InitStatusCallback,
    ) {
        let to_remove_old_data: Db = if use_shared_db {
            Rc::clone(&client) as Db
        } else {
            Rc::clone(&unique_db)
        };
        let this = Rc::clone(self);
        to_remove_old_data.update_entries_with_remove_filter(
            KeyValueVector::new(),
            Some(accept_all()),
            Box::new(move |delete_success| {
                this.maybe_do_migration_on_deleting_old(
                    unique_db,
                    client,
                    callback,
                    use_shared_db,
                    delete_success,
                )
            }),
        );
    }

    /// `ProtoDatabaseSelector::MaybeDoMigrationOnDeletingOld`.
    fn maybe_do_migration_on_deleting_old(
        self: &Rc<Self>,
        unique_db: Db,
        client: Client,
        callback: InitStatusCallback,
        use_shared_db: bool,
        delete_success: bool,
    ) {
        if !delete_success {
            // Old data has not been removed from the database we want to use. We
            // also know that previous attempt of migration failed for same reason.
            // Give up on this database and use the other.
            // This update is not necessary since this was the old value. But
            // update to be clear.
            client.update_client_init_metadata(if use_shared_db {
                MigrationStatus::MIGRATE_TO_UNIQUE_SHARED_TO_BE_DELETED
            } else {
                MigrationStatus::MIGRATE_TO_SHARED_UNIQUE_TO_BE_DELETED
            });
            self.set_db(Some(if use_shared_db {
                unique_db
            } else {
                client as Db
            }));
            callback(InitStatus::Ok);
            self.on_init_done(ProtoDatabaseInitState::DeletionOfOldDataFailed);
            return;
        }

        let (from, to, state) = if use_shared_db {
            (
                Rc::clone(&unique_db),
                Rc::clone(&client) as Db,
                ProtoDatabaseInitState::MigrateToSharedAttempted,
            )
        } else {
            (
                Rc::clone(&client) as Db,
                Rc::clone(&unique_db),
                ProtoDatabaseInitState::MigrateToUniqueAttempted,
            )
        };
        self.record(state);
        self.start_migration(from, to, unique_db, client, use_shared_db, callback);
    }

    /// `ProtoDatabaseSelector::OnMigrationTransferComplete`.
    fn on_migration_transfer_complete(
        self: &Rc<Self>,
        unique_db: Db,
        client: Client,
        use_shared_db: bool,
        callback: InitStatusCallback,
        success: bool,
    ) {
        if success {
            // Call Destroy on the DB we no longer want to use.
            let destroy_target: Db = if use_shared_db {
                Rc::clone(&unique_db)
            } else {
                Rc::clone(&client) as Db
            };
            let this = Rc::clone(self);
            destroy_target.destroy(Box::new(move |destroyed| {
                this.on_migration_cleanup_complete(
                    unique_db,
                    client,
                    use_shared_db,
                    callback,
                    destroyed,
                )
            }));
            return;
        }

        // Failing to transfer the old data means that the requested database to
        // be used could have some bad data. So, mark them to be deleted before
        // use in the next runs.
        client.update_client_init_metadata(if use_shared_db {
            MigrationStatus::MIGRATE_TO_UNIQUE_SHARED_TO_BE_DELETED
        } else {
            MigrationStatus::MIGRATE_TO_SHARED_UNIQUE_TO_BE_DELETED
        });
        self.set_db(Some(if use_shared_db {
            unique_db
        } else {
            client as Db
        }));
        callback(InitStatus::Ok);
        self.on_init_done(if use_shared_db {
            ProtoDatabaseInitState::MigrateToSharedFailed
        } else {
            ProtoDatabaseInitState::MigrateToUniqueFailed
        });
    }

    /// `ProtoDatabaseSelector::OnMigrationCleanupComplete`.
    fn on_migration_cleanup_complete(
        self: &Rc<Self>,
        unique_db: Db,
        client: Client,
        use_shared_db: bool,
        callback: InitStatusCallback,
        success: bool,
    ) {
        // We still return true in our callback below because we do have a
        // database as far as the original caller is concerned. As long as |db_|
        // is assigned, we return true.
        let state = if success {
            client.update_client_init_metadata(if use_shared_db {
                MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL
            } else {
                MigrationStatus::MIGRATE_TO_UNIQUE_SUCCESSFUL
            });
            if use_shared_db {
                ProtoDatabaseInitState::MigrateToSharedSuccess
            } else {
                ProtoDatabaseInitState::MigrateToUniqueSuccess
            }
        } else {
            client.update_client_init_metadata(if use_shared_db {
                MigrationStatus::MIGRATE_TO_SHARED_UNIQUE_TO_BE_DELETED
            } else {
                MigrationStatus::MIGRATE_TO_UNIQUE_SHARED_TO_BE_DELETED
            });
            if use_shared_db {
                ProtoDatabaseInitState::MigrateToUniqueCompleteDeletionFailed
            } else {
                ProtoDatabaseInitState::MigrateToSharedCompleteDeletionFailed
            }
        };
        // Migration transfer was complete. So, we should use the requested
        // database.
        self.set_db(Some(if use_shared_db {
            client as Db
        } else {
            unique_db
        }));
        callback(InitStatus::Ok);
        self.on_init_done(state);
    }

    /// `ProtoDatabaseSelector::InvokeInitUniqueDbMissingSharedCleared`.
    fn invoke_init_unique_db_missing_shared_cleared(
        self: &Rc<Self>,
        client: Client,
        callback: InitStatusCallback,
        shared_cleared: bool,
    ) {
        if !shared_cleared {
            self.on_init_done(ProtoDatabaseInitState::FailureUniqueDbMissingClearSharedFailed);
            callback(InitStatus::Error);
            return;
        }
        // Reset state to migrated to shared since unique db is missing.
        client.update_client_init_metadata(MigrationStatus::MIGRATE_TO_SHARED_SUCCESSFUL);
        self.set_db(Some(client as Db));
        self.on_init_done(ProtoDatabaseInitState::UniqueDbMissingSharedReturned);
        callback(InitStatus::Ok);
    }

    /// The migration of `from` to `to`, then `OnMigrationTransferComplete` with
    /// the two databases and the callback.
    fn start_migration(
        self: &Rc<Self>,
        from: Db,
        to: Db,
        unique_db: Db,
        client: Client,
        use_shared_db: bool,
        callback: InitStatusCallback,
    ) {
        let this = Rc::clone(self);
        do_migration(
            from,
            to,
            self.task_runner.clone(),
            Box::new(move |success| {
                this.on_migration_transfer_complete(
                    unique_db,
                    client,
                    use_shared_db,
                    callback,
                    success,
                )
            }),
        );
    }

    /// The state of a migration that the C++ switch does not name. The C++ code
    /// has no case for it. Here the open fails with the state of a failed open
    /// of both databases.
    fn on_unknown_migration_status(&self, callback: InitStatusCallback) {
        callback(InitStatus::Error);
        self.on_init_done(ProtoDatabaseInitState::BothUniqueAndSharedFailedOpen);
    }

    /// `OnInitDone(state)`: records the state, and runs the pending transactions
    /// on the task runner, in the order they were added.
    fn on_init_done(&self, state: ProtoDatabaseInitState) {
        self.record(state);
        let pending: Vec<Box<dyn FnOnce()>> = {
            let mut selector = self.state.borrow_mut();
            selector.status = SelectorStatus::Done;
            selector.pending_tasks.drain(..).collect()
        };
        for task in pending {
            self.task_runner.post(task);
        }
    }

    /// The `RecordInitState` of the selector, with the histograms of `self`.
    fn record(&self, state: ProtoDatabaseInitState) {
        init_state::record_init_state(&self.histograms, state);
    }

    /// The database in use, if any. The state is not borrowed after this.
    fn current_db(&self) -> Option<Db> {
        self.state.borrow().db.clone()
    }

    /// Replaces `db_`. The old database is dropped after the state is free.
    fn set_db(&self, db: Option<Db>) {
        let old = std::mem::replace(&mut self.state.borrow_mut().db, db);
        drop(old);
    }
}

impl Drop for ProtoDatabaseSelector {
    /// `~ProtoDatabaseSelector`: the database is deleted on the task runner.
    fn drop(&mut self) {
        if let Some(db) = self.state.get_mut().db.take() {
            self.task_runner.post(move || drop(db));
        }
    }
}

/// `RunInitCallbackOnTaskRunner`: runs `callback` with `status` on `task_runner`.
fn run_init_callback_on_task_runner(
    callback: InitStatusCallback,
    task_runner: TaskQueue,
    status: InitStatus,
) {
    task_runner.post(move || callback(status));
}

/// A filter that keeps every key: `base::BindRepeating([](const std::string&
/// key) { return true; })`.
fn accept_all() -> KeyFilter {
    Rc::new(|_key: &[u8]| true)
}

/// `MigrationDelegate::DoMigration(from, to, callback)`: copies the keys and
/// the entries of `from` into `to`, then calls `callback` on `queue` with
/// whether it worked.
///
/// The C++ class works on `UniqueProtoDatabase` only. Here the databases are
/// the traits of this module, so the copy is made by this function. A load
/// that reports success without any entries is treated as a failure.
fn do_migration(from: Db, to: Db, queue: TaskQueue, callback: Box<dyn FnOnce(bool)>) {
    let queue_for_load = queue.clone();
    from.load_keys_and_entries(Box::new(move |success, keys_entries| {
        match (success, keys_entries) {
            (true, Some(keys_entries)) => {
                // Convert the map into the pairs that UpdateEntries takes. The
                // pairs keep the map's key order.
                let entries: KeyValueVector = keys_entries.into_iter().collect();
                // Save the entries in `to`.
                to.update_entries(
                    entries,
                    KeyVector::new(),
                    Box::new(move |saved| {
                        // The C++ code does not check that the entries match after
                        // a successful update, and this port does not either.
                        queue_for_load.post(move || callback(saved));
                    }),
                );
            }
            _ => {
                queue_for_load.post(move || callback(false));
            }
        }
    }));
}

#[cfg(test)]
mod tests;
