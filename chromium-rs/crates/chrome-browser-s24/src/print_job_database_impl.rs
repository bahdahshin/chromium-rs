// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/printing/history/print_job_database_impl.{h,cc}`.
//!
//! The database keeps a cache of every print job, so that reads do not wait
//! for the storage. A request that comes before the database is initialized
//! waits in a queue, and runs when the initialization has finished. After a
//! failed initialization, every request gets `false` at once.
//!
//! Callbacks run on the [`TaskQueue`] that is given to [`PrintJobDatabaseImpl::new`],
//! never inside the call that takes them. A callback of the storage that
//! comes back after the database was dropped does nothing, and neither do the
//! queued requests that were waiting for the initialization.
//!
//! The storage is a [`ProtoDatabase`] from the [`ProtoDatabaseProvider`]. The
//! C++ posts requests to a database sequence of its own. This port runs the
//! storage's requests on the same queue as the callers.
//!
//! The entries are keyed by the bytes of the print job id, the key of the
//! storage.
//!
//! # Panics
//!
//! `initialize` panics if the database is not in its first state, as the C++
//! `CHECK_EQ` ends the process. A storage status other than `Ok` or `Error`
//! panics, as the C++ `NOTREACHED()` does.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::rc::Rc;

use chrome_browser_s23::print_job_database::{
    DeletePrintJobsCallback, GetPrintJobsCallback, GetPrintJobsFromProtoDatabaseCallback,
    InitializeCallback, PrintJobDatabase, SavePrintJobCallback,
};
use chrome_browser_s23::print_job_info::PrintJobInfo;
use chromium_base::task::TaskQueue;
use components_history_s1::proto_database::InitStatus as DbInitStatus;
use components_segmentation_platform_s6::leveldb_proto::public::proto_database_provider::{
    BoxedProtoDatabase, ProtoDatabaseFactory, ProtoDatabaseProvider,
};
use components_trusted_vault_s2::shared_proto_database_client_list::ProtoDbType;

/// `kPrintJobDatabaseName`.
const PRINT_JOB_DATABASE_NAME: &str = "PrintJobDatabase";

/// `kMaxInitializeAttempts`: how many times the initialization is tried again
/// after an error.
const MAX_INITIALIZE_ATTEMPTS: i32 = 3;

/// `PrintJobDatabaseImpl::InitStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InitStatus {
    Uninitialized,
    Pending,
    Initialized,
    Failed,
}

/// The state that the requests and the callbacks change.
struct State {
    init_status: InitStatus,
    /// `initialize_attempts_`.
    initialize_attempts: i32,
    /// `cache_`: the print jobs, by the bytes of their id.
    cache: BTreeMap<Vec<u8>, PrintJobInfo>,
    /// `deferred_callbacks_`: the requests that wait for the initialization.
    deferred_callbacks: VecDeque<Box<dyn FnOnce()>>,
}

/// What the database and the callbacks of the storage share. A callback of the
/// storage holds a `Weak` reference to it, so that the storage does not keep
/// the database alive.
struct Shared {
    queue: TaskQueue,
    database: RefCell<BoxedProtoDatabase<PrintJobInfo, PrintJobInfo>>,
    state: RefCell<State>,
}

/// `PrintJobDatabaseImpl`.
pub struct PrintJobDatabaseImpl {
    shared: Rc<Shared>,
}

impl PrintJobDatabaseImpl {
    /// `PrintJobDatabaseImpl(database_provider, profile_path)`. The storage is
    /// the database in the folder `PrintJobDatabase` of `profile_path`.
    pub fn new<F: ProtoDatabaseFactory + 'static>(
        database_provider: &ProtoDatabaseProvider<F>,
        profile_path: &Path,
        task_queue: TaskQueue,
    ) -> Self {
        let database_path = profile_path.join(PRINT_JOB_DATABASE_NAME);
        let database = database_provider.get_db::<PrintJobInfo, PrintJobInfo>(
            ProtoDbType::PrintJobDatabase,
            database_path,
            task_queue.clone(),
        );
        PrintJobDatabaseImpl {
            shared: Rc::new(Shared {
                queue: task_queue,
                database: RefCell::new(database),
                state: RefCell::new(State {
                    init_status: InitStatus::Uninitialized,
                    initialize_attempts: 0,
                    cache: BTreeMap::new(),
                    deferred_callbacks: VecDeque::new(),
                }),
            }),
        }
    }

    /// `GetPrintJobsFromProtoDatabase`. The C++ keeps it private, and only its
    /// test calls it, so it is public here to be used by that test.
    pub fn get_print_jobs_from_proto_database(
        &mut self,
        callback: GetPrintJobsFromProtoDatabaseCallback,
    ) {
        get_print_jobs_from_proto_database_on(&self.shared, callback);
    }
}

impl PrintJobDatabase for PrintJobDatabaseImpl {
    fn initialize(&mut self, callback: InitializeCallback) {
        let status = self.shared.state.borrow().init_status;
        if status == InitStatus::Pending {
            // The callback is dropped. The first call is the one that answers.
            return;
        }
        assert_eq!(status, InitStatus::Uninitialized);
        self.shared.state.borrow_mut().init_status = InitStatus::Pending;
        let weak = Rc::downgrade(&self.shared);
        self.shared
            .database
            .borrow_mut()
            .init(Box::new(move |status| {
                if let Some(shared) = weak.upgrade() {
                    on_initialized(&shared, callback, status);
                }
            }));
    }

    fn is_initialized(&mut self) -> bool {
        self.shared.state.borrow().init_status == InitStatus::Initialized
    }

    fn save_print_job(&mut self, print_job_info: &PrintJobInfo, callback: SavePrintJobCallback) {
        save_print_job_on(&self.shared, print_job_info.clone(), callback);
    }

    fn delete_print_jobs(&mut self, ids: &[String], callback: DeletePrintJobsCallback) {
        let keys = ids.iter().map(|id| id.as_bytes().to_vec()).collect();
        delete_print_jobs_on(&self.shared, keys, callback);
    }

    fn clear(&mut self, callback: DeletePrintJobsCallback) {
        clear_on(&self.shared, callback);
    }

    fn get_print_jobs(&mut self, callback: GetPrintJobsCallback) {
        get_print_jobs_on(&self.shared, callback);
    }
}

/// Runs `task` on the queue, after the current call has returned.
fn post(shared: &Shared, task: impl FnOnce() + 'static) {
    shared.queue.post(task);
}

/// Keeps `task` to run with the database once it is initialized. The task does
/// nothing if the database was dropped by then.
fn defer(shared: &Rc<Shared>, task: impl FnOnce(Rc<Shared>) + 'static) {
    let weak = Rc::downgrade(shared);
    shared
        .state
        .borrow_mut()
        .deferred_callbacks
        .push_back(Box::new(move || {
            if let Some(shared) = weak.upgrade() {
                task(shared);
            }
        }));
}

/// `SavePrintJob`.
fn save_print_job_on(
    shared: &Rc<Shared>,
    print_job_info: PrintJobInfo,
    callback: SavePrintJobCallback,
) {
    let status = shared.state.borrow().init_status;
    match status {
        InitStatus::Failed => {
            post(shared, move || callback(false));
            return;
        }
        InitStatus::Initialized => {}
        InitStatus::Uninitialized | InitStatus::Pending => {
            defer(shared, move |shared| {
                save_print_job_on(&shared, print_job_info, callback);
            });
            return;
        }
    }

    let key = print_job_info.id.as_bytes().to_vec();
    shared
        .state
        .borrow_mut()
        .cache
        .insert(key.clone(), print_job_info.clone());
    let weak = Rc::downgrade(shared);
    let saved_key = key.clone();
    shared.database.borrow_mut().update_entries(
        vec![(key, print_job_info)],
        Vec::new(),
        Box::new(move |success| {
            if let Some(shared) = weak.upgrade() {
                on_print_job_saved(&shared, &saved_key, callback, success);
            }
        }),
    );
}

/// `OnPrintJobSaved`.
fn on_print_job_saved(shared: &Shared, key: &[u8], callback: SavePrintJobCallback, success: bool) {
    if !success {
        shared.state.borrow_mut().cache.remove(key);
    }
    post(shared, move || callback(success));
}

/// `DeletePrintJobs`. The ids are the bytes of the print job ids.
fn delete_print_jobs_on(shared: &Rc<Shared>, ids: Vec<Vec<u8>>, callback: DeletePrintJobsCallback) {
    let status = shared.state.borrow().init_status;
    match status {
        InitStatus::Failed => {
            post(shared, move || callback(false));
            return;
        }
        InitStatus::Initialized => {}
        InitStatus::Uninitialized | InitStatus::Pending => {
            defer(shared, move |shared| {
                delete_print_jobs_on(&shared, ids, callback);
            });
            return;
        }
    }

    let weak = Rc::downgrade(shared);
    let deleted = ids.clone();
    shared.database.borrow_mut().update_entries(
        Vec::new(),
        ids,
        Box::new(move |success| {
            if let Some(shared) = weak.upgrade() {
                on_print_jobs_deleted(&shared, &deleted, callback, success);
            }
        }),
    );
}

/// `Clear`: deletes every print job that is in the cache.
fn clear_on(shared: &Rc<Shared>, callback: DeletePrintJobsCallback) {
    let status = shared.state.borrow().init_status;
    match status {
        InitStatus::Failed => {
            post(shared, move || callback(false));
            return;
        }
        InitStatus::Initialized => {}
        InitStatus::Uninitialized | InitStatus::Pending => {
            defer(shared, move |shared| clear_on(&shared, callback));
            return;
        }
    }

    let ids: Vec<Vec<u8>> = shared
        .state
        .borrow()
        .cache
        .values()
        .map(|info| info.id.as_bytes().to_vec())
        .collect();
    let weak = Rc::downgrade(shared);
    let deleted = ids.clone();
    shared.database.borrow_mut().update_entries(
        Vec::new(),
        ids,
        Box::new(move |success| {
            if let Some(shared) = weak.upgrade() {
                on_print_jobs_deleted(&shared, &deleted, callback, success);
            }
        }),
    );
}

/// `OnPrintJobsDeleted`.
fn on_print_jobs_deleted(
    shared: &Shared,
    ids: &[Vec<u8>],
    callback: DeletePrintJobsCallback,
    success: bool,
) {
    if success {
        let mut state = shared.state.borrow_mut();
        for id in ids {
            state.cache.remove(id);
        }
    }
    post(shared, move || callback(success));
}

/// `GetPrintJobs`: answers with the print jobs of the cache.
fn get_print_jobs_on(shared: &Rc<Shared>, callback: GetPrintJobsCallback) {
    let status = shared.state.borrow().init_status;
    match status {
        InitStatus::Failed => {
            post(shared, move || callback(false, Vec::new()));
            return;
        }
        InitStatus::Initialized => {}
        InitStatus::Uninitialized | InitStatus::Pending => {
            defer(shared, move |shared| get_print_jobs_on(&shared, callback));
            return;
        }
    }

    let entries: Vec<PrintJobInfo> = shared.state.borrow().cache.values().cloned().collect();
    post(shared, move || callback(true, entries));
}

/// `OnInitialized`.
fn on_initialized(shared: &Rc<Shared>, callback: InitializeCallback, status: DbInitStatus) {
    match status {
        DbInitStatus::Error => {
            let attempts = shared.state.borrow().initialize_attempts;
            if attempts < MAX_INITIALIZE_ATTEMPTS {
                shared.state.borrow_mut().initialize_attempts += 1;
                let weak = Rc::downgrade(shared);
                shared.database.borrow_mut().init(Box::new(move |status| {
                    if let Some(shared) = weak.upgrade() {
                        on_initialized(&shared, callback, status);
                    }
                }));
            } else {
                finish_initialization(shared, callback, false);
            }
        }
        DbInitStatus::Ok => {
            let weak = Rc::downgrade(shared);
            shared.database.borrow_mut().load_keys_and_entries(Box::new(
                move |success, entries| {
                    if let Some(shared) = weak.upgrade() {
                        on_keys_and_entries_loaded(&shared, callback, success, entries);
                    }
                },
            ));
        }
        DbInitStatus::InvalidOperation | DbInitStatus::NotInitialized | DbInitStatus::Corrupt => {
            unreachable!("PrintJobDatabaseImpl::OnInitialized: unexpected status {status:?}")
        }
    }
}

/// `OnKeysAndEntriesLoaded`. Entries that are already cached are kept.
fn on_keys_and_entries_loaded(
    shared: &Rc<Shared>,
    callback: InitializeCallback,
    success: bool,
    entries: Option<BTreeMap<Vec<u8>, PrintJobInfo>>,
) {
    if let (true, Some(entries)) = (success, entries) {
        let mut state = shared.state.borrow_mut();
        for (key, info) in entries {
            state.cache.entry(key).or_insert(info);
        }
    }
    finish_initialization(shared, callback, success);
}

/// `FinishInitialization`: answers the initialization, then runs the requests
/// that waited for it, even when it failed, so that no caller waits forever.
fn finish_initialization(shared: &Rc<Shared>, callback: InitializeCallback, success: bool) {
    shared.state.borrow_mut().init_status = if success {
        InitStatus::Initialized
    } else {
        InitStatus::Failed
    };
    post(shared, move || callback(success));
    let deferred = std::mem::take(&mut shared.state.borrow_mut().deferred_callbacks);
    for task in deferred {
        post(shared, task);
    }
}

/// `GetPrintJobsFromProtoDatabase`: reads every entry from the storage.
fn get_print_jobs_from_proto_database_on(
    shared: &Rc<Shared>,
    callback: GetPrintJobsFromProtoDatabaseCallback,
) {
    let status = shared.state.borrow().init_status;
    match status {
        InitStatus::Failed => {
            post(shared, move || callback(false, None));
            return;
        }
        InitStatus::Initialized => {}
        InitStatus::Uninitialized | InitStatus::Pending => {
            defer(shared, move |shared| {
                get_print_jobs_from_proto_database_on(&shared, callback);
            });
            return;
        }
    }

    let weak = Rc::downgrade(shared);
    shared
        .database
        .borrow_mut()
        .load_entries(Box::new(move |success, entries| {
            if let Some(shared) = weak.upgrade() {
                post(&shared, move || callback(success, entries));
            }
        }));
}

#[cfg(test)]
mod tests {
    use std::any::Any;
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;

    use chrome_browser_s23::print_job_database::{
        DeletePrintJobsCallback, GetPrintJobsCallback, PrintJobDatabase, SavePrintJobCallback,
    };
    use chrome_browser_s23::print_job_info::PrintJobInfo;
    use chromium_base::task::{RunLoop, TaskQueue};
    use components_history_s1::proto_database::{
        InitStatus as DbInitStatus, InitStatusCallback, InternalLoadCallback,
        InternalLoadKeysAndEntriesCallback, KeyEntryVector, KeyFilter, KeyIteratorController,
        LoadKeysCallback, DestroyCallback, InternalGetCallback, ProtoDatabase, SimpleOptions,
        UpdateCallback,
    };
    use components_segmentation_platform_s6::leveldb_proto::internal::shared_proto_database_provider::{
        SharedProtoDatabase, SharedProtoDatabaseProvider,
    };
    use components_segmentation_platform_s6::leveldb_proto::public::proto_database_provider::{
        BoxedProtoDatabase, ProtoDatabaseFactory, ProtoDatabaseProvider,
    };
    use components_trusted_vault_s2::shared_proto_database_client_list::ProtoDbType;

    use super::PrintJobDatabaseImpl;

    const ID1: &str = "id1";
    const ID2: &str = "id2";
    const TITLE1: &str = "title1";
    const TITLE2: &str = "title2";

    fn construct_print_job_info(id: &str, title: &str) -> PrintJobInfo {
        PrintJobInfo {
            id: id.to_owned(),
            title: title.to_owned(),
            ..Default::default()
        }
    }

    /// The entries that the fake storage holds, and the number of
    /// initializations that still fail.
    #[derive(Default)]
    struct FakeStorage {
        entries: BTreeMap<Vec<u8>, PrintJobInfo>,
        init_failures: u32,
    }

    /// A storage that answers on its queue, as the C++ storage answers on the
    /// sequence of its caller. It implements the methods that
    /// `PrintJobDatabaseImpl` calls. The other methods panic, so that a test that
    /// reaches them fails.
    struct FakeDatabase {
        storage: Rc<RefCell<FakeStorage>>,
        queue: TaskQueue,
    }

    impl ProtoDatabase<PrintJobInfo, PrintJobInfo> for FakeDatabase {
        type ReadOptions = ();
        type DbOptions = SimpleOptions;

        fn init(&mut self, callback: InitStatusCallback) {
            let status = {
                let mut storage = self.storage.borrow_mut();
                if storage.init_failures > 0 {
                    storage.init_failures -= 1;
                    DbInitStatus::Error
                } else {
                    DbInitStatus::Ok
                }
            };
            self.queue.post(move || callback(status));
        }

        fn init_with_options(
            &mut self,
            _unique_db_options: &SimpleOptions,
            callback: InitStatusCallback,
        ) {
            self.init(callback);
        }

        fn update_entries(
            &mut self,
            entries_to_save: KeyEntryVector<PrintJobInfo>,
            keys_to_remove: Vec<Vec<u8>>,
            callback: UpdateCallback,
        ) {
            {
                let mut storage = self.storage.borrow_mut();
                for (key, info) in entries_to_save {
                    storage.entries.insert(key, info);
                }
                for key in keys_to_remove {
                    storage.entries.remove(&key);
                }
            }
            self.queue.post(move || callback(true));
        }

        fn update_entries_with_remove_filter(
            &mut self,
            _entries_to_save: KeyEntryVector<PrintJobInfo>,
            _delete_key_filter: &KeyFilter,
            _callback: UpdateCallback,
        ) {
            panic!("not used by PrintJobDatabaseImpl");
        }

        fn load_entries(&mut self, callback: InternalLoadCallback<PrintJobInfo>) {
            let entries: Vec<PrintJobInfo> =
                self.storage.borrow().entries.values().cloned().collect();
            self.queue.post(move || callback(true, Some(entries)));
        }

        fn load_entries_with_filter(
            &mut self,
            _filter: &KeyFilter,
            _callback: InternalLoadCallback<PrintJobInfo>,
        ) {
            panic!("not used by PrintJobDatabaseImpl");
        }

        fn load_entries_with_filter_and_options(
            &mut self,
            _key_filter: &KeyFilter,
            _options: &(),
            _target_prefix: &[u8],
            _callback: InternalLoadCallback<PrintJobInfo>,
        ) {
            panic!("not used by PrintJobDatabaseImpl");
        }

        fn load_keys_and_entries(
            &mut self,
            callback: InternalLoadKeysAndEntriesCallback<PrintJobInfo>,
        ) {
            let entries = self.storage.borrow().entries.clone();
            self.queue.post(move || callback(true, Some(entries)));
        }

        fn load_keys_and_entries_with_filter(
            &mut self,
            _filter: &KeyFilter,
            _callback: InternalLoadKeysAndEntriesCallback<PrintJobInfo>,
        ) {
            panic!("not used by PrintJobDatabaseImpl");
        }

        fn load_keys_and_entries_with_filter_and_options(
            &mut self,
            _filter: &KeyFilter,
            _options: &(),
            _target_prefix: &[u8],
            _callback: InternalLoadKeysAndEntriesCallback<PrintJobInfo>,
        ) {
            panic!("not used by PrintJobDatabaseImpl");
        }

        fn load_keys_and_entries_in_range(
            &mut self,
            _start: &[u8],
            _end: &[u8],
            _callback: InternalLoadKeysAndEntriesCallback<PrintJobInfo>,
        ) {
            panic!("not used by PrintJobDatabaseImpl");
        }

        fn load_keys_and_entries_while(
            &mut self,
            _start: &[u8],
            _controller: &KeyIteratorController,
            _callback: InternalLoadKeysAndEntriesCallback<PrintJobInfo>,
        ) {
            panic!("not used by PrintJobDatabaseImpl");
        }

        fn load_keys(&mut self, _callback: LoadKeysCallback) {
            panic!("not used by PrintJobDatabaseImpl");
        }

        fn get_entry(&mut self, _key: &[u8], _callback: InternalGetCallback<PrintJobInfo>) {
            panic!("not used by PrintJobDatabaseImpl");
        }

        fn destroy(&mut self, _callback: DestroyCallback) {
            panic!("not used by PrintJobDatabaseImpl");
        }
    }

    /// The factory of the provider. It opens a [`FakeDatabase`] and records the
    /// folder of each database.
    struct FakeFactory {
        storage: Rc<RefCell<FakeStorage>>,
        opened_folders: Rc<RefCell<Vec<PathBuf>>>,
    }

    impl FakeFactory {
        /// Opens a fake database for the types `P` and `T`. The fake stores
        /// print jobs only, so other types panic.
        fn open<P: 'static, T: 'static>(&self, queue: TaskQueue) -> BoxedProtoDatabase<P, T> {
            let database: BoxedProtoDatabase<PrintJobInfo, PrintJobInfo> = Box::new(FakeDatabase {
                storage: Rc::clone(&self.storage),
                queue,
            });
            let erased: Box<dyn Any> = Box::new(database);
            *erased
                .downcast::<BoxedProtoDatabase<P, T>>()
                .unwrap_or_else(|_| panic!("the fake stores print jobs only"))
        }
    }

    impl ProtoDatabaseFactory for FakeFactory {
        fn unique_db<P: 'static, T: 'static>(
            &self,
            _db_type: ProtoDbType,
            db_dir: PathBuf,
            task_queue: TaskQueue,
        ) -> BoxedProtoDatabase<P, T> {
            self.opened_folders.borrow_mut().push(db_dir);
            self.open::<P, T>(task_queue)
        }

        fn shared_db<P: 'static, T: 'static>(
            &self,
            _db_type: ProtoDbType,
            unique_db_dir: PathBuf,
            task_queue: TaskQueue,
            _shared: SharedProtoDatabaseProvider,
        ) -> BoxedProtoDatabase<P, T> {
            self.opened_folders.borrow_mut().push(unique_db_dir);
            self.open::<P, T>(task_queue)
        }

        fn shared_proto_database(
            &self,
            _client_name: &str,
            _db_dir: PathBuf,
        ) -> Rc<dyn SharedProtoDatabase> {
            panic!("not used by PrintJobDatabaseImpl");
        }
    }

    /// Runs the queue until the run loop quits. The run loop must quit.
    fn run(queue: &TaskQueue, run_loop: &RunLoop) {
        assert!(
            run_loop.run(queue),
            "no task is left that could quit the run loop"
        );
    }

    /// A callback that checks for success, and then quits the run loop.
    fn quit_on_success(quit: impl Fn() + 'static) -> Box<dyn FnOnce(bool)> {
        Box::new(move |success| {
            assert!(success);
            quit();
        })
    }

    /// A callback that stores the print jobs that it gets, and then quits.
    fn store_entries(
        entries: Rc<RefCell<Vec<PrintJobInfo>>>,
        quit: impl Fn() + 'static,
    ) -> GetPrintJobsCallback {
        Box::new(move |success, list| {
            assert!(success);
            *entries.borrow_mut() = list;
            quit();
        })
    }

    struct Fixture {
        queue: TaskQueue,
        storage: Rc<RefCell<FakeStorage>>,
        opened_folders: Rc<RefCell<Vec<PathBuf>>>,
        database: PrintJobDatabaseImpl,
    }

    impl Fixture {
        /// `SetUp`: the database of a profile folder, whose storage fails the
        /// first `init_failures` initializations.
        fn new(init_failures: u32) -> Self {
            let queue = TaskQueue::default();
            let storage = Rc::new(RefCell::new(FakeStorage {
                init_failures,
                ..Default::default()
            }));
            let opened_folders = Rc::new(RefCell::new(Vec::new()));
            let factory = FakeFactory {
                storage: Rc::clone(&storage),
                opened_folders: Rc::clone(&opened_folders),
            };
            let provider =
                ProtoDatabaseProvider::new(PathBuf::from("profile"), false, factory, queue.clone());
            let database =
                PrintJobDatabaseImpl::new(&provider, Path::new("profile"), queue.clone());
            Fixture {
                queue,
                storage,
                opened_folders,
                database,
            }
        }

        /// `Initialize()` of the C++ fixture: does not wait for it.
        fn initialize(&mut self) {
            self.database
                .initialize(Box::new(|success| assert!(success)));
        }

        fn save(&mut self, print_job_info: &PrintJobInfo) {
            let run_loop = RunLoop::default();
            let callback: SavePrintJobCallback = quit_on_success(run_loop.quit_closure());
            self.database.save_print_job(print_job_info, callback);
            run(&self.queue, &run_loop);
        }

        fn delete(&mut self, ids: &[String]) {
            let run_loop = RunLoop::default();
            let callback: DeletePrintJobsCallback = quit_on_success(run_loop.quit_closure());
            self.database.delete_print_jobs(ids, callback);
            run(&self.queue, &run_loop);
        }

        fn clear(&mut self) {
            let run_loop = RunLoop::default();
            let callback: DeletePrintJobsCallback = quit_on_success(run_loop.quit_closure());
            self.database.clear(callback);
            run(&self.queue, &run_loop);
        }

        fn get_print_jobs(&mut self) -> Vec<PrintJobInfo> {
            let run_loop = RunLoop::default();
            let entries = Rc::new(RefCell::new(Vec::new()));
            self.database
                .get_print_jobs(store_entries(Rc::clone(&entries), run_loop.quit_closure()));
            run(&self.queue, &run_loop);
            entries.take()
        }

        fn get_print_jobs_from_database(&mut self) -> Vec<PrintJobInfo> {
            let run_loop = RunLoop::default();
            let entries = Rc::new(RefCell::new(Vec::new()));
            let out = Rc::clone(&entries);
            let quit = run_loop.quit_closure();
            self.database
                .get_print_jobs_from_proto_database(Box::new(move |success, list| {
                    assert!(success);
                    *out.borrow_mut() = list.unwrap_or_default();
                    quit();
                }));
            run(&self.queue, &run_loop);
            entries.take()
        }
    }

    #[test]
    fn initialize() {
        let mut fixture = Fixture::new(0);
        let run_loop = RunLoop::default();
        fixture
            .database
            .initialize(quit_on_success(run_loop.quit_closure()));
        run(&fixture.queue, &run_loop);
        assert!(fixture.database.is_initialized());
    }

    #[test]
    fn save_print_job() {
        let mut fixture = Fixture::new(0);
        fixture.initialize();
        let print_job_info = construct_print_job_info(ID1, TITLE1);
        fixture.save(&print_job_info);
        let entries = fixture.get_print_jobs();
        assert_eq!(1, entries.len());
        assert_eq!(ID1, entries[0].id);
        assert_eq!(TITLE1, entries[0].title);
    }

    #[test]
    fn delete_print_jobs() {
        let mut fixture = Fixture::new(0);
        fixture.initialize();
        fixture.save(&construct_print_job_info(ID1, TITLE1));
        fixture.save(&construct_print_job_info(ID2, TITLE2));
        fixture.delete(&[ID1.to_owned()]);
        let entries = fixture.get_print_jobs();
        assert_eq!(1, entries.len());
        assert_eq!(ID2, entries[0].id);
        assert_eq!(TITLE2, entries[0].title);
    }

    #[test]
    fn clear() {
        let mut fixture = Fixture::new(0);
        fixture.initialize();
        fixture.save(&construct_print_job_info(ID1, TITLE1));
        fixture.save(&construct_print_job_info(ID2, TITLE2));
        assert_eq!(2, fixture.get_print_jobs().len());
        fixture.clear();
        assert_eq!(0, fixture.get_print_jobs().len());
    }

    #[test]
    fn get_print_jobs_from_database() {
        let mut fixture = Fixture::new(0);
        fixture.initialize();
        fixture.save(&construct_print_job_info(ID1, TITLE1));
        let entries = fixture.get_print_jobs_from_database();
        assert_eq!(1, entries.len());
        assert_eq!(ID1, entries[0].id);
        assert_eq!(TITLE1, entries[0].title);
    }

    #[test]
    fn two_simultaneous_save_print_job_requests() {
        let mut fixture = Fixture::new(0);
        fixture.initialize();
        let print_job_info = construct_print_job_info(ID1, TITLE1);
        let print_job_info2 = construct_print_job_info(ID2, TITLE2);

        let run_loop = RunLoop::default();
        let run_loop2 = RunLoop::default();
        fixture
            .database
            .save_print_job(&print_job_info, quit_on_success(run_loop.quit_closure()));
        fixture
            .database
            .save_print_job(&print_job_info2, quit_on_success(run_loop2.quit_closure()));
        run(&fixture.queue, &run_loop);
        run(&fixture.queue, &run_loop2);

        let entries = fixture.get_print_jobs_from_database();
        assert_eq!(2, entries.len());
        let ids: Vec<&str> = entries.iter().map(|entry| entry.id.as_str()).collect();
        assert!(ids.contains(&ID1));
        assert!(ids.contains(&ID2));
    }

    #[test]
    fn requests_before_initialization() {
        let mut fixture = Fixture::new(0);
        let print_job_info = construct_print_job_info(ID1, TITLE1);
        let save_run_loop = RunLoop::default();
        fixture.database.save_print_job(
            &print_job_info,
            quit_on_success(save_run_loop.quit_closure()),
        );
        let get_run_loop = RunLoop::default();
        let entries = Rc::new(RefCell::new(Vec::new()));
        fixture.database.get_print_jobs(store_entries(
            Rc::clone(&entries),
            get_run_loop.quit_closure(),
        ));
        fixture.initialize();
        run(&fixture.queue, &save_run_loop);
        run(&fixture.queue, &get_run_loop);

        let entries = entries.take();
        assert_eq!(1, entries.len());
        assert_eq!(ID1, entries[0].id);
        assert_eq!(TITLE1, entries[0].title);
    }

    #[test]
    fn database_is_opened_in_the_profile_folder() {
        let fixture = Fixture::new(0);
        assert_eq!(
            vec![PathBuf::from("profile").join("PrintJobDatabase")],
            *fixture.opened_folders.borrow()
        );
    }

    #[test]
    fn initialization_is_retried_three_times_then_fails() {
        // The first attempt and the three retries fail.
        let mut fixture = Fixture::new(4);
        let result = Rc::new(Cell::new(None));
        let recorded = Rc::clone(&result);
        fixture.database.initialize(Box::new(move |success| {
            recorded.set(Some(success));
        }));
        fixture.queue.run_until_idle();
        assert_eq!(Some(false), result.get());
        assert_eq!(0, fixture.storage.borrow().init_failures);
        assert!(!fixture.database.is_initialized());

        let saved = Rc::new(Cell::new(None));
        let recorded = Rc::clone(&saved);
        fixture.database.save_print_job(
            &construct_print_job_info(ID1, TITLE1),
            Box::new(move |success| recorded.set(Some(success))),
        );
        fixture.queue.run_until_idle();
        assert_eq!(Some(false), saved.get());
    }

    #[test]
    fn initialization_succeeds_on_the_last_retry() {
        let mut fixture = Fixture::new(3);
        let result = Rc::new(Cell::new(None));
        let recorded = Rc::clone(&result);
        fixture.database.initialize(Box::new(move |success| {
            recorded.set(Some(success));
        }));
        fixture.queue.run_until_idle();
        assert_eq!(Some(true), result.get());
        assert!(fixture.database.is_initialized());
    }

    #[test]
    fn a_second_initialize_while_pending_is_ignored() {
        let mut fixture = Fixture::new(0);
        let second_called = Rc::new(Cell::new(false));
        let flag = Rc::clone(&second_called);
        fixture.initialize();
        fixture
            .database
            .initialize(Box::new(move |_success| flag.set(true)));
        fixture.queue.run_until_idle();
        assert!(fixture.database.is_initialized());
        assert!(!second_called.get());
    }

    #[test]
    fn requests_of_a_dropped_database_do_not_run() {
        let mut fixture = Fixture::new(0);
        let called = Rc::new(Cell::new(false));
        let flag = Rc::clone(&called);
        fixture.database.save_print_job(
            &construct_print_job_info(ID1, TITLE1),
            Box::new(move |_success| flag.set(true)),
        );
        fixture.initialize();
        let Fixture {
            queue, database, ..
        } = fixture;
        drop(database);
        queue.run_until_idle();
        assert!(!called.get());
    }
}
