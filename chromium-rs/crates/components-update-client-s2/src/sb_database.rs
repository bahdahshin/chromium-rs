// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/db/sb_database.{h,cc}`.
//!
//! `SBDatabase` manages the stores of the Safe Browsing lists. The C++ runs
//! the database on a `SequencedTaskRunner` and the callers on another one, and
//! posts a task from one to the other. Here both are
//! [`SequencedTaskRunner`]s, and a task that the C++ posts is posted to the
//! same runner. The database is in an `Rc<RefCell<_>>`, and a task holds a
//! `Weak` to it, so that a task after the database is dropped does nothing.
//!
//! The stores come from [`SbStoreFactory`]. The V4 and V5 store factories are
//! in `v4_store.h` and `v5_store.h`, which no crate has, so the caller supplies
//! them in [`SbDatabaseEnv`].

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::strings::match_pattern;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_proto::components::safe_browsing::core::common::proto::webui::{
    DatabaseManagerInfo_DatabaseInfo, DatabaseManagerInfo_DatabaseInfo_StoreInfo,
};
use components_safe_browsing_s2::features::{
    LOCAL_LISTS_USE_S_BV5, SAFE_BROWSING_DELETE_UNUSED_STORES,
};
use components_safe_browsing_s4::sb_protocol_manager_util::{
    FullHashStr, FullHashToStoreAndHashPrefixesMap, ListIdentifier, ListInfo, ListInfos,
    StoreAndHashPrefix, StoreStateMap, StoresToCheck,
};
use components_safe_browsing_s6::histograms::histograms;
use components_safe_browsing_s6::sb_store::{
    cleanup_extra_files, SbStoreFactory, SbStorePtr, SbUpdateResponseMap, UpdatedStoreReadyCallback,
};
use components_safe_browsing_s6::task_runner::SequencedTaskRunner;
use components_zucchini_s2::utils::delete_file;

/// `kUmaMinTime`: the smallest value of the database update latency.
pub const UMA_MIN_TIME: TimeDelta = TimeDelta::from_millis(1);
/// `kUmaMaxTime`: the largest value of the database update latency.
pub const UMA_MAX_TIME: TimeDelta = TimeDelta::from_secs(5 * 60 * 60);
/// `kUmaNumBuckets`: the number of buckets of the update latency histogram.
pub const UMA_NUM_BUCKETS: i32 = 50;

/// Scheduled when the database has been read from disk and is ready to process
/// resource reputation requests.
pub type NewDatabaseReadyCallback = Box<dyn FnOnce(Rc<RefCell<SbDatabase>>)>;

/// Scheduled when the checksum of all the stores has been verified. The stores
/// whose checksum did not match are passed, and need to be reset.
pub type DatabaseReadyForUpdatesCallback = Box<dyn FnOnce(Vec<ListIdentifier>)>;

/// Scheduled once the database has processed the update requests of all the
/// stores. `base::RepeatingClosure`, which is kept while it can still run.
pub type DatabaseUpdatedCallback = Rc<dyn Fn()>;

/// The stores of the database, by list. The C++ `StoreMap`.
pub type StoreMap = HashMap<ListIdentifier, SbStorePtr>;

/// Results and timings of a local database lookup.
#[derive(Default)]
pub struct DbLookupResult {
    /// The matching full hashes and the stores that they matched.
    pub results: FullHashToStoreAndHashPrefixesMap,
    /// When the lookup was posted to the database.
    pub db_thread_post_time: TimeTicks,
    /// When the lookup started on the database.
    pub db_thread_start_time: TimeTicks,
    /// When the lookup finished on the database.
    pub db_thread_end_time: TimeTicks,
}

/// The objects that the database and its stores are made with.
#[derive(Clone)]
pub struct SbDatabaseEnv {
    /// The sequence of the database. `db_task_runner_` in C++.
    pub db_task_runner: Rc<dyn SequencedTaskRunner>,
    /// The sequence that calls the database. Callbacks that have no
    /// `reply_task_runner` go here, as `SequencedTaskRunner::GetCurrentDefault()`
    /// does in C++.
    pub callback_task_runner: Rc<dyn SequencedTaskRunner>,
    /// The clock for the timings.
    pub clock: Rc<dyn Clock>,
    /// The features of the process, which choose V4 or V5.
    pub features: FeatureList,
    /// The factory of the V4 stores, `V4StoreFactory` in `v4_store.h`.
    pub v4_store_factory: Rc<dyn SbStoreFactory>,
    /// The factory of the V5 stores, `V5StoreFactory` in `v5_store.h`.
    pub v5_store_factory: Rc<dyn SbStoreFactory>,
}

/// `SBDatabaseFactory`: creates the database. Tests replace it.
pub trait SbDatabaseFactory {
    /// `Create`: makes a database with `store_map`.
    fn create(&self, env: &SbDatabaseEnv, store_map: StoreMap) -> Rc<RefCell<SbDatabase>> {
        SbDatabase::new_rc(env, store_map)
    }
}

thread_local! {
    /// The factory set by [`register_database_factory_for_test`]. The C++ keeps
    /// it in a static `NoDestructor`.
    static DATABASE_FACTORY: RefCell<Option<Box<dyn SbDatabaseFactory>>> =
        const { RefCell::new(None) };
    /// The factory set by [`register_store_factory_for_test`].
    static STORE_FACTORY: RefCell<Option<Box<dyn SbStoreFactory>>> =
        const { RefCell::new(None) };
}

/// `GetDatabaseFactory`: the factory slot of the database, which `f` reads or
/// changes. The slot is empty unless a test registered a factory.
fn get_database_factory<R>(f: impl FnOnce(&mut Option<Box<dyn SbDatabaseFactory>>) -> R) -> R {
    DATABASE_FACTORY.with(|slot| f(&mut slot.borrow_mut()))
}

/// `GetStoreFactory`: the factory slot of the stores, which `f` reads or
/// changes. The slot is empty unless a test registered a factory.
fn get_store_factory<R>(f: impl FnOnce(&mut Option<Box<dyn SbStoreFactory>>) -> R) -> R {
    STORE_FACTORY.with(|slot| f(&mut slot.borrow_mut()))
}

/// `SBDatabase::RegisterDatabaseFactoryForTest`. Only for tests. `None` restores
/// the default factory.
pub fn register_database_factory_for_test(factory: Option<Box<dyn SbDatabaseFactory>>) {
    get_database_factory(|slot| *slot = factory);
}

/// `SBDatabase::RegisterStoreFactoryForTest`. Only for tests. `None` restores
/// the V4 and V5 factories of `env`.
pub fn register_store_factory_for_test(factory: Option<Box<dyn SbStoreFactory>>) {
    get_store_factory(|slot| *slot = factory);
}

/// `GetMetricName`: the prefix, then `V5` or `V4`, then the suffix.
fn get_metric_name(features: &FeatureList, prefix: &str, suffix: &str) -> String {
    let version = if features.is_enabled(&LOCAL_LISTS_USE_S_BV5) {
        "V5"
    } else {
        "V4"
    };
    format!("{prefix}{version}{suffix}")
}

/// `RecordCheckStoresTimeTaken`: the time goes to two histograms, one with the
/// V4 or V5 name and one with the `SBCheckUrl` name.
fn record_check_stores_time_taken(features: &FeatureList, metric_name: &str, delta: TimeDelta) {
    let millis = delta.in_millis();
    histograms().record(
        &get_metric_name(
            features,
            "SafeBrowsing.",
            &format!("CheckUrl.TimeTaken.LocalLookup.{metric_name}"),
        ),
        millis,
    );
    histograms().record(
        &format!("SafeBrowsing.SBCheckUrl.TimeTaken.LocalLookup.{metric_name}"),
        millis,
    );
}

/// `CheckStores`: the hash prefixes of `ids` that match `full_hashes`. The
/// stores are the ones in `store_map`, and an identifier without a store is
/// skipped.
fn check_stores(
    full_hashes: &[FullHashStr],
    store_map: &mut StoreMap,
    ids: &[ListIdentifier],
    post_time: TimeTicks,
    clock: &dyn Clock,
    features: &FeatureList,
) -> DbLookupResult {
    let start = clock.now_ticks();
    record_check_stores_time_taken(features, "DbThreadQueueDelay", start - post_time);

    let mut results = FullHashToStoreAndHashPrefixesMap::new();
    for id in ids {
        let Some(store) = store_map.get_mut(id) else {
            continue;
        };
        for full_hash in full_hashes {
            let hash_prefix = store.get_matching_hash_prefix(full_hash);
            if !hash_prefix.is_empty() {
                results
                    .entry(full_hash.clone())
                    .or_default()
                    .push(StoreAndHashPrefix {
                        list_id: *id,
                        hash_prefix,
                    });
            }
        }
    }

    let end = clock.now_ticks();
    record_check_stores_time_taken(features, "StoreLookupDuration", end - start);
    DbLookupResult {
        results,
        db_thread_post_time: post_time,
        db_thread_start_time: start,
        db_thread_end_time: end,
    }
}

/// `VerifyChecksums`: the identifiers of the stores whose checksum does not
/// match. The stores are the ones in `store_map`, in the order of `ids`.
fn verify_checksums(store_map: &mut StoreMap, ids: &[ListIdentifier]) -> Vec<ListIdentifier> {
    let mut stores_to_reset = Vec::new();
    for id in ids {
        if let Some(store) = store_map.get_mut(id) {
            if !store.verify_checksum() {
                stores_to_reset.push(*id);
            }
        }
    }
    stores_to_reset
}

/// The database if it is alive and not stopped. `StopOnUIThread` makes the
/// weak pointers of the C++ invalid, so a stopped database gives `None`.
fn live(weak: &Weak<RefCell<SbDatabase>>) -> Option<Rc<RefCell<SbDatabase>>> {
    let db = weak.upgrade()?;
    let stopped = db.borrow().stopped;
    if stopped {
        None
    } else {
        Some(db)
    }
}

/// `SBDatabase::CreateStore`: the store for `list_info`. A store factory that
/// a test registered is used first. Otherwise the V5 or the V4 factory is used.
fn create_store(env: &SbDatabaseEnv, base_path: &Path, list_info: &ListInfo) -> SbStorePtr {
    let from_test = get_store_factory(|slot| {
        slot.as_ref()
            .map(|factory| factory.create_store(env.db_task_runner.clone(), base_path, list_info))
    });
    if let Some(store) = from_test {
        return store;
    }
    let factory = if env.features.is_enabled(&LOCAL_LISTS_USE_S_BV5) {
        &env.v5_store_factory
    } else {
        &env.v4_store_factory
    };
    factory.create_store(env.db_task_runner.clone(), base_path, list_info)
}

/// `SBDatabase::CreateOnTaskRunner`: runs on the database sequence. Makes the
/// stores, the database, and passes the database to `new_db_callback` on the
/// callback sequence.
fn create_on_task_runner(
    env: SbDatabaseEnv,
    base_path: &Path,
    list_infos: &ListInfos,
    new_db_callback: NewDatabaseReadyCallback,
) {
    // The C++ returns without a callback if the directory cannot be made.
    if fs::create_dir_all(base_path).is_err() {
        return;
    }

    let mut store_map = StoreMap::new();
    for list_info in list_infos {
        if !list_info.fetch_updates() {
            // This list is not fetched, and is not stored on disk.
            continue;
        }
        let mut store = create_store(&env, base_path, list_info);
        // Logs SafeBrowsing.V4Store.ReadyOnStartup or V5Store.ReadyOnStartup.
        let ready = i64::from(store.has_valid_data());
        histograms().record(
            &get_metric_name(&env.features, "SafeBrowsing.", "Store.ReadyOnStartup"),
            ready,
        );
        histograms().record("SafeBrowsing.SBStore.ReadyOnStartup", ready);
        // `insert` keeps the store that is already there, as in C++.
        store_map.entry(*list_info.list_id()).or_insert(store);
    }

    let factory_db = get_database_factory(|slot| {
        slot.as_ref()
            .map(|factory| factory.create(&env, std::mem::take(&mut store_map)))
    });
    let sb_database = match factory_db {
        Some(db) => db,
        None => SbDatabase::new_rc(&env, store_map),
    };

    if env.features.is_enabled(&SAFE_BROWSING_DELETE_UNUSED_STORES) {
        sb_database
            .borrow_mut()
            .delete_unused_store_files(base_path);
    }

    // The database is done loading. It goes to the callback sequence, which
    // unblocks the resource loads.
    let callback_runner = env.callback_task_runner.clone();
    callback_runner.post_task(Box::new(move || new_db_callback(sb_database)));
}

/// The database that manages the stores. See `sb_database.h`.
///
/// Only the callers on the callback sequence use it, and only the stores are
/// used on the database sequence.
pub struct SbDatabase {
    /// The stores by list, which the database owns. `store_map_` in C++.
    store_map: StoreMap,
    db_task_runner: Rc<dyn SequencedTaskRunner>,
    callback_task_runner: Rc<dyn SequencedTaskRunner>,
    clock: Rc<dyn Clock>,
    features: FeatureList,
    /// The callback of the update in progress. `db_updated_callback_` in C++.
    db_updated_callback: Option<DatabaseUpdatedCallback>,
    /// The number of stores whose update has not finished. When it is zero the
    /// database is ready for the next update.
    pending_store_updates: u32,
    /// When the last update finished. `None` is the null time.
    last_update: Option<Time>,
    /// Points to this database, for the tasks that it posts.
    weak_self: Weak<RefCell<SbDatabase>>,
    /// Set by `StopOnUIThread`. The callbacks that the C++ invalidates with the
    /// weak pointers do nothing after that.
    stopped: bool,
}

impl SbDatabase {
    /// `SBDatabaseFactory::Create` and the constructor: a database with
    /// `store_map`, on the sequence of `env`.
    pub fn new_rc(env: &SbDatabaseEnv, store_map: StoreMap) -> Rc<RefCell<SbDatabase>> {
        Rc::new_cyclic(|weak| {
            RefCell::new(SbDatabase {
                store_map,
                db_task_runner: env.db_task_runner.clone(),
                callback_task_runner: env.callback_task_runner.clone(),
                clock: env.clock.clone(),
                features: env.features.clone(),
                db_updated_callback: None,
                pending_store_updates: 0,
                last_update: None,
                weak_self: weak.clone(),
                stopped: false,
            })
        })
    }

    /// `SBDatabase::Create`: makes the database in `base_path` with the stores
    /// of `list_infos`, on the database sequence. `new_db_callback` gets it on
    /// the callback sequence.
    ///
    /// # Panics
    ///
    /// Panics if `base_path` is not absolute or if `list_infos` is empty, as
    /// the C++ `CHECK`s do.
    pub fn create(
        env: SbDatabaseEnv,
        base_path: &Path,
        list_infos: &ListInfos,
        new_db_callback: NewDatabaseReadyCallback,
    ) {
        assert!(base_path.is_absolute(), "base_path must be absolute");
        assert!(!list_infos.is_empty(), "list_infos must not be empty");
        let runner = env.db_task_runner.clone();
        let base_path = base_path.to_path_buf();
        let list_infos = list_infos.clone();
        runner.post_task(Box::new(move || {
            create_on_task_runner(env, &base_path, &list_infos, new_db_callback);
        }));
    }

    /// `InitializeOnUIThread`: binds the database to the callback sequence. The
    /// sequence check of C++ is not kept, since the caller owns the database.
    pub fn initialize_on_ui_thread(&self) {}

    /// `StopOnUIThread`: the callbacks that are still queued do nothing.
    pub fn stop_on_ui_thread(&mut self) {
        self.stopped = true;
    }

    /// `ApplyUpdate`: updates the stores with the responses in `update_map`, and
    /// runs `db_updated_callback` when they are all done.
    ///
    /// # Panics
    ///
    /// Panics if an update is already in progress, if an identifier has no
    /// store, or if a response has neither a V4 nor a V5 part, as the C++
    /// `CHECK`s do.
    pub fn apply_update(
        &mut self,
        update_map: SbUpdateResponseMap,
        db_updated_callback: DatabaseUpdatedCallback,
    ) {
        assert!(self.pending_store_updates == 0, "an update is in progress");
        assert!(self.db_updated_callback.is_none(), "a callback is pending");
        self.db_updated_callback = Some(db_updated_callback);

        let current_task_runner = self.callback_task_runner.clone();
        for (list_id, response) in update_map {
            assert!(
                self.store_map.contains_key(&list_id),
                "got an update for an unexpected identifier"
            );
            assert!(
                response.v4_response.is_some() || response.v5_response.is_some(),
                "an update has neither a V4 nor a V5 response"
            );
            let new_state: Vec<u8> = match (&response.v4_response, &response.v5_response) {
                (Some(v4), _) => v4.new_client_state().to_vec(),
                (None, Some(v5)) => v5.version.clone(),
                (None, None) => Vec::new(),
            };
            let differs = self
                .store_map
                .get(&list_id)
                .is_some_and(|store| store.get_store_state().as_bytes() != new_state.as_slice());
            if !differs {
                continue;
            }

            // A different state implies that there are updates to process.
            self.pending_store_updates += 1;
            let weak_ready = self.weak_self.clone();
            let ready_runner = current_task_runner.clone();
            let store_ready: UpdatedStoreReadyCallback = Box::new(move |new_store| {
                on_updated_store_ready(weak_ready, list_id, new_store);
            });
            // The store update runs on the database sequence, and its callback
            // on the current sequence.
            let weak_task = self.weak_self.clone();
            self.db_task_runner.post_task(Box::new(move || {
                let Some(db) = live(&weak_task) else {
                    return;
                };
                let mut guard = db.borrow_mut();
                if let Some(store) = guard.store_map.get_mut(&list_id) {
                    store.apply_update(response, ready_runner, store_ready);
                }
            }));
        }

        if self.pending_store_updates == 0 {
            if let Some(callback) = self.db_updated_callback.clone() {
                current_task_runner.post_task(Box::new(move || callback()));
            }
            self.db_updated_callback = None;
            self.record_database_update_latency();
            self.last_update = Some(self.clock.now());
        }
    }

    /// `GetStoreStateMap`: the state of each store.
    pub fn get_store_state_map(&self) -> StoreStateMap {
        self.store_map
            .iter()
            .map(|(id, store)| (*id, store.get_store_state().as_bytes().to_vec()))
            .collect()
    }

    /// `GetStoreSizeInBytes`: the size of the store file, or 0 if there is no
    /// store for `identifier`.
    pub fn get_store_size_in_bytes(&self, identifier: &ListIdentifier) -> i64 {
        self.store_map
            .get(identifier)
            .map_or(0, |store| store.file_size())
    }

    /// `AreAnyStoresAvailable`: whether one of `stores_to_check` has valid data.
    pub fn are_any_stores_available(&mut self, stores_to_check: &StoresToCheck) -> bool {
        for id in stores_to_check {
            if self.is_store_available(id) {
                return true;
            }
        }
        false
    }

    /// `AreAllStoresAvailable`: whether all of `stores_to_check` have valid
    /// data.
    pub fn are_all_stores_available(&mut self, stores_to_check: &StoresToCheck) -> bool {
        for id in stores_to_check {
            if !self.is_store_available(id) {
                return false;
            }
        }
        true
    }

    /// `GetStoresMatchingFullHash`: looks up `full_hashes` in the available
    /// stores of `stores_to_check`. `callback` gets the result on
    /// `reply_task_runner`, or else on the callback sequence.
    pub fn get_stores_matching_full_hash(
        &mut self,
        full_hashes: &[FullHashStr],
        stores_to_check: &StoresToCheck,
        callback: Box<dyn FnOnce(DbLookupResult)>,
        reply_task_runner: Option<Rc<dyn SequencedTaskRunner>>,
    ) {
        let mut ids = Vec::new();
        for id in stores_to_check {
            if self.is_store_available(id) {
                ids.push(*id);
            }
        }

        let post_time = self.clock.now_ticks();
        let reply = reply_task_runner.unwrap_or_else(|| self.callback_task_runner.clone());
        let weak = self.weak_self.clone();
        let clock = self.clock.clone();
        let features = self.features.clone();
        let full_hashes = full_hashes.to_vec();
        self.db_task_runner.post_task(Box::new(move || {
            // The stores are the database's, so a database that is gone has no
            // result to give.
            let Some(db) = weak.upgrade() else {
                return;
            };
            let result = {
                let mut guard = db.borrow_mut();
                check_stores(
                    &full_hashes,
                    &mut guard.store_map,
                    &ids,
                    post_time,
                    clock.as_ref(),
                    &features,
                )
            };
            reply.post_task(Box::new(move || callback(result)));
        }));
    }

    /// `ResetStores`: empties the stores in `stores_to_reset`.
    ///
    /// # Panics
    ///
    /// Panics if one of the identifiers has no store, as `at()` does in C++.
    pub fn reset_stores(&mut self, stores_to_reset: &[ListIdentifier]) {
        for id in stores_to_reset {
            let Some(store) = self.store_map.get_mut(id) else {
                panic!("ResetStores: no store for the identifier");
            };
            store.reset();
        }
    }

    /// `VerifyChecksum`: checks the checksum of every store on the database
    /// sequence. `callback` gets the stores that do not match, on the callback
    /// sequence.
    pub fn verify_checksum(
        &mut self,
        db_ready_for_updates_callback: DatabaseReadyForUpdatesCallback,
    ) {
        let ids: Vec<ListIdentifier> = self.store_map.keys().copied().collect();
        let weak = self.weak_self.clone();
        let reply = self.callback_task_runner.clone();
        self.db_task_runner.post_task(Box::new(move || {
            let Some(db) = weak.upgrade() else {
                return;
            };
            let stores_to_reset = {
                let mut guard = db.borrow_mut();
                verify_checksums(&mut guard.store_map, &ids)
            };
            drop(db);
            let weak_reply = weak;
            reply.post_task(Box::new(move || {
                on_checksum_verified(&weak_reply, db_ready_for_updates_callback, stores_to_reset);
            }));
        }));
    }

    /// `RecordFileSizeHistograms`: the size of the database and of each store.
    pub fn record_file_size_histograms(&self) {
        let size_metric = get_metric_name(&self.features, "SafeBrowsing.", "Database.Size");
        let mut db_size: i64 = 0;
        for store in self.store_map.values() {
            db_size += store.record_and_return_file_size(&size_metric);
        }
        let db_size_kilobytes = db_size / 1024;
        histograms().record(&size_metric, db_size_kilobytes);

        let db_size_megabytes = db_size_kilobytes / 1024;
        histograms().record(
            &get_metric_name(&self.features, "SafeBrowsing.", "Database.SizeLinear"),
            db_size_megabytes,
        );
    }

    /// `RecordDatabaseUpdateLatency`: the time since the last update. Nothing is
    /// recorded before the first update.
    fn record_database_update_latency(&self) {
        if let Some(last_update) = self.last_update {
            let delta = self.clock.now() - last_update;
            histograms().record(
                &get_metric_name(&self.features, "SafeBrowsing.", "Database.UpdateLatency"),
                delta.in_millis(),
            );
        }
    }

    /// `DeleteUnusedStoreFiles`: deletes the `*.store*` files of `base_path` that
    /// no store uses.
    pub fn delete_unused_store_files(&mut self, base_path: &Path) {
        let start = self.clock.now_ticks();
        self.delete_unused_store_files_inner(base_path);
        histograms().record(
            "SafeBrowsing.UnusedStoresCleanup.Time",
            (self.clock.now_ticks() - start).in_millis(),
        );
    }

    fn delete_unused_store_files_inner(&self, base_path: &Path) {
        let mut paths_in_use = BTreeSet::new();
        for store in self.store_map.values() {
            for path in store.get_paths_in_use() {
                paths_in_use.insert(path);
            }
        }

        let mut files_to_delete = Vec::new();
        let mut active_store_files_remaining_count: i64 = 0;
        if let Ok(entries) = fs::read_dir(base_path) {
            for entry in entries.flatten() {
                if entry.file_type().is_ok_and(|file_type| file_type.is_dir()) {
                    continue;
                }
                let name = entry.file_name();
                if !match_pattern(name.as_bytes(), b"*.store*") {
                    continue;
                }
                let file_path = base_path.join(&name);
                if paths_in_use.contains(&file_path) {
                    active_store_files_remaining_count += 1;
                } else {
                    files_to_delete.push(file_path);
                }
            }
        }

        let is_cleanup_needed = !files_to_delete.is_empty();
        histograms().record(
            "SafeBrowsing.UnusedStoresCleanup.Needed",
            i64::from(is_cleanup_needed),
        );
        if !is_cleanup_needed {
            return;
        }

        let mut files_cleaned_count: i64 = 0;
        let mut files_failed_to_delete_count: i64 = 0;
        for file_path in &files_to_delete {
            if delete_file(file_path) {
                files_cleaned_count += 1;
            } else {
                files_failed_to_delete_count += 1;
            }
        }

        histograms().record(
            "SafeBrowsing.UnusedStoresCleanup.FileCount.Cleaned",
            files_cleaned_count,
        );
        histograms().record(
            "SafeBrowsing.UnusedStoresCleanup.FileCount.DeleteFailed",
            files_failed_to_delete_count,
        );
        histograms().record(
            "SafeBrowsing.UnusedStoresCleanup.FileCount.ActiveRemaining",
            active_store_files_remaining_count,
        );
    }

    /// `CollectDatabaseInfo`: adds the store information and the database size
    /// to `database_info`.
    pub fn collect_database_info(&self, database_info: &mut DatabaseManagerInfo_DatabaseInfo) {
        let mut db_size: i64 = 0;
        for store in self.store_map.values() {
            let mut store_info = DatabaseManagerInfo_DatabaseInfo_StoreInfo::default();
            store.collect_store_info(&mut store_info);
            db_size += store_info.file_size_bytes.unwrap_or(0);
            database_info.store_info.push(store_info);
        }
        database_info.database_size_bytes = Some(db_size as u64);
    }

    /// `IsStoreAvailable`: the store of `identifier` exists and has valid data.
    fn is_store_available(&mut self, identifier: &ListIdentifier) -> bool {
        self.store_map
            .get_mut(identifier)
            .is_some_and(|store| store.has_valid_data())
    }
}

/// `OnChecksumVerified`: runs on the callback sequence, and passes the stores to
/// reset to the callback. The C++ binds it to the weak pointer of the database,
/// so it does nothing once the database has been stopped or dropped.
fn on_checksum_verified(
    weak: &Weak<RefCell<SbDatabase>>,
    db_ready_for_updates_callback: DatabaseReadyForUpdatesCallback,
    stores_to_reset: Vec<ListIdentifier>,
) {
    if live(weak).is_some() {
        db_ready_for_updates_callback(stores_to_reset);
    }
}

/// `UpdatedStoreReady`: runs on the callback sequence, once a store update has
/// been applied. The new store replaces the old one, and the files that the
/// store no longer uses are deleted on the database sequence. After a failed
/// update there is no new store, and the old one stays.
fn on_updated_store_ready(
    weak: Weak<RefCell<SbDatabase>>,
    identifier: ListIdentifier,
    new_store: Option<SbStorePtr>,
) {
    let Some(db) = live(&weak) else {
        return;
    };
    let (db_task_runner, callback_task_runner) = {
        let guard = db.borrow();
        (
            guard.db_task_runner.clone(),
            guard.callback_task_runner.clone(),
        )
    };
    let cleanup = {
        let mut guard = db.borrow_mut();
        assert!(
            guard.pending_store_updates > 0,
            "a store became ready without an update"
        );
        match (guard.store_map.get_mut(&identifier), new_store) {
            (Some(slot), Some(new_store)) => {
                let old_store = std::mem::replace(slot, new_store);
                let paths_in_use: BTreeSet<PathBuf> = slot.get_paths_in_use().into_iter().collect();
                let store_path = slot.store_path().to_path_buf();
                Some((old_store, store_path, paths_in_use))
            }
            _ => None,
        }
    };

    match cleanup {
        Some((old_store, store_path, paths_in_use)) => {
            // Dropping the old store posts its deletion to its own sequence.
            drop(old_store);
            let weak_reply = weak.clone();
            db_task_runner.post_task(Box::new(move || {
                cleanup_extra_files(&store_path, &paths_in_use);
                callback_task_runner
                    .post_task(Box::new(move || on_store_update_finalized(weak_reply)));
            }));
        }
        None => on_store_update_finalized(weak),
    }
}

/// `OnStoreUpdateFinalized`: one store update has finished. When the last one
/// has finished, the database update callback runs.
fn on_store_update_finalized(weak: Weak<RefCell<SbDatabase>>) {
    let Some(db) = live(&weak) else {
        return;
    };
    let callback = {
        let mut guard = db.borrow_mut();
        assert!(
            guard.pending_store_updates > 0,
            "a store update finished without a pending update"
        );
        guard.pending_store_updates -= 1;
        if guard.pending_store_updates != 0 {
            return;
        }
        guard.db_updated_callback.clone()
    };
    if let Some(callback) = callback {
        callback();
    }
    let mut guard = db.borrow_mut();
    guard.record_database_update_latency();
    let now = guard.clock.now();
    guard.last_update = Some(now);
    guard.db_updated_callback = None;
}

#[cfg(test)]
mod tests;
