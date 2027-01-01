// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capabilities/video_decode_stats_db_impl_unittest.cc`.
//!
//! The C++ test uses `leveldb_proto::test::FakeDB`. Its operations apply their
//! writes at once and keep their callbacks until the test runs them, and
//! [`FakeDb`] does the same. The mock time of the C++ task environment is the
//! [`TaskQueue`] of the test, and the wall clock of the database is a
//! [`TestClock`] that the test moves.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use components_history_s1::proto_database::{
    DestroyCallback, InitStatus, InitStatusCallback, InternalGetCallback, InternalLoadCallback,
    InternalLoadKeysAndEntriesCallback, KeyEntryVector, KeyFilter, KeyIteratorController,
    LoadKeysCallback, ProtoDatabase, SimpleOptions, UpdateCallback,
};
use media_base_s2::media_switches::MEDIA_CAPABILITIES_WITH_PARAMETERS;
use media_base_s3::video_codecs::VideoCodecProfile;
use media_cast_s1::video_decode_stats_db::{
    DecodeStatsEntry, InitializeCb, VideoDecodeStatsDB, VideoDescKey,
};
use ui_gfx_s1::geometry::size::Size;

use super::{
    get_enable_unweighted_entries, get_field_trial_params, get_max_days_to_keep_stats,
    get_max_frames_per_buffer, VideoDecodeStatsDBImpl, ENABLE_UNWEIGHTED_ENTRIES_PARAM_NAME,
    MAX_DAYS_TO_KEEP_STATS_PARAM_NAME, MAX_FRAMES_PER_BUFFER_PARAM_NAME,
};
use crate::video_decode_stats_proto::DecodeStatsProto;

/// The entries of the fake database, by serialized key.
type Entries = Rc<RefCell<BTreeMap<Vec<u8>, DecodeStatsProto>>>;

/// The results of the `GetDecodeStats` calls: whether each succeeded and its entry.
type GetResults = Rc<RefCell<Vec<(bool, Option<DecodeStatsEntry>)>>>;

/// The state of [`FakeDb`]. The test reaches it through a [`FakeDbHandle`].
#[derive(Default)]
struct FakeState {
    /// The callback of `Init`.
    init_callback: Option<InitStatusCallback>,
    /// The callback of `GetEntry`, which the test runs with `GetCallback`.
    get_callback: Option<Box<dyn FnOnce(bool)>>,
    /// The callback of the last update, which the test runs with
    /// `UpdateCallback`.
    update_callback: Option<UpdateCallback>,
}

/// `leveldb_proto::test::FakeDB<DecodeStatsProto>`.
struct FakeDb {
    entries: Entries,
    state: Rc<RefCell<FakeState>>,
}

/// The test's handle to the [`FakeDb`] it made.
#[derive(Clone)]
struct FakeDbHandle {
    state: Rc<RefCell<FakeState>>,
}

/// Runs a callback that the test asks for. Fails if none is pending.
fn run_pending(callback: Option<Box<dyn FnOnce(bool)>>, success: bool, name: &str) {
    match callback {
        Some(callback) => callback(success),
        None => panic!("{name} is called without a pending operation"),
    }
}

impl FakeDbHandle {
    /// `FakeDB::InitStatusCallback(status)`.
    fn init_status_callback(&self, status: InitStatus) {
        let callback = self.state.borrow_mut().init_callback.take();
        match callback {
            Some(callback) => callback(status),
            None => panic!("InitStatusCallback is called without an Init"),
        }
    }

    /// `FakeDB::GetCallback(success)`.
    fn get_callback(&self, success: bool) {
        let callback = self.state.borrow_mut().get_callback.take();
        run_pending(callback, success, "GetCallback");
    }

    /// `FakeDB::UpdateCallback(success)`.
    fn update_callback(&self, success: bool) {
        let callback = self.state.borrow_mut().update_callback.take();
        run_pending(callback, success, "UpdateCallback");
    }
}

impl ProtoDatabase<DecodeStatsProto, DecodeStatsProto> for FakeDb {
    type ReadOptions = ();
    type DbOptions = SimpleOptions;

    fn init(&mut self, callback: InitStatusCallback) {
        self.state.borrow_mut().init_callback = Some(callback);
    }

    fn init_with_options(
        &mut self,
        _unique_db_options: &SimpleOptions,
        callback: InitStatusCallback,
    ) {
        self.init(callback);
    }

    /// `FakeDB::UpdateEntries`: the writes apply now, the callback waits.
    fn update_entries(
        &mut self,
        entries_to_save: KeyEntryVector<DecodeStatsProto>,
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
        self.state.borrow_mut().update_callback = Some(callback);
    }

    /// `FakeDB::UpdateEntriesWithRemoveFilter`.
    fn update_entries_with_remove_filter(
        &mut self,
        entries_to_save: KeyEntryVector<DecodeStatsProto>,
        delete_key_filter: &KeyFilter,
        callback: UpdateCallback,
    ) {
        {
            let mut entries = self.entries.borrow_mut();
            entries.retain(|key, _| !delete_key_filter(key));
            for (key, proto) in entries_to_save {
                entries.insert(key, proto);
            }
        }
        self.state.borrow_mut().update_callback = Some(callback);
    }

    /// `FakeDB::GetEntry`: the entry is read now, and the callback waits.
    fn get_entry(&mut self, key: &[u8], callback: InternalGetCallback<DecodeStatsProto>) {
        let entry: Option<DecodeStatsProto> = self.entries.borrow().get(key).copied();
        self.state.borrow_mut().get_callback =
            Some(Box::new(move |success| callback(success, entry)));
    }

    fn load_entries(&mut self, _callback: InternalLoadCallback<DecodeStatsProto>) {
        panic!("FakeDb::load_entries is not used by the decode stats tests");
    }

    fn load_entries_with_filter(
        &mut self,
        _filter: &KeyFilter,
        _callback: InternalLoadCallback<DecodeStatsProto>,
    ) {
        panic!("FakeDb::load_entries_with_filter is not used by the decode stats tests");
    }

    fn load_entries_with_filter_and_options(
        &mut self,
        _key_filter: &KeyFilter,
        _options: &(),
        _target_prefix: &[u8],
        _callback: InternalLoadCallback<DecodeStatsProto>,
    ) {
        panic!(
            "FakeDb::load_entries_with_filter_and_options is not used by the decode stats tests"
        );
    }

    fn load_keys_and_entries(
        &mut self,
        _callback: InternalLoadKeysAndEntriesCallback<DecodeStatsProto>,
    ) {
        panic!("FakeDb::load_keys_and_entries is not used by the decode stats tests");
    }

    fn load_keys_and_entries_with_filter(
        &mut self,
        _filter: &KeyFilter,
        _callback: InternalLoadKeysAndEntriesCallback<DecodeStatsProto>,
    ) {
        panic!("FakeDb::load_keys_and_entries_with_filter is not used by the decode stats tests");
    }

    fn load_keys_and_entries_with_filter_and_options(
        &mut self,
        _filter: &KeyFilter,
        _options: &(),
        _target_prefix: &[u8],
        _callback: InternalLoadKeysAndEntriesCallback<DecodeStatsProto>,
    ) {
        panic!(
            "FakeDb::load_keys_and_entries_with_filter_and_options is not used by the decode stats tests"
        );
    }

    fn load_keys_and_entries_in_range(
        &mut self,
        _start: &[u8],
        _end: &[u8],
        _callback: InternalLoadKeysAndEntriesCallback<DecodeStatsProto>,
    ) {
        panic!("FakeDb::load_keys_and_entries_in_range is not used by the decode stats tests");
    }

    fn load_keys_and_entries_while(
        &mut self,
        _start: &[u8],
        _controller: &KeyIteratorController,
        _callback: InternalLoadKeysAndEntriesCallback<DecodeStatsProto>,
    ) {
        panic!("FakeDb::load_keys_and_entries_while is not used by the decode stats tests");
    }

    fn load_keys(&mut self, _callback: LoadKeysCallback) {
        panic!("FakeDb::load_keys is not used by the decode stats tests");
    }

    fn destroy(&mut self, _callback: DestroyCallback) {
        panic!("FakeDb::destroy is not used by the decode stats tests");
    }
}

/// `VideoDecodeStatsDBImplTest::kStatsKeyVp9`.
fn stats_key_vp9() -> VideoDescKey {
    VideoDescKey::make_bucketed_key(
        VideoCodecProfile::Vp9Profile3,
        Size::new(1024, 768),
        60,
        "com.widevine.alpha".to_owned(),
        true,
    )
}

/// `VideoDecodeStatsDBImplTest::kStatsKeyAvc`.
fn stats_key_avc() -> VideoDescKey {
    VideoDescKey::make_bucketed_key(
        VideoCodecProfile::H264Baseline,
        Size::new(1024, 768),
        60,
        String::new(),
        false,
    )
}

/// The "now" of the tests. The C++ tests use the mock time, and the tests only
/// use times relative to this one. It is a whole number of milliseconds.
fn test_now() -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_millis(1_767_225_600_000)
}

/// `base::Time::InMillisecondsFSinceUnixEpoch`.
fn ms_since_epoch(time: Time) -> f64 {
    (time - Time::UNIX_EPOCH).in_micros() as f64 / 1000.0
}

/// `VideoDecodeStatsDBImpl::GetMaxFramesPerBuffer()` with the default feature.
fn default_max_frames() -> i32 {
    get_max_frames_per_buffer(&FeatureList::default())
}

/// `VideoDecodeStatsDBImpl::GetMaxDaysToKeepStats()` with the default feature.
fn default_max_days() -> i32 {
    get_max_days_to_keep_stats(&FeatureList::default())
}

/// The feature list of a test that overrides `kMediaCapabilitiesWithParameters`
/// with `params`, as `InitAndEnableFeatureWithParameters` does.
fn features_with_params(params: &[(&str, &str)]) -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&MEDIA_CAPABILITIES_WITH_PARAMETERS, true);
    for (name, value) in params {
        features.set_param(&MEDIA_CAPABILITIES_WITH_PARAMETERS, name, value);
    }
    features
}

/// The parameters that `params` stand for, as `FieldTrialParams` is a map.
fn expected_params(params: &[(&str, &str)]) -> BTreeMap<String, String> {
    params
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

/// A full-buffer entry with the given ratios of `max_frames` frames.
fn full_buffer_entry(max_frames: i32, drop_rate: f64, efficient_rate: f64) -> DecodeStatsEntry {
    DecodeStatsEntry::new(
        max_frames as u64,
        (drop_rate * f64::from(max_frames)).round() as u64,
        (efficient_rate * f64::from(max_frames)).round() as u64,
    )
}

/// Takes what a recorder has collected so far.
fn take<T>(recorded: &Rc<RefCell<Vec<T>>>) -> Vec<T> {
    std::mem::take(&mut *recorded.borrow_mut())
}

/// An `InitializeCb` that records its result.
fn init_callback(results: &Rc<RefCell<Vec<bool>>>) -> InitializeCb {
    let results = results.clone();
    Box::new(move |success| results.borrow_mut().push(success))
}

/// The test fixture: the database with its fake proto database.
struct Harness {
    /// `stats_db_`.
    stats_db: Box<VideoDecodeStatsDBImpl>,
    /// The entries of the fake database (`fake_db_map_`).
    entries: Entries,
    /// `fake_db_`.
    fake_db: FakeDbHandle,
    /// The task queue of the database, which is the mock time of the test.
    task_queue: TaskQueue,
    init_results: Rc<RefCell<Vec<bool>>>,
    append_results: Rc<RefCell<Vec<bool>>>,
    get_results: GetResults,
    clear_count: Rc<Cell<u32>>,
}

impl Harness {
    /// The constructor of `VideoDecodeStatsDBImplTest`, with the features that
    /// the test sets up before it makes the database.
    fn new(features: FeatureList) -> Self {
        let entries: Entries = Rc::default();
        let fake_state = Rc::new(RefCell::new(FakeState::default()));
        let fake_db = FakeDbHandle {
            state: fake_state.clone(),
        };
        let task_queue = TaskQueue::default();
        let clock = TestClock::default();
        clock.set_now(test_now());
        let stats_db = VideoDecodeStatsDBImpl::with_database(
            Box::new(FakeDb {
                entries: entries.clone(),
                state: fake_state,
            }),
            task_queue.clone(),
            features,
            Histograms::default(),
            Rc::new(clock.clone()),
        );
        Self {
            stats_db,
            entries,
            fake_db,
            task_queue,
            init_results: Rc::default(),
            append_results: Rc::default(),
            get_results: Rc::default(),
            clear_count: Rc::default(),
        }
    }

    /// `VerifyOnePendingOp`.
    fn verify_one_pending_op(&self, op_name: &str) {
        let ops = self.stats_db.pending_operations_for_test();
        assert_eq!(ops.len(), 1);
        assert!(
            ops[0].ends_with(op_name),
            "{ops:?} does not end with {op_name}"
        );
    }

    /// `VerifyNoPendingOps`.
    fn verify_no_pending_ops(&self) {
        assert!(self.stats_db.pending_operations_for_test().is_empty());
    }

    /// `SetDBClock`.
    fn set_db_clock(&mut self, clock: &TestClock) {
        self.stats_db
            .set_wall_clock_for_test(Rc::new(clock.clone()));
    }

    /// `InitializeDB`.
    fn initialize_db(&mut self) {
        self.stats_db.initialize(init_callback(&self.init_results));
        self.fake_db.init_status_callback(InitStatus::Ok);
        assert_eq!(take(&self.init_results), vec![true]);
    }

    /// `AppendStats`.
    fn append_stats(&mut self, key: &VideoDescKey, entry: DecodeStatsEntry) {
        let results = self.append_results.clone();
        self.stats_db.append_decode_stats(
            key,
            &entry,
            Box::new(move |success| results.borrow_mut().push(success)),
        );
        self.verify_one_pending_op("Read");
        self.fake_db.get_callback(true);
        self.verify_one_pending_op("Write");
        self.fake_db.update_callback(true);
        assert_eq!(take(&self.append_results), vec![true]);
    }

    /// Calls `GetDecodeStats` and checks that its only callback is pending.
    fn read_stats(&mut self, key: &VideoDescKey) {
        let results = self.get_results.clone();
        self.stats_db.get_decode_stats(
            key,
            Box::new(move |success, entry| results.borrow_mut().push((success, entry))),
        );
        self.verify_one_pending_op("Read");
        self.fake_db.get_callback(true);
    }

    /// `VerifyReadStats`.
    fn verify_read_stats(&mut self, key: &VideoDescKey, expected: DecodeStatsEntry) {
        self.read_stats(key);
        assert_eq!(take(&self.get_results), vec![(true, Some(expected))]);
    }

    /// `VerifyEmptyStats`.
    fn verify_empty_stats(&mut self, key: &VideoDescKey) {
        self.read_stats(key);
        assert_eq!(take(&self.get_results), vec![(true, None)]);
    }

    /// `AppendToProtoDB`: the entry is in the fake database when the update
    /// callback runs.
    fn append_to_proto_db(&self, key: &VideoDescKey, proto: &DecodeStatsProto) {
        self.entries
            .borrow_mut()
            .insert(key.serialize().into_bytes(), *proto);
    }

    /// `fake_db_map_->emplace`: an entry that was stored before the test.
    fn seed_entry(&self, key: &VideoDescKey, proto: DecodeStatsProto) {
        self.entries
            .borrow_mut()
            .entry(key.serialize().into_bytes())
            .or_insert(proto);
    }
}

impl Drop for Harness {
    /// `~VideoDecodeStatsDBImplTest`: every test completes its operations.
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.verify_no_pending_ops();
        }
    }
}

#[test]
fn initialize_failed() {
    let mut h = Harness::new(FeatureList::default());
    h.stats_db.initialize(init_callback(&h.init_results));
    h.fake_db.init_status_callback(InitStatus::Error);
    assert_eq!(take(&h.init_results), vec![false]);
}

#[test]
fn initialize_timed_out() {
    let mut h = Harness::new(FeatureList::default());
    // Queue up an Initialize.
    h.stats_db.initialize(init_callback(&h.init_results));
    h.verify_one_pending_op("Initialize");

    // Move time forward enough to trigger timeout.
    h.task_queue.fast_forward_by(TimeDelta::from_secs(100));
    h.task_queue.run_until_idle();

    // No init callback, and the task is no longer pending (it timed out).
    assert!(take(&h.init_results).is_empty());
    h.verify_no_pending_ops();

    // The callback still works if init completes very late.
    h.fake_db.init_status_callback(InitStatus::Error);
    assert_eq!(take(&h.init_results), vec![false]);
}

#[test]
fn read_expecting_nothing() {
    let mut h = Harness::new(FeatureList::default());
    h.initialize_db();
    h.verify_empty_stats(&stats_key_vp9());
}

#[test]
fn write_read_and_clear() {
    let mut h = Harness::new(FeatureList::default());
    h.initialize_db();
    let vp9 = stats_key_vp9();
    let avc = stats_key_avc();

    // Append and read back some VP9 stats.
    let entry = DecodeStatsEntry::new(1000, 2, 10);
    h.append_stats(&vp9, entry);
    h.verify_read_stats(&vp9, entry);

    // Reading with the wrong key (different codec) should still return nothing.
    h.verify_empty_stats(&avc);

    // Appending same VP9 stats should read back as 2x the initial entry.
    h.append_stats(&vp9, entry);
    h.verify_read_stats(&vp9, DecodeStatsEntry::new(2000, 4, 20));

    // Clear all stats from the DB.
    h.clear_stats_and_finish();
    assert_eq!(h.clear_count.get(), 1);

    // Database is now empty. Expect null entry.
    h.verify_empty_stats(&vp9);
}

impl Harness {
    /// `ClearStats` with its callback, then the update that finishes it.
    fn clear_stats_and_finish(&mut self) {
        let count = self.clear_count.clone();
        self.stats_db
            .clear_stats(Box::new(move || count.set(count.get() + 1)));
        self.verify_one_pending_op("Clear");
        self.fake_db.update_callback(true);
    }
}

#[test]
fn configure_max_frames_per_buffer() {
    // Set up a tiny window of 1 decoded frame.
    let previous_max_frames_per_buffer = default_max_frames();
    let new_max_frames_per_buffer = 1;
    assert!(new_max_frames_per_buffer < previous_max_frames_per_buffer);

    let new_value = new_max_frames_per_buffer.to_string();
    let params = [(MAX_FRAMES_PER_BUFFER_PARAM_NAME, new_value.as_str())];
    let features = features_with_params(&params);

    assert_eq!(get_field_trial_params(&features), expected_params(&params));
    assert_eq!(
        get_max_frames_per_buffer(&features),
        new_max_frames_per_buffer
    );

    // Now verify the configured window is used by writing a frame and then
    // writing another.
    let mut h = Harness::new(features);
    h.initialize_db();
    let vp9 = stats_key_vp9();

    // Append single frame which was, sadly, dropped and not efficient.
    let entry = DecodeStatsEntry::new(1, 1, 0);
    h.append_stats(&vp9, entry);
    h.verify_read_stats(&vp9, entry);

    // Appending another frame which is *not* dropped and *is* efficient.
    // Verify that only this last entry is still in the buffer (no aggregation).
    let second_entry = DecodeStatsEntry::new(1, 0, 1);
    h.append_stats(&vp9, second_entry);
    h.verify_read_stats(&vp9, second_entry);
}

#[test]
fn configure_expire_days() {
    let previous_max_days_to_keep_stats = default_max_days();
    let new_max_days_to_keep_stats = 4;
    assert!(new_max_days_to_keep_stats < previous_max_days_to_keep_stats);

    let new_value = new_max_days_to_keep_stats.to_string();
    let params = [(MAX_DAYS_TO_KEEP_STATS_PARAM_NAME, new_value.as_str())];
    let features = features_with_params(&params);
    assert_eq!(get_field_trial_params(&features), expected_params(&params));
    assert_eq!(
        get_max_days_to_keep_stats(&features),
        new_max_days_to_keep_stats
    );

    let mut h = Harness::new(features);
    h.initialize_db();
    let vp9 = stats_key_vp9();

    // Inject a test clock and initialize with the current time.
    let clock = TestClock::default();
    clock.set_now(test_now());
    h.set_db_clock(&clock);

    // Append and verify read-back.
    h.append_stats(&vp9, DecodeStatsEntry::new(200, 20, 2));
    h.verify_read_stats(&vp9, DecodeStatsEntry::new(200, 20, 2));

    // Some simple math to avoid troubles of integer division.
    let half_days_to_keep_stats = new_max_days_to_keep_stats / 2;
    let remaining_days_to_keep_stats = new_max_days_to_keep_stats - half_days_to_keep_stats;

    // Advance time half way through grace period. Verify stats not expired.
    clock.advance(TimeDelta::from_days(i64::from(half_days_to_keep_stats)));
    h.verify_read_stats(&vp9, DecodeStatsEntry::new(200, 20, 2));

    // Advance time 1 day beyond grace period, verify stats are expired.
    clock.advance(TimeDelta::from_days(
        i64::from(remaining_days_to_keep_stats) + 1,
    ));
    h.verify_empty_stats(&vp9);

    // Advance the clock 100 extra days. Verify stats still expired.
    clock.advance(TimeDelta::from_days(100));
    h.verify_empty_stats(&vp9);
}

#[test]
fn failed_write() {
    let mut h = Harness::new(FeatureList::default());
    h.initialize_db();

    // Append stats, but fail the internal DB update.
    let results = h.append_results.clone();
    h.stats_db.append_decode_stats(
        &stats_key_vp9(),
        &DecodeStatsEntry::new(1000, 2, 10),
        Box::new(move |success| results.borrow_mut().push(success)),
    );
    h.fake_db.get_callback(true);
    h.fake_db.update_callback(false);

    // The callback indicates success = false when the write fails.
    assert_eq!(take(&h.append_results), vec![false]);
}

#[test]
fn fill_buffer_in_mixed_increments() {
    let mut h = Harness::new(FeatureList::default());
    h.initialize_db();
    let vp9 = stats_key_vp9();
    let max_frames = default_max_frames();
    let max_f = f64::from(max_frames);

    // Setup DB entry that half fills the buffer with 10% of frames dropped and
    // 50% of frames power efficient.
    let num_frames_entry_a = max_frames / 2;
    let entry_a = DecodeStatsEntry::new(
        num_frames_entry_a as u64,
        (0.1 * f64::from(num_frames_entry_a)).round() as u64,
        (0.5 * f64::from(num_frames_entry_a)).round() as u64,
    );
    let drop_rate_a = entry_a.frames_dropped as f64 / entry_a.frames_decoded as f64;
    let efficient_rate_a = entry_a.frames_power_efficient as f64 / entry_a.frames_decoded as f64;

    // Append entryA to half fill the buffer and verify read.
    h.append_stats(&vp9, entry_a);
    h.verify_read_stats(&vp9, entry_a);

    // Append same entryA again to completely fill the buffer. Verify read gives
    // out aggregated stats (2x the initial entryA)
    h.append_stats(&vp9, entry_a);
    h.verify_read_stats(
        &vp9,
        full_buffer_entry(max_frames, drop_rate_a, efficient_rate_a),
    );

    // This row in the DB is now "full" (appended frames >= kMaxFramesPerBuffer).
    //
    // Future appends will not increase the total count of decoded frames. The
    // ratios of dropped and power efficient frames will be a weighted average.
    // The weight of new appends is determined by how much of the buffer they
    // fill, i.e.
    //
    //   new_append_weight = min(1, new_append_frame_count / kMaxFramesPerBuffer);
    //   old_data_weight = 1 - new_append_weight;

    // Append same entryA a 3rd time. Verify we still only get the aggregated
    // stats from above (2x entryA) because the buffer is full and the ratio of
    // dropped and efficient frames is the same.
    h.append_stats(&vp9, entry_a);
    h.verify_read_stats(
        &vp9,
        full_buffer_entry(max_frames, drop_rate_a, efficient_rate_a),
    );

    // Append entryB that will fill just 10% of the buffer. The new entry has
    // different rates of dropped and power efficient frames to help verify that
    // it is given proper weight as it mixes with existing data in the buffer.
    let num_frames_entry_b = (0.1 * max_f).round() as i32;
    let entry_b = DecodeStatsEntry::new(
        num_frames_entry_b as u64,
        (0.25 * f64::from(num_frames_entry_b)).round() as u64,
        (1.0 * f64::from(num_frames_entry_b)).round() as u64,
    );
    let drop_rate_b = entry_b.frames_dropped as f64 / entry_b.frames_decoded as f64;
    let efficient_rate_b = entry_b.frames_power_efficient as f64 / entry_b.frames_decoded as f64;
    h.append_stats(&vp9, entry_b);
    // Verify that buffer is still full, but dropped and power efficient frame
    // rates are now higher according to entryB's impact (10%) on the full buffer.
    let mut mixed_drop_rate = 0.1 * drop_rate_b + 0.9 * drop_rate_a;
    let mut mixed_efficiency_rate = 0.1 * efficient_rate_b + 0.9 * efficient_rate_a;
    h.verify_read_stats(
        &vp9,
        full_buffer_entry(max_frames, mixed_drop_rate, mixed_efficiency_rate),
    );

    // After appending entryB again, verify aggregate ratios behave according to
    // the formula above (appending repeated entryB brings ratios closer to those
    // in entryB, further from entryA).
    h.append_stats(&vp9, entry_b);
    mixed_drop_rate = 0.1 * drop_rate_b + 0.9 * mixed_drop_rate;
    mixed_efficiency_rate = 0.1 * efficient_rate_b + 0.9 * mixed_efficiency_rate;
    h.verify_read_stats(
        &vp9,
        full_buffer_entry(max_frames, mixed_drop_rate, mixed_efficiency_rate),
    );

    // Appending entry *A* again, verify aggregate ratios behave according to
    // the formula above (ratio's move back in direction of those in entryA).
    // Since entryA fills half the buffer it gets a higher weight than entryB did
    // above.
    h.append_stats(&vp9, entry_a);
    mixed_drop_rate = 0.5 * drop_rate_a + 0.5 * mixed_drop_rate;
    mixed_efficiency_rate = 0.5 * efficient_rate_a + 0.5 * mixed_efficiency_rate;
    h.verify_read_stats(
        &vp9,
        full_buffer_entry(max_frames, mixed_drop_rate, mixed_efficiency_rate),
    );

    // Now append entryC with a frame count of 2x the buffer max. Verify entryC
    // gets 100% of the weight, erasing the mixed stats from earlier appends.
    let num_frames_entry_c = 2 * max_frames;
    let entry_c = DecodeStatsEntry::new(
        num_frames_entry_c as u64,
        (0.3 * f64::from(num_frames_entry_c)).round() as u64,
        (0.25 * f64::from(num_frames_entry_c)).round() as u64,
    );
    let drop_rate_c = entry_c.frames_dropped as f64 / entry_c.frames_decoded as f64;
    let efficient_rate_c = entry_c.frames_power_efficient as f64 / entry_c.frames_decoded as f64;
    h.append_stats(&vp9, entry_c);
    h.verify_read_stats(
        &vp9,
        full_buffer_entry(max_frames, drop_rate_c, efficient_rate_c),
    );
}

/// Overfilling an empty buffer triggers the codepath to compute weighted dropped
/// and power efficient ratios under a circumstance where the existing counts are
/// all zero. This test ensures that we don't do any dividing by zero with that
/// empty data.
#[test]
fn overfill_empty_buffer() {
    let mut h = Harness::new(FeatureList::default());
    h.initialize_db();
    let vp9 = stats_key_vp9();
    let max_frames = default_max_frames();

    // Setup DB entry that overflows the buffer max (by 1) with 10% of frames
    // dropped and 50% of frames power efficient.
    let num_frames_overfill = max_frames + 1;
    let entry_a = DecodeStatsEntry::new(
        num_frames_overfill as u64,
        (0.1 * f64::from(num_frames_overfill)).round() as u64,
        (0.5 * f64::from(num_frames_overfill)).round() as u64,
    );

    // Append entry to completely fill the buffer and verify read.
    h.append_stats(&vp9, entry_a);
    // Read-back stats should have same ratios, but scaled such that
    // frames_decoded = GetMaxFramesPerBuffer().
    h.verify_read_stats(
        &vp9,
        DecodeStatsEntry::new(
            max_frames as u64,
            (0.1 * f64::from(max_frames)).round() as u64,
            (0.5 * f64::from(max_frames)).round() as u64,
        ),
    );

    // Append another entry that again overfills with different dropped and power
    // efficient ratios. Verify that read-back only reflects latest entry.
    let entry_b = DecodeStatsEntry::new(
        num_frames_overfill as u64,
        (0.2 * f64::from(num_frames_overfill)).round() as u64,
        (0.6 * f64::from(num_frames_overfill)).round() as u64,
    );
    h.append_stats(&vp9, entry_b);
    h.verify_read_stats(
        &vp9,
        DecodeStatsEntry::new(
            max_frames as u64,
            (0.2 * f64::from(max_frames)).round() as u64,
            (0.6 * f64::from(max_frames)).round() as u64,
        ),
    );
}

/// The default write time, `kDefaultWriteTime`, as a time.
fn default_write_time() -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_secs(DEFAULT_WRITE_TIME_SECONDS_FOR_TESTS)
}

/// `VideoDecodeStatsDBImpl::kDefaultWriteTime` parsed as UTC, in seconds after
/// the Unix epoch. The value is checked against the date in the test below.
const DEFAULT_WRITE_TIME_SECONDS_FOR_TESTS: i64 = 1_549_022_400;

#[test]
fn default_write_time_is_feb_1_2019_noon_utc() {
    // 2019-02-01 12:00, from the date of the C++ string "01-FEB-2019 12:00pm".
    let seconds_from_2019_jan_1 = 31 * 86_400 + 12 * 3_600;
    assert_eq!(
        DEFAULT_WRITE_TIME_SECONDS_FOR_TESTS,
        1_546_300_800 + seconds_from_2019_jan_1
    );
    assert_eq!(
        default_write_time(),
        Time::UNIX_EPOCH + TimeDelta::from_secs(1_549_022_400)
    );
}

#[test]
fn no_write_date_read_and_expire() {
    let mut h = Harness::new(FeatureList::default());
    h.initialize_db();
    let vp9 = stats_key_vp9();

    // Seed the fake proto DB with an old-style entry lacking a write date. This
    // will cause the DB to use kDefaultWriteTime.
    h.seed_entry(
        &vp9,
        DecodeStatsProto {
            frames_decoded: 100,
            frames_dropped: 10,
            frames_power_efficient: 1,
            ..DecodeStatsProto::default()
        },
    );

    // Set "now" to be *before* the default write date.
    let clock = TestClock::default();
    clock.set_now(default_write_time() - TimeDelta::from_days(10));
    h.set_db_clock(&clock);
    // Verify the stats are readable (not expired).
    h.verify_read_stats(&vp9, DecodeStatsEntry::new(100, 10, 1));

    // Set "now" to be in the middle of the grace period. Verify stats are still
    // readable (not expired).
    let max_days = i64::from(default_max_days());
    clock.set_now(default_write_time() + TimeDelta::from_days(max_days / 2));
    h.verify_read_stats(&vp9, DecodeStatsEntry::new(100, 10, 1));

    // Set the clock 1 day beyond the expiry date. Verify stats are no longer
    // readable due to expiration.
    clock.set_now(default_write_time() + TimeDelta::from_days(max_days + 1));
    h.verify_empty_stats(&vp9);

    // Write some stats to the entry. Verify we get back exactly what's written
    // without summing with the expired stats.
    h.append_stats(&vp9, DecodeStatsEntry::new(50, 5, 0));
    h.verify_read_stats(&vp9, DecodeStatsEntry::new(50, 5, 0));
}

#[test]
fn no_write_date_append_read_and_expire() {
    let mut h = Harness::new(FeatureList::default());
    h.initialize_db();
    let vp9 = stats_key_vp9();

    // Seed the fake proto DB with an old-style entry lacking a write date.
    h.seed_entry(
        &vp9,
        DecodeStatsProto {
            frames_decoded: 100,
            frames_dropped: 10,
            frames_power_efficient: 1,
            ..DecodeStatsProto::default()
        },
    );

    // Set "now" to be *before* the default write date.
    let clock = TestClock::default();
    clock.set_now(default_write_time() - TimeDelta::from_days(10));
    h.set_db_clock(&clock);
    // Verify the stats are readable (not expired).
    h.verify_read_stats(&vp9, DecodeStatsEntry::new(100, 10, 1));

    // Append some stats and verify the aggregate math is correct. This will
    // update the last_write_date to the current clock time.
    h.append_stats(&vp9, DecodeStatsEntry::new(200, 20, 2));
    h.verify_read_stats(&vp9, DecodeStatsEntry::new(300, 30, 3));

    // Set "now" to be in the middle of the grace period. Verify stats are still
    // readable (not expired).
    let max_days = i64::from(default_max_days());
    clock.set_now(default_write_time() + TimeDelta::from_days(max_days / 2));
    h.verify_read_stats(&vp9, DecodeStatsEntry::new(300, 30, 3));

    // Set the clock 1 day beyond the expiry date. Verify stats are no longer
    // readable due to expiration.
    clock.set_now(default_write_time() + TimeDelta::from_days(max_days + 1));
    h.verify_empty_stats(&vp9);
}

#[test]
fn append_and_expire() {
    let mut h = Harness::new(FeatureList::default());
    h.initialize_db();
    let vp9 = stats_key_vp9();

    // Inject a test clock and initialize with the current time.
    let clock = TestClock::default();
    clock.set_now(test_now());
    h.set_db_clock(&clock);

    // Append and verify read-back.
    h.append_stats(&vp9, DecodeStatsEntry::new(200, 20, 2));
    h.verify_read_stats(&vp9, DecodeStatsEntry::new(200, 20, 2));

    // Advance time half way through grace period. Verify stats not expired.
    let max_days = i64::from(default_max_days());
    clock.advance(TimeDelta::from_days(max_days / 2));
    h.verify_read_stats(&vp9, DecodeStatsEntry::new(200, 20, 2));

    // Advance time 1 day beyond grace period, verify stats are expired.
    clock.advance(TimeDelta::from_days(max_days / 2 + 1));
    h.verify_empty_stats(&vp9);

    // Advance the clock 100 days. Verify stats still expired.
    clock.advance(TimeDelta::from_days(100));
    h.verify_empty_stats(&vp9);
}

#[test]
fn enable_unweighted_entries() {
    // Default is false.
    assert!(!get_enable_unweighted_entries(&FeatureList::default()));

    // Override field trial.
    let params = [(ENABLE_UNWEIGHTED_ENTRIES_PARAM_NAME, "true")];
    let features = features_with_params(&params);
    assert_eq!(get_field_trial_params(&features), expected_params(&params));

    // Confirm field trial overridden.
    assert_ne!(get_max_days_to_keep_stats(&features), 0);
    assert!(get_enable_unweighted_entries(&features));

    let mut h = Harness::new(features);
    h.initialize_db();
    let vp9 = stats_key_vp9();

    // Append 200 frames with 10% dropped, 1% efficient.
    h.append_stats(
        &vp9,
        DecodeStatsEntry::new(200, (0.10 * 200.0) as u64, (0.01 * 200.0) as u64),
    );
    // Use real doubles to keep track of these things to make sure the precision
    // math for repeating decimals works out with what's done internally.
    let mut num_appends: i64 = 1;
    let mut unweighted_smoothness_avg = 0.10;
    let mut unweighted_efficiency_avg = 0.01;

    // NOTE, the members of DecodeStatsEntry have a different meaning when using
    // unweighted DB entries. The denominator is 100,000 * the number of appends
    // and the numerator is whatever value achieves the correct unweighted ratio
    // for those appends.
    let num_append_scale: i64 = 100_000;
    let mut expected_denominator = num_append_scale * num_appends;
    h.verify_read_stats(
        &vp9,
        DecodeStatsEntry::new(
            expected_denominator as u64,
            (unweighted_smoothness_avg * expected_denominator as f64) as u64,
            (unweighted_efficiency_avg * expected_denominator as f64) as u64,
        ),
    );

    // Append 20K frames with 5% dropped and 10% efficient.
    h.append_stats(
        &vp9,
        DecodeStatsEntry::new(20000, (0.05 * 20000.0) as u64, (0.10 * 20000.0) as u64),
    );
    num_appends += 1;
    unweighted_smoothness_avg = (0.10 + 0.05) / num_appends as f64;
    unweighted_efficiency_avg = (0.01 + 0.10) / num_appends as f64;

    // While new record had 100x more frames than the previous append, the ratios
    // should be an unweighted average of the two records (7.5% dropped and
    // 5.5% efficient).
    expected_denominator = num_append_scale * num_appends;
    h.verify_read_stats(
        &vp9,
        DecodeStatsEntry::new(
            expected_denominator as u64,
            (unweighted_smoothness_avg * expected_denominator as f64) as u64,
            (unweighted_efficiency_avg * expected_denominator as f64) as u64,
        ),
    );

    // Append 1M frames with 3.4567% dropped and 3.4567% efficient.
    h.append_stats(
        &vp9,
        DecodeStatsEntry::new(
            1_000_000,
            (0.012345 * 1_000_000.0) as u64,
            (0.034567 * 1_000_000.0) as u64,
        ),
    );
    num_appends += 1;
    unweighted_smoothness_avg = (0.10 + 0.05 + 0.012345) / num_appends as f64;
    unweighted_efficiency_avg = (0.01 + 0.10 + 0.034567) / num_appends as f64;

    // Here, the ratios should still be averaged in the unweighted fashion, but
    // truncated after the 3rd decimal place of the percentage (e.g. 1.234%
    // or the 5th decimal place when represented as a fraction of 1 (0.01234)).
    expected_denominator = num_append_scale * num_appends;
    h.verify_read_stats(
        &vp9,
        DecodeStatsEntry::new(
            expected_denominator as u64,
            (unweighted_smoothness_avg * expected_denominator as f64) as u64,
            (unweighted_efficiency_avg * expected_denominator as f64) as u64,
        ),
    );
}

#[test]
fn discard_corrupted_db_data() {
    let mut h = Harness::new(FeatureList::default());
    h.initialize_db();

    // Inject a test clock and initialize with the current time.
    let clock = TestClock::default();
    clock.set_now(test_now());
    h.set_db_clock(&clock);

    // Construct several distinct key values for storing/retrieving the corrupted
    // data. The details of the keys are not important.
    let key_for = |profile: VideoCodecProfile| {
        VideoDescKey::make_bucketed_key(profile, Size::new(1024, 768), 60, String::new(), false)
    };
    let key_a = key_for(VideoCodecProfile::Vp9Profile0);
    let key_b = key_for(VideoCodecProfile::Vp9Profile1);
    let key_c = key_for(VideoCodecProfile::Vp9Profile2);
    let key_d = key_for(VideoCodecProfile::Vp9Profile3);
    let key_e = key_for(VideoCodecProfile::H264Baseline);
    let key_f = key_for(VideoCodecProfile::H264Main);
    let key_g = key_for(VideoCodecProfile::H264Extended);

    // Start with a proto that represents a valid uncorrupted and unexpired entry.
    let proto_a = DecodeStatsProto {
        frames_decoded: 100,
        frames_dropped: 15,
        frames_power_efficient: 50,
        last_write_date: ms_since_epoch(clock.now()),
        unweighted_average_frames_dropped: 15.0 / 100.0,
        unweighted_average_frames_efficient: 50.0 / 100.0,
        num_unweighted_playbacks: 1,
    };

    // Append it and read it back without issue.
    h.append_to_proto_db(&key_a, &proto_a);
    h.verify_read_stats(&key_a, DecodeStatsEntry::new(100, 15, 50));

    // Make the valid proto invalid with more dropped frames than decoded. Verify
    // you can't read it back (filtered for corruption).
    let proto_b = DecodeStatsProto {
        frames_dropped: 150,
        ..proto_a
    };
    h.append_to_proto_db(&key_b, &proto_b);
    h.verify_empty_stats(&key_b);

    // Make an invalid proto with more power efficient frames than decoded.
    let proto_c = DecodeStatsProto {
        frames_power_efficient: 150,
        ..proto_a
    };
    h.append_to_proto_db(&key_c, &proto_c);
    h.verify_empty_stats(&key_c);

    // Make an invalid proto with an unweighted average dropped ratio > 1.
    let proto_d = DecodeStatsProto {
        unweighted_average_frames_dropped: 2.0,
        ..proto_a
    };
    h.append_to_proto_db(&key_d, &proto_d);
    h.verify_empty_stats(&key_d);

    // Make an invalid proto with an unweighted average efficient ratio > 1.
    let proto_e = DecodeStatsProto {
        unweighted_average_frames_efficient: 2.0,
        ..proto_a
    };
    h.append_to_proto_db(&key_e, &proto_e);
    h.verify_empty_stats(&key_e);

    // Make an invalid proto with a negative last write date.
    let proto_f = DecodeStatsProto {
        last_write_date: -1.0,
        ..proto_a
    };
    h.append_to_proto_db(&key_f, &proto_f);
    h.verify_empty_stats(&key_f);

    // Make an invalid proto with a last write date in the future.
    let proto_g = DecodeStatsProto {
        last_write_date: ms_since_epoch(clock.now() + TimeDelta::from_days(1)),
        ..proto_a
    };
    h.append_to_proto_db(&key_g, &proto_g);
    h.verify_empty_stats(&key_g);
}
