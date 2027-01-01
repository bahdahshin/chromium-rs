// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/session_proto_db/session_proto_db.h`.
//!
//! [`SessionProtoDB`] stores the protocol buffer messages of one session in a
//! proto database. Operations that are called before the database has
//! initialized are kept, and run in order once the initialization completes.
//! Operations on a database that failed to initialize reply with a failure on
//! the UI task queue.
//!
//! Differences from the C++:
//! - The `KeyedService` base class is not ported. The object is owned by its
//!   creator, which drops it when the session ends.
//! - The proto message type is generic, and its key is read through
//!   [`ProtoKey`].
//! - The read option `fill_cache = false` of the prefix load is not passed,
//!   since the trait of the database has no such option.
//! - Keys are byte strings, as the C++ `std::string` keys may hold any bytes.
//! - A `None` in place of a null `unique_ptr` of `UpdateEntries` means an empty
//!   list.
//! - The orphaned data count is recorded with the [`Histograms`] that the
//!   caller passes.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use components_autofill_s13::session_proto_storage::{
    KeyAndValue, LoadCallback, OperationCallback, SessionProtoStorage,
};
use components_history_s1::proto_database::{InitStatus, KeyFilter};
use components_segmentation_platform_s6::leveldb_proto::public::proto_database_provider::{
    BoxedProtoDatabase, ProtoDatabaseFactory, ProtoDatabaseProvider,
};
use components_trusted_vault_s2::shared_proto_database_client_list::ProtoDbType;

/// `kOrphanedDataCountHistogramName`.
pub(crate) const ORPHANED_DATA_COUNT_HISTOGRAM_NAME: &str =
    "Tabs.PersistedTabData.Storage.LevelDB.OrphanedDataCount";

/// The key of a protocol buffer message, under which the database stores it.
///
/// Stands for `T::key()` of the messages that the C++ class stores.
pub trait ProtoKey {
    /// The `key` field of the message.
    fn key(&self) -> &[u8];
}

/// The state of the database that operations change.
struct State<T> {
    /// `database_status_`: `None` until the database has initialized.
    database_status: Option<InitStatus>,
    /// `storage_database_`. It is shared, so that a call into it is made after
    /// the borrow of the state is released.
    storage_database: Rc<RefCell<BoxedProtoDatabase<T, T>>>,
    /// `deferred_operations_`: operations that were called before the
    /// initialization completed.
    deferred_operations: Vec<Box<dyn FnOnce()>>,
}

/// The shared part of a [`SessionProtoDB`]. The callbacks of the database and
/// of the deferred operations hold a `Weak` reference to it, as the C++ class
/// binds `WeakPtr`s.
struct Inner<T> {
    state: RefCell<State<T>>,
    /// `ui_thread_task_runner_`.
    ui_task_queue: TaskQueue,
    /// The UMA histograms.
    histograms: Histograms,
}

/// What an operation does, given the status of the database.
enum Dispatch {
    /// `InitStatusUnknown()`: the operation waits for the initialization.
    Defer,
    /// `FailedToInit()`: the operation fails at once.
    Fail,
    /// The operation runs on the database.
    Run,
}

/// `SessionProtoDB<T>`: a proto database for one session.
pub struct SessionProtoDB<T: ProtoKey + Clone + 'static> {
    inner: Rc<Inner<T>>,
}

/// `base::StartsWith(key, key_prefix, CompareCase::SENSITIVE)`.
fn has_prefix(key: &[u8], key_prefix: &[u8]) -> bool {
    key.starts_with(key_prefix)
}

/// `std::string::contains`: true for an empty `needle`.
fn contains_substring(haystack: &[u8], needle: &[u8]) -> bool {
    needle.is_empty()
        || haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

impl<T: ProtoKey + Clone + 'static> SessionProtoDB<T> {
    /// `SessionProtoDB(proto_database_provider, database_dir, proto_db_type,
    /// ui_thread_task_runner)`. The database gets a task queue of its own, as
    /// the C++ class gets a sequenced task runner.
    pub fn new<F: ProtoDatabaseFactory + 'static>(
        proto_database_provider: &ProtoDatabaseProvider<F>,
        database_dir: PathBuf,
        proto_db_type: ProtoDbType,
        ui_task_queue: TaskQueue,
        histograms: Histograms,
    ) -> Self {
        let storage_database = proto_database_provider.get_db::<T, T>(
            proto_db_type,
            database_dir,
            TaskQueue::default(),
        );
        Self::from_storage_database(storage_database, ui_task_queue, histograms)
    }

    /// `SessionProtoDB(storage_database, task_runner, ui_thread_task_runner)`,
    /// the constructor for tests. It starts the initialization of the database.
    pub fn from_storage_database(
        storage_database: BoxedProtoDatabase<T, T>,
        ui_task_queue: TaskQueue,
        histograms: Histograms,
    ) -> Self {
        let inner = Rc::new(Inner {
            state: RefCell::new(State {
                database_status: None,
                storage_database: Rc::new(RefCell::new(storage_database)),
                deferred_operations: Vec::new(),
            }),
            ui_task_queue,
            histograms,
        });
        let weak = Rc::downgrade(&inner);
        let database = inner.database();
        database.borrow_mut().init(Box::new(move |status| {
            if let Some(inner) = weak.upgrade() {
                inner.on_database_initialized(status);
            }
        }));
        Self { inner }
    }
}

impl<T: ProtoKey + Clone + 'static> Inner<T> {
    /// The database, for one call into it. The borrow of the state is released
    /// before the call, since the database is a trait that the caller supplies.
    fn database(&self) -> Rc<RefCell<BoxedProtoDatabase<T, T>>> {
        Rc::clone(&self.state.borrow().storage_database)
    }

    /// `SessionProtoDB::InitStatusUnknown` and `SessionProtoDB::FailedToInit`,
    /// which tell what an operation does.
    fn dispatch(&self) -> Dispatch {
        match self.state.borrow().database_status {
            None => Dispatch::Defer,
            Some(InitStatus::Ok) => Dispatch::Run,
            Some(_) => Dispatch::Fail,
        }
    }

    /// `SessionProtoDB::OnDatabaseInitialized`: records the status, then runs
    /// the deferred operations in order.
    fn on_database_initialized(&self, status: InitStatus) {
        let deferred = {
            let mut state = self.state.borrow_mut();
            state.database_status = Some(status);
            std::mem::take(&mut state.deferred_operations)
        };
        for operation in deferred {
            operation();
        }
    }

    /// Keeps `operation` until the database initializes. It runs only while
    /// the database is alive, as a `WeakPtr` bound callback does.
    fn defer(self: &Rc<Self>, operation: impl FnOnce(Rc<Self>) + 'static) {
        let weak = Rc::downgrade(self);
        self.state
            .borrow_mut()
            .deferred_operations
            .push(Box::new(move || {
                if let Some(inner) = weak.upgrade() {
                    operation(inner);
                }
            }));
    }

    /// Posts the failure of a load to the UI task queue.
    fn fail_load(&self, callback: LoadCallback<T>) {
        self.ui_task_queue.post(move || callback(false, Vec::new()));
    }

    /// Posts the failure of an operation to the UI task queue.
    fn fail_operation(&self, callback: OperationCallback) {
        self.ui_task_queue.post(move || callback(false));
    }

    /// Wraps the callback of an operation of the database. It runs only while
    /// the database is alive.
    fn guard_operation(self: &Rc<Self>, callback: OperationCallback) -> OperationCallback {
        let weak = Rc::downgrade(self);
        Box::new(move |success| {
            if weak.upgrade().is_some() {
                callback(success);
            }
        })
    }

    /// Wraps the callback of a load of the database. It runs only while the
    /// database is alive.
    fn guard_load(
        self: &Rc<Self>,
        callback: LoadCallback<T>,
    ) -> Box<dyn FnOnce(bool, Option<Vec<T>>)> {
        let weak = Rc::downgrade(self);
        Box::new(move |success, content| {
            if weak.upgrade().is_some() {
                on_load_content(callback, success, content);
            }
        })
    }

    /// Wraps the callback of a single-entry load of the database. It runs only
    /// while the database is alive.
    fn guard_load_one(
        self: &Rc<Self>,
        callback: LoadCallback<T>,
    ) -> Box<dyn FnOnce(bool, Option<T>)> {
        let weak = Rc::downgrade(self);
        Box::new(move |success, entry| {
            if weak.upgrade().is_some() {
                on_load_one_entry(callback, success, entry);
            }
        })
    }

    /// `SessionProtoDB::LoadOneEntry`.
    fn load_one_entry(self: Rc<Self>, key: Vec<u8>, callback: LoadCallback<T>) {
        match self.dispatch() {
            Dispatch::Defer => self.defer(move |inner| inner.load_one_entry(key, callback)),
            Dispatch::Fail => self.fail_load(callback),
            Dispatch::Run => {
                let guarded = self.guard_load_one(callback);
                self.database().borrow_mut().get_entry(&key, guarded);
            }
        }
    }

    /// `SessionProtoDB::LoadAllEntries`.
    fn load_all_entries(self: Rc<Self>, callback: LoadCallback<T>) {
        match self.dispatch() {
            Dispatch::Defer => self.defer(move |inner| inner.load_all_entries(callback)),
            Dispatch::Fail => self.fail_load(callback),
            Dispatch::Run => {
                let guarded = self.guard_load(callback);
                self.database().borrow_mut().load_entries(guarded);
            }
        }
    }

    /// `SessionProtoDB::LoadContentWithPrefix`.
    fn load_content_with_prefix(self: Rc<Self>, key_prefix: Vec<u8>, callback: LoadCallback<T>) {
        match self.dispatch() {
            Dispatch::Defer => {
                self.defer(move |inner| inner.load_content_with_prefix(key_prefix, callback))
            }
            Dispatch::Fail => self.fail_load(callback),
            Dispatch::Run => {
                let filter: KeyFilter = Rc::new(move |key: &[u8]| has_prefix(key, &key_prefix));
                let guarded = self.guard_load(callback);
                self.database()
                    .borrow_mut()
                    .load_entries_with_filter(&filter, guarded);
            }
        }
    }

    /// `SessionProtoDB::PerformMaintenance`: loads the entries whose key
    /// contains `key_substring_to_match` and is not in `keys_to_keep`, then
    /// removes them.
    fn perform_maintenance(
        self: Rc<Self>,
        keys_to_keep: Vec<Vec<u8>>,
        key_substring_to_match: Vec<u8>,
        callback: OperationCallback,
    ) {
        match self.dispatch() {
            Dispatch::Defer => self.defer(move |inner| {
                inner.perform_maintenance(keys_to_keep, key_substring_to_match, callback)
            }),
            Dispatch::Fail => self.fail_operation(callback),
            Dispatch::Run => {
                // The C++ code could use UpdateEntriesWithRemoveFilter, but then
                // it could not record how much orphaned data there was.
                let filter: KeyFilter = Rc::new(move |key: &[u8]| {
                    contains_substring(key, &key_substring_to_match)
                        && !keys_to_keep.iter().any(|kept| kept == key)
                });
                let weak = Rc::downgrade(&self);
                let guarded: Box<dyn FnOnce(bool, Option<Vec<T>>)> =
                    Box::new(move |success, entries| {
                        if let Some(inner) = weak.upgrade() {
                            inner.on_perform_maintenance(callback, success, entries);
                        }
                    });
                self.database()
                    .borrow_mut()
                    .load_entries_with_filter(&filter, guarded);
            }
        }
    }

    /// `SessionProtoDB::OnPerformMaintenance`: removes the keys of the
    /// entries that were found, and reports the result of the removal.
    fn on_perform_maintenance(
        self: &Rc<Self>,
        callback: OperationCallback,
        success: bool,
        entries_to_delete: Option<Vec<T>>,
    ) {
        let mut keys_to_delete: Vec<Vec<u8>> = Vec::new();
        if success {
            let entries = entries_to_delete.unwrap_or_default();
            for proto in &entries {
                keys_to_delete.push(proto.key().to_vec());
            }
            self.histograms.record(
                ORPHANED_DATA_COUNT_HISTOGRAM_NAME,
                i64::try_from(keys_to_delete.len()).unwrap_or(i64::MAX),
            );
        }
        let guarded = self.guard_operation(callback);
        self.database()
            .borrow_mut()
            .update_entries(Vec::new(), keys_to_delete, guarded);
    }

    /// `SessionProtoDB::InsertContent`.
    fn insert_content(self: Rc<Self>, key: Vec<u8>, value: T, callback: OperationCallback) {
        match self.dispatch() {
            Dispatch::Defer => self.defer(move |inner| inner.insert_content(key, value, callback)),
            Dispatch::Fail => self.fail_operation(callback),
            Dispatch::Run => {
                let guarded = self.guard_operation(callback);
                self.database().borrow_mut().update_entries(
                    vec![(key, value)],
                    Vec::new(),
                    guarded,
                );
            }
        }
    }

    /// `SessionProtoDB::DeleteOneEntry`.
    fn delete_one_entry(self: Rc<Self>, key: Vec<u8>, callback: OperationCallback) {
        match self.dispatch() {
            Dispatch::Defer => self.defer(move |inner| inner.delete_one_entry(key, callback)),
            Dispatch::Fail => self.fail_operation(callback),
            Dispatch::Run => {
                let guarded = self.guard_operation(callback);
                self.database()
                    .borrow_mut()
                    .update_entries(Vec::new(), vec![key], guarded);
            }
        }
    }

    /// `SessionProtoDB::UpdateEntries`.
    fn update_entries(
        self: Rc<Self>,
        entries_to_update: Vec<(Vec<u8>, T)>,
        keys_to_remove: Vec<Vec<u8>>,
        callback: OperationCallback,
    ) {
        match self.dispatch() {
            Dispatch::Defer => self.defer(move |inner| {
                inner.update_entries(entries_to_update, keys_to_remove, callback)
            }),
            Dispatch::Fail => self.fail_operation(callback),
            Dispatch::Run => {
                let guarded = self.guard_operation(callback);
                self.database().borrow_mut().update_entries(
                    entries_to_update,
                    keys_to_remove,
                    guarded,
                );
            }
        }
    }

    /// `SessionProtoDB::DeleteContentWithPrefix`.
    fn delete_content_with_prefix(
        self: Rc<Self>,
        key_prefix: Vec<u8>,
        callback: OperationCallback,
    ) {
        match self.dispatch() {
            Dispatch::Defer => {
                self.defer(move |inner| inner.delete_content_with_prefix(key_prefix, callback))
            }
            Dispatch::Fail => self.fail_operation(callback),
            Dispatch::Run => {
                let filter: KeyFilter = Rc::new(move |key: &[u8]| has_prefix(key, &key_prefix));
                let guarded = self.guard_operation(callback);
                self.database()
                    .borrow_mut()
                    .update_entries_with_remove_filter(Vec::new(), &filter, guarded);
            }
        }
    }

    /// `SessionProtoDB::DeleteAllContent`: the callback is the one of the
    /// database's `Destroy`, as in the C++ code.
    fn delete_all_content(self: Rc<Self>, callback: OperationCallback) {
        match self.dispatch() {
            Dispatch::Defer => self.defer(move |inner| inner.delete_all_content(callback)),
            Dispatch::Fail => self.fail_operation(callback),
            Dispatch::Run => {
                self.database().borrow_mut().destroy(callback);
            }
        }
    }
}

/// `SessionProtoDB::OnLoadContent`: the keys are the keys of the messages.
fn on_load_content<T: ProtoKey + Clone>(
    callback: LoadCallback<T>,
    success: bool,
    content: Option<Vec<T>>,
) {
    let mut results: Vec<KeyAndValue<T>> = Vec::new();
    if success {
        for proto in content.unwrap_or_default() {
            results.push((proto.key().to_vec(), proto));
        }
    }
    callback(success, results);
}

/// `SessionProtoDB::OnLoadOneEntry`: the entry, when the load succeeded and
/// found one.
fn on_load_one_entry<T: ProtoKey + Clone>(
    callback: LoadCallback<T>,
    success: bool,
    entry: Option<T>,
) {
    let mut results: Vec<KeyAndValue<T>> = Vec::new();
    if let (true, Some(entry)) = (success, entry) {
        results.push((entry.key().to_vec(), entry));
    }
    callback(success, results);
}

impl<T: ProtoKey + Clone + 'static> SessionProtoStorage<T> for SessionProtoDB<T> {
    fn load_one_entry(&self, key: &[u8], callback: LoadCallback<T>) {
        Rc::clone(&self.inner).load_one_entry(key.to_vec(), callback);
    }

    fn load_all_entries(&self, callback: LoadCallback<T>) {
        Rc::clone(&self.inner).load_all_entries(callback);
    }

    fn load_content_with_prefix(&self, key_prefix: &[u8], callback: LoadCallback<T>) {
        Rc::clone(&self.inner).load_content_with_prefix(key_prefix.to_vec(), callback);
    }

    fn perform_maintenance(
        &self,
        keys_to_keep: &[Vec<u8>],
        key_substring_to_match: &[u8],
        callback: OperationCallback,
    ) {
        Rc::clone(&self.inner).perform_maintenance(
            keys_to_keep.to_vec(),
            key_substring_to_match.to_vec(),
            callback,
        );
    }

    fn insert_content(&self, key: &[u8], value: &T, callback: OperationCallback) {
        Rc::clone(&self.inner).insert_content(key.to_vec(), value.clone(), callback);
    }

    fn delete_one_entry(&self, key: &[u8], callback: OperationCallback) {
        Rc::clone(&self.inner).delete_one_entry(key.to_vec(), callback);
    }

    fn update_entries(
        &self,
        entries_to_update: Option<Vec<KeyAndValue<T>>>,
        keys_to_remove: Option<Vec<Vec<u8>>>,
        callback: OperationCallback,
    ) {
        Rc::clone(&self.inner).update_entries(
            entries_to_update.unwrap_or_default(),
            keys_to_remove.unwrap_or_default(),
            callback,
        );
    }

    fn delete_content_with_prefix(&self, key_prefix: &[u8], callback: OperationCallback) {
        Rc::clone(&self.inner).delete_content_with_prefix(key_prefix.to_vec(), callback);
    }

    fn delete_all_content(&self, callback: OperationCallback) {
        Rc::clone(&self.inner).delete_all_content(callback);
    }

    /// `SessionProtoDB::Destroy`: does nothing, as the C++ code does. The
    /// database is released with the session.
    fn destroy(&self) {}
}

#[cfg(test)]
mod tests;
