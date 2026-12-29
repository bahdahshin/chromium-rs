// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/leveldb_proto/internal/shared_proto_database.{h,cc}`.
//!
//! [`SharedProtoDatabase`] controls one LevelDB database that many clients
//! share. Each client is a [`SharedProtoDatabaseClient`] with its own key prefix.
//! The database keeps a metadata database beside it, with a global record (the
//! corruption count, the failure count and the migration status) and one
//! record per client.
//!
//! Every call that the C++ makes to its task runner is a [`TaskQueue::post`] to
//! the database's own queue. A callback goes back to the queue of its caller
//! (`callback_task_runner` in C++), as in C++.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_proto::components::leveldb_proto::internal::proto::shared_db_metadata::{
    SharedDBMetadataProto, SharedDBMetadataProto_MigrationStatus,
};
use chromium_proto::wire::Message;
use components_history_s1::proto_database::{
    create_simple_options, InitStatus, InitStatusCallback, UpdateCallback,
};
use components_leveldb_proto_s1::leveldb::Options;
use components_leveldb_proto_s1::leveldb_database::{
    DbContext, KeyValueVector, LevelDb, SharedLevelDb,
};
use components_leveldb_proto_s1::proto_leveldb_wrapper::ProtoLevelDbWrapper;
use components_leveldb_proto_s1::unique_proto_database::UniqueProtoDatabase;
use components_segmentation_platform_s6::leveldb_proto::internal::shared_proto_database_provider::SharedProtoDatabase as SharedProtoDatabaseProviderApi;
use components_trusted_vault_s2::shared_proto_database_client_list::ProtoDbType;

use crate::proto_database_selector::{record_init_state, ProtoDatabaseInitState};
use crate::shared_proto_database_client::{ObsoleteClientsCleaner, SharedProtoDatabaseClient};

/// `SharedDBMetadataProto::MigrationStatus`.
pub type MigrationStatus = SharedDBMetadataProto_MigrationStatus;

/// `SharedProtoDatabase::SharedClientInitCallback`.
pub type SharedClientInitCallback = Box<dyn FnOnce(InitStatus, MigrationStatus)>;

/// The callback of `GetClientAsync`: the client, which is absent on a failure,
/// and the status.
pub type GetClientCallback = Box<dyn FnOnce(Option<Box<SharedProtoDatabaseClient>>, InitStatus)>;

/// The metadata database is opened under this name, which is the
/// `ProtoDbTypeToString(SHARED_DB_METADATA)` of C++.
const METADATA_DB_CLIENT_NAME: &str = "Metadata";

/// `kMetadataDatabasePath`: the directory of the metadata database, under the
/// shared database's directory.
const METADATA_DATABASE_PATH: &str = "metadata";

/// `kMaxInitMetaDatabaseAttempts`: the number of attempts within a session to
/// open the metadata database.
const MAX_INIT_META_DATABASE_ATTEMPTS: i32 = 3;

/// `kMaxSharedDbFailuresBeforeDestroy`: the number of consecutive failures when
/// opening the shared database, after which it is destroyed and created again.
const MAX_SHARED_DB_FAILURES_BEFORE_DESTROY: u32 = 5;

/// `kGlobalMetadataKey`: the metadata key of the database as a whole.
const GLOBAL_METADATA_KEY: &str = "__global";

/// The delay of `delete_obsolete_delay_`: `base::Seconds(120)`.
const DEFAULT_DELETE_OBSOLETE_DELAY: TimeDelta = TimeDelta::from_secs(120);

/// `SharedProtoDatabase::InitState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InitState {
    /// Initialization hasn't been attempted.
    NotAttempted,
    /// Initialization is in progress. New requests are queued.
    InProgress,
    /// Initialization succeeded. New requests get the existing database.
    Success,
    /// Initialization failed. New requests get `InitStatus::Error`.
    Failure,
    /// The shared database does not exist. A request with `create_if_missing`
    /// creates it. A request without it gets `InitStatus::InvalidOperation`.
    NotFound,
}

/// `SharedProtoDatabase::InitRequest`.
struct InitRequest {
    callback: SharedClientInitCallback,
    task_runner: TaskQueue,
    client_db_id: String,
}

/// The metadata database of the shared database. In C++ it is a
/// `ProtoDatabase<SharedDBMetadataProto>` from `ProtoDatabaseProvider`. Here it
/// is a [`UniqueProtoDatabase`] of the encoded protos, in the `metadata`
/// directory.
struct MetadataDatabase {
    db: UniqueProtoDatabase,
}

impl MetadataDatabase {
    /// `ProtoDatabaseProvider::GetUniqueDB<SharedDBMetadataProto>`.
    fn new(db_dir: PathBuf, task_runner: TaskQueue, context: DbContext) -> Self {
        let options = Options::from(create_simple_options(false));
        Self {
            db: UniqueProtoDatabase::with_directory(db_dir, options, task_runner, context),
        }
    }

    /// `Init(callback)`.
    fn init(&mut self, callback: InitStatusCallback) {
        self.db.init(METADATA_DB_CLIENT_NAME, callback);
    }

    /// `UpdateEntries(entries_to_save, keys_to_remove, callback)`.
    fn update_entries(
        &self,
        entries_to_save: Vec<(String, SharedDBMetadataProto)>,
        keys_to_remove: Vec<Vec<u8>>,
        callback: UpdateCallback,
    ) {
        let entries: KeyValueVector = entries_to_save
            .into_iter()
            .map(|(key, proto)| (key.into_bytes(), proto.encode()))
            .collect();
        self.db.update_entries(entries, keys_to_remove, callback);
    }

    /// `GetEntry(key, callback)`. A value that does not decode is a failure.
    fn get_entry(
        &self,
        key: &[u8],
        callback: Box<dyn FnOnce(bool, Option<SharedDBMetadataProto>)>,
    ) {
        self.db.get_entry(
            key,
            Box::new(move |success, value| {
                let decoded = value
                    .as_deref()
                    .map(SharedDBMetadataProto::decode)
                    .and_then(Result::ok);
                let ok = success && (value.is_none() || decoded.is_some());
                callback(ok, decoded)
            }),
        );
    }
}

/// `leveldb_proto::SharedProtoDatabase`. Controls one LevelDB database for
/// many clients. It is always owned through an `Rc`, as the C++ owns it through
/// a `scoped_refptr`.
pub struct SharedProtoDatabase {
    /// The `Rc` that this object is owned by, for the callbacks that post to it.
    this: std::rc::Weak<SharedProtoDatabase>,
    /// `task_runner_`: the sequence that sequences `Init` and the state checks.
    task_runner: TaskQueue,
    /// `db_dir_`.
    db_dir: PathBuf,
    /// The environment and the features of the databases.
    context: DbContext,
    /// `db_`: the LevelDB of the shared database.
    db: SharedLevelDb,
    /// `db_wrapper_`.
    db_wrapper: RefCell<ProtoLevelDbWrapper>,
    /// `metadata_db_wrapper_`.
    metadata_db: RefCell<MetadataDatabase>,
    /// `metadata_`: the global metadata. Absent until it is read or created.
    metadata: RefCell<Option<SharedDBMetadataProto>>,
    /// `init_state_`.
    init_state: Cell<InitState>,
    /// `init_status_`: the status that the last initialization gave, which is
    /// used to report corruptions.
    init_status: Cell<InitStatus>,
    /// `outstanding_init_requests_`.
    outstanding_init_requests: RefCell<VecDeque<InitRequest>>,
    /// `create_if_missing_`: whether any request has asked to create the
    /// database.
    create_if_missing: Cell<bool>,
    /// The histograms that `RecordInitState` records into.
    histograms: Histograms,
    /// `delete_obsolete_delay_`.
    delete_obsolete_delay: Cell<TimeDelta>,
    /// `delete_obsolete_task_`: the posted removal of obsolete clients, if any.
    delete_obsolete_task: Cell<Option<TaskId>>,
    /// The removal of the obsolete clients: `DestroyObsoleteSharedProtoDatabaseClients`
    /// is virtual in C++, so the caller supplies it.
    cleaner: Rc<dyn ObsoleteClientsCleaner>,
}

impl SharedProtoDatabase {
    /// `SharedProtoDatabase(client_db_id, db_dir)`. The database runs on a new
    /// task queue. `context` gives the environment that opens the database.
    /// `cleaner` removes the data of the obsolete clients.
    pub fn new(
        client_db_id: &str,
        db_dir: PathBuf,
        context: DbContext,
        cleaner: Rc<dyn ObsoleteClientsCleaner>,
        histograms: Histograms,
    ) -> Rc<Self> {
        let task_runner = TaskQueue::default();
        let db: SharedLevelDb = Rc::new(RefCell::new(LevelDb::new(client_db_id, context.clone())));
        let metadata_db = MetadataDatabase::new(
            db_dir.join(METADATA_DATABASE_PATH),
            task_runner.clone(),
            context.clone(),
        );
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            db_wrapper: RefCell::new(ProtoLevelDbWrapper::new(task_runner.clone())),
            task_runner,
            db_dir,
            context,
            db,
            metadata_db: RefCell::new(metadata_db),
            metadata: RefCell::new(None),
            init_state: Cell::new(InitState::NotAttempted),
            init_status: Cell::new(InitStatus::NotInitialized),
            outstanding_init_requests: RefCell::new(VecDeque::new()),
            create_if_missing: Cell::new(false),
            histograms,
            delete_obsolete_delay: Cell::new(DEFAULT_DELETE_OBSOLETE_DELAY),
            delete_obsolete_task: Cell::new(None),
            cleaner,
        })
    }

    /// The `Rc` that this object is owned by. It is absent only while the
    /// object is being dropped.
    fn strong(&self) -> Option<Rc<Self>> {
        self.this.upgrade()
    }

    /// `database_task_runner_for_testing()`: the queue of the database.
    pub fn database_task_runner_for_testing(&self) -> TaskQueue {
        self.task_runner.clone()
    }

    /// `GetLevelDBForTesting()`: the LevelDB of the shared database.
    pub fn get_level_db_for_testing(&self) -> SharedLevelDb {
        self.db.clone()
    }

    /// `SetDeleteObsoleteDelayForTesting(delay)`.
    pub fn set_delete_obsolete_delay_for_testing(&self, delay: TimeDelta) {
        self.delete_obsolete_delay.set(delay);
    }

    /// `GetDatabaseInitStatusAsync(client_db_id, callback)`. `calling_queue` is
    /// the queue of the caller, which gets the callback.
    pub fn get_database_init_status_async(
        &self,
        _client_db_id: &str,
        callback: InitStatusCallback,
        calling_queue: TaskQueue,
    ) {
        let Some(this) = self.strong() else { return };
        self.task_runner
            .post(move || this.run_init_callback(callback, calling_queue));
    }

    /// `RunInitCallback(callback, callback_task_runner)`.
    fn run_init_callback(&self, callback: InitStatusCallback, callback_task_runner: TaskQueue) {
        let status = self.init_status.get();
        callback_task_runner.post(move || callback(status));
    }

    /// `UpdateClientMetadataAsync(client_db_id, migration_status, callback)`.
    ///
    /// The C++ runs the write at once when the caller is already on the
    /// database sequence. Here it is always posted to the database queue.
    pub fn update_client_metadata_async(
        &self,
        client_db_id: &str,
        migration_status: MigrationStatus,
        callback: UpdateCallback,
    ) {
        let Some(this) = self.strong() else { return };
        let client_db_id = client_db_id.to_string();
        self.task_runner.post(move || {
            this.update_client_metadata_on_queue(client_db_id, migration_status, callback);
        });
    }

    /// The body of [`SharedProtoDatabase::update_client_metadata_async`], on the
    /// database queue.
    fn update_client_metadata_on_queue(
        &self,
        client_db_id: String,
        migration_status: MigrationStatus,
        callback: UpdateCallback,
    ) {
        let corruptions = self
            .metadata
            .borrow()
            .as_ref()
            .map_or(0, SharedDBMetadataProto::corruptions);
        let write_proto = SharedDBMetadataProto {
            corruptions: Some(corruptions),
            migration_status: Some(migration_status),
            ..Default::default()
        };
        self.metadata_db.borrow().update_entries(
            vec![(client_db_id, write_proto)],
            Vec::new(),
            callback,
        );
    }

    /// `GetClientMetadataAsync`. The metadata lookup runs on the database
    /// queue, and the reply goes to `callback_task_runner`.
    fn get_client_metadata_async(
        &self,
        client_db_id: &str,
        callback: SharedClientInitCallback,
        callback_task_runner: TaskQueue,
    ) {
        let Some(this) = self.strong() else { return };
        let client_db_id = client_db_id.to_string();
        let key = client_db_id.clone().into_bytes();
        self.metadata_db.borrow().get_entry(
            &key,
            Box::new(move |success, proto| {
                this.on_get_client_metadata(
                    &client_db_id,
                    callback,
                    callback_task_runner,
                    success,
                    proto,
                );
            }),
        );
    }

    /// `OnGetClientMetadata`. The callback runs on `callback_task_runner`, which
    /// is the sequence that `Init` was called from.
    fn on_get_client_metadata(
        &self,
        client_db_id: &str,
        callback: SharedClientInitCallback,
        callback_task_runner: TaskQueue,
        success: bool,
        proto: Option<SharedDBMetadataProto>,
    ) {
        let histograms = self.histograms.clone();
        // If fetching the metadata failed, the error is ignored.
        if !success {
            run_init_status_callback_on_calling_sequence(
                &histograms,
                callback,
                callback_task_runner,
                InitStatus::Ok,
                MigrationStatus::MIGRATION_NOT_ATTEMPTED,
                ProtoDatabaseInitState::SharedDbMetadataLoadFailed,
            );
            return;
        }
        let proto = match proto {
            Some(proto) if proto.has_migration_status() => proto,
            _ => {
                // No record for this client yet: write one.
                self.update_client_metadata_async(
                    client_db_id,
                    MigrationStatus::MIGRATION_NOT_ATTEMPTED,
                    Box::new(move |_update_success| {
                        // The update result does not matter: the next time, the
                        // corruption and migration status are reset to 0.
                        run_init_status_callback_on_calling_sequence(
                            &histograms,
                            callback,
                            callback_task_runner,
                            InitStatus::Ok,
                            MigrationStatus::MIGRATION_NOT_ATTEMPTED,
                            ProtoDatabaseInitState::SharedDbMetadataWriteFailed,
                        );
                    }),
                );
                return;
            }
        };

        // The status of the database is OK. It is corrupt if the metadata
        // disagrees.
        let stored_corruptions = self
            .metadata
            .borrow()
            .as_ref()
            .map_or(0, SharedDBMetadataProto::corruptions);
        let is_corrupt = stored_corruptions != proto.corruptions();
        run_init_status_callback_on_calling_sequence(
            &histograms,
            callback,
            callback_task_runner,
            if is_corrupt {
                InitStatus::Corrupt
            } else {
                InitStatus::Ok
            },
            proto.migration_status(),
            if is_corrupt {
                ProtoDatabaseInitState::SharedDbClientCorrupt
            } else {
                ProtoDatabaseInitState::SharedDbClientSuccess
            },
        );
    }

    /// `CheckCorruptionAndRunInitCallback`. It uses the status that the
    /// database holds, not the `status` argument, as C++ does.
    fn check_corruption_and_run_init_callback(
        &self,
        client_db_id: &str,
        callback: SharedClientInitCallback,
        callback_task_runner: TaskQueue,
    ) {
        if self.init_status.get() == InitStatus::Ok {
            self.get_client_metadata_async(client_db_id, callback, callback_task_runner);
            return;
        }
        run_init_status_callback_on_calling_sequence(
            &self.histograms,
            callback,
            callback_task_runner,
            self.init_status.get(),
            MigrationStatus::MIGRATION_NOT_ATTEMPTED,
            ProtoDatabaseInitState::SharedLevelDbInitFailure,
        );
    }

    /// `Init(create_if_missing, client_db_id, callback, callback_task_runner)`.
    ///
    /// Setting `create_if_missing` to false lets a client test whether the
    /// shared database exists, which helps to migrate data from it to a unique
    /// database. Clients that use the shared database should all ask with true,
    /// because the order of calls with different values can matter.
    fn init(
        &self,
        create_if_missing: bool,
        client_db_id: String,
        callback: SharedClientInitCallback,
        callback_task_runner: TaskQueue,
    ) {
        // Create the database if any request asked for it.
        self.create_if_missing
            .set(create_if_missing || self.create_if_missing.get());

        match self.init_state.get() {
            InitState::NotAttempted => {
                self.push_init_request(callback, callback_task_runner, client_db_id);
                self.init_state.set(InitState::InProgress);
                // First, initialize the metadata database.
                self.init_metadata_database(0, false);
            }
            InitState::InProgress => {
                self.push_init_request(callback, callback_task_runner, client_db_id);
            }
            // Already succeeded: check the corruption status and run the callback.
            InitState::Success => {
                self.check_corruption_and_run_init_callback(
                    &client_db_id,
                    callback,
                    callback_task_runner,
                );
            }
            // Already failed: run the callback with Error.
            InitState::Failure => {
                run_init_status_callback_on_calling_sequence(
                    &self.histograms,
                    callback,
                    callback_task_runner,
                    InitStatus::Error,
                    MigrationStatus::MIGRATION_NOT_ATTEMPTED,
                    ProtoDatabaseInitState::SharedLevelDbInitFailure,
                );
            }
            InitState::NotFound => {
                if self.create_if_missing.get() {
                    // The shared database does not exist and must be created:
                    // skip the metadata database and initialize the shared
                    // database directly.
                    debug_assert!(self.metadata.borrow().is_some());
                    self.init_state.set(InitState::InProgress);
                    self.push_init_request(callback, callback_task_runner, client_db_id);
                    self.init_database();
                } else {
                    // The shared database does not exist, and must not be
                    // created: the callback gets InvalidOperation (not found).
                    run_init_status_callback_on_calling_sequence(
                        &self.histograms,
                        callback,
                        callback_task_runner,
                        InitStatus::InvalidOperation,
                        MigrationStatus::MIGRATION_NOT_ATTEMPTED,
                        ProtoDatabaseInitState::SharedDbClientMissing,
                    );
                }
            }
        }
    }

    /// `outstanding_init_requests_.emplace(...)`.
    fn push_init_request(
        &self,
        callback: SharedClientInitCallback,
        task_runner: TaskQueue,
        client_db_id: String,
    ) {
        self.outstanding_init_requests
            .borrow_mut()
            .push_back(InitRequest {
                callback,
                task_runner,
                client_db_id,
            });
    }

    /// `ProcessInitRequests(status)`: runs every queued request, in order.
    ///
    /// The `status` argument is passed on to each request, which does not read
    /// it, as in C++.
    fn process_init_requests(&self, _status: InitStatus) {
        debug_assert!(!self.outstanding_init_requests.borrow().is_empty());
        loop {
            // The borrow ends before the callback runs, since it can queue more.
            let request = self.outstanding_init_requests.borrow_mut().pop_front();
            let Some(request) = request else { break };
            self.check_corruption_and_run_init_callback(
                &request.client_db_id,
                request.callback,
                request.task_runner,
            );
        }
    }

    /// `InitMetadataDatabase(attempt, corruption)`.
    fn init_metadata_database(&self, attempt: i32, corruption: bool) {
        // The C++ code does not yet decide what to destroy on corruption, so the
        // corruption flag is only passed on to the completion step.
        let Some(this) = self.strong() else { return };
        self.metadata_db.borrow_mut().init(Box::new(move |status| {
            this.on_metadata_init_complete(attempt, corruption, status);
        }));
    }

    /// `OnMetadataInitComplete(attempt, corruption, status)`.
    fn on_metadata_init_complete(&self, attempt: i32, corruption: bool, status: InitStatus) {
        if status != InitStatus::Ok {
            // The metadata database is crucial, so some attempts are allowed. A
            // corrupt one gets at least one retry, which creates it again.
            if attempt < MAX_INIT_META_DATABASE_ATTEMPTS {
                self.init_metadata_database(attempt + 1, corruption);
                return;
            }
            self.init_state.set(InitState::Failure);
            self.init_status.set(InitStatus::Error);
            self.process_init_requests(InitStatus::Error);
            return;
        }

        // Read or initialize the corruption count of this database. If
        // `corruption` is true, the count starts at 1, so that every database is
        // treated as corrupt, because the shared database cannot be trusted.
        let Some(this) = self.strong() else { return };
        self.metadata_db.borrow().get_entry(
            GLOBAL_METADATA_KEY.as_bytes(),
            Box::new(move |success, proto| {
                this.on_get_global_metadata(corruption, success, proto);
            }),
        );
    }

    /// `OnGetGlobalMetadata(corruption, success, proto)`.
    fn on_get_global_metadata(
        &self,
        corruption: bool,
        success: bool,
        proto: Option<SharedDBMetadataProto>,
    ) {
        if let (true, Some(proto)) = (success, proto) {
            // It existed, so keep it as the metadata.
            let failure_count = proto.failure_count();
            *self.metadata.borrow_mut() = Some(proto);

            if failure_count >= MAX_SHARED_DB_FAILURES_BEFORE_DESTROY {
                let Some(this) = self.strong() else { return };
                ProtoLevelDbWrapper::destroy_directory(
                    &self.db_dir,
                    &self.task_runner,
                    Rc::clone(&self.context.env),
                    Box::new(move |success| this.on_destroy_shared_database(success)),
                );
                return;
            }

            self.init_database();
            return;
        }

        // The global metadata could not be read, so it is created now.
        *self.metadata.borrow_mut() = Some(SharedDBMetadataProto {
            corruptions: Some(if corruption { 1 } else { 0 }),
            migration_status: None,
            failure_count: Some(0),
            unknown_fields: Vec::new(),
        });
        let Some(this) = self.strong() else { return };
        self.commit_updated_global_metadata(Box::new(move |success| {
            this.on_write_metadata_at_init(success);
        }));
    }

    /// `OnWriteMetadataAtInit(success)`.
    fn on_write_metadata_at_init(&self, success: bool) {
        // A single failed write is not retried, so a broken metadata database
        // fails the whole initialization.
        if !success {
            self.init_state.set(InitState::Failure);
            self.init_status.set(InitStatus::Error);
            self.process_init_requests(InitStatus::Error);
            return;
        }
        self.init_database();
    }

    /// `OnDestroySharedDatabase(success)`.
    fn on_destroy_shared_database(&self, success: bool) {
        if success {
            // Destroying only deletes files, which fails less often than
            // opening. On a failure the count is kept, and the next session tries
            // again. Otherwise the database is opened normally.
            if let Some(metadata) = self.metadata.borrow_mut().as_mut() {
                metadata.failure_count = Some(0);
            }
            // The metadata is committed, but a failure is ignored.
            self.commit_updated_global_metadata(Box::new(|_success| {}));
        }
        record_init_state(
            &self.histograms,
            if success {
                ProtoDatabaseInitState::DeletedSharedDbOnRepeatedFailures
            } else {
                ProtoDatabaseInitState::DeletionOfSharedDbFailed
            },
        );
        self.init_database();
    }

    /// `InitDatabase()`.
    fn init_database(&self) {
        let Some(this) = self.strong() else { return };
        let create_if_missing = self.create_if_missing.get();
        let mut options = Options::from(create_simple_options(false));
        options.create_if_missing = create_if_missing;
        // The wrapper runs on the queue that `Init` runs on, so `on_database_init`
        // runs on the same sequence. Callers that use the same queue can rely on
        // the init state being final after `Init`.
        self.db_wrapper.borrow_mut().init_with_database(
            Rc::clone(&self.db),
            &self.db_dir,
            &options,
            false,
            Box::new(move |status| this.on_database_init(create_if_missing, status)),
        );
    }

    /// `OnDatabaseInit(create_if_missing, status)`.
    fn on_database_init(&self, create_if_missing: bool, status: InitStatus) {
        // A corrupt database: count the corruption, in memory and on disk.
        if status == InitStatus::Corrupt {
            // If this write fails, the init callback gets an error. A failed
            // write means the metadata database is in trouble.
            if let Some(metadata) = self.metadata.borrow_mut().as_mut() {
                metadata.corruptions = Some(metadata.corruptions().wrapping_add(1));
                metadata.failure_count = Some(metadata.failure_count().wrapping_add(1));
            }
            let Some(this) = self.strong() else { return };
            self.commit_updated_global_metadata(Box::new(move |success| {
                this.on_update_corruption_count_at_init(success);
            }));
            return;
        }

        // The previous initialization did not create the database, but this
        // request asks for it. Initialize again, now creating it.
        if self.create_if_missing.get()
            && !create_if_missing
            && status == InitStatus::InvalidOperation
        {
            debug_assert!(matches!(
                self.init_state.get(),
                InitState::InProgress | InitState::NotFound
            ));
            self.init_database();
            return;
        }

        self.init_status.set(status);
        match status {
            InitStatus::Ok => self.init_state.set(InitState::Success),
            InitStatus::InvalidOperation => {
                debug_assert!(!self.create_if_missing.get());
                self.init_state.set(InitState::NotFound);
            }
            InitStatus::Error | InitStatus::NotInitialized | InitStatus::Corrupt => {
                self.init_state.set(InitState::Failure);
            }
        }

        self.process_init_requests(status);

        if self.init_state.get() == InitState::Success {
            // Keep the shared database alive until the removal of the obsolete
            // clients is done, or until `shutdown` cancels it.
            self.schedule_destroy_obsolete_clients();
        }

        if let Some(metadata) = self.metadata.borrow_mut().as_mut() {
            if self.init_state.get() == InitState::Success {
                metadata.failure_count = Some(0);
            } else {
                metadata.failure_count = Some(metadata.failure_count().wrapping_add(1));
            }
        }
        // A failed commit is ignored.
        self.commit_updated_global_metadata(Box::new(|_success| {}));
    }

    /// Posts the removal of the obsolete clients, after the delay. A task that
    /// is already posted is cancelled. The posted task holds a `Weak`, so that a
    /// pending removal does not keep the database alive.
    fn schedule_destroy_obsolete_clients(&self) {
        if let Some(previous) = self.delete_obsolete_task.take() {
            self.task_runner.cancel(previous);
        }
        let this = self.this.clone();
        let delay = self.delete_obsolete_delay.get();
        let id = self.task_runner.post_delayed(delay, move || {
            let Some(this) = this.upgrade() else { return };
            // The `done` callback keeps the database alive until the removal ends.
            let keep_shared_db_alive = Rc::clone(&this);
            let done: UpdateCallback = Box::new(move |_success| drop(keep_shared_db_alive));
            this.destroy_obsolete_shared_proto_database_clients(done);
        });
        self.delete_obsolete_task.set(Some(id));
    }

    /// `OnUpdateCorruptionCountAtInit(success)`.
    fn on_update_corruption_count_at_init(&self, success: bool) {
        // A failed write of the counter gives an error. Clients must not keep
        // persisting data when a metadata record could not be loaded.
        self.init_state.set(if success {
            InitState::Success
        } else {
            InitState::Failure
        });
        self.init_status.set(if success {
            InitStatus::Corrupt
        } else {
            InitStatus::Error
        });
        self.process_init_requests(self.init_status.get());
    }

    /// `CommitUpdatedGlobalMetadata(callback)`: writes the global metadata.
    fn commit_updated_global_metadata(&self, callback: UpdateCallback) {
        let write_proto = self.metadata.borrow().clone().unwrap_or_default();
        self.metadata_db.borrow().update_entries(
            vec![(GLOBAL_METADATA_KEY.to_string(), write_proto)],
            Vec::new(),
            callback,
        );
    }

    /// `GetClientInternal(db_type)`: a client that uses the database through its
    /// own wrapper.
    fn get_client_internal(&self, db_type: ProtoDbType) -> Box<SharedProtoDatabaseClient> {
        Box::new(SharedProtoDatabaseClient::new(
            ProtoLevelDbWrapper::with_database(self.task_runner.clone(), Rc::clone(&self.db)),
            db_type,
            self.this.clone(),
        ))
    }

    /// `GetClientAsync(db_type, create_if_missing, callback)`. `calling_queue` is
    /// the queue of the caller, which gets `callback`.
    pub fn get_client_async(
        &self,
        db_type: ProtoDbType,
        create_if_missing: bool,
        calling_queue: TaskQueue,
        callback: GetClientCallback,
    ) {
        let client = self.get_client_internal(db_type);
        let client_db_id = client.client_db_id().to_string();
        let Some(this) = self.strong() else { return };
        self.task_runner.post(move || {
            let reply_queue = calling_queue.clone();
            this.init(
                create_if_missing,
                client_db_id,
                Box::new(move |status, migration_status| {
                    get_client_init_callback(
                        callback,
                        client,
                        status,
                        migration_status,
                        reply_queue,
                    );
                }),
                calling_queue,
            );
        });
    }

    /// `GetClientForTesting(db_type, create_if_missing, callback)`. The client is
    /// returned at once. It may only be used if `callback` reports success.
    /// `calling_queue` is the queue of the caller, which gets `callback`.
    pub fn get_client_for_testing(
        &self,
        db_type: ProtoDbType,
        create_if_missing: bool,
        callback: SharedClientInitCallback,
        calling_queue: TaskQueue,
    ) -> Box<SharedProtoDatabaseClient> {
        let client = self.get_client_internal(db_type);
        let client_db_id = client.client_db_id().to_string();
        if let Some(this) = self.strong() {
            self.task_runner.post(move || {
                this.init(create_if_missing, client_db_id, callback, calling_queue);
            });
        }
        client
    }

    /// `DestroyObsoleteSharedProtoDatabaseClients(done)`: the removal of the
    /// data of the obsolete clients. `done` runs once it is finished.
    fn destroy_obsolete_shared_proto_database_clients(&self, done: UpdateCallback) {
        // A wrapper for the removal, as each client has one. One wrapper serves
        // all the clients, and it is dropped when the removal is done.
        let db_wrapper =
            ProtoLevelDbWrapper::with_database(self.task_runner.clone(), Rc::clone(&self.db));
        self.cleaner
            .destroy_obsolete_shared_proto_database_clients(db_wrapper, done);
    }

    /// `Shutdown()`: cancels the removal of the obsolete clients.
    ///
    /// The C++ posts this call to the database sequence when the caller is on
    /// another sequence. A [`TaskQueue`] is single-threaded, so the task is
    /// cancelled at once.
    pub fn shutdown(&self) {
        if let Some(id) = self.delete_obsolete_task.take() {
            self.task_runner.cancel(id);
        }
    }
}

/// `RunInitStatusCallbackOnCallingSequence`: records the state, then posts the
/// callback to the caller's queue.
fn run_init_status_callback_on_calling_sequence(
    histograms: &Histograms,
    callback: SharedClientInitCallback,
    callback_task_runner: TaskQueue,
    status: InitStatus,
    migration_status: MigrationStatus,
    metric: ProtoDatabaseInitState,
) {
    record_init_state(histograms, metric);
    callback_task_runner.post(move || callback(status, migration_status));
}

/// `GetClientInitCallback`: keeps the client only if the status is OK or
/// corrupt, sets its migration status, and posts the callback to the caller.
fn get_client_init_callback(
    callback: GetClientCallback,
    client: Box<SharedProtoDatabaseClient>,
    status: InitStatus,
    migration_status: MigrationStatus,
    current_task_runner: TaskQueue,
) {
    let mut client = if status != InitStatus::Ok && status != InitStatus::Corrupt {
        None
    } else {
        Some(client)
    };
    // The metadata database was already updated.
    if let Some(client) = client.as_mut() {
        client.set_migration_status(migration_status);
    }
    current_task_runner.post(move || callback(client, status));
}

impl SharedProtoDatabaseProviderApi for SharedProtoDatabase {
    fn shutdown(&self) {
        SharedProtoDatabase::shutdown(self);
    }

    fn set_delete_obsolete_delay_for_testing(&self, delay: TimeDelta) {
        SharedProtoDatabase::set_delete_obsolete_delay_for_testing(self, delay);
    }
}

#[cfg(test)]
mod tests;
