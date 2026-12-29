// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/optimization_guide/core/hints/optimization_guide_store.h` and
//! `.cc`.
//!
//! The store keeps the hints in a [`ProtoDatabase`] of `StoreEntry`. The
//! database calls its callbacks later, so the store is shared: its state is in
//! an `Rc<RefCell<..>>`, and the callbacks hold a `Weak` to it, as C++ holds a
//! `WeakPtr`. A callback that runs after the store is dropped does nothing.
//!
//! The database must not call a callback during the call that gave it. The
//! store holds a `RefCell` borrow while it calls the database, and a callback
//! would then fail to borrow. The C++ database also posts its callbacks.
//!
//! A user callback is run after the `RefCell` borrow is released, as the C++
//! code moves the callback out before it runs it.
//!
//! Differences from the C++:
//! - The store task runner is not passed in. The database runs the callbacks,
//!   so there is no sequence to post to.
//! - `ProtoDatabaseProvider::GetDB` is the trait [`ProtoDatabaseProvider`].
//! - `FindHintEntryKey` returns the key, or `None`. C++ also writes a key when
//!   it returns false. No caller reads that key.
//! - Keys are `String`. The store only writes keys built from ASCII prefixes and
//!   hint keys, so a stored key is UTF-8. A key that is not UTF-8 is not loaded.
//! - The histograms are recorded in the `Histograms` passed to [`OptimizationGuideStore::new`].
//!   `LOCAL_HISTOGRAM_CUSTOM_TIMES` records milliseconds without the bucket range.
//! - `host_model_features_update_time_` is not kept: nothing reads it.
//! - `GetPredictionModelEntryKeyPrefix` is declared in the header but not
//!   defined in the `.cc`, so it is not ported.
//! - The `DCHECK`s are not checked.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::Path;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_proto::components::optimization_guide::proto::hint_cache::StoreEntry;
use chromium_proto::components::optimization_guide::proto::hints::Hint;
use components_history_s1::proto_database::{
    InitStatus, KeyEntryVector, KeyFilter, ProtoDatabase, SimpleOptions,
};
use components_omnibox_s1::optimization_guide_store as shared_keys;
use components_omnibox_s1::optimization_guide_store::MetadataType;
use components_omnibox_s1::store_update_data::StoreUpdateData;
use components_optimization_guide_s2::memory_hint::MemoryHint;
use components_update_client_s1::version::Version;

/// `kOptimizationGuideHintStore`: the name of the database directory.
pub const OPTIMIZATION_GUIDE_HINT_STORE: &str = "optimization_guide_hint_cache_store";

/// `OptimizationGuideStore::kStoreSchemaVersion`.
pub const STORE_SCHEMA_VERSION: &str = "1";

/// `kDatabaseWriteBufferSizeBytes`: 128 KB.
const DATABASE_WRITE_BUFFER_SIZE_BYTES: usize = 128 * 1024;

/// The histogram of the store status.
const STATUS_HISTOGRAM: &str = "OptimizationGuide.HintCacheLevelDBStore.Status";

/// The histogram of the expiry of a fetched hint on load.
const FETCHED_HINT_TIME_TO_EXPIRATION_HISTOGRAM: &str =
    "OptimizationGuide.HintCache.FetchedHint.TimeToExpiration";

/// The histogram of a fetched hint that is expired when it is loaded.
const FETCHED_HINT_EXPIRED_HISTOGRAM: &str =
    "OptimizationGuide.HintCacheStore.OnLoadHint.FetchedHintExpired";

/// `OptimizationGuideStore::EntryKey`.
pub type EntryKey = String;

/// `OptimizationGuideStore::EntryKeyPrefix`.
pub type EntryKeyPrefix = String;

/// The database of the store.
pub type StoreEntryProtoDatabase =
    dyn ProtoDatabase<StoreEntry, StoreEntry, ReadOptions = (), DbOptions = SimpleOptions>;

/// `OptimizationGuideStore::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Status {
    Uninitialized = 0,
    Initializing = 1,
    Available = 2,
    Failed = 3,
}

/// `HintLoadedCallback` of the store: receives the entry key and the hint.
pub type HintLoadedCallback = Box<dyn FnOnce(&str, Option<MemoryHint>)>;

/// The callback to run once the store has released its borrow.
type Next = Option<Box<dyn FnOnce()>>;

/// `leveldb_proto::ProtoDatabaseProvider::GetDB`: makes the database of the
/// store in `database_dir`.
pub trait ProtoDatabaseProvider {
    fn get_db(&self, database_dir: &Path) -> Box<StoreEntryProtoDatabase>;
}

/// `OptimizationGuideStore`. A shared handle to the store.
pub struct OptimizationGuideStore {
    inner: Rc<RefCell<Inner>>,
}

/// `base::WeakPtr<OptimizationGuideStore>`.
#[derive(Clone)]
pub struct WeakOptimizationGuideStore(Weak<RefCell<Inner>>);

impl WeakOptimizationGuideStore {
    /// The store, if it still exists.
    pub fn upgrade(&self) -> Option<OptimizationGuideStore> {
        self.0
            .upgrade()
            .map(|inner| OptimizationGuideStore { inner })
    }
}

/// The state of the store.
pub struct Inner {
    /// Refers to this state, for the database callbacks.
    this: Weak<RefCell<Inner>>,
    database: Box<StoreEntryProtoDatabase>,
    histograms: Histograms,
    /// `base::Time::Now()`.
    clock: Rc<dyn Clock>,
    status: Status,
    component_version: Option<Version>,
    component_hint_entry_key_prefix: EntryKeyPrefix,
    fetched_update_time: Time,
    /// The keys of the entries. `None` while they are not loaded.
    entry_keys: Option<BTreeSet<EntryKey>>,
}

/// Runs `f` on the store, and then runs the callback that `f` returns. The
/// borrow of the store ends before the callback runs.
fn with_store(this: &Weak<RefCell<Inner>>, f: impl FnOnce(&mut Inner) -> Next) {
    let Some(inner) = this.upgrade() else {
        // The store is gone, and so are its callbacks.
        return;
    };
    let next = f(&mut inner.borrow_mut());
    if let Some(callback) = next {
        callback();
    }
}

/// `OptimizationGuideStore::GetMetadataEntryKeyPrefix`. The key helpers are
/// shared with `components-omnibox-s1`, which writes the same keys.
fn get_metadata_entry_key_prefix() -> EntryKeyPrefix {
    shared_keys::get_metadata_entry_key_prefix()
}

/// `OptimizationGuideStore::GetMetadataTypeEntryKey`.
fn get_metadata_type_entry_key(metadata_type: MetadataType) -> EntryKey {
    shared_keys::get_metadata_type_entry_key(metadata_type)
}

/// `OptimizationGuideStore::GetComponentHintEntryKeyPrefixWithoutVersion`.
fn get_component_hint_entry_key_prefix_without_version() -> EntryKeyPrefix {
    shared_keys::get_component_hint_entry_key_prefix_without_version()
}

/// `OptimizationGuideStore::GetComponentHintEntryKeyPrefix`.
fn get_component_hint_entry_key_prefix(component_version: &Version) -> EntryKeyPrefix {
    shared_keys::get_component_hint_entry_key_prefix(component_version)
}

/// `OptimizationGuideStore::GetFetchedHintEntryKeyPrefix`.
fn get_fetched_hint_entry_key_prefix() -> EntryKeyPrefix {
    shared_keys::get_fetched_hint_entry_key_prefix()
}

/// `OnDatabaseDestroyed`: does nothing.
fn on_database_destroyed(_success: bool) {}

/// Returns the key filter that keeps the keys that start with `prefix`.
fn database_prefix_filter(prefix: EntryKeyPrefix) -> KeyFilter {
    Rc::new(move |key: &[u8]| key.starts_with(prefix.as_bytes()))
}

/// Returns the key filter that keeps the keys in `keys`.
fn key_set_filter(keys: BTreeSet<EntryKey>) -> KeyFilter {
    Rc::new(move |key: &[u8]| std::str::from_utf8(key).is_ok_and(|key| keys.contains(key)))
}

/// `base::Time::ToDeltaSinceWindowsEpoch().InSeconds()`. `Time` counts from the
/// Windows epoch, so this is its `since_origin`.
fn seconds_since_windows_epoch(time: Time) -> i64 {
    time.since_origin().in_secs()
}

/// The keys that are UTF-8. The store writes only UTF-8 keys.
fn keys_as_strings(entries: BTreeSet<Vec<u8>>) -> BTreeSet<EntryKey> {
    entries
        .into_iter()
        .filter_map(|key| String::from_utf8(key).ok())
        .collect()
}

impl OptimizationGuideStore {
    /// `OptimizationGuideStore(ProtoDatabaseProvider*, dir, task_runner)`.
    pub fn with_provider(
        database_provider: &dyn ProtoDatabaseProvider,
        database_dir: &Path,
        histograms: Histograms,
        clock: Rc<dyn Clock>,
    ) -> Self {
        Self::new(database_provider.get_db(database_dir), histograms, clock)
    }

    /// `OptimizationGuideStore(unique_ptr<ProtoDatabase>, task_runner)`.
    pub fn new(
        database: Box<StoreEntryProtoDatabase>,
        histograms: Histograms,
        clock: Rc<dyn Clock>,
    ) -> Self {
        let inner = Rc::new_cyclic(|this| {
            RefCell::new(Inner {
                this: this.clone(),
                database,
                histograms,
                clock,
                status: Status::Uninitialized,
                component_version: None,
                component_hint_entry_key_prefix: String::new(),
                fetched_update_time: Time::default(),
                entry_keys: None,
            })
        });
        let store = Self { inner };
        store.inner.borrow().record_status_change();
        store
    }

    /// `AsWeakPtr()`.
    pub fn as_weak(&self) -> WeakOptimizationGuideStore {
        WeakOptimizationGuideStore(Rc::downgrade(&self.inner))
    }

    /// `Initialize`: initializes the database, and then runs `callback`.
    /// `purge_existing_data` removes the data of the store first.
    pub fn initialize(&self, purge_existing_data: bool, callback: Box<dyn FnOnce()>) {
        let next = self
            .inner
            .borrow_mut()
            .initialize(purge_existing_data, callback);
        if let Some(callback) = next {
            callback();
        }
    }

    /// `MaybeCreateUpdateDataForComponentHints`: update data for a component
    /// version, or `None` if the store is not available or the version is not
    /// newer than the stored one.
    pub fn maybe_create_update_data_for_component_hints(
        &self,
        version: &Version,
    ) -> Option<Box<StoreUpdateData>> {
        let inner = self.inner.borrow();
        if !inner.is_available() {
            return None;
        }
        if let Some(stored) = &inner.component_version {
            if version.compare(stored).is_le() {
                return None;
            }
        }
        Some(StoreUpdateData::create_component_store_update_data(version))
    }

    /// `CreateUpdateDataForFetchedHints`.
    pub fn create_update_data_for_fetched_hints(&self, update_time: Time) -> Box<StoreUpdateData> {
        StoreUpdateData::create_fetched_store_update_data(update_time)
    }

    /// `UpdateComponentHints`: writes the component hints, and removes the
    /// hints of the other component versions.
    pub fn update_component_hints(
        &self,
        mut component_data: Box<StoreUpdateData>,
        callback: Box<dyn FnOnce()>,
    ) {
        let next = self
            .inner
            .borrow_mut()
            .update_component_hints(&mut component_data, callback);
        if let Some(callback) = next {
            callback();
        }
    }

    /// `UpdateFetchedHints`: writes the fetched hints.
    pub fn update_fetched_hints(
        &self,
        mut fetched_hints_data: Box<StoreUpdateData>,
        callback: Box<dyn FnOnce()>,
    ) {
        let next = self
            .inner
            .borrow_mut()
            .update_fetched_hints(&mut fetched_hints_data, callback);
        if let Some(callback) = next {
            callback();
        }
    }

    /// `PurgeExpiredFetchedHints`: removes the fetched hints that have expired.
    pub fn purge_expired_fetched_hints(&self) {
        self.inner.borrow_mut().purge_expired_fetched_hints();
    }

    /// `RemoveFetchedHintsByKey`: removes the fetched hints of `hint_keys`, and
    /// then runs `on_success`.
    pub fn remove_fetched_hints_by_key(
        &self,
        on_success: Box<dyn FnOnce()>,
        hint_keys: &BTreeSet<String>,
    ) {
        let next = self
            .inner
            .borrow_mut()
            .remove_fetched_hints_by_key(on_success, hint_keys);
        if let Some(callback) = next {
            callback();
        }
    }

    /// `FindHintEntryKey`: the entry key of the hint for `host`. The fetched
    /// hints are looked up first, then the component hints.
    pub fn find_hint_entry_key(&self, host: &str) -> Option<EntryKey> {
        self.inner.borrow().find_hint_entry_key(host)
    }

    /// `LoadHint`: loads the hint of `hint_entry_key`, and passes it to
    /// `callback`.
    pub fn load_hint(&self, hint_entry_key: &EntryKey, callback: HintLoadedCallback) {
        let next = self.inner.borrow_mut().load_hint(hint_entry_key, callback);
        if let Some(callback) = next {
            callback();
        }
    }

    /// `GetFetchedHintsUpdateTime`. The null time if the store is not
    /// available.
    pub fn get_fetched_hints_update_time(&self) -> Time {
        let inner = self.inner.borrow();
        if !inner.is_available() {
            return Time::default();
        }
        inner.fetched_update_time
    }

    /// `ClearFetchedHintsFromDatabase`: removes all the fetched hints.
    pub fn clear_fetched_hints_from_database(&self) {
        self.inner.borrow_mut().clear_fetched_hints_from_database();
    }

    /// `IsAvailable`.
    pub fn is_available(&self) -> bool {
        self.inner.borrow().is_available()
    }

    /// `GetEntryKeyCount`: the number of loaded entry keys.
    pub fn get_entry_key_count(&self) -> usize {
        self.inner
            .borrow()
            .entry_keys
            .as_ref()
            .map_or(0, BTreeSet::len)
    }

    /// `status_`: the status of the store.
    pub fn status(&self) -> Status {
        self.inner.borrow().status
    }

    /// `GetComponentHintEntryKeyPrefix(component_version)` of the stored
    /// component version, or the empty prefix.
    pub fn component_hint_entry_key_prefix(&self) -> EntryKeyPrefix {
        self.inner.borrow().component_hint_entry_key_prefix.clone()
    }

    /// `component_version_`.
    pub fn component_version(&self) -> Option<Version> {
        self.inner.borrow().component_version.clone()
    }
}

impl Inner {
    /// `RecordStatusChange`.
    fn record_status_change(&self) {
        self.histograms
            .record(STATUS_HISTOGRAM, i64::from(self.status as i32));
    }

    /// `IsAvailable`.
    fn is_available(&self) -> bool {
        self.status == Status::Available
    }

    /// `Initialize`.
    fn initialize(&mut self, purge_existing_data: bool, callback: Box<dyn FnOnce()>) -> Next {
        if self.status >= Status::Initializing {
            return Some(callback);
        }
        self.update_status(Status::Initializing);
        let options = SimpleOptions {
            create_if_missing: true,
            max_open_files: 0,
            write_buffer_size: DATABASE_WRITE_BUFFER_SIZE_BYTES,
        };
        let this = self.this.clone();
        self.database.init_with_options(
            &options,
            Box::new(move |status| {
                with_store(&this, |inner| {
                    inner.on_database_initialized(purge_existing_data, callback, status)
                })
            }),
        );
        None
    }

    /// `UpdateStatus`. The status only moves forward, and a failed store
    /// destroys its database.
    fn update_status(&mut self, new_status: Status) {
        if self.status == new_status {
            return;
        }
        self.status = new_status;
        self.record_status_change();
        if self.status == Status::Failed {
            self.database.destroy(Box::new(on_database_destroyed));
            self.clear_component_version();
            self.entry_keys = None;
        }
    }

    /// `SetComponentVersion`.
    fn set_component_version(&mut self, component_version: Version) {
        self.component_hint_entry_key_prefix =
            get_component_hint_entry_key_prefix(&component_version);
        self.component_version = Some(component_version);
    }

    /// `ClearComponentVersion`.
    fn clear_component_version(&mut self) {
        self.component_version = None;
        self.component_hint_entry_key_prefix.clear();
    }

    /// `UpdateComponentHints`. Returns the callback to run now, if the update is
    /// not needed.
    fn update_component_hints(
        &mut self,
        component_data: &mut StoreUpdateData,
        callback: Box<dyn FnOnce()>,
    ) -> Next {
        if !self.is_available() {
            return Some(callback);
        }
        let Some(data_version) = component_data.component_version().cloned() else {
            // Update data without a version has no version to store, so the
            // update is skipped.
            return Some(callback);
        };
        if let Some(stored) = &self.component_version {
            if data_version.compare(stored).is_le() {
                return Some(callback);
            }
        }

        self.set_component_version(data_version.clone());
        self.entry_keys = None;
        let retain_prefix = get_component_hint_entry_key_prefix(&data_version);
        let filter_prefix = get_component_hint_entry_key_prefix_without_version();
        let filter: KeyFilter = Rc::new(move |key: &[u8]| {
            !key.starts_with(retain_prefix.as_bytes()) && key.starts_with(filter_prefix.as_bytes())
        });
        let entries: KeyEntryVector<StoreEntry> =
            component_data.take_update_entries().unwrap_or_default();
        let this = self.this.clone();
        self.database.update_entries_with_remove_filter(
            entries,
            &filter,
            Box::new(move |success| {
                with_store(&this, |inner| inner.on_update_store(callback, success))
            }),
        );
        None
    }

    /// `UpdateFetchedHints`.
    fn update_fetched_hints(
        &mut self,
        fetched_hints_data: &mut StoreUpdateData,
        callback: Box<dyn FnOnce()>,
    ) -> Next {
        if !self.is_available() {
            return Some(callback);
        }
        self.fetched_update_time = fetched_hints_data.update_time().unwrap_or_default();
        self.entry_keys = None;
        let entries: KeyEntryVector<StoreEntry> =
            fetched_hints_data.take_update_entries().unwrap_or_default();
        let filter = database_prefix_filter(get_metadata_type_entry_key(MetadataType::Fetched));
        let this = self.this.clone();
        self.database.update_entries_with_remove_filter(
            entries,
            &filter,
            Box::new(move |success| {
                with_store(&this, |inner| inner.on_update_store(callback, success))
            }),
        );
        None
    }

    /// `PurgeExpiredFetchedHints`.
    fn purge_expired_fetched_hints(&mut self) {
        if !self.is_available() {
            return;
        }
        let filter = database_prefix_filter(get_fetched_hint_entry_key_prefix());
        let this = self.this.clone();
        self.database.load_keys_and_entries_with_filter(
            &filter,
            Box::new(move |success, entries| {
                with_store(&this, |inner| {
                    inner.on_load_entries_to_purge_expired(success, entries)
                })
            }),
        );
    }

    /// `OnLoadEntriesToPurgeExpired`: removes the entries whose expiry time has
    /// passed.
    fn on_load_entries_to_purge_expired(
        &mut self,
        success: bool,
        entries: Option<std::collections::BTreeMap<Vec<u8>, StoreEntry>>,
    ) -> Next {
        let entries = entries.filter(|_| success)?;
        let now_since_epoch = seconds_since_windows_epoch(self.clock.now());
        let mut expired_keys_to_remove = BTreeSet::new();
        for (key, entry) in entries {
            let Ok(key) = String::from_utf8(key) else {
                continue;
            };
            if entry
                .expiry_time_secs
                .is_some_and(|expiry| expiry <= now_since_epoch)
            {
                expired_keys_to_remove.insert(key);
            }
        }
        self.entry_keys = None;
        let filter = key_set_filter(expired_keys_to_remove);
        let this = self.this.clone();
        self.database.update_entries_with_remove_filter(
            KeyEntryVector::new(),
            &filter,
            Box::new(move |success| {
                with_store(&this, |inner| {
                    inner.on_update_store(Box::new(|| {}), success)
                })
            }),
        );
        None
    }

    /// `RemoveFetchedHintsByKey`.
    fn remove_fetched_hints_by_key(
        &mut self,
        on_success: Box<dyn FnOnce()>,
        hint_keys: &BTreeSet<String>,
    ) -> Next {
        let mut keys_to_remove = BTreeSet::new();
        for key in hint_keys {
            if let Some(store_key) =
                self.find_entry_key_for_host_with_prefix(key, &get_fetched_hint_entry_key_prefix())
            {
                keys_to_remove.insert(store_key);
            }
        }
        if keys_to_remove.is_empty() {
            return Some(on_success);
        }
        if let Some(entry_keys) = self.entry_keys.as_mut() {
            for key in &keys_to_remove {
                entry_keys.remove(key);
            }
        }
        let filter = key_set_filter(keys_to_remove.clone());
        let this = self.this.clone();
        self.database.update_entries_with_remove_filter(
            KeyEntryVector::new(),
            &filter,
            Box::new(move |success| {
                with_store(&this, |inner| {
                    inner.on_fetched_entries_removed(on_success, &keys_to_remove, success)
                })
            }),
        );
        None
    }

    /// `OnFetchedEntriesRemoved`.
    fn on_fetched_entries_removed(
        &mut self,
        on_success: Box<dyn FnOnce()>,
        _keys: &BTreeSet<EntryKey>,
        success: bool,
    ) -> Next {
        if !success {
            self.update_status(Status::Failed);
            return None;
        }
        Some(on_success)
    }

    /// `FindHintEntryKey`.
    fn find_hint_entry_key(&self, host: &str) -> Option<EntryKey> {
        if let Some(key) =
            self.find_entry_key_for_host_with_prefix(host, &get_fetched_hint_entry_key_prefix())
        {
            return Some(key);
        }
        self.find_entry_key_for_host_with_prefix(host, &self.component_hint_entry_key_prefix)
    }

    /// `FindEntryKeyForHostWithPrefix`: the key `prefix + host`, if it is a
    /// loaded entry key.
    fn find_entry_key_for_host_with_prefix(
        &self,
        host: &str,
        entry_key_prefix: &EntryKeyPrefix,
    ) -> Option<EntryKey> {
        let candidate = format!("{entry_key_prefix}{host}");
        let loaded = self
            .entry_keys
            .as_ref()
            .is_some_and(|entry_keys| entry_keys.contains(&candidate));
        loaded.then_some(candidate)
    }

    /// `LoadHint`. Returns the callback to run now, if the store is not
    /// available.
    fn load_hint(&mut self, hint_entry_key: &EntryKey, callback: HintLoadedCallback) -> Next {
        if !self.is_available() {
            let key = hint_entry_key.clone();
            return Some(Box::new(move || callback(&key, None)));
        }
        let key = hint_entry_key.clone();
        let this = self.this.clone();
        self.database.get_entry(
            hint_entry_key.as_bytes(),
            Box::new(move |success, entry| {
                with_store(&this, |inner| {
                    inner.on_load_hint(&key, callback, success, entry)
                })
            }),
        );
        None
    }

    /// `OnLoadHint`. Returns the callback to run, with the hint.
    fn on_load_hint(
        &mut self,
        entry_key: &str,
        callback: HintLoadedCallback,
        success: bool,
        entry: Option<StoreEntry>,
    ) -> Option<Box<dyn FnOnce()>> {
        let entry = entry.filter(|_| success && self.is_available());
        let key = entry_key.to_string();
        let Some(entry) = entry.filter(|entry| entry.hint.is_some()) else {
            return Some(Box::new(move || callback(&key, None)));
        };
        let now = self.clock.now();
        let now_since_epoch = seconds_since_windows_epoch(now);
        if entry
            .expiry_time_secs
            .is_some_and(|expiry| expiry <= now_since_epoch)
        {
            self.histograms.record(FETCHED_HINT_EXPIRED_HISTOGRAM, 1);
            return Some(Box::new(move || callback(&key, None)));
        }
        let expiry_time = entry
            .expiry_time_secs
            .map(|secs| Time::from_origin(TimeDelta::from_secs(secs)));
        if let Some(expiry) = expiry_time {
            self.histograms.record(
                FETCHED_HINT_TIME_TO_EXPIRATION_HISTOGRAM,
                (expiry - now).in_millis(),
            );
        }
        let hint: Option<Hint> = entry.hint;
        let memory_hint = MemoryHint::new(expiry_time, hint.map(Box::new));
        Some(Box::new(move || callback(&key, Some(memory_hint))))
    }

    /// `PurgeDatabase`: removes everything except the schema entry, and writes
    /// the schema version.
    fn purge_database(&mut self, callback: Box<dyn FnOnce()>) {
        let schema_entry_key = get_metadata_type_entry_key(MetadataType::Schema);
        let schema_entry = StoreEntry {
            version: Some(STORE_SCHEMA_VERSION.to_string()),
            ..StoreEntry::default()
        };
        let entries_to_save: KeyEntryVector<StoreEntry> =
            vec![(schema_entry_key.clone().into_bytes(), schema_entry)];
        let filter: KeyFilter =
            Rc::new(move |key: &[u8]| !key.starts_with(schema_entry_key.as_bytes()));
        let this = self.this.clone();
        self.database.update_entries_with_remove_filter(
            entries_to_save,
            &filter,
            Box::new(move |success| {
                with_store(&this, |inner| inner.on_purge_database(callback, success))
            }),
        );
    }

    /// `ClearFetchedHintsFromDatabase`.
    fn clear_fetched_hints_from_database(&mut self) {
        if !self.is_available() {
            return;
        }
        self.entry_keys = None;
        let filter = database_prefix_filter(get_fetched_hint_entry_key_prefix());
        let this = self.this.clone();
        self.database.update_entries_with_remove_filter(
            KeyEntryVector::new(),
            &filter,
            Box::new(move |success| {
                with_store(&this, |inner| {
                    inner.on_update_store(Box::new(|| {}), success)
                })
            }),
        );
    }

    /// `MaybeLoadEntryKeys`: loads the keys of the hint entries. Returns the
    /// callback to run now, if the store is not available.
    fn maybe_load_entry_keys(&mut self, callback: Box<dyn FnOnce()>) -> Next {
        if !self.is_available() {
            return Some(callback);
        }
        // The filter collects the keys, and loads none of the entries.
        let collected = Rc::new(RefCell::new(BTreeSet::new()));
        let collected_in_filter = collected.clone();
        let metadata_prefix = get_metadata_entry_key_prefix();
        let filter: KeyFilter = Rc::new(move |key: &[u8]| {
            if !key.starts_with(metadata_prefix.as_bytes()) {
                collected_in_filter.borrow_mut().insert(key.to_vec());
            }
            false
        });
        let this = self.this.clone();
        self.database.load_keys_and_entries_with_filter(
            &filter,
            Box::new(move |success, entries| {
                let keys = std::mem::take(&mut *collected.borrow_mut());
                let keys = keys_as_strings(keys);
                with_store(&this, |inner| {
                    inner.on_load_entry_keys(keys, callback, success, entries.map(|_| ()))
                })
            }),
        );
        None
    }

    /// `OnDatabaseInitialized`.
    fn on_database_initialized(
        &mut self,
        purge_existing_data: bool,
        callback: Box<dyn FnOnce()>,
        status: InitStatus,
    ) -> Next {
        if status != InitStatus::Ok {
            self.update_status(Status::Failed);
            return Some(callback);
        }
        if purge_existing_data {
            self.purge_database(callback);
            return None;
        }
        let filter = database_prefix_filter(get_metadata_entry_key_prefix());
        let this = self.this.clone();
        self.database.load_keys_and_entries_with_filter(
            &filter,
            Box::new(move |success, entries| {
                with_store(&this, |inner| {
                    inner.on_load_metadata(callback, success, entries)
                })
            }),
        );
        None
    }

    /// `OnLoadMetadata`.
    fn on_load_metadata(
        &mut self,
        callback: Box<dyn FnOnce()>,
        success: bool,
        metadata_entries: Option<std::collections::BTreeMap<Vec<u8>, StoreEntry>>,
    ) -> Next {
        let Some(metadata_entries) = metadata_entries.filter(|_| success) else {
            self.update_status(Status::Failed);
            return Some(callback);
        };
        let metadata: std::collections::BTreeMap<String, StoreEntry> = metadata_entries
            .into_iter()
            .filter_map(|(key, entry)| String::from_utf8(key).ok().map(|key| (key, entry)))
            .collect();

        let schema_key = get_metadata_type_entry_key(MetadataType::Schema);
        let schema_is_current = metadata
            .get(&schema_key)
            .is_some_and(|entry| entry.version.as_deref() == Some(STORE_SCHEMA_VERSION));
        if !schema_is_current {
            self.purge_database(callback);
            return None;
        }

        let component_key = get_metadata_type_entry_key(MetadataType::Component);
        if let Some(entry) = metadata.get(&component_key) {
            self.set_component_version(Version::parse(entry.version.as_deref().unwrap_or("")));
        }

        let fetched_key = get_metadata_type_entry_key(MetadataType::Fetched);
        self.fetched_update_time = match metadata.get(&fetched_key) {
            Some(entry) => Time::from_origin(TimeDelta::from_secs(
                entry.update_time_secs.unwrap_or_default(),
            )),
            None => Time::default(),
        };

        self.update_status(Status::Available);
        self.maybe_load_entry_keys(callback)
    }

    /// `OnPurgeDatabase`.
    fn on_purge_database(&mut self, callback: Box<dyn FnOnce()>, success: bool) -> Next {
        self.update_status(if success {
            Status::Available
        } else {
            Status::Failed
        });
        Some(callback)
    }

    /// `OnUpdateStore`.
    fn on_update_store(&mut self, callback: Box<dyn FnOnce()>, success: bool) -> Next {
        if !success {
            self.update_status(Status::Failed);
            return Some(callback);
        }
        self.maybe_load_entry_keys(callback)
    }

    /// `OnLoadEntryKeys`.
    fn on_load_entry_keys(
        &mut self,
        hint_entry_keys: BTreeSet<EntryKey>,
        callback: Box<dyn FnOnce()>,
        success: bool,
        _unused: Option<()>,
    ) -> Next {
        if !success {
            self.update_status(Status::Failed);
            return Some(callback);
        }
        self.entry_keys = if self.is_available() {
            Some(hint_entry_keys)
        } else {
            None
        };
        Some(callback)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::collections::BTreeMap;

    use chromium_base::time::{Clock, TimeDelta, TimeTicks};
    use chromium_proto::components::optimization_guide::proto::common_types::Duration as ProtoDuration;
    use chromium_proto::components::optimization_guide::proto::hint_cache::StoreEntryType;
    use chromium_proto::components::optimization_guide::proto::hints::{
        Hint, KeyRepresentation, PageHint,
    };
    use components_history_s1::proto_database::{
        DestroyCallback, InitStatusCallback, InternalGetCallback, InternalLoadCallback,
        InternalLoadKeysAndEntriesCallback, KeyIteratorController, LoadKeysCallback,
        UpdateCallback,
    };

    use super::*;

    type EntryMap = BTreeMap<Vec<u8>, StoreEntry>;

    /// The entry key and the hint of the last `load_hint` callback.
    type LastLoaded = Rc<RefCell<Option<(EntryKey, Option<MemoryHint>)>>>;

    /// The state of `FakeDB`. It is shared with the test, which runs the
    /// database callbacks by hand, as the C++ `FakeDB` does.
    #[derive(Default)]
    struct FakeDbState {
        entries: EntryMap,
        init_cb: Option<InitStatusCallback>,
        update_cb: Option<UpdateCallback>,
        /// The callback of the last load. The data is read when the load starts.
        load_cb: Option<Box<dyn FnOnce(bool)>>,
        get_cb: Option<Box<dyn FnOnce(bool)>>,
    }

    type Handle = Rc<RefCell<FakeDbState>>;

    /// `leveldb_proto::test::FakeDB`: writes at once, and waits for the test to
    /// run the callbacks. Only the methods the store uses are implemented.
    struct FakeDb(Handle);

    impl FakeDb {
        fn matching(&self, filter: &KeyFilter) -> EntryMap {
            self.0
                .borrow()
                .entries
                .iter()
                .filter(|(key, _)| filter(key))
                .map(|(key, entry)| (key.clone(), entry.clone()))
                .collect()
        }
    }

    impl ProtoDatabase<StoreEntry, StoreEntry> for FakeDb {
        type ReadOptions = ();
        type DbOptions = SimpleOptions;

        fn init(&mut self, callback: InitStatusCallback) {
            self.0.borrow_mut().init_cb = Some(callback);
        }

        fn init_with_options(&mut self, _options: &SimpleOptions, callback: InitStatusCallback) {
            self.0.borrow_mut().init_cb = Some(callback);
        }

        fn update_entries(
            &mut self,
            save: KeyEntryVector<StoreEntry>,
            remove: Vec<Vec<u8>>,
            callback: UpdateCallback,
        ) {
            let mut state = self.0.borrow_mut();
            for key in remove {
                state.entries.remove(&key);
            }
            state.entries.extend(save);
            state.update_cb = Some(callback);
        }

        fn update_entries_with_remove_filter(
            &mut self,
            save: KeyEntryVector<StoreEntry>,
            filter: &KeyFilter,
            callback: UpdateCallback,
        ) {
            let mut state = self.0.borrow_mut();
            state.entries.retain(|key, _| !filter(key));
            state.entries.extend(save);
            state.update_cb = Some(callback);
        }

        fn load_entries(&mut self, _callback: InternalLoadCallback<StoreEntry>) {
            panic!("the store does not load entries without keys");
        }

        fn load_entries_with_filter(
            &mut self,
            _filter: &KeyFilter,
            _callback: InternalLoadCallback<StoreEntry>,
        ) {
            panic!("the store does not load entries without keys");
        }

        fn load_entries_with_filter_and_options(
            &mut self,
            _key_filter: &KeyFilter,
            _options: &(),
            _target_prefix: &[u8],
            _callback: InternalLoadCallback<StoreEntry>,
        ) {
            panic!("the store does not load entries without keys");
        }

        fn load_keys_and_entries(
            &mut self,
            _callback: InternalLoadKeysAndEntriesCallback<StoreEntry>,
        ) {
            panic!("the store uses a filter");
        }

        fn load_keys_and_entries_with_filter(
            &mut self,
            filter: &KeyFilter,
            callback: InternalLoadKeysAndEntriesCallback<StoreEntry>,
        ) {
            let data = self.matching(filter);
            self.0.borrow_mut().load_cb =
                Some(Box::new(move |success| callback(success, Some(data))));
        }

        fn load_keys_and_entries_with_filter_and_options(
            &mut self,
            _filter: &KeyFilter,
            _options: &(),
            _target_prefix: &[u8],
            _callback: InternalLoadKeysAndEntriesCallback<StoreEntry>,
        ) {
            panic!("the store does not pass a prefix");
        }

        fn load_keys_and_entries_in_range(
            &mut self,
            _start: &[u8],
            _end: &[u8],
            _callback: InternalLoadKeysAndEntriesCallback<StoreEntry>,
        ) {
            panic!("the store does not load ranges");
        }

        fn load_keys_and_entries_while(
            &mut self,
            _start: &[u8],
            _controller: &KeyIteratorController,
            _callback: InternalLoadKeysAndEntriesCallback<StoreEntry>,
        ) {
            panic!("the store does not iterate");
        }

        fn load_keys(&mut self, _callback: LoadKeysCallback) {
            panic!("the store uses load_keys_and_entries_with_filter");
        }

        fn get_entry(&mut self, key: &[u8], callback: InternalGetCallback<StoreEntry>) {
            let entry = self.0.borrow().entries.get(key).cloned();
            self.0.borrow_mut().get_cb = Some(Box::new(move |success| callback(success, entry)));
        }

        fn destroy(&mut self, callback: DestroyCallback) {
            let mut state = self.0.borrow_mut();
            state.entries.clear();
            drop(callback);
        }
    }

    // Each helper takes its callback out of the state before it runs it, so
    // the store can call the database from inside the callback.

    fn fire_init(db: &Handle, status: InitStatus) {
        let callback = db.borrow_mut().init_cb.take();
        callback.expect("no pending init callback")(status);
    }

    fn fire_update(db: &Handle, success: bool) {
        let callback = db.borrow_mut().update_cb.take();
        callback.expect("no pending update callback")(success);
    }

    fn fire_load(db: &Handle, success: bool) {
        let callback = db.borrow_mut().load_cb.take();
        callback.expect("no pending load callback")(success);
    }

    fn fire_get(db: &Handle, success: bool) {
        let callback = db.borrow_mut().get_cb.take();
        callback.expect("no pending get callback")(success);
    }

    fn get_host(id: usize) -> String {
        if id.is_multiple_of(2) {
            format!("domain{id}.org")
        } else {
            format!("different.domain{id}.co.in")
        }
    }

    const DEFAULT_COMPONENT_VERSION: &str = "1.0.0";
    const UPDATE_COMPONENT_VERSION: &str = "2.0.0";
    const STATUS_HISTOGRAM: &str = "OptimizationGuide.HintCacheLevelDBStore.Status";

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum SchemaState {
        Missing,
        Invalid,
        Valid,
    }

    /// The fixture of `OptimizationGuideStoreTest`.
    struct Fixture {
        clock: FixedClock,
        histograms: Histograms,
        db: Handle,
        store: Option<OptimizationGuideStore>,
        db_writes_done: Rc<Cell<usize>>,
        last_loaded: LastLoaded,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                clock: FixedClock(test_time()),
                histograms: Histograms::default(),
                db: Rc::new(RefCell::new(FakeDbState::default())),
                store: None,
                db_writes_done: Rc::new(Cell::new(0)),
                last_loaded: Rc::new(RefCell::new(None)),
            }
        }

        fn store(&self) -> &OptimizationGuideStore {
            self.store.as_ref().expect("the database was not created")
        }

        /// `SeedInitialData`. `component_hint_count` of 0 seeds no component data.
        fn seed(
            &self,
            state: SchemaState,
            component_hint_count: usize,
            fetched_update: Option<Time>,
        ) {
            let mut db = self.db.borrow_mut();
            db.entries.clear();
            let schema_key = get_metadata_type_entry_key(MetadataType::Schema).into_bytes();
            match state {
                SchemaState::Valid => {
                    db.entries.entry(schema_key).or_default().version =
                        Some(STORE_SCHEMA_VERSION.to_string());
                }
                SchemaState::Invalid => {
                    db.entries.entry(schema_key).or_default().version = Some("0".to_string());
                }
                SchemaState::Missing => {}
            }
            if component_hint_count > 0 {
                let version = Version::parse(DEFAULT_COMPONENT_VERSION);
                db.entries
                    .entry(get_metadata_type_entry_key(MetadataType::Component).into_bytes())
                    .or_default()
                    .version = Some(DEFAULT_COMPONENT_VERSION.to_string());
                let prefix = get_component_hint_entry_key_prefix(&version);
                for i in 0..component_hint_count {
                    let host = get_host(i);
                    let entry = db
                        .entries
                        .entry(format!("{prefix}{host}").into_bytes())
                        .or_default();
                    entry.entry_type = Some(StoreEntryType::COMPONENT_HINT);
                    entry.hint = Some(host_hint(&host, i));
                }
            }
            if let Some(update_time) = fetched_update {
                db.entries
                    .entry(get_metadata_type_entry_key(MetadataType::Fetched).into_bytes())
                    .or_default()
                    .update_time_secs = Some(update_time.since_origin().in_secs());
            }
        }

        /// `CreateDatabase`.
        fn create_database(&mut self) {
            self.store = Some(OptimizationGuideStore::new(
                Box::new(FakeDb(self.db.clone())),
                self.histograms.clone(),
                Rc::new(FixedClock(self.clock.0)),
            ));
        }

        /// `InitializeDatabase`: runs `initialize`, then the init callback.
        fn initialize_database(&self, success: bool, purge_existing_data: bool) -> Rc<Cell<bool>> {
            let initialized = Rc::new(Cell::new(false));
            let flag = initialized.clone();
            self.store()
                .initialize(purge_existing_data, Box::new(move || flag.set(true)));
            fire_init(
                &self.db,
                if success {
                    InitStatus::Ok
                } else {
                    InitStatus::Error
                },
            );
            initialized
        }

        /// `InitializeStore`: initializes, purges or loads the existing data,
        /// and answers each database call as the valid or invalid schema needs.
        fn initialize_store(&self, state: SchemaState, purge_existing_data: bool) {
            self.initialize_database(true, purge_existing_data);
            if purge_existing_data {
                fire_update(&self.db, true);
                return;
            }
            // Load the metadata first. A missing or invalid schema purges the
            // database, which is one update. A valid schema loads the keys.
            fire_load(&self.db, true);
            if state == SchemaState::Valid {
                fire_load(&self.db, true);
            } else {
                fire_update(&self.db, true);
            }
        }

        fn update_component_hints(
            &self,
            data: Box<StoreUpdateData>,
            update_success: bool,
            load_keys_success: bool,
        ) {
            let done = self.db_writes_done.clone();
            self.store()
                .update_component_hints(data, Box::new(move || done.set(done.get() + 1)));
            fire_update(&self.db, update_success);
            if update_success {
                fire_load(&self.db, load_keys_success);
            }
        }

        fn update_fetched_hints(
            &self,
            data: Box<StoreUpdateData>,
            update_success: bool,
            load_keys_success: bool,
        ) {
            let done = self.db_writes_done.clone();
            self.store()
                .update_fetched_hints(data, Box::new(move || done.set(done.get() + 1)));
            fire_update(&self.db, update_success);
            if update_success {
                fire_load(&self.db, load_keys_success);
            }
        }

        fn load_hint(&self, key: &str) {
            let loaded = self.last_loaded.clone();
            self.store().load_hint(
                &key.to_string(),
                Box::new(move |entry_key, hint| {
                    *loaded.borrow_mut() = Some((entry_key.to_string(), hint));
                }),
            );
        }

        fn db_len(&self) -> usize {
            self.db.borrow().entries.len()
        }

        fn is_key_present(&self, key: &str) -> bool {
            self.db.borrow().entries.contains_key(key.as_bytes())
        }

        fn status_count(&self, status: Status) -> usize {
            self.histograms
                .count(STATUS_HISTOGRAM, i64::from(status as i32))
        }

        /// `ExpectComponentHintsPresent`.
        fn expect_component_hints_present(&self, version: &str, count: usize) {
            let db = self.db.borrow();
            let metadata = db
                .entries
                .get(get_metadata_type_entry_key(MetadataType::Component).as_bytes());
            assert_eq!(
                metadata.and_then(|entry| entry.version.as_deref()),
                Some(version)
            );
            let prefix = get_component_hint_entry_key_prefix(&Version::parse(version));
            for i in 0..count {
                let host = get_host(i);
                let key = format!("{prefix}{host}");
                let entry = db
                    .entries
                    .get(key.as_bytes())
                    .expect("component hint entry");
                assert_eq!(
                    entry.hint.as_ref().map(|hint| hint.key()),
                    Some(host.as_str())
                );
            }
        }
    }

    /// A hint for `host`, with one page hint.
    fn host_hint(host: &str, index: usize) -> Hint {
        Hint {
            key: Some(host.to_string()),
            key_representation: Some(KeyRepresentation::HOST),
            page_hints: vec![PageHint {
                page_pattern: Some(format!("page pattern {index}")),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    /// A clock that always reads the same time.
    struct FixedClock(Time);

    impl Clock for FixedClock {
        fn now(&self) -> Time {
            self.0
        }

        fn now_ticks(&self) -> TimeTicks {
            TimeTicks::default()
        }
    }

    /// A time for the tests: the fetched hints are stored with it.
    fn test_time() -> Time {
        Time::from_origin(TimeDelta::from_secs(1_000_000_000))
    }

    /// `SeedComponentUpdateData`: moves `count` hints into `data`.
    fn seed_component_update(data: &mut StoreUpdateData, count: usize, clock: &dyn Clock) {
        for i in 0..count {
            data.move_hint_into_update_data(host_hint(&get_host(i), i), clock);
        }
    }

    fn component_update(fixture: &Fixture, version: &str) -> Option<Box<StoreUpdateData>> {
        fixture
            .store()
            .maybe_create_update_data_for_component_hints(&Version::parse(version))
    }

    #[test]
    fn no_initialization_records_only_uninitialized() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Missing, 0, None);
        fixture.create_database();
        assert_eq!(fixture.status_count(Status::Uninitialized), 1);
        assert_eq!(fixture.status_count(Status::Initializing), 0);
        assert_eq!(fixture.status_count(Status::Available), 0);
        assert_eq!(fixture.status_count(Status::Failed), 0);
    }

    #[test]
    fn initialize_failed_on_initialize_with_no_initial_data() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Missing, 0, None);
        fixture.create_database();
        let initialized = fixture.initialize_database(false, false);
        assert!(initialized.get());
        assert_eq!(fixture.db_len(), 0);
        assert_eq!(fixture.store().get_entry_key_count(), 0);
        assert_eq!(fixture.status_count(Status::Initializing), 1);
        assert_eq!(fixture.status_count(Status::Failed), 1);
    }

    #[test]
    fn initialize_failed_on_load_metadata_with_no_initial_data() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Missing, 0, None);
        fixture.create_database();
        fixture.initialize_database(true, false);
        fire_load(&fixture.db, false);
        assert_eq!(fixture.db_len(), 0);
        assert_eq!(fixture.store().get_entry_key_count(), 0);
        assert_eq!(fixture.status_count(Status::Failed), 1);
    }

    #[test]
    fn initialize_failed_on_update_metadata_with_no_initial_data() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Missing, 0, None);
        fixture.create_database();
        fixture.initialize_database(true, false);
        fire_load(&fixture.db, true);
        fire_update(&fixture.db, false);
        assert_eq!(fixture.db_len(), 0);
        assert_eq!(fixture.status_count(Status::Failed), 1);
    }

    #[test]
    fn initialize_failed_on_initialize_with_initial_data() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_database(false, false);
        assert_eq!(fixture.db_len(), 0);
        assert_eq!(fixture.store().get_entry_key_count(), 0);
        assert_eq!(fixture.status_count(Status::Failed), 1);
    }

    #[test]
    fn initialize_failed_on_load_metadata_with_initial_data() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_database(true, false);
        fire_load(&fixture.db, false);
        assert_eq!(fixture.db_len(), 0);
        assert_eq!(fixture.status_count(Status::Failed), 1);
    }

    #[test]
    fn initialize_failed_on_load_hint_entry_keys_with_initial_data() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, Some(test_time()));
        fixture.create_database();
        fixture.initialize_database(true, false);
        fire_load(&fixture.db, true);
        fire_load(&fixture.db, false);
        assert_eq!(fixture.store().get_entry_key_count(), 0);
        assert_eq!(fixture.status_count(Status::Failed), 1);
    }

    #[test]
    fn initialize_succeeded_without_schema_entry() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Missing, 0, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Missing, false);
        assert_eq!(fixture.db_len(), 1);
        assert_eq!(fixture.store().get_entry_key_count(), 0);
        assert!(fixture.is_key_present(&get_metadata_type_entry_key(MetadataType::Schema)));
        assert_eq!(fixture.status_count(Status::Available), 1);
    }

    #[test]
    fn initialize_succeeded_with_invalid_schema_entry() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Invalid, 0, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Invalid, false);
        assert_eq!(fixture.db_len(), 1);
        assert_eq!(fixture.store().get_entry_key_count(), 0);
        assert!(fixture.is_key_present(&get_metadata_type_entry_key(MetadataType::Schema)));
    }

    #[test]
    fn initialize_succeeded_with_valid_schema_entry() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 0, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        assert_eq!(fixture.db_len(), 1);
        assert_eq!(fixture.store().get_entry_key_count(), 0);
        assert!(fixture.is_key_present(&get_metadata_type_entry_key(MetadataType::Schema)));
        assert_eq!(fixture.status_count(Status::Available), 1);
    }

    #[test]
    fn initialize_succeeded_with_purge_existing_data() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, true);
        assert_eq!(fixture.db_len(), 1);
        assert_eq!(fixture.store().get_entry_key_count(), 0);
        assert!(fixture.is_key_present(&get_metadata_type_entry_key(MetadataType::Schema)));
    }

    #[test]
    fn initialize_succeeded_with_valid_schema_entry_and_initial_data() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, Some(test_time()));
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        assert_eq!(fixture.db_len(), 13);
        assert_eq!(fixture.store().get_entry_key_count(), 10);
        fixture.expect_component_hints_present(DEFAULT_COMPONENT_VERSION, 10);
    }

    #[test]
    fn initialize_succeeded_with_valid_schema_entry_and_component_data_only() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        assert_eq!(fixture.db_len(), 12);
        assert_eq!(fixture.store().get_entry_key_count(), 10);
        fixture.expect_component_hints_present(DEFAULT_COMPONENT_VERSION, 10);
    }

    #[test]
    fn initialize_succeeded_with_valid_schema_entry_and_fetched_metadata() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 0, Some(test_time()));
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        assert_eq!(fixture.db_len(), 2);
        assert_eq!(fixture.store().get_entry_key_count(), 0);
        assert!(fixture.is_key_present(&get_metadata_type_entry_key(MetadataType::Schema)));
    }

    #[test]
    fn create_component_update_data_fails_for_uninitialized_store() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        assert!(component_update(&fixture, UPDATE_COMPONENT_VERSION).is_none());
    }

    #[test]
    fn create_component_update_data_fails_for_earlier_version() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        assert!(component_update(&fixture, "0.0.0").is_none());
    }

    #[test]
    fn create_component_update_data_fails_for_current_version() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        assert!(component_update(&fixture, DEFAULT_COMPONENT_VERSION).is_none());
    }

    #[test]
    fn create_component_update_data_succeeds_with_no_preexisting_version() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 0, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        assert!(component_update(&fixture, DEFAULT_COMPONENT_VERSION).is_some());
    }

    #[test]
    fn create_component_update_data_succeeds_for_newer_version() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        assert!(component_update(&fixture, UPDATE_COMPONENT_VERSION).is_some());
    }

    #[test]
    fn create_component_data_with_already_updated_version_fails() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        let mut data = component_update(&fixture, UPDATE_COMPONENT_VERSION).expect("update data");
        seed_component_update(&mut data, 5, &fixture.clock);
        fixture.update_component_hints(data, true, true);
        assert!(component_update(&fixture, UPDATE_COMPONENT_VERSION).is_none());
    }

    #[test]
    fn update_component_hints_update_entries_fails() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        let mut data = component_update(&fixture, UPDATE_COMPONENT_VERSION).expect("update data");
        seed_component_update(&mut data, 5, &fixture.clock);
        fixture.update_component_hints(data, false, true);
        assert_eq!(fixture.db_len(), 0);
        assert_eq!(fixture.store().get_entry_key_count(), 0);
        assert_eq!(fixture.status_count(Status::Failed), 1);
    }

    #[test]
    fn update_component_hints_get_keys_fails() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        let mut data = component_update(&fixture, UPDATE_COMPONENT_VERSION).expect("update data");
        seed_component_update(&mut data, 5, &fixture.clock);
        fixture.update_component_hints(data, true, false);
        assert_eq!(fixture.db_len(), 0);
        assert_eq!(fixture.store().get_entry_key_count(), 0);
        assert_eq!(fixture.status_count(Status::Failed), 1);
    }

    #[test]
    fn update_component_hints() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        let mut data = component_update(&fixture, UPDATE_COMPONENT_VERSION).expect("update data");
        seed_component_update(&mut data, 5, &fixture.clock);
        fixture.update_component_hints(data, true, true);
        assert_eq!(fixture.db_len(), 7);
        assert_eq!(fixture.store().get_entry_key_count(), 5);
        fixture.expect_component_hints_present(UPDATE_COMPONENT_VERSION, 5);
    }

    #[test]
    fn load_hint_on_unavailable_store() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.load_hint("invalid");
        let loaded = fixture.last_loaded.borrow();
        let (key, hint) = loaded.as_ref().expect("callback ran");
        assert_eq!(key, "invalid");
        assert!(hint.is_none());
    }

    #[test]
    fn load_hint_failure() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        fixture.load_hint("invalid");
        fire_get(&fixture.db, false);
        let loaded = fixture.last_loaded.borrow();
        let (key, hint) = loaded.as_ref().expect("callback ran");
        assert_eq!(key, "invalid");
        assert!(hint.is_none());
    }

    #[test]
    fn find_hint_entry_key_on_unavailable_store() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        assert_eq!(fixture.store().find_hint_entry_key(&get_host(0)), None);
    }

    #[test]
    fn find_hint_entry_key_initial_data() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        for i in 0..20 {
            assert_eq!(
                fixture.store().find_hint_entry_key(&get_host(i)).is_some(),
                i < 10,
                "host {i}"
            );
        }
    }

    #[test]
    fn find_hint_entry_key_update_data() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        let mut data = component_update(&fixture, UPDATE_COMPONENT_VERSION).expect("update data");
        seed_component_update(&mut data, 5, &fixture.clock);
        fixture.update_component_hints(data, true, true);
        for i in 0..10 {
            assert_eq!(
                fixture.store().find_hint_entry_key(&get_host(i)).is_some(),
                i < 5,
                "host {i}"
            );
        }
    }

    #[test]
    fn fetched_hints_metadata_stored() {
        let mut fixture = Fixture::new();
        let update_time = test_time();
        fixture.seed(SchemaState::Valid, 10, Some(update_time));
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        assert_eq!(fixture.store().get_fetched_hints_update_time(), update_time);
    }

    #[test]
    fn find_hint_entry_key_for_fetched_hints() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 0, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        let mut data = fixture
            .store()
            .create_update_data_for_fetched_hints(test_time());
        seed_component_update(&mut data, 5, &fixture.clock);
        fixture.update_fetched_hints(data, true, true);
        for i in 0..10 {
            assert_eq!(
                fixture.store().find_hint_entry_key(&get_host(i)).is_some(),
                i < 5,
                "host {i}"
            );
        }
    }

    /// A hint that has only a host key.
    fn key_hint(host: &str) -> Hint {
        Hint {
            key: Some(host.to_string()),
            key_representation: Some(KeyRepresentation::HOST),
            ..Default::default()
        }
    }

    /// A fetched hint for `host` whose maximum cache duration is `seconds`.
    fn fetched_hint_with_duration(host: &str, seconds: i64) -> Hint {
        Hint {
            max_cache_duration: Some(ProtoDuration {
                seconds: Some(seconds),
                ..Default::default()
            }),
            ..key_hint(host)
        }
    }

    const SECONDS_PER_DAY: i64 = 24 * 60 * 60;

    /// `ClearFetchedHintsFromDatabase` of the C++ test: the database runs the
    /// update, and then the reload of the keys.
    fn clear_fetched_hints_from_database(fixture: &Fixture) {
        fixture.store().clear_fetched_hints_from_database();
        fire_update(&fixture.db, true);
        fire_load(&fixture.db, true);
    }

    /// `PurgeExpiredFetchedHints` of the C++ test: the load of the expired
    /// entries, the update, and the reload of the keys.
    fn purge_expired_fetched_hints(fixture: &Fixture) {
        fixture.store().purge_expired_fetched_hints();
        fire_load(&fixture.db, true);
        fire_update(&fixture.db, true);
        fire_load(&fixture.db, true);
    }

    /// Checks the hint that was loaded for `entry_key`, which has `host` as its
    /// key and no expiry time.
    fn assert_loaded_component_hint(fixture: &Fixture, entry_key: &str, host: &str) {
        let loaded = fixture.last_loaded.borrow();
        let (loaded_key, hint) = loaded.as_ref().expect("callback ran");
        assert_eq!(loaded_key, entry_key);
        let hint = hint.as_ref().expect("the hint is loaded");
        assert_eq!(hint.hint().map(|hint| hint.key()), Some(host));
        assert!(hint.expiry_time().is_none());
    }

    #[test]
    fn initialize_failed_on_update_metadata_with_invalid_schema_entry() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Invalid, 10, None);
        fixture.create_database();
        fixture.initialize_database(true, false);
        // OnLoadMetadata callback.
        fire_load(&fixture.db, true);
        // OnPurgeDatabase callback.
        fire_update(&fixture.db, false);

        // In the case where initialization fails, the store should be fully purged.
        assert_eq!(fixture.db_len(), 0);
        assert_eq!(fixture.store().get_entry_key_count(), 0);
        assert_eq!(fixture.status_count(Status::Uninitialized), 1);
        assert_eq!(fixture.status_count(Status::Initializing), 1);
        assert_eq!(fixture.status_count(Status::Available), 0);
        assert_eq!(fixture.status_count(Status::Failed), 1);
    }

    #[test]
    fn initialize_succeeded_with_invalid_schema_entry_and_initial_data() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Invalid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Invalid, false);

        // The store should contain the schema metadata entry and nothing else,
        // as the initial component hints are all purged.
        assert_eq!(fixture.db_len(), 1);
        assert_eq!(fixture.store().get_entry_key_count(), 0);
        assert!(fixture.is_key_present(&get_metadata_type_entry_key(MetadataType::Schema)));
        assert_eq!(fixture.status_count(Status::Uninitialized), 1);
        assert_eq!(fixture.status_count(Status::Initializing), 1);
        assert_eq!(fixture.status_count(Status::Available), 1);
        assert_eq!(fixture.status_count(Status::Failed), 0);
    }

    #[test]
    fn update_component_hints_after_initialization_data_purge() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, true);
        let mut data = component_update(&fixture, UPDATE_COMPONENT_VERSION).expect("update data");
        seed_component_update(&mut data, 5, &fixture.clock);
        fixture.update_component_hints(data, true, true);

        // The schema metadata entry, the component metadata entry and the five
        // component hints of the update.
        assert_eq!(fixture.db_len(), 5 + 2);
        assert_eq!(fixture.store().get_entry_key_count(), 5);
        fixture.expect_component_hints_present(UPDATE_COMPONENT_VERSION, 5);
    }

    #[test]
    fn update_component_hints_with_updated_version_fails() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);

        // Two updates for the same component version with different counts.
        let mut update_data_1 =
            component_update(&fixture, UPDATE_COMPONENT_VERSION).expect("update data");
        seed_component_update(&mut update_data_1, 5, &fixture.clock);
        let mut update_data_2 =
            component_update(&fixture, UPDATE_COMPONENT_VERSION).expect("update data");
        seed_component_update(&mut update_data_2, 15, &fixture.clock);

        fixture.update_component_hints(update_data_1, true, true);

        // The second update is not newer than the stored version, so its
        // callback runs at once and the store keeps the data of the first.
        let ran = Rc::new(Cell::new(false));
        let flag = ran.clone();
        fixture
            .store()
            .update_component_hints(update_data_2, Box::new(move || flag.set(true)));
        assert!(ran.get());

        assert_eq!(fixture.db_len(), 5 + 2);
        assert_eq!(fixture.store().get_entry_key_count(), 5);
        fixture.expect_component_hints_present(UPDATE_COMPONENT_VERSION, 5);
    }

    #[test]
    fn load_hint_success_initial_data() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);

        // All the component hints of the initial data can be loaded.
        for i in 0..10 {
            let host = get_host(i);
            let key = fixture
                .store()
                .find_hint_entry_key(&host)
                .expect("hint entry found");
            fixture.load_hint(&key);
            fire_get(&fixture.db, true);
            assert_loaded_component_hint(&fixture, &key, &host);
        }
    }

    #[test]
    fn load_hint_success_update_data() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        let mut data = component_update(&fixture, UPDATE_COMPONENT_VERSION).expect("update data");
        seed_component_update(&mut data, 5, &fixture.clock);
        fixture.update_component_hints(data, true, true);

        // All the component hints of a successful update can be loaded.
        for i in 0..5 {
            let host = get_host(i);
            let key = fixture
                .store()
                .find_hint_entry_key(&host)
                .expect("hint entry found");
            fixture.load_hint(&key);
            fire_get(&fixture.db, true);
            assert_loaded_component_hint(&fixture, &key, &host);
        }
    }

    #[test]
    fn find_hint_entry_key_check_fetched_before_component_hints() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        let mut data = component_update(&fixture, UPDATE_COMPONENT_VERSION).expect("update data");
        data.move_hint_into_update_data(key_hint("domain1.org"), &fixture.clock);
        data.move_hint_into_update_data(key_hint("host.domain2.org"), &fixture.clock);
        fixture.update_component_hints(data, true, true);

        // Add fetched hints that overlap with the same hosts as the component
        // hints.
        let mut fetched = fixture
            .store()
            .create_update_data_for_fetched_hints(test_time());
        fetched.move_hint_into_update_data(key_hint("host.domain2.org"), &fixture.clock);
        fixture.update_fetched_hints(fetched, true, true);

        // The fetched hint takes priority over the component hint.
        assert_eq!(
            fixture
                .store()
                .find_hint_entry_key("host.domain2.org")
                .as_deref(),
            Some("3_host.domain2.org")
        );
        assert_eq!(
            fixture
                .store()
                .find_hint_entry_key("domain1.org")
                .as_deref(),
            Some("2_2.0.0_domain1.org")
        );
    }

    #[test]
    fn successful_removed_fetched_hints_by_key() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        let mut component =
            component_update(&fixture, UPDATE_COMPONENT_VERSION).expect("update data");
        component.move_hint_into_update_data(key_hint("domain1.org"), &fixture.clock);
        component.move_hint_into_update_data(key_hint("domain2.org"), &fixture.clock);
        fixture.update_component_hints(component, true, true);

        let mut fetched = fixture
            .store()
            .create_update_data_for_fetched_hints(test_time());
        fetched.move_hint_into_update_data(key_hint("domain2.org"), &fixture.clock);
        fetched.move_hint_into_update_data(key_hint("domain3.org"), &fixture.clock);
        fixture.update_fetched_hints(fetched, true, true);

        let ran = Rc::new(Cell::new(false));
        let flag = ran.clone();
        let keys = BTreeSet::from([
            "domain1.org".to_string(),
            "domain2.org".to_string(),
            "domain3.org".to_string(),
            "domain4.org".to_string(),
        ]);
        fixture
            .store()
            .remove_fetched_hints_by_key(Box::new(move || flag.set(true)), &keys);
        fire_update(&fixture.db, true);
        assert!(ran.get());

        // The keys that should exist.
        assert_eq!(
            fixture
                .store()
                .find_hint_entry_key("domain1.org")
                .as_deref(),
            Some("2_2.0.0_domain1.org")
        );
        assert_eq!(
            fixture
                .store()
                .find_hint_entry_key("domain2.org")
                .as_deref(),
            Some("2_2.0.0_domain2.org")
        );
        // The key that should not exist.
        assert_eq!(fixture.store().find_hint_entry_key("domain3.org"), None);
    }

    #[test]
    fn failed_removed_fetched_hints_by_key() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        let mut component =
            component_update(&fixture, UPDATE_COMPONENT_VERSION).expect("update data");
        component.move_hint_into_update_data(key_hint("domain1.org"), &fixture.clock);
        component.move_hint_into_update_data(key_hint("domain2.org"), &fixture.clock);
        fixture.update_component_hints(component, true, true);

        let mut fetched = fixture
            .store()
            .create_update_data_for_fetched_hints(test_time());
        fetched.move_hint_into_update_data(key_hint("domain2.org"), &fixture.clock);
        fetched.move_hint_into_update_data(key_hint("domain3.org"), &fixture.clock);
        fixture.update_fetched_hints(fetched, true, true);

        let ran = Rc::new(Cell::new(false));
        let flag = ran.clone();
        let keys = BTreeSet::from([
            "domain1.org".to_string(),
            "domain2.org".to_string(),
            "domain3.org".to_string(),
            "domain4.org".to_string(),
        ]);
        fixture
            .store()
            .remove_fetched_hints_by_key(Box::new(move || flag.set(true)), &keys);
        fire_update(&fixture.db, false);
        assert!(!ran.get());

        // The update did not succeed, so the store is no longer available.
        assert_eq!(fixture.store().get_entry_key_count(), 0);
        assert!(!fixture.store().is_available());
    }

    #[test]
    fn clear_fetched_hints() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        let mut component =
            component_update(&fixture, UPDATE_COMPONENT_VERSION).expect("update data");
        component.move_hint_into_update_data(key_hint("domain1.org"), &fixture.clock);
        component.move_hint_into_update_data(key_hint("host.domain2.org"), &fixture.clock);
        fixture.update_component_hints(component, true, true);

        let mut fetched = fixture
            .store()
            .create_update_data_for_fetched_hints(test_time());
        fetched.move_hint_into_update_data(key_hint("host.domain2.org"), &fixture.clock);
        fetched.move_hint_into_update_data(key_hint("domain3.org"), &fixture.clock);
        fixture.update_fetched_hints(fetched, true, true);

        // The fetched hint takes priority over the component hint.
        assert_eq!(
            fixture
                .store()
                .find_hint_entry_key("host.domain2.org")
                .as_deref(),
            Some("3_host.domain2.org")
        );
        assert_eq!(
            fixture
                .store()
                .find_hint_entry_key("domain1.org")
                .as_deref(),
            Some("2_2.0.0_domain1.org")
        );

        clear_fetched_hints_from_database(&fixture);

        // The component hint still exists, and the fetched hint does not.
        assert!(fixture.store().find_hint_entry_key("domain1.org").is_some());
        assert_eq!(fixture.store().find_hint_entry_key("domain3.org"), None);

        // Components of a newer version are added.
        let mut newer = component_update(&fixture, "3.0.0").expect("update data");
        newer.move_hint_into_update_data(key_hint("host.domain2.org"), &fixture.clock);
        fixture.update_component_hints(newer, true, true);
        assert!(fixture
            .store()
            .find_hint_entry_key("host.domain2.org")
            .is_some());

        let mut fetched = fixture
            .store()
            .create_update_data_for_fetched_hints(test_time());
        fetched.move_hint_into_update_data(key_hint("domain1.org"), &fixture.clock);
        fixture.update_fetched_hints(fetched, true, true);
        assert_eq!(
            fixture
                .store()
                .find_hint_entry_key("domain1.org")
                .as_deref(),
            Some("3_domain1.org")
        );
    }

    #[test]
    fn fetched_hints_purge_expired_fetched_hints() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        let mut component =
            component_update(&fixture, UPDATE_COMPONENT_VERSION).expect("update data");
        component.move_hint_into_update_data(key_hint("domain1.org"), &fixture.clock);
        component.move_hint_into_update_data(key_hint("host.domain2.org"), &fixture.clock);
        fixture.update_component_hints(component, true, true);

        // Fetched hints that are valid for seven days.
        let mut fetched = fixture
            .store()
            .create_update_data_for_fetched_hints(test_time());
        fetched.move_hint_into_update_data(
            fetched_hint_with_duration("domain2.org", 7 * SECONDS_PER_DAY),
            &fixture.clock,
        );
        fetched.move_hint_into_update_data(
            fetched_hint_with_duration("domain3.org", 7 * SECONDS_PER_DAY),
            &fixture.clock,
        );
        fixture.update_fetched_hints(fetched, true, true);

        // Fetched hints that expired seven days ago.
        let mut expired = fixture
            .store()
            .create_update_data_for_fetched_hints(test_time());
        expired.move_hint_into_update_data(
            fetched_hint_with_duration("domain4.org", -7 * SECONDS_PER_DAY),
            &fixture.clock,
        );
        expired.move_hint_into_update_data(
            fetched_hint_with_duration("domain5.org", -7 * SECONDS_PER_DAY),
            &fixture.clock,
        );
        fixture.update_fetched_hints(expired, true, true);

        purge_expired_fetched_hints(&fixture);

        assert_eq!(fixture.store().find_hint_entry_key("domain4.org"), None);
        assert_eq!(fixture.store().find_hint_entry_key("domain5.org"), None);
        assert!(fixture.store().find_hint_entry_key("domain2.org").is_some());
        assert!(fixture.store().find_hint_entry_key("domain3.org").is_some());
    }

    #[test]
    fn fetched_hints_load_expired_hint() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        let mut component =
            component_update(&fixture, UPDATE_COMPONENT_VERSION).expect("update data");
        component.move_hint_into_update_data(key_hint("domain1.org"), &fixture.clock);
        component.move_hint_into_update_data(key_hint("host.domain2.org"), &fixture.clock);
        fixture.update_component_hints(component, true, true);

        // The fetched hint expired ten days ago.
        let mut fetched = fixture
            .store()
            .create_update_data_for_fetched_hints(test_time());
        fetched.move_hint_into_update_data(
            fetched_hint_with_duration("host.domain2.org", -10 * SECONDS_PER_DAY),
            &fixture.clock,
        );
        fetched.move_hint_into_update_data(key_hint("domain3.org"), &fixture.clock);
        fixture.update_fetched_hints(fetched, true, true);

        let key = fixture
            .store()
            .find_hint_entry_key("host.domain2.org")
            .expect("hint entry found");
        assert_eq!(key, "3_host.domain2.org");

        fixture.load_hint(&key);
        fire_get(&fixture.db, true);
        {
            let loaded = fixture.last_loaded.borrow();
            let (loaded_key, hint) = loaded.as_ref().expect("callback ran");
            assert_eq!(loaded_key, &key);
            // An expired hint is not returned.
            assert!(hint.is_none());
        }
        assert_eq!(
            fixture.histograms.count(
                "OptimizationGuide.HintCacheStore.OnLoadHint.FetchedHintExpired",
                1
            ),
            1
        );
    }

    #[test]
    fn fetched_hints_load_populates_expiry_time() {
        let mut fixture = Fixture::new();
        fixture.seed(SchemaState::Valid, 10, None);
        fixture.create_database();
        fixture.initialize_store(SchemaState::Valid, false);
        let mut component =
            component_update(&fixture, UPDATE_COMPONENT_VERSION).expect("update data");
        component.move_hint_into_update_data(key_hint("domain1.org"), &fixture.clock);
        component.move_hint_into_update_data(key_hint("host.domain2.org"), &fixture.clock);
        fixture.update_component_hints(component, true, true);

        // The fetched hint is valid for ten days.
        let mut fetched = fixture
            .store()
            .create_update_data_for_fetched_hints(test_time());
        fetched.move_hint_into_update_data(
            fetched_hint_with_duration("host.domain2.org", 10 * SECONDS_PER_DAY),
            &fixture.clock,
        );
        fetched.move_hint_into_update_data(key_hint("domain3.org"), &fixture.clock);
        fixture.update_fetched_hints(fetched, true, true);

        let key = fixture
            .store()
            .find_hint_entry_key("host.domain2.org")
            .expect("hint entry found");
        assert_eq!(key, "3_host.domain2.org");

        fixture.load_hint(&key);
        fire_get(&fixture.db, true);
        let loaded = fixture.last_loaded.borrow();
        let (loaded_key, hint) = loaded.as_ref().expect("callback ran");
        assert_eq!(loaded_key, &key);
        let hint = hint.as_ref().expect("the hint is loaded");
        assert!(hint.expiry_time().is_some());
    }
}
