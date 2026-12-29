// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/leveldb_proto/internal/proto_database_impl.{h,cc}`.
//!
//! [`ProtoDatabaseImpl`] implements the public [`ProtoDatabase`] interface on
//! top of a [`ProtoDatabaseSelector`]. Every call is a transaction: it runs on
//! the task queue of the database, and its callback runs on the task queue of
//! the caller.
//!
//! Two differences from the C++ template:
//!
//! - The C++ callbacks run on `SequencedTaskRunner::GetCurrentDefault()`. There
//!   is no such current queue here, so the callbacks run on the queue that the
//!   database was created with. In the single-threaded setting of this port,
//!   that is the queue that the caller uses.
//! - The client type `T` converts to and from the proto `P` through
//!   [`ProtoConvert`]. C++ uses `DataToProto` and `ProtoToData`, and a client
//!   type that is itself a proto message uses the message directly. The blanket
//!   implementation of [`ProtoConvert`] for `P: Message` does that.

use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_proto::wire::Message;
use components_history_s1::proto_database::{
    create_simple_options, DestroyCallback, InitStatusCallback, InternalGetCallback,
    InternalLoadCallback, InternalLoadKeysAndEntriesCallback, KeyEntryVector, KeyFilter,
    KeyIteratorController, LoadKeysCallback, ProtoDatabase, SimpleOptions, UpdateCallback,
};
use components_leveldb_proto_s1::leveldb::{Options, ReadOptions};
use components_leveldb_proto_s1::leveldb_database::{KeyValueVector, KeyVector, SharedLevelDb};
use components_leveldb_proto_s3::proto_database_selector::{
    ProtoDatabaseSelector, SharedDatabaseProvider,
};
use components_trusted_vault_s2::shared_proto_database_client_list::{
    ProtoDbType, SharedProtoDatabaseClientList,
};

/// Converts a client type `T` to the proto `P` that is stored, and back.
///
/// `DataToProto` and `ProtoToData` of the C++ code. A proto that is the client
/// type converts to itself, through the blanket implementation.
pub trait ProtoConvert<P>: Sized + Default {
    /// `DataToProto`: the proto that stores `self`.
    fn to_proto(&self) -> P;

    /// `ProtoToData`: the client value of `proto`.
    fn from_proto(proto: &P) -> Self;
}

impl<P: Message> ProtoConvert<P> for P {
    fn to_proto(&self) -> P {
        self.clone()
    }

    fn from_proto(proto: &P) -> Self {
        proto.clone()
    }
}

/// `SerializeAsString<P, T>`: the bytes of `entry`.
fn serialize_as_string<P, T>(entry: &T) -> Vec<u8>
where
    P: Message,
    T: ProtoConvert<P>,
{
    entry.to_proto().encode()
}

/// `ParseToProto`: parses `serialized_entry` into a proto. On failure the
/// result is the default proto, and the function returns `None`.
fn parse_to_proto<P: Message>(serialized_entry: &[u8]) -> Option<P> {
    // C++ logs a warning here: "Unable to parse leveldb_proto entry".
    P::decode(serialized_entry).ok()
}

/// `ParseToClientType`: the client value of `serialized_entry`. On failure the
/// result is the default value, and the function returns `None`.
fn parse_to_client_type<P, T>(serialized_entry: &[u8]) -> Option<T>
where
    P: Message,
    T: ProtoConvert<P>,
{
    let proto = parse_to_proto::<P>(serialized_entry)?;
    Some(T::from_proto(&proto))
}

/// `ParseToClientType` as the loads use it: a failure gives the default value.
fn parse_or_default<P, T>(serialized_entry: &[u8]) -> (bool, T)
where
    P: Message,
    T: ProtoConvert<P>,
{
    match parse_to_client_type::<P, T>(serialized_entry) {
        Some(value) => (true, value),
        None => (false, T::default()),
    }
}

/// `RunUpdateCallback`: returns a callback that posts `callback` to
/// `callback_task_runner`, with the result.
pub fn run_update_callback(
    callback_task_runner: TaskQueue,
    callback: UpdateCallback,
) -> UpdateCallback {
    Box::new(move |success| {
        callback_task_runner.post(move || callback(success));
    })
}

/// `RunLoadKeysCallback`: posts `callback` to `callback_task_runner`, with the
/// keys.
pub fn run_load_keys_callback(
    callback_task_runner: TaskQueue,
    callback: LoadKeysCallback,
) -> LoadKeysCallback {
    Box::new(move |success, keys| {
        callback_task_runner.post(move || callback(success, keys));
    })
}

/// `RunDestroyCallback`: posts `callback` to `callback_task_runner`, with the
/// result.
pub fn run_destroy_callback(
    callback_task_runner: TaskQueue,
    callback: DestroyCallback,
) -> DestroyCallback {
    Box::new(move |success| {
        callback_task_runner.post(move || callback(success));
    })
}

/// The callback of the loads that the selector runs with the raw bytes.
type RawLoadCallback = Box<dyn FnOnce(bool, Option<Vec<Vec<u8>>>)>;

/// The callback of the key loads that the selector runs with the raw bytes.
type RawLoadKeysAndEntriesCallback = Box<dyn FnOnce(bool, Option<BTreeMap<Vec<u8>, Vec<u8>>>)>;

/// The callback of the get that the selector runs with the raw bytes.
type RawGetCallback = Box<dyn FnOnce(bool, Option<Vec<u8>>)>;

/// `ParseLoadedEntries`: parses the loaded values into client values, then
/// posts `callback` with them. A value that does not parse stays as the default
/// value, and the success flag is not changed, as in C++.
fn parse_loaded_entries<P, T>(
    callback_task_runner: TaskQueue,
    callback: InternalLoadCallback<T>,
) -> RawLoadCallback
where
    P: Message + 'static,
    T: ProtoConvert<P> + 'static,
{
    Box::new(move |success, loaded_entries| {
        let entries = match loaded_entries {
            Some(loaded) if success => Some(
                loaded
                    .iter()
                    .map(|serialized| parse_or_default::<P, T>(serialized).1)
                    .collect::<Vec<T>>(),
            ),
            _ => None,
        };
        callback_task_runner.post(move || callback(success, entries));
    })
}

/// `ParseLoadedKeysAndEntries`: parses the loaded values into client values
/// by key, then posts `callback` with them.
fn parse_loaded_keys_and_entries<P, T>(
    callback_task_runner: TaskQueue,
    callback: InternalLoadKeysAndEntriesCallback<T>,
) -> RawLoadKeysAndEntriesCallback
where
    P: Message + 'static,
    T: ProtoConvert<P> + 'static,
{
    Box::new(move |success, loaded_entries| {
        let keys_entries = match loaded_entries {
            Some(loaded) if success => Some(
                loaded
                    .into_iter()
                    .map(|(key, serialized)| (key, parse_or_default::<P, T>(&serialized).1))
                    .collect::<BTreeMap<Vec<u8>, T>>(),
            ),
            _ => None,
        };
        callback_task_runner.post(move || callback(success, keys_entries));
    })
}

/// `ParseLoadedEntry`: parses the value of one key, then posts `callback`.
/// Unlike the loads, a value that does not parse makes the success flag false,
/// and the value is the default value, which is not null.
fn parse_loaded_entry<P, T>(
    callback_task_runner: TaskQueue,
    callback: InternalGetCallback<T>,
) -> RawGetCallback
where
    P: Message + 'static,
    T: ProtoConvert<P> + 'static,
{
    Box::new(move |mut success, serialized_entry| {
        let entry = match serialized_entry {
            Some(serialized) if success => {
                let (parsed, value) = parse_or_default::<P, T>(&serialized);
                if !parsed {
                    success = false;
                }
                Some(value)
            }
            _ => None,
        };
        callback_task_runner.post(move || callback(success, entry));
    })
}

/// `ProtoDatabaseImpl<P, T>`. It implements [`ProtoDatabase`], so that clients
/// do not need to know whether the data is in a unique or in a shared database.
pub struct ProtoDatabaseImpl<P, T = P> {
    db_type: ProtoDbType,
    /// `db_wrapper_`.
    db_wrapper: Rc<ProtoDatabaseSelector>,
    /// `force_unique_db_`: the shared database is never used.
    force_unique_db: bool,
    task_runner: TaskQueue,
    db_dir: PathBuf,
    /// Feature list that decides whether the shared database is used.
    features: FeatureList,
    /// What `base::SysInfo::IsLowEndDeviceOrPartialLowEndModeEnabled()` returns.
    /// `CreateSimpleOptions()` picks the write buffer size with it.
    is_low_end_device: bool,
    _types: PhantomData<fn() -> (P, T)>,
}

impl<P, T> ProtoDatabaseImpl<P, T>
where
    P: Message + 'static,
    T: ProtoConvert<P> + 'static,
{
    /// `ProtoDatabaseImpl(db_type, db_dir, task_runner)`, which forces the use
    /// of the unique database. `context` gives the environment that opens the
    /// databases, and the feature list.
    pub fn new(
        db_type: ProtoDbType,
        db_dir: &Path,
        task_runner: TaskQueue,
        context: components_leveldb_proto_s1::leveldb_database::DbContext,
    ) -> Self {
        let features = context.features.clone();
        Self {
            db_type,
            db_wrapper: ProtoDatabaseSelector::new(
                db_type,
                task_runner.clone(),
                None,
                context,
                Histograms::default(),
            ),
            force_unique_db: true,
            task_runner,
            db_dir: db_dir.to_path_buf(),
            features,
            is_low_end_device: false,
            _types: PhantomData,
        }
    }

    /// `ProtoDatabaseImpl(db_type, db_dir, task_runner, db_provider)`. The
    /// internal selector chooses between the unique and the shared database.
    pub fn new_with_shared(
        db_type: ProtoDbType,
        db_dir: &Path,
        task_runner: TaskQueue,
        db_provider: Box<dyn SharedDatabaseProvider>,
        context: components_leveldb_proto_s1::leveldb_database::DbContext,
    ) -> Self {
        let features = context.features.clone();
        Self {
            db_type,
            db_wrapper: ProtoDatabaseSelector::new(
                db_type,
                task_runner.clone(),
                Some(db_provider),
                context,
                Histograms::default(),
            ),
            force_unique_db: false,
            task_runner,
            db_dir: db_dir.to_path_buf(),
            features,
            is_low_end_device: false,
            _types: PhantomData,
        }
    }

    /// Sets whether the device is a low-end device, which
    /// `base::SysInfo::IsLowEndDeviceOrPartialLowEndModeEnabled()` reports. The
    /// default is `false`. `init` uses it for the write buffer size of the
    /// unique database, as `CreateSimpleOptions()` does.
    #[must_use]
    pub fn with_low_end_device(mut self, is_low_end_device: bool) -> Self {
        self.is_low_end_device = is_low_end_device;
        self
    }

    /// `Init(unique_db_options, callback)`: opens the database with the
    /// given LevelDB options.
    pub fn init_with_leveldb_options(
        &mut self,
        unique_db_options: &Options,
        callback: InitStatusCallback,
    ) {
        let use_shared_db = !self.force_unique_db
            && SharedProtoDatabaseClientList::should_use_shared_db(self.db_type, &self.features);
        let client_uma_name = SharedProtoDatabaseClientList::proto_db_type_to_string(self.db_type);
        self.init_internal(client_uma_name, unique_db_options, use_shared_db, callback);
    }

    /// `InitInternal`. Posts the initialization of the selector.
    fn init_internal(
        &self,
        client_name: &str,
        unique_db_options: &Options,
        use_shared_db: bool,
        callback: InitStatusCallback,
    ) {
        let selector = Rc::clone(&self.db_wrapper);
        let client_name = client_name.to_string();
        let db_dir = self.db_dir.clone();
        let options = unique_db_options.clone();
        let callback_task_runner = self.task_runner.clone();
        self.task_runner.post(move || {
            selector.init_unique_or_shared(
                &client_name,
                db_dir,
                &options,
                use_shared_db,
                callback_task_runner,
                callback,
            );
        });
    }

    /// `InitWithDatabase(database, database_dir, options, callback)`. Internal
    /// only. Opens `database`, which is used as the unique database.
    ///
    /// # Panics
    ///
    /// Debug builds panic if the database may use the shared database, as the
    /// C++ `DCHECK` does.
    pub fn init_with_database(
        &self,
        database: SharedLevelDb,
        database_dir: &Path,
        options: &Options,
        callback: InitStatusCallback,
    ) {
        debug_assert!(self.force_unique_db);
        let selector = Rc::clone(&self.db_wrapper);
        let database_dir = database_dir.to_path_buf();
        let options = options.clone();
        let callback_task_runner = self.task_runner.clone();
        self.task_runner.post(move || {
            selector.init_with_database(
                database,
                &database_dir,
                &options,
                callback_task_runner,
                callback,
            );
        });
    }

    /// `PostTransaction(task)`: posts `task` to the selector, which runs it
    /// when the database is ready.
    fn post_transaction(&self, task: Box<dyn FnOnce()>) {
        let selector = Rc::clone(&self.db_wrapper);
        self.task_runner
            .post(move || selector.add_transaction(task));
    }

    /// `UpdateEntriesWithRemoveFilter`. The entries are serialized on the
    /// database's queue, as in C++.
    pub fn update_entries_with_remove_filter(
        &self,
        entries_to_save: KeyEntryVector<T>,
        delete_key_filter: &KeyFilter,
        callback: UpdateCallback,
    ) {
        let selector = Rc::clone(&self.db_wrapper);
        let delete_key_filter = Rc::clone(delete_key_filter);
        let callback = run_update_callback(self.task_runner.clone(), callback);
        self.post_transaction(Box::new(move || {
            let pairs_to_save = serialize_entries::<P, T>(entries_to_save);
            selector.update_entries_with_remove_filter(pairs_to_save, delete_key_filter, callback);
        }));
    }

    /// `LoadEntriesWithFilter(key_filter, options, target_prefix, callback)`.
    pub fn load_entries_with_filter_and_read_options(
        &self,
        key_filter: &KeyFilter,
        options: &ReadOptions,
        target_prefix: &[u8],
        callback: InternalLoadCallback<T>,
    ) {
        let selector = Rc::clone(&self.db_wrapper);
        let key_filter = Rc::clone(key_filter);
        let options = *options;
        let target_prefix = target_prefix.to_vec();
        let callback = parse_loaded_entries::<P, T>(self.task_runner.clone(), callback);
        self.post_transaction(Box::new(move || {
            selector.load_entries_with_filter(key_filter, options, &target_prefix, callback);
        }));
    }

    /// `LoadKeysAndEntriesWithFilter(filter, options, target_prefix, callback)`.
    pub fn load_keys_and_entries_with_filter_and_read_options(
        &self,
        filter: &KeyFilter,
        options: &ReadOptions,
        target_prefix: &[u8],
        callback: InternalLoadKeysAndEntriesCallback<T>,
    ) {
        let selector = Rc::clone(&self.db_wrapper);
        let filter = Rc::clone(filter);
        let options = *options;
        let target_prefix = target_prefix.to_vec();
        let callback = parse_loaded_keys_and_entries::<P, T>(self.task_runner.clone(), callback);
        self.post_transaction(Box::new(move || {
            selector.load_keys_and_entries_with_filter(filter, options, &target_prefix, callback);
        }));
    }

    /// `RemoveKeysForTesting(key_filter, target_prefix, callback)`.
    pub fn remove_keys_for_testing(
        &self,
        key_filter: &KeyFilter,
        target_prefix: &[u8],
        callback: UpdateCallback,
    ) {
        let selector = Rc::clone(&self.db_wrapper);
        let key_filter = Rc::clone(key_filter);
        let target_prefix = target_prefix.to_vec();
        let callback = run_update_callback(self.task_runner.clone(), callback);
        self.post_transaction(Box::new(move || {
            selector.remove_keys_for_testing(key_filter, &target_prefix, callback);
        }));
    }

    /// `db_wrapper_for_testing()`. Not thread safe.
    pub fn db_wrapper_for_testing(&self) -> &Rc<ProtoDatabaseSelector> {
        &self.db_wrapper
    }
}

/// `UpdateEntriesFromTaskRunner` and the serialization of the entries that the
/// update transactions share: each client value becomes its bytes.
fn serialize_entries<P, T>(entries: KeyEntryVector<T>) -> KeyValueVector
where
    P: Message,
    T: ProtoConvert<P>,
{
    entries
        .into_iter()
        .map(|(key, entry)| (key, serialize_as_string::<P, T>(&entry)))
        .collect()
}

impl<P, T> ProtoDatabase<P, T> for ProtoDatabaseImpl<P, T>
where
    P: Message + 'static,
    T: ProtoConvert<P> + 'static,
{
    type ReadOptions = ReadOptions;
    type DbOptions = SimpleOptions;

    fn init(&mut self, callback: InitStatusCallback) {
        self.init_with_leveldb_options(
            &Options::from(create_simple_options(self.is_low_end_device)),
            callback,
        );
    }

    fn init_with_options(
        &mut self,
        unique_db_options: &SimpleOptions,
        callback: InitStatusCallback,
    ) {
        self.init_with_leveldb_options(&Options::from(*unique_db_options), callback);
    }

    fn update_entries(
        &mut self,
        entries_to_save: KeyEntryVector<T>,
        keys_to_remove: Vec<Vec<u8>>,
        callback: UpdateCallback,
    ) {
        let selector = Rc::clone(&self.db_wrapper);
        let callback = run_update_callback(self.task_runner.clone(), callback);
        self.post_transaction(Box::new(move || {
            let pairs_to_save = serialize_entries::<P, T>(entries_to_save);
            let keys_to_remove: KeyVector = keys_to_remove;
            selector.update_entries(pairs_to_save, keys_to_remove, callback);
        }));
    }

    fn update_entries_with_remove_filter(
        &mut self,
        entries_to_save: KeyEntryVector<T>,
        delete_key_filter: &KeyFilter,
        callback: UpdateCallback,
    ) {
        ProtoDatabaseImpl::update_entries_with_remove_filter(
            self,
            entries_to_save,
            delete_key_filter,
            callback,
        );
    }

    fn load_entries(&mut self, callback: InternalLoadCallback<T>) {
        // An empty filter keeps every key, as the null KeyFilter of C++ does.
        let filter: KeyFilter = Rc::new(|_| true);
        self.load_entries_with_filter_and_read_options(
            &filter,
            &ReadOptions::default(),
            &[],
            callback,
        );
    }

    fn load_entries_with_filter(&mut self, filter: &KeyFilter, callback: InternalLoadCallback<T>) {
        self.load_entries_with_filter_and_read_options(
            filter,
            &ReadOptions::default(),
            &[],
            callback,
        );
    }

    fn load_entries_with_filter_and_options(
        &mut self,
        key_filter: &KeyFilter,
        options: &ReadOptions,
        target_prefix: &[u8],
        callback: InternalLoadCallback<T>,
    ) {
        self.load_entries_with_filter_and_read_options(
            key_filter,
            options,
            target_prefix,
            callback,
        );
    }

    fn load_keys_and_entries(&mut self, callback: InternalLoadKeysAndEntriesCallback<T>) {
        let filter: KeyFilter = Rc::new(|_| true);
        self.load_keys_and_entries_with_filter_and_read_options(
            &filter,
            &ReadOptions::default(),
            &[],
            callback,
        );
    }

    fn load_keys_and_entries_with_filter(
        &mut self,
        filter: &KeyFilter,
        callback: InternalLoadKeysAndEntriesCallback<T>,
    ) {
        self.load_keys_and_entries_with_filter_and_read_options(
            filter,
            &ReadOptions::default(),
            &[],
            callback,
        );
    }

    fn load_keys_and_entries_with_filter_and_options(
        &mut self,
        filter: &KeyFilter,
        options: &ReadOptions,
        target_prefix: &[u8],
        callback: InternalLoadKeysAndEntriesCallback<T>,
    ) {
        self.load_keys_and_entries_with_filter_and_read_options(
            filter,
            options,
            target_prefix,
            callback,
        );
    }

    fn load_keys_and_entries_in_range(
        &mut self,
        start: &[u8],
        end: &[u8],
        callback: InternalLoadKeysAndEntriesCallback<T>,
    ) {
        let selector = Rc::clone(&self.db_wrapper);
        let start = start.to_vec();
        let end = end.to_vec();
        let callback = parse_loaded_keys_and_entries::<P, T>(self.task_runner.clone(), callback);
        self.post_transaction(Box::new(move || {
            selector.load_keys_and_entries_in_range(&start, &end, callback);
        }));
    }

    fn load_keys_and_entries_while(
        &mut self,
        start: &[u8],
        controller: &KeyIteratorController,
        callback: InternalLoadKeysAndEntriesCallback<T>,
    ) {
        let selector = Rc::clone(&self.db_wrapper);
        let start = start.to_vec();
        let controller = Rc::clone(controller);
        let callback = parse_loaded_keys_and_entries::<P, T>(self.task_runner.clone(), callback);
        self.post_transaction(Box::new(move || {
            selector.load_keys_and_entries_while(&start, controller, callback);
        }));
    }

    fn load_keys(&mut self, callback: LoadKeysCallback) {
        let selector = Rc::clone(&self.db_wrapper);
        let callback = run_load_keys_callback(self.task_runner.clone(), callback);
        self.post_transaction(Box::new(move || {
            selector.load_keys(callback);
        }));
    }

    fn get_entry(&mut self, key: &[u8], callback: InternalGetCallback<T>) {
        let selector = Rc::clone(&self.db_wrapper);
        let key = key.to_vec();
        let callback = parse_loaded_entry::<P, T>(self.task_runner.clone(), callback);
        self.post_transaction(Box::new(move || {
            selector.get_entry(&key, callback);
        }));
    }

    fn destroy(&mut self, callback: DestroyCallback) {
        let selector = Rc::clone(&self.db_wrapper);
        let callback = run_destroy_callback(self.task_runner.clone(), callback);
        self.post_transaction(Box::new(move || {
            selector.destroy(callback);
        }));
    }
}

#[cfg(test)]
mod tests;
