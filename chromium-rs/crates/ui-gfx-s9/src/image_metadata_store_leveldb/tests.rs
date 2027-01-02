// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `image_metadata_store_leveldb_unittest.cc`, with all 32 of its
//! `TEST_F` cases.
//!
//! `FakeDb` stands for `leveldb_proto::test::FakeDB`. Its writes land in the
//! entry map at once, as in C++. Each read takes a snapshot of the map when it
//! is called, and hands it over when the test runs its callback. The test runs
//! the callbacks itself, as `FakeDB::GetCallback` and the other methods do.
//!
//! The C++ `EXPECT_CALL` checks become assertions after the call that should
//! have run the callback. The C++ `TaskEnvironment::RunUntilIdle` has nothing
//! to run here: the store posts no tasks, and the fake runs nothing by itself.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use components_download_s2::image_fetcher_metrics_reporter::ImageFetcherCacheResult;
use components_download_s2::image_store_types::{
    CacheOption, ImageMetadataCallback, KeysCallback, StoreKeysCallback,
};
use components_history_s1::proto_database::{
    DestroyCallback, InitStatus, InitStatusCallback, InternalGetCallback, InternalLoadCallback,
    InternalLoadKeysAndEntriesCallback, KeyEntryVector, KeyFilter, KeyIteratorController,
    LoadKeysCallback, ProtoDatabase, SimpleOptions, UpdateCallback,
};

use super::{ImageMetadataStoreLevelDB, MetadataDatabase};
use crate::cached_image_metadata_proto::{CacheStrategy, CachedImageMetadataProto};
use crate::image_metadata_store::ImageMetadataStore;

const IMAGE_KEY: &[u8] = b"http://cat.org/cat.jpg";
const OTHER_IMAGE_KEY: &[u8] = b"http://cat.org/dog.jpg";
const IMAGE_DATA_LENGTH: usize = 5;
const CACHE_RESULT_HISTOGRAM: &str = "ImageFetcher.CacheResult";

/// The entries of the fake database. The fixture keeps them across
/// `create_database`, as `db_store_` is kept in C++.
type EntryMap = Rc<RefCell<BTreeMap<Vec<u8>, CachedImageMetadataProto>>>;

/// The callbacks that the fake database has not run yet.
#[derive(Default)]
struct PendingCallbacks {
    init_status: Option<InitStatusCallback>,
    load: Option<Box<dyn FnOnce(bool)>>,
    load_keys: Option<Box<dyn FnOnce(bool)>>,
    get: Option<Box<dyn FnOnce(bool)>>,
    update: Option<UpdateCallback>,
}

/// `leveldb_proto::test::FakeDB<CachedImageMetadataProto>`.
struct FakeDb {
    entries: EntryMap,
    pending: Rc<RefCell<PendingCallbacks>>,
}

impl ProtoDatabase<CachedImageMetadataProto, CachedImageMetadataProto> for FakeDb {
    type ReadOptions = ();
    type DbOptions = SimpleOptions;

    fn init(&mut self, callback: InitStatusCallback) {
        self.pending.borrow_mut().init_status = Some(callback);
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
        entries_to_save: KeyEntryVector<CachedImageMetadataProto>,
        keys_to_remove: Vec<Vec<u8>>,
        callback: UpdateCallback,
    ) {
        {
            let mut entries = self.entries.borrow_mut();
            for (key, proto) in entries_to_save {
                entries.insert(key, proto);
            }
            for key in &keys_to_remove {
                entries.remove(key);
            }
        }
        self.pending.borrow_mut().update = Some(callback);
    }

    fn update_entries_with_remove_filter(
        &mut self,
        _entries_to_save: KeyEntryVector<CachedImageMetadataProto>,
        _delete_key_filter: &KeyFilter,
        _callback: UpdateCallback,
    ) {
        panic!("the store does not call UpdateEntriesWithRemoveFilter");
    }

    fn load_entries(&mut self, callback: InternalLoadCallback<CachedImageMetadataProto>) {
        let snapshot: Vec<CachedImageMetadataProto> =
            self.entries.borrow().values().cloned().collect();
        self.pending.borrow_mut().load = Some(Box::new(move |success: bool| {
            callback(success, Some(snapshot))
        }));
    }

    fn load_entries_with_filter(
        &mut self,
        _filter: &KeyFilter,
        _callback: InternalLoadCallback<CachedImageMetadataProto>,
    ) {
        panic!("the store does not call LoadEntriesWithFilter");
    }

    fn load_entries_with_filter_and_options(
        &mut self,
        _key_filter: &KeyFilter,
        _options: &(),
        _target_prefix: &[u8],
        _callback: InternalLoadCallback<CachedImageMetadataProto>,
    ) {
        panic!("the store does not call LoadEntriesWithFilter");
    }

    fn load_keys_and_entries(
        &mut self,
        _callback: InternalLoadKeysAndEntriesCallback<CachedImageMetadataProto>,
    ) {
        panic!("the store does not call LoadKeysAndEntries");
    }

    fn load_keys_and_entries_with_filter(
        &mut self,
        _filter: &KeyFilter,
        _callback: InternalLoadKeysAndEntriesCallback<CachedImageMetadataProto>,
    ) {
        panic!("the store does not call LoadKeysAndEntriesWithFilter");
    }

    fn load_keys_and_entries_with_filter_and_options(
        &mut self,
        _filter: &KeyFilter,
        _options: &(),
        _target_prefix: &[u8],
        _callback: InternalLoadKeysAndEntriesCallback<CachedImageMetadataProto>,
    ) {
        panic!("the store does not call LoadKeysAndEntriesWithFilter");
    }

    fn load_keys_and_entries_in_range(
        &mut self,
        _start: &[u8],
        _end: &[u8],
        _callback: InternalLoadKeysAndEntriesCallback<CachedImageMetadataProto>,
    ) {
        panic!("the store does not call LoadKeysAndEntriesInRange");
    }

    fn load_keys_and_entries_while(
        &mut self,
        _start: &[u8],
        _controller: &KeyIteratorController,
        _callback: InternalLoadKeysAndEntriesCallback<CachedImageMetadataProto>,
    ) {
        panic!("the store does not call LoadKeysAndEntriesWhile");
    }

    fn load_keys(&mut self, callback: LoadKeysCallback) {
        let keys: Vec<Vec<u8>> = self.entries.borrow().keys().cloned().collect();
        self.pending.borrow_mut().load_keys =
            Some(Box::new(move |success: bool| callback(success, Some(keys))));
    }

    fn get_entry(&mut self, key: &[u8], callback: InternalGetCallback<CachedImageMetadataProto>) {
        let entry = self.entries.borrow().get(key).cloned();
        self.pending.borrow_mut().get =
            Some(Box::new(move |success: bool| callback(success, entry)));
    }

    fn destroy(&mut self, _callback: DestroyCallback) {
        panic!("the store does not call Destroy");
    }
}

struct Fixture {
    clock: TestClock,
    entries: EntryMap,
    pending: Rc<RefCell<PendingCallbacks>>,
    store: ImageMetadataStoreLevelDB,
    histograms: Histograms,
    initialized_count: Rc<Cell<usize>>,
}

impl Fixture {
    fn new() -> Self {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let entries: EntryMap = Rc::default();
        let pending = Rc::default();
        let store = store_on(&entries, &pending, &clock, &histograms);
        Self {
            clock,
            entries,
            pending,
            store,
            histograms,
            initialized_count: Rc::default(),
        }
    }

    /// `CreateDatabase()`: a new store and a new fake, on the same entries.
    fn create_database(&mut self) {
        self.clock.set_now(Time::from_origin(TimeDelta::ZERO));
        self.pending = Rc::default();
        self.store = store_on(&self.entries, &self.pending, &self.clock, &self.histograms);
    }

    /// `InitializeDatabase()`.
    fn initialize_database(&mut self) {
        let before = self.initialized_count.get();
        let count = Rc::clone(&self.initialized_count);
        self.store
            .initialize(Box::new(move || count.set(count.get() + 1)));
        self.run_init_status_callback(InitStatus::Ok);
        assert_eq!(self.initialized_count.get(), before + 1, "OnInitialized");
    }

    /// `PrepareDatabase(initialize)`.
    fn prepare_database(&mut self, initialize: bool) {
        self.create_database();
        self.initialize_database();
        self.store
            .save_image_metadata(IMAGE_KEY, IMAGE_DATA_LENGTH, false, None);
        assert!(self.is_data_present(IMAGE_KEY));
        if !initialize {
            self.create_database();
        }
    }

    /// `RunGarbageCollection(move_clock_forward, look_back_time, callback,
    /// specify_bytes, bytes_left)`.
    fn run_garbage_collection(
        &mut self,
        move_clock_forward: TimeDelta,
        look_back_time: TimeDelta,
        callback: Box<dyn FnOnce(Vec<Vec<u8>>)>,
        specify_bytes: bool,
        bytes_left: usize,
    ) {
        self.clock.set_now(self.clock.now() + move_clock_forward);
        let expiration_time = self.clock.now() - look_back_time;
        if specify_bytes {
            self.store
                .evict_image_metadata(expiration_time, bytes_left, callback);
        } else {
            self.store
                .evict_image_metadata_without_limit(expiration_time, callback);
        }
    }

    fn is_data_present(&self, key: &[u8]) -> bool {
        self.entries.borrow().contains_key(key)
    }

    /// `AssertDataPresent(...)`.
    fn assert_data_present(
        &self,
        key: &[u8],
        data_size: i64,
        creation_time: Time,
        last_used_time: Time,
        needs_transcoding: bool,
        expiration_interval: Option<TimeDelta>,
    ) {
        let entries = self.entries.borrow();
        let entry = entries.get(key).expect("data is present");
        assert_eq!(entry.data_size(), data_size);
        assert_eq!(
            entry.creation_time(),
            creation_time.since_origin().in_micros()
        );
        assert_eq!(
            entry.last_used_time(),
            last_used_time.since_origin().in_micros()
        );
        assert_eq!(entry.needs_transcoding(), needs_transcoding);
        match expiration_interval {
            Some(interval) => {
                assert_eq!(entry.expiration_interval(), interval.in_micros());
                assert_eq!(entry.cache_strategy(), CacheStrategy::HoldUntilExpired);
            }
            None => {
                assert_eq!(entry.cache_strategy(), CacheStrategy::BestEffort);
                assert!(!entry.has_expiration_interval());
            }
        }
    }

    fn run_init_status_callback(&self, status: InitStatus) {
        let callback = self
            .pending
            .borrow_mut()
            .init_status
            .take()
            .expect("InitStatusCallback is pending");
        callback(status);
    }

    fn run_load_callback(&self, success: bool) {
        let callback = self
            .pending
            .borrow_mut()
            .load
            .take()
            .expect("LoadCallback is pending");
        callback(success);
    }

    fn run_load_keys_callback(&self, success: bool) {
        let callback = self
            .pending
            .borrow_mut()
            .load_keys
            .take()
            .expect("LoadKeysCallback is pending");
        callback(success);
    }

    fn run_get_callback(&self, success: bool) {
        let callback = self
            .pending
            .borrow_mut()
            .get
            .take()
            .expect("GetCallback is pending");
        callback(success);
    }

    fn run_update_callback(&self, success: bool) {
        let callback = self
            .pending
            .borrow_mut()
            .update
            .take()
            .expect("UpdateCallback is pending");
        callback(success);
    }

    fn expect_bucket_count(&self, name: &str, sample: i64, expected: usize) {
        assert_eq!(
            self.histograms.count(name, sample),
            expected,
            "{name} {sample}"
        );
    }

    fn expect_cache_result(&self, result: ImageFetcherCacheResult, expected: usize) {
        self.expect_bucket_count(CACHE_RESULT_HISTOGRAM, result as i64, expected);
    }
}

fn store_on(
    entries: &EntryMap,
    pending: &Rc<RefCell<PendingCallbacks>>,
    clock: &TestClock,
    histograms: &Histograms,
) -> ImageMetadataStoreLevelDB {
    let database: MetadataDatabase = Box::new(FakeDb {
        entries: Rc::clone(entries),
        pending: Rc::clone(pending),
    });
    ImageMetadataStoreLevelDB::with_database(database, Rc::new(clock.clone()), histograms.clone())
}

/// The calls that a recording callback got.
type Calls<T> = Rc<RefCell<Vec<T>>>;

/// A callback that records each call it gets.
fn recorder<T: 'static>() -> (Calls<T>, Calls<T>) {
    let calls: Calls<T> = Rc::default();
    (Rc::clone(&calls), calls)
}

/// `ImageMetadataCallback` that records what it gets.
fn metadata_sink(
    calls: &Calls<Option<CachedImageMetadataProto>>,
) -> ImageMetadataCallback<CachedImageMetadataProto> {
    let calls = Rc::clone(calls);
    Box::new(move |entry: Option<CachedImageMetadataProto>| calls.borrow_mut().push(entry))
}

/// `KeysCallback` that records what it gets.
fn keys_sink(calls: &Calls<Vec<Vec<u8>>>) -> KeysCallback {
    let calls = Rc::clone(calls);
    Box::new(move |keys: Vec<Vec<u8>>| calls.borrow_mut().push(keys))
}

/// `StoreKeysCallback` that records what it gets.
fn store_keys_sink(calls: &Calls<Option<Vec<Vec<u8>>>>) -> StoreKeysCallback {
    let calls = Rc::clone(calls);
    Box::new(move |keys: Option<Vec<Vec<u8>>>| calls.borrow_mut().push(keys))
}

fn keys(list: &[&[u8]]) -> Vec<Vec<u8>> {
    list.iter().map(|key| key.to_vec()).collect()
}

#[test]
fn initialize() {
    let mut f = Fixture::new();
    f.create_database();
    assert!(!f.store.is_initialized());
    f.initialize_database();
    assert!(f.store.is_initialized());
    f.expect_cache_result(
        ImageFetcherCacheResult::MetadataStoreInitializationSucceeded,
        1,
    );
}

#[test]
fn reports_initialization_failure() {
    let mut f = Fixture::new();
    f.create_database();
    let count = Rc::clone(&f.initialized_count);
    f.store
        .initialize(Box::new(move || count.set(count.get() + 1)));
    f.run_init_status_callback(InitStatus::Error);
    assert_eq!(f.initialized_count.get(), 1);
    f.expect_cache_result(
        ImageFetcherCacheResult::MetadataStoreInitializationFailed,
        1,
    );
}

#[test]
fn reports_load_failure() {
    let mut f = Fixture::new();
    f.create_database();
    f.initialize_database();
    let (calls, sink) = recorder();
    f.store
        .load_image_metadata(IMAGE_KEY, metadata_sink(&calls));
    f.run_get_callback(false);
    assert_eq!(*sink.borrow(), vec![None]);
    f.expect_cache_result(ImageFetcherCacheResult::MetadataStoreReadFailed, 1);
}

#[test]
fn reports_save_failure() {
    let mut f = Fixture::new();
    f.create_database();
    f.initialize_database();
    f.store
        .save_image_metadata(IMAGE_KEY, IMAGE_DATA_LENGTH, false, None);
    f.run_update_callback(false);
    f.expect_cache_result(ImageFetcherCacheResult::MetadataStoreUpdateFailed, 1);
}

#[test]
fn reports_delete_failure() {
    let mut f = Fixture::new();
    f.prepare_database(true);
    f.store.delete_image_metadata(IMAGE_KEY);
    f.run_update_callback(false);
    f.expect_cache_result(ImageFetcherCacheResult::MetadataStoreUpdateFailed, 1);
}

#[test]
fn reports_last_used_time_read_failure() {
    let mut f = Fixture::new();
    f.prepare_database(true);
    f.store.update_image_metadata(IMAGE_KEY);
    f.run_get_callback(false);
    f.expect_cache_result(ImageFetcherCacheResult::MetadataStoreReadFailed, 1);
}

#[test]
fn reports_last_used_time_write_failure() {
    let mut f = Fixture::new();
    f.prepare_database(true);
    f.clock.set_now(f.clock.now() + TimeDelta::from_hours(1));
    f.store.update_image_metadata(IMAGE_KEY);
    f.run_get_callback(true);
    f.run_update_callback(false);
    f.expect_cache_result(ImageFetcherCacheResult::MetadataStoreUpdateFailed, 1);
}

#[test]
fn reports_load_keys_failure() {
    let mut f = Fixture::new();
    f.create_database();
    f.initialize_database();
    let (calls, sink) = recorder();
    f.store.get_all_keys(store_keys_sink(&calls));
    f.run_load_keys_callback(false);
    assert_eq!(*sink.borrow(), vec![None]);
    f.expect_cache_result(ImageFetcherCacheResult::MetadataStoreReadFailed, 1);
}

#[test]
fn reports_missing_metadata_as_cache_miss() {
    let mut f = Fixture::new();
    f.create_database();
    f.initialize_database();
    let (calls, sink) = recorder();
    f.store
        .load_image_metadata(IMAGE_KEY, metadata_sink(&calls));
    f.run_get_callback(true);
    f.store.update_image_metadata(IMAGE_KEY);
    f.run_get_callback(true);
    assert_eq!(*sink.borrow(), vec![None]);
    f.expect_cache_result(ImageFetcherCacheResult::MetadataStoreReadMiss, 2);
    f.expect_cache_result(ImageFetcherCacheResult::MetadataStoreReadFailed, 0);
}

#[test]
fn save_before_init() {
    let mut f = Fixture::new();
    f.create_database();
    assert!(!f.store.is_initialized());
    // The request is ignored, because the store is not initialized yet.
    f.store
        .save_image_metadata(IMAGE_KEY, IMAGE_DATA_LENGTH, false, None);
    f.initialize_database();
    assert!(f.store.is_initialized());
    assert!(!f.is_data_present(IMAGE_KEY));
}

#[test]
fn failed_initialization_is_not_initialized() {
    let mut f = Fixture::new();
    f.create_database();
    let (flag, sink) = recorder::<()>();
    f.store
        .initialize(Box::new(move || flag.borrow_mut().push(())));
    f.run_init_status_callback(InitStatus::Error);
    assert_eq!(sink.borrow().len(), 1);
    assert!(!f.store.is_initialized());
}

#[test]
fn save() {
    let mut f = Fixture::new();
    f.create_database();
    f.initialize_database();
    f.store
        .save_image_metadata(IMAGE_KEY, IMAGE_DATA_LENGTH, false, None);
    let now = f.clock.now();
    f.assert_data_present(IMAGE_KEY, 5, now, now, false, None);
    let expiration_interval = TimeDelta::from_hours(1);
    f.store.save_image_metadata(
        IMAGE_KEY,
        IMAGE_DATA_LENGTH,
        true,
        Some(expiration_interval),
    );
    f.assert_data_present(IMAGE_KEY, 5, now, now, true, Some(expiration_interval));
    f.run_update_callback(true);
    f.expect_cache_result(ImageFetcherCacheResult::MetadataStoreUpdateSucceeded, 1);
}

#[test]
fn delete_before_init() {
    let mut f = Fixture::new();
    f.prepare_database(false);
    // The request is ignored, because the store is not initialized yet.
    f.store.delete_image_metadata(IMAGE_KEY);
    f.initialize_database();
    assert!(f.is_data_present(IMAGE_KEY));
}

#[test]
fn delete() {
    let mut f = Fixture::new();
    f.create_database();
    f.initialize_database();
    f.store
        .save_image_metadata(IMAGE_KEY, IMAGE_DATA_LENGTH, false, None);
    assert!(f.is_data_present(IMAGE_KEY));
    f.store.delete_image_metadata(IMAGE_KEY);
    assert!(!f.is_data_present(IMAGE_KEY));
}

#[test]
fn delete_different_key() {
    let mut f = Fixture::new();
    f.create_database();
    f.initialize_database();
    f.store
        .save_image_metadata(IMAGE_KEY, IMAGE_DATA_LENGTH, false, None);
    assert!(f.is_data_present(IMAGE_KEY));
    f.store.delete_image_metadata(OTHER_IMAGE_KEY);
    assert!(f.is_data_present(IMAGE_KEY));
}

#[test]
fn update_image_metadata_before_init() {
    let mut f = Fixture::new();
    f.prepare_database(false);
    // The call is ignored, because the store is not initialized yet.
    f.store.update_image_metadata(IMAGE_KEY);
    f.initialize_database();
    let now = f.clock.now();
    f.assert_data_present(IMAGE_KEY, 5, now, now, false, None);
}

#[test]
fn update_image_metadata() {
    let mut f = Fixture::new();
    f.prepare_database(true);
    f.clock.set_now(Time::from_origin(TimeDelta::from_hours(1)));
    f.store.update_image_metadata(IMAGE_KEY);
    f.run_get_callback(true);
    f.run_update_callback(true);
    let now = f.clock.now();
    f.assert_data_present(
        IMAGE_KEY,
        5,
        now - TimeDelta::from_hours(1),
        now,
        false,
        None,
    );
}

#[test]
fn update_image_metadata_skips_write_within_freshness_window() {
    let mut f = Fixture::new();
    f.prepare_database(true);
    let initial_time = f.clock.now();
    // Within the 15-minute window, the write is skipped.
    f.clock.set_now(initial_time + TimeDelta::from_minutes(10));
    f.store.update_image_metadata(IMAGE_KEY);
    f.run_get_callback(true);
    f.assert_data_present(IMAGE_KEY, 5, initial_time, initial_time, false, None);
    f.expect_cache_result(ImageFetcherCacheResult::MetadataStoreUpdateSucceeded, 0);

    // Once the window has elapsed, the updated timestamp is written.
    f.clock.set_now(initial_time + TimeDelta::from_minutes(15));
    f.store.update_image_metadata(IMAGE_KEY);
    f.run_get_callback(true);
    f.run_update_callback(true);
    f.assert_data_present(IMAGE_KEY, 5, initial_time, f.clock.now(), false, None);
    f.expect_cache_result(ImageFetcherCacheResult::MetadataStoreUpdateSucceeded, 1);
}

#[test]
fn update_image_metadata_no_hits() {
    let mut f = Fixture::new();
    f.prepare_database(true);
    f.store.update_image_metadata(OTHER_IMAGE_KEY);
    f.run_get_callback(true);
    let now = f.clock.now();
    f.assert_data_present(IMAGE_KEY, 5, now, now, false, None);
}

#[test]
fn update_image_metadata_load_failed() {
    let mut f = Fixture::new();
    f.prepare_database(true);
    f.store.update_image_metadata(OTHER_IMAGE_KEY);
    f.run_get_callback(false);
    let now = f.clock.now();
    f.assert_data_present(IMAGE_KEY, 5, now, now, false, None);
}

#[test]
fn get_all_keys_before_init() {
    let mut f = Fixture::new();
    f.prepare_database(false);
    let (calls, sink) = recorder();
    f.store.get_all_keys(store_keys_sink(&calls));
    assert_eq!(*sink.borrow(), vec![None]);
}

#[test]
fn get_all_keys() {
    let mut f = Fixture::new();
    f.prepare_database(true);
    f.store
        .save_image_metadata(OTHER_IMAGE_KEY, IMAGE_DATA_LENGTH, false, None);
    let (calls, sink) = recorder();
    f.store.get_all_keys(store_keys_sink(&calls));
    f.run_load_keys_callback(true);
    assert_eq!(
        *sink.borrow(),
        vec![Some(keys(&[IMAGE_KEY, OTHER_IMAGE_KEY]))]
    );
}

#[test]
fn get_all_keys_load_failed() {
    let mut f = Fixture::new();
    f.prepare_database(true);
    f.store
        .save_image_metadata(OTHER_IMAGE_KEY, IMAGE_DATA_LENGTH, false, None);
    let (calls, sink) = recorder();
    f.store.get_all_keys(store_keys_sink(&calls));
    f.run_load_keys_callback(false);
    assert_eq!(*sink.borrow(), vec![None]);
}

#[test]
fn get_estimated_size() {
    let mut f = Fixture::new();
    f.prepare_database(true);
    assert_eq!(f.store.get_estimated_size(CacheOption::BestEffort), 5);
    f.store
        .save_image_metadata(OTHER_IMAGE_KEY, 15, false, Some(TimeDelta::from_days(7)));
    assert_eq!(f.store.get_estimated_size(CacheOption::BestEffort), 5);
    assert_eq!(
        f.store.get_estimated_size(CacheOption::HoldUntilExpired),
        15
    );
}

#[test]
fn garbage_collect_before_init() {
    let mut f = Fixture::new();
    f.prepare_database(false);
    // A garbage collection before the database is initialized is ignored.
    let (calls, sink) = recorder();
    f.run_garbage_collection(
        TimeDelta::from_hours(1),
        TimeDelta::from_hours(1),
        keys_sink(&calls),
        true,
        0,
    );
    assert_eq!(*sink.borrow(), vec![Vec::<Vec<u8>>::new()]);
    assert!(f.is_data_present(IMAGE_KEY));
}

#[test]
fn garbage_collect() {
    let mut f = Fixture::new();
    f.prepare_database(true);
    f.store
        .save_image_metadata(OTHER_IMAGE_KEY, 100, false, Some(TimeDelta::from_secs(1)));
    f.run_update_callback(true);
    assert_eq!(
        f.store.get_estimated_size(CacheOption::BestEffort),
        IMAGE_DATA_LENGTH as i64
    );
    assert_eq!(
        f.store.get_estimated_size(CacheOption::HoldUntilExpired),
        100
    );

    // Something is garbage collected.
    let (calls, sink) = recorder();
    f.run_garbage_collection(
        TimeDelta::from_hours(1),
        TimeDelta::from_hours(1),
        keys_sink(&calls),
        false,
        0,
    );
    f.run_load_callback(true);
    f.run_update_callback(true);
    assert_eq!(*sink.borrow(), vec![keys(&[IMAGE_KEY, OTHER_IMAGE_KEY])]);
    assert!(!f.is_data_present(IMAGE_KEY));
    assert!(!f.is_data_present(OTHER_IMAGE_KEY));
    assert_eq!(f.store.get_estimated_size(CacheOption::BestEffort), 0);
    assert_eq!(f.store.get_estimated_size(CacheOption::HoldUntilExpired), 0);
    f.expect_bucket_count("ImageFetcher.CacheSize.BestEffort", 0, 1);
    f.expect_bucket_count("ImageFetcher.CacheMetadataCount.BestEffort", 0, 1);
    f.expect_bucket_count("ImageFetcher.CacheSize.HoldUntilExpired", 0, 1);
    f.expect_bucket_count("ImageFetcher.CacheMetadataCount.HoldUntilExpired", 0, 1);
}

#[test]
fn garbage_collect_no_hits() {
    let mut f = Fixture::new();
    f.prepare_database(true);
    // Without moving the clock forward, nothing is garbage collected.
    let (calls, sink) = recorder();
    f.run_garbage_collection(
        TimeDelta::from_hours(0),
        TimeDelta::from_hours(1),
        keys_sink(&calls),
        false,
        0,
    );
    f.run_load_callback(true);
    f.run_update_callback(true);
    assert_eq!(*sink.borrow(), vec![Vec::<Vec<u8>>::new()]);
    assert!(f.is_data_present(IMAGE_KEY));
    f.expect_bucket_count("ImageFetcher.CacheSize.BestEffort", 0 /* kb */, 1);
    f.expect_bucket_count("ImageFetcher.CacheMetadataCount.BestEffort", 1, 1);
}

#[test]
fn garbage_collect_with_bytes_provided() {
    let mut f = Fixture::new();
    f.prepare_database(true);
    // An entry that is one hour younger.
    f.clock.set_now(f.clock.now() + TimeDelta::from_hours(1));
    f.store
        .save_image_metadata(OTHER_IMAGE_KEY, IMAGE_DATA_LENGTH, false, None);
    f.clock.set_now(f.clock.now() - TimeDelta::from_hours(1));
    assert!(f.is_data_present(OTHER_IMAGE_KEY));

    // The byte limit is met once the older entry is gone, so only IMAGE_KEY
    // is garbage collected.
    let (calls, sink) = recorder();
    f.run_garbage_collection(
        TimeDelta::from_hours(1),
        TimeDelta::from_hours(1),
        keys_sink(&calls),
        true,
        5,
    );
    f.run_load_callback(true);
    f.run_update_callback(true);
    assert_eq!(*sink.borrow(), vec![keys(&[IMAGE_KEY])]);
    assert!(!f.is_data_present(IMAGE_KEY));
}

#[test]
fn garbage_collect_no_hits_but_bytes_provided() {
    let mut f = Fixture::new();
    f.prepare_database(true);
    // A byte limit of 0 removes everything.
    let (calls, sink) = recorder();
    f.run_garbage_collection(
        TimeDelta::from_hours(0),
        TimeDelta::from_hours(1),
        keys_sink(&calls),
        true,
        0,
    );
    f.run_load_callback(true);
    f.run_update_callback(true);
    assert_eq!(*sink.borrow(), vec![keys(&[IMAGE_KEY])]);
    assert!(!f.is_data_present(IMAGE_KEY));
}

#[test]
fn garbage_collect_load_failed() {
    let mut f = Fixture::new();
    f.prepare_database(true);
    // A failed load returns an empty list.
    let (calls, sink) = recorder();
    f.run_garbage_collection(
        TimeDelta::from_hours(1),
        TimeDelta::from_hours(1),
        keys_sink(&calls),
        false,
        0,
    );
    f.run_load_callback(false);
    assert_eq!(*sink.borrow(), vec![Vec::<Vec<u8>>::new()]);
    assert!(f.is_data_present(IMAGE_KEY));
    f.expect_cache_result(ImageFetcherCacheResult::MetadataStoreReadFailed, 1);
}

#[test]
fn garbage_collect_update_failed() {
    let mut f = Fixture::new();
    f.prepare_database(true);
    let (calls, sink) = recorder();
    f.run_garbage_collection(
        TimeDelta::from_hours(1),
        TimeDelta::from_hours(1),
        keys_sink(&calls),
        false,
        0,
    );
    f.run_load_callback(true);
    f.run_update_callback(false);
    // A failed update returns an empty list. The removal itself is simulated
    // by the callback only, so the entry is already gone from the fake.
    assert_eq!(*sink.borrow(), vec![Vec::<Vec<u8>>::new()]);
    f.expect_cache_result(ImageFetcherCacheResult::MetadataStoreUpdateFailed, 1);
}

#[test]
fn load_image_metadata() {
    let mut f = Fixture::new();
    f.prepare_database(true);
    f.store
        .save_image_metadata(OTHER_IMAGE_KEY, IMAGE_DATA_LENGTH, true, None);
    let (calls, sink) = recorder();
    f.store
        .load_image_metadata(OTHER_IMAGE_KEY, metadata_sink(&calls));
    f.run_get_callback(true);
    let loaded = sink.borrow();
    assert_eq!(loaded.len(), 1);
    assert_eq!(
        loaded[0].as_ref().map(CachedImageMetadataProto::key),
        Some(OTHER_IMAGE_KEY)
    );
    f.expect_cache_result(ImageFetcherCacheResult::MetadataStoreReadSucceeded, 1);
}
