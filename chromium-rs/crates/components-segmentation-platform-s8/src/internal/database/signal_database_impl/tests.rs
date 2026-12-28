// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/database/signal_database_impl_unittest.cc`.
//!
//! The C++ test uses `leveldb_proto::test::FakeDB`, which runs each callback
//! only when the test calls the matching `...Callback` method. [`FakeDb`] does
//! the same: each operation keeps its callback, and [`FakeDbHandle`] runs it.
//! The fake applies writes at once and takes the snapshot of a load when the
//! load starts, as the C++ fake does.
//!
//! Where the C++ test uses `base::Time::Now()`, these tests use [`base_now`],
//! a fixed time. The tests only use the times relative to it.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use super::SignalDatabaseImpl;
use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use chromium_proto::components::segmentation_platform::internal::proto::signal::SignalData;
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
use components_history_s1::proto_database::{
    DestroyCallback, InitStatus, InitStatusCallback, InternalGetCallback, InternalLoadCallback,
    InternalLoadKeysAndEntriesCallback, KeyEntryVector, KeyFilter, KeyIteratorAction,
    KeyIteratorController, LoadKeysCallback, ProtoDatabase, SimpleOptions, UpdateCallback,
};
use components_segmentation_platform_s2::internal::database::signal_database::{
    DbEntry, SignalDatabase,
};
use components_segmentation_platform_s2::public::features::SEGMENTATION_PLATFORM_SIGNAL_DB_CACHE;

/// The state of [`FakeDb`]. It is shared with the [`FakeDbHandle`] of the test.
#[derive(Default)]
struct FakeState {
    /// `db_entries_`: the entries of the database, by key.
    entries: BTreeMap<Vec<u8>, SignalData>,
    init_status_callback: Option<InitStatusCallback>,
    load_callback: Option<Box<dyn FnOnce(bool)>>,
    load_keys_callback: Option<Box<dyn FnOnce(bool)>>,
    get_callback: Option<Box<dyn FnOnce(bool)>>,
    update_callback: Option<Box<dyn FnOnce(bool)>>,
    destroy_callback: Option<Box<dyn FnOnce(bool)>>,
}

/// The fake proto database. Its operations are applied at once, and their
/// callbacks are kept until the test runs them.
pub struct FakeDb {
    state: Rc<RefCell<FakeState>>,
}

/// The handle of the test to the [`FakeDb`] it made.
#[derive(Clone)]
pub struct FakeDbHandle {
    state: Rc<RefCell<FakeState>>,
}

impl FakeDbHandle {
    /// `InitStatusCallback(status)`.
    fn init_status_callback(&self, status: InitStatus) {
        let callback = self.state.borrow_mut().init_status_callback.take();
        match callback {
            Some(callback) => callback(status),
            None => panic!("InitStatusCallback is called without an init"),
        }
    }

    /// `LoadCallback(success)`.
    fn load_callback(&self, success: bool) {
        run_pending(
            &self.state,
            |state| state.load_callback.take(),
            success,
            "LoadCallback",
        );
    }

    /// `UpdateCallback(success)`.
    fn update_callback(&self, success: bool) {
        run_pending(
            &self.state,
            |state| state.update_callback.take(),
            success,
            "UpdateCallback",
        );
    }

    /// The number of entries of the database.
    fn entry_count(&self) -> usize {
        self.state.borrow().entries.len()
    }
}

/// Takes the pending callback out of the state, and runs it outside the borrow.
fn run_pending(
    state: &Rc<RefCell<FakeState>>,
    take: impl FnOnce(&mut FakeState) -> Option<Box<dyn FnOnce(bool)>>,
    success: bool,
    name: &str,
) {
    let callback = take(&mut state.borrow_mut());
    match callback {
        Some(callback) => callback(success),
        None => panic!("{name} is called without a pending operation"),
    }
}

/// Makes a fake database and the handle of the test to it.
fn make_fake_db() -> (Box<FakeDb>, FakeDbHandle) {
    let state = Rc::new(RefCell::new(FakeState::default()));
    (
        Box::new(FakeDb {
            state: state.clone(),
        }),
        FakeDbHandle { state },
    )
}

/// Keeps the keys that match `filter` and start with `prefix`.
fn snapshot(
    entries: &BTreeMap<Vec<u8>, SignalData>,
    filter: Option<&KeyFilter>,
    prefix: &[u8],
) -> BTreeMap<Vec<u8>, SignalData> {
    entries
        .iter()
        .filter(|(key, _)| key.starts_with(prefix))
        .filter(|(key, _)| filter.is_none_or(|filter| filter(key)))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

impl ProtoDatabase<SignalData> for FakeDb {
    type ReadOptions = ();
    type DbOptions = SimpleOptions;

    fn init(&mut self, callback: InitStatusCallback) {
        self.state.borrow_mut().init_status_callback = Some(callback);
    }

    fn init_with_options(&mut self, _options: &SimpleOptions, callback: InitStatusCallback) {
        self.init(callback);
    }

    fn update_entries(
        &mut self,
        entries_to_save: KeyEntryVector<SignalData>,
        keys_to_remove: Vec<Vec<u8>>,
        callback: UpdateCallback,
    ) {
        let mut state = self.state.borrow_mut();
        for (key, value) in entries_to_save {
            state.entries.insert(key, value);
        }
        for key in keys_to_remove {
            state.entries.remove(&key);
        }
        state.update_callback = Some(callback);
    }

    fn update_entries_with_remove_filter(
        &mut self,
        entries_to_save: KeyEntryVector<SignalData>,
        delete_key_filter: &KeyFilter,
        callback: UpdateCallback,
    ) {
        let mut state = self.state.borrow_mut();
        state.entries.retain(|key, _| !delete_key_filter(key));
        for (key, value) in entries_to_save {
            state.entries.insert(key, value);
        }
        state.update_callback = Some(callback);
    }

    fn load_entries(&mut self, callback: InternalLoadCallback<SignalData>) {
        let all = self.load_snapshot(None, &[]);
        self.set_load(Box::new(move |success| {
            callback(success, Some(all.into_values().collect()))
        }));
    }

    fn load_entries_with_filter(
        &mut self,
        filter: &KeyFilter,
        callback: InternalLoadCallback<SignalData>,
    ) {
        let snap = self.load_snapshot(Some(filter), &[]);
        self.set_load(Box::new(move |success| {
            callback(success, Some(snap.into_values().collect()))
        }));
    }

    fn load_entries_with_filter_and_options(
        &mut self,
        key_filter: &KeyFilter,
        _options: &(),
        target_prefix: &[u8],
        callback: InternalLoadCallback<SignalData>,
    ) {
        let snap = self.load_snapshot(Some(key_filter), target_prefix);
        self.set_load(Box::new(move |success| {
            callback(success, Some(snap.into_values().collect()))
        }));
    }

    fn load_keys_and_entries(&mut self, callback: InternalLoadKeysAndEntriesCallback<SignalData>) {
        let snap = self.load_snapshot(None, &[]);
        self.set_load(Box::new(move |success| callback(success, Some(snap))));
    }

    fn load_keys_and_entries_with_filter(
        &mut self,
        filter: &KeyFilter,
        callback: InternalLoadKeysAndEntriesCallback<SignalData>,
    ) {
        let snap = self.load_snapshot(Some(filter), &[]);
        self.set_load(Box::new(move |success| callback(success, Some(snap))));
    }

    fn load_keys_and_entries_with_filter_and_options(
        &mut self,
        filter: &KeyFilter,
        _options: &(),
        target_prefix: &[u8],
        callback: InternalLoadKeysAndEntriesCallback<SignalData>,
    ) {
        let snap = self.load_snapshot(Some(filter), target_prefix);
        self.set_load(Box::new(move |success| callback(success, Some(snap))));
    }

    fn load_keys_and_entries_in_range(
        &mut self,
        start: &[u8],
        end: &[u8],
        callback: InternalLoadKeysAndEntriesCallback<SignalData>,
    ) {
        let snap: BTreeMap<Vec<u8>, SignalData> = self
            .state
            .borrow()
            .entries
            .iter()
            .filter(|(key, _)| key.as_slice() >= start && key.as_slice() <= end)
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        self.set_load(Box::new(move |success| callback(success, Some(snap))));
    }

    fn load_keys_and_entries_while(
        &mut self,
        start: &[u8],
        controller: &KeyIteratorController,
        callback: InternalLoadKeysAndEntriesCallback<SignalData>,
    ) {
        let mut snap = BTreeMap::new();
        for (key, value) in self.state.borrow().entries.iter() {
            if key.as_slice() < start {
                continue;
            }
            let action = controller(key);
            if action == KeyIteratorAction::LoadAndContinue
                || action == KeyIteratorAction::LoadAndStop
            {
                snap.insert(key.clone(), value.clone());
            }
            if action == KeyIteratorAction::SkipAndStop || action == KeyIteratorAction::LoadAndStop
            {
                break;
            }
        }
        self.set_load(Box::new(move |success| callback(success, Some(snap))));
    }

    fn load_keys(&mut self, callback: LoadKeysCallback) {
        let keys: Vec<Vec<u8>> = self.state.borrow().entries.keys().cloned().collect();
        self.state.borrow_mut().load_keys_callback =
            Some(Box::new(move |success| callback(success, Some(keys))));
    }

    fn get_entry(&mut self, key: &[u8], callback: InternalGetCallback<SignalData>) {
        let entry = self.state.borrow().entries.get(key).cloned();
        self.state.borrow_mut().get_callback =
            Some(Box::new(move |success| callback(success, entry)));
    }

    fn destroy(&mut self, callback: DestroyCallback) {
        let mut state = self.state.borrow_mut();
        state.entries.clear();
        state.destroy_callback = Some(callback);
    }
}

impl FakeDb {
    /// The snapshot of the entries for a load, now.
    fn load_snapshot(
        &self,
        filter: Option<&KeyFilter>,
        prefix: &[u8],
    ) -> BTreeMap<Vec<u8>, SignalData> {
        snapshot(&self.state.borrow().entries, filter, prefix)
    }

    /// Keeps the callback of a load, with the result of the snapshot.
    fn set_load(&mut self, callback: Box<dyn FnOnce(bool)>) {
        self.state.borrow_mut().load_callback = Some(callback);
    }
}

fn check_same_list_within_one_second(expected: &[DbEntry], actual: &[DbEntry]) {
    assert_eq!(expected.len(), actual.len());
    let mut equal_count = 0;
    for expected_entry in expected {
        for actual_entry in actual {
            if expected_entry.name_hash == actual_entry.name_hash
                && expected_entry.r#type == actual_entry.r#type
                && expected_entry.value == actual_entry.value
                && is_within_one_second(expected_entry.time, actual_entry.time)
            {
                equal_count += 1;
            }
        }
    }
    assert_eq!(equal_count, actual.len());
}

/// `IsWithinOneSecond`.
fn is_within_one_second(t1: Time, t2: Time) -> bool {
    let difference = t1 - t2;
    let magnitude = if difference < TimeDelta::ZERO {
        TimeDelta::ZERO - difference
    } else {
        difference
    };
    magnitude < TimeDelta::from_secs(1)
}

/// The fixed time of the tests, in place of `base::Time::Now()`.
fn base_now() -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_days(20_000)
}

fn entry(r#type: SignalType, name_hash: u64, time: Time, value: i32) -> DbEntry {
    DbEntry {
        r#type,
        name_hash,
        time,
        value,
    }
}

/// The test fixture: the database, its clock and the fake database.
struct Fixture {
    clock: TestClock,
    db: SignalDatabaseImpl,
    handle: FakeDbHandle,
}

impl Fixture {
    /// The fixture of `SignalDatabaseImplTest`: the clock is 100 days after the
    /// epoch, and the signal cache is enabled.
    fn new() -> Self {
        let clock = TestClock::default();
        clock.advance(TimeDelta::from_days(100));
        let mut features = FeatureList::default();
        features.set_enabled(&SEGMENTATION_PLATFORM_SIGNAL_DB_CACHE, true);
        let (fake, handle) = make_fake_db();
        let db = SignalDatabaseImpl::new(fake, Rc::new(clock.clone()), &features);
        Fixture { clock, db, handle }
    }

    /// `SetUpDB`: initializes the database and sets the clock to 8:00 UTC of
    /// the fixed day.
    fn set_up_db(&mut self) {
        self.db.initialize(Box::new(|_| {}));
        self.handle.init_status_callback(InitStatus::Ok);
        self.handle.load_callback(true);
        self.clock
            .set_now(utc_midnight_of(base_now()) + TimeDelta::from_hours(8));
    }

    /// `ExpectGetSamples` with the end time of the clock.
    fn expect_get_samples_from(
        &mut self,
        signal_type: SignalType,
        name_hash: u64,
        start_time: Time,
        expected: &[DbEntry],
    ) {
        let end = self.clock.now();
        self.expect_get_samples(signal_type, name_hash, start_time, end, expected);
    }

    fn expect_get_samples(
        &mut self,
        signal_type: SignalType,
        name_hash: u64,
        start_time: Time,
        end_time: Time,
        expected: &[DbEntry],
    ) {
        let result: Rc<RefCell<Option<Vec<DbEntry>>>> = Rc::new(RefCell::new(None));
        let sink = result.clone();
        self.db.get_samples(
            signal_type,
            name_hash,
            start_time,
            end_time,
            Box::new(move |samples| *sink.borrow_mut() = Some(samples)),
        );
        self.handle.load_callback(true);
        let actual = result.borrow_mut().take().expect("the get callback ran");
        check_same_list_within_one_second(expected, &actual);
    }

    fn expect_get_all_samples(&mut self, expected: &[DbEntry]) {
        let actual = self
            .db
            .get_all_samples()
            .expect("the signal cache is loaded")
            .to_vec();
        check_same_list_within_one_second(expected, &actual);
    }

    fn write(&mut self, signal_type: SignalType, name_hash: u64, value: Option<i32>) {
        self.db
            .write_sample(signal_type, name_hash, value, Box::new(|_| {}));
    }
}

/// `UTCMidnight` of `time`.
fn utc_midnight_of(time: Time) -> Time {
    google_apis_common_s1::time_util::utc_midnight(time)
}

#[test]
fn write_sample_and_read() {
    let mut f = Fixture::new();
    f.set_up_db();
    let now = utc_midnight_of(base_now()) + TimeDelta::from_hours(8);
    let name_hash = 1234;
    let signal_type = SignalType::HISTOGRAM_VALUE;

    // No entries to begin with.
    f.expect_get_samples_from(signal_type, name_hash, utc_midnight_of(now), &[]);
    f.expect_get_all_samples(&[]);

    // Write a sample.
    let value = 10;
    let timestamp = now - TimeDelta::from_hours(1);
    f.clock.set_now(timestamp);
    f.db.write_sample(signal_type, name_hash, Some(value), Box::new(|_| {}));
    f.handle.update_callback(true);

    // Read back the sample and verify.
    f.expect_get_samples_from(
        signal_type,
        name_hash,
        utc_midnight_of(now),
        &[entry(signal_type, name_hash, timestamp, value)],
    );
    f.expect_get_all_samples(&[entry(signal_type, name_hash, timestamp, value)]);
    assert_eq!(1, f.handle.entry_count());

    // Write another sample right away. Both the values should be persisted
    // correctly without being overwritten.
    let value2 = 20;
    f.write(signal_type, name_hash, Some(value2));
    f.handle.update_callback(true);
    let expected = [
        entry(signal_type, name_hash, timestamp, value),
        entry(signal_type, name_hash, timestamp, value2),
    ];
    f.expect_get_samples_from(signal_type, name_hash, utc_midnight_of(now), &expected);
    f.expect_get_all_samples(&expected);
    assert_eq!(1, f.handle.entry_count());
}

#[test]
fn write_sample_and_read_with_prefix_mismatch() {
    let mut f = Fixture::new();
    f.set_up_db();
    let now = utc_midnight_of(base_now()) + TimeDelta::from_hours(8);
    let name_hash_1 = 1234;
    let name_hash_2 = name_hash_1;
    let name_hash_3 = 1235;
    let name_hash_4 = name_hash_3;
    let signal_type_1 = SignalType::HISTOGRAM_VALUE;
    let signal_type_2 = SignalType::USER_ACTION;
    let signal_type_3 = SignalType::HISTOGRAM_VALUE;
    let signal_type_4 = SignalType::USER_ACTION;

    // Write a sample for signal 1.
    let value = 10;
    let timestamp = now - TimeDelta::from_hours(1);
    f.clock.set_now(timestamp);
    f.write(signal_type_1, name_hash_1, Some(value));
    f.handle.update_callback(true);

    // Read samples for signals 2, 3 and 4 and verify.
    f.expect_get_samples_from(signal_type_2, name_hash_2, utc_midnight_of(now), &[]);
    f.expect_get_samples_from(signal_type_3, name_hash_3, utc_midnight_of(now), &[]);
    f.expect_get_samples_from(signal_type_4, name_hash_4, utc_midnight_of(now), &[]);
    f.expect_get_all_samples(&[entry(signal_type_1, name_hash_1, timestamp, value)]);
}

#[test]
fn delete_samples() {
    let mut f = Fixture::new();
    f.set_up_db();
    let signal_type = SignalType::USER_ACTION;
    let name_hash = 1234;
    let timestamp1 = f.clock.now() - TimeDelta::from_hours(3);
    let timestamp2 = timestamp1 + TimeDelta::from_hours(1);
    let timestamp3 = timestamp2 + TimeDelta::from_hours(1);

    // Write two samples, at timestamp1 and timestamp3.
    f.clock.set_now(timestamp1);
    f.write(signal_type, name_hash, None);
    f.handle.update_callback(true);
    assert_eq!(1, f.handle.entry_count());
    f.clock.set_now(timestamp3);
    f.write(signal_type, name_hash, None);
    f.handle.update_callback(true);
    assert_eq!(2, f.handle.entry_count());

    // Now delete samples till timestamp2 and verify.
    f.db.delete_samples(signal_type, name_hash, timestamp2, Box::new(|_| {}));
    f.handle.load_callback(true);
    f.handle.update_callback(true);
    assert_eq!(1, f.handle.entry_count());

    // Now delete samples till timestamp3 and verify.
    f.db.delete_samples(signal_type, name_hash, timestamp3, Box::new(|_| {}));
    f.handle.load_callback(true);
    f.handle.update_callback(true);
    assert_eq!(0, f.handle.entry_count());

    // Try deleting again for the same period.
    f.db.delete_samples(signal_type, name_hash, timestamp3, Box::new(|_| {}));
    f.handle.load_callback(true);
    f.handle.update_callback(true);
    assert_eq!(0, f.handle.entry_count());
}

#[test]
fn write_multiple_samples_and_run_compaction() {
    // Set up three consecutive date timestamps, each at 8:00AM.
    let day1 = utc_midnight_of(base_now()) + TimeDelta::from_hours(8) - TimeDelta::from_days(2);
    let day2 = day1 + TimeDelta::from_days(1);
    let day3 = day2 + TimeDelta::from_days(1);
    let end_of_day1 = utc_midnight_of(day1) + TimeDelta::from_days(1) - TimeDelta::from_secs(1);
    let end_of_day2 = end_of_day1 + TimeDelta::from_days(1);
    let end_of_day3 = end_of_day2 + TimeDelta::from_days(1);

    let mut f = Fixture::new();
    f.set_up_db();
    assert_eq!(0, f.handle.entry_count());
    let signal_type = SignalType::USER_ACTION;
    let name_hash = 1234;

    // Collect two samples on day1, and one on day2.
    let timestamp_day1_1 = day1 + TimeDelta::from_hours(1);
    let timestamp_day1_2 = day1 + TimeDelta::from_hours(2);
    let timestamp_day2_1 = day2 + TimeDelta::from_hours(2);
    f.clock.set_now(timestamp_day1_1);
    f.write(signal_type, name_hash, None);
    f.handle.update_callback(true);
    f.clock.set_now(timestamp_day1_2);
    f.write(signal_type, name_hash, None);
    f.handle.update_callback(true);
    f.clock.set_now(timestamp_day2_1);
    f.write(signal_type, name_hash, None);
    f.handle.update_callback(true);
    let all_cached_samples = [
        entry(signal_type, name_hash, timestamp_day1_1, 0),
        entry(signal_type, name_hash, timestamp_day1_2, 0),
        entry(signal_type, name_hash, timestamp_day2_1, 0),
    ];
    assert_eq!(3, f.handle.entry_count());

    // Verify samples for the day1. There should be two of them.
    let day1_samples = [
        entry(signal_type, name_hash, timestamp_day1_1, 0),
        entry(signal_type, name_hash, timestamp_day1_2, 0),
    ];
    f.expect_get_samples(
        signal_type,
        name_hash,
        utc_midnight_of(day1),
        utc_midnight_of(day2),
        &day1_samples,
    );
    f.expect_get_all_samples(&all_cached_samples);

    // Compact samples for the day1 and verify. We will have two samples, but
    // one less entry.
    f.db.compact_samples_for_day(signal_type, name_hash, end_of_day1, Box::new(|_| {}));
    f.handle.load_callback(true);
    f.handle.update_callback(true);
    f.db.compact_samples_for_day(signal_type, name_hash, end_of_day1, Box::new(|_| {}));
    f.handle.load_callback(true);
    f.db.compact_samples_for_day(signal_type, name_hash, end_of_day1, Box::new(|_| {}));
    f.handle.load_callback(true);
    f.expect_get_samples(
        signal_type,
        name_hash,
        utc_midnight_of(day1),
        utc_midnight_of(day2),
        &day1_samples,
    );
    f.expect_get_all_samples(&all_cached_samples);
    assert_eq!(2, f.handle.entry_count());

    // Compact samples for the day2 and verify.
    f.db.compact_samples_for_day(signal_type, name_hash, end_of_day2, Box::new(|_| {}));
    f.handle.load_callback(true);
    f.expect_get_samples(
        signal_type,
        name_hash,
        utc_midnight_of(day2),
        utc_midnight_of(day3),
        &[entry(signal_type, name_hash, timestamp_day2_1, 0)],
    );
    f.expect_get_all_samples(&all_cached_samples);
    // The C++ test returns here, because the cached samples are not empty, so
    // the checks below are not run. They are not run here either.
    if !all_cached_samples.is_empty() {
        return;
    }
    assert_eq!(2, f.handle.entry_count());

    // Compact samples for the day3 and verify. There should be no change since
    // there are no samples.
    f.db.compact_samples_for_day(signal_type, name_hash, end_of_day3, Box::new(|_| {}));
    f.handle.load_callback(true);
    f.db.compact_samples_for_day(signal_type, name_hash, end_of_day3, Box::new(|_| {}));
    f.handle.load_callback(true);
    f.expect_get_samples(
        signal_type,
        name_hash,
        utc_midnight_of(day3),
        utc_midnight_of(day3) + TimeDelta::from_days(1),
        &[],
    );
    f.expect_get_all_samples(&all_cached_samples);
    assert_eq!(2, f.handle.entry_count());

    // Read a range of samples not aligned to midnight.
    f.expect_get_samples(
        signal_type,
        name_hash,
        timestamp_day1_1 + TimeDelta::from_hours(1),
        timestamp_day2_1 - TimeDelta::from_hours(1),
        &[entry(signal_type, name_hash, timestamp_day1_2, 0)],
    );
    f.expect_get_all_samples(&all_cached_samples);
}

#[test]
fn compact_samples_for_day_multiple_signals_and_days() {
    let day1 = utc_midnight_of(base_now()) + TimeDelta::from_hours(8) - TimeDelta::from_days(3);
    let day2 = day1 + TimeDelta::from_days(1);
    let end_of_day1 = utc_midnight_of(day1) + TimeDelta::from_days(1) - TimeDelta::from_secs(1);
    let end_of_day2 = end_of_day1 + TimeDelta::from_days(1);

    let mut f = Fixture::new();
    f.set_up_db();
    let hash1 = 1234;
    let hash2 = 5678;
    let kind = SignalType::HISTOGRAM_VALUE;

    // Write two samples for `hash1` and two for `hash2` on `day1`, and two for
    // `hash1` on `day2`.
    f.clock.set_now(day1 + TimeDelta::from_hours(1));
    f.write_and_update(kind, hash1, 10);
    f.write_and_update(kind, hash2, 100);
    f.clock.set_now(day1 + TimeDelta::from_hours(2));
    f.write_and_update(kind, hash1, 20);
    f.write_and_update(kind, hash2, 200);
    f.clock.set_now(day2 + TimeDelta::from_hours(1));
    f.write_and_update(kind, hash1, 30);
    f.clock.set_now(day2 + TimeDelta::from_hours(2));
    f.write_and_update(kind, hash1, 40);
    assert_eq!(6, f.handle.entry_count());

    // Compact both signals on `day1` (reusing cached `day_start_time`). Each
    // compaction merges two entries into one (6 -> 5 -> 4) without affecting
    // other signals or days.
    f.db.compact_samples_for_day(kind, hash1, end_of_day1, Box::new(|_| {}));
    f.handle.load_callback(true);
    f.handle.update_callback(true);
    assert_eq!(5, f.handle.entry_count());
    f.db.compact_samples_for_day(kind, hash2, end_of_day1, Box::new(|_| {}));
    f.handle.load_callback(true);
    f.handle.update_callback(true);
    assert_eq!(4, f.handle.entry_count());

    // Compact `hash1` on `day2` (invalidating cached `day_start_time`), merging
    // its two entries into one (4 -> 3).
    f.db.compact_samples_for_day(kind, hash1, end_of_day2, Box::new(|_| {}));
    f.handle.load_callback(true);
    f.handle.update_callback(true);
    assert_eq!(3, f.handle.entry_count());

    // Expect all six original samples to remain readable for their respective
    // signal and day ranges after compaction.
    f.expect_get_samples(
        kind,
        hash1,
        utc_midnight_of(day1),
        utc_midnight_of(day2),
        &[
            entry(kind, hash1, day1 + TimeDelta::from_hours(1), 10),
            entry(kind, hash1, day1 + TimeDelta::from_hours(2), 20),
        ],
    );
    f.expect_get_samples(
        kind,
        hash2,
        utc_midnight_of(day1),
        utc_midnight_of(day2),
        &[
            entry(kind, hash2, day1 + TimeDelta::from_hours(1), 100),
            entry(kind, hash2, day1 + TimeDelta::from_hours(2), 200),
        ],
    );
    f.expect_get_samples(
        kind,
        hash1,
        utc_midnight_of(day2),
        utc_midnight_of(day2) + TimeDelta::from_days(1),
        &[
            entry(kind, hash1, day2 + TimeDelta::from_hours(1), 30),
            entry(kind, hash1, day2 + TimeDelta::from_hours(2), 40),
        ],
    );
}

impl Fixture {
    /// Writes a sample with `value`, and runs the update callback.
    fn write_and_update(&mut self, signal_type: SignalType, name_hash: u64, value: i32) {
        self.write(signal_type, name_hash, Some(value));
        self.handle.update_callback(true);
    }
}
