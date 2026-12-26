// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `signal_storage_config`, from `signal_storage_config_unittest.cc`.
//!
//! The C++ tests use `base::HashMetricName`. Here they use the stand-in
//! `TestHasher`, for the names and for the hashes that the tests set.
//!
//! The database is `FakeDb`, which keeps its entries in memory. Its callbacks
//! are queued and run by `FakeDb::run_pending`, as the C++ `FakeDB` leaves them
//! for the test to run. The operations that these tests do not use report
//! failure.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;

use chromium_base::time::{TestClock, Time, TimeDelta};
use chromium_proto::components::segmentation_platform::internal::proto::signal_storage_config::{
    SignalStorageConfig as SignalStorageConfigProto, SignalStorageConfigs,
};
use chromium_proto::components::segmentation_platform::public::proto::aggregation::Aggregation;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::{
    InputFeature, InputFeature_FeatureOneof, SegmentationModelMetadata, SqlFeature, UMAFeature,
};
use chromium_proto::components::segmentation_platform::public::proto::output_config::TimeUnit;
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
use components_history_s1::proto_database::{
    DestroyCallback, InitStatus, InitStatusCallback, InternalGetCallback, InternalLoadCallback,
    InternalLoadKeysAndEntriesCallback, KeyEntryVector, KeyFilter, KeyIteratorController,
    LoadKeysCallback, ProtoDatabase, SimpleOptions, UpdateCallback,
};
use components_segmentation_platform_s1::internal::database::ukm_types::CleanupItem;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::MetricNameHasher;

use super::SignalStorageConfig;

/// The key of the one and only entry in the database.
const DATABASE_KEY: &[u8] = b"config";

/// A stand-in for `base::HashMetricName`: FNV-1a over the bytes of the name.
struct TestHasher;

impl MetricNameHasher for TestHasher {
    fn hash_metric_name(&self, name: &str) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in name.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }
}

const HASHER: TestHasher = TestHasher;

fn hasher() -> &'static dyn MetricNameHasher {
    &HASHER
}

/// A callback that is queued by the fake database.
type PendingCallback = Box<dyn FnOnce()>;

/// The fake database: its entries are shared with the test, and its callbacks
/// wait in a queue until `run_pending` runs them.
#[derive(Clone, Default)]
struct FakeDb {
    entries: Rc<RefCell<BTreeMap<Vec<u8>, SignalStorageConfigs>>>,
    pending: Rc<RefCell<VecDeque<PendingCallback>>>,
}

impl FakeDb {
    /// Runs the queued callbacks in order. The borrow of the queue ends before
    /// each callback runs, so a callback may queue more callbacks.
    fn run_pending(&self) {
        loop {
            let next = self.pending.borrow_mut().pop_front();
            match next {
                Some(callback) => callback(),
                None => break,
            }
        }
    }

    fn defer(&self, callback: impl FnOnce() + 'static) {
        self.pending.borrow_mut().push_back(Box::new(callback));
    }

    fn entry(&self, key: &str) -> Option<SignalStorageConfigs> {
        self.entries.borrow().get(key.as_bytes()).cloned()
    }

    fn len(&self) -> usize {
        self.entries.borrow().len()
    }
}

impl ProtoDatabase<SignalStorageConfigs> for FakeDb {
    type ReadOptions = ();
    type DbOptions = SimpleOptions;

    fn init(&mut self, callback: InitStatusCallback) {
        self.defer(move || callback(InitStatus::Ok));
    }

    fn init_with_options(&mut self, _options: &SimpleOptions, callback: InitStatusCallback) {
        self.defer(move || callback(InitStatus::Ok));
    }

    fn update_entries(
        &mut self,
        entries_to_save: KeyEntryVector<SignalStorageConfigs>,
        keys_to_remove: Vec<Vec<u8>>,
        callback: UpdateCallback,
    ) {
        {
            let mut entries = self.entries.borrow_mut();
            for (key, value) in entries_to_save {
                entries.insert(key, value);
            }
            for key in keys_to_remove {
                entries.remove(&key);
            }
        }
        self.defer(move || callback(true));
    }

    fn update_entries_with_remove_filter(
        &mut self,
        entries_to_save: KeyEntryVector<SignalStorageConfigs>,
        delete_key_filter: &KeyFilter,
        callback: UpdateCallback,
    ) {
        {
            let mut entries = self.entries.borrow_mut();
            entries.retain(|key, _| !delete_key_filter(key));
            for (key, value) in entries_to_save {
                entries.insert(key, value);
            }
        }
        self.defer(move || callback(true));
    }

    fn load_entries(&mut self, callback: InternalLoadCallback<SignalStorageConfigs>) {
        let values: Vec<SignalStorageConfigs> = self.entries.borrow().values().cloned().collect();
        self.defer(move || callback(true, Some(values)));
    }

    fn load_entries_with_filter(
        &mut self,
        filter: &KeyFilter,
        callback: InternalLoadCallback<SignalStorageConfigs>,
    ) {
        let values: Vec<SignalStorageConfigs> = self
            .entries
            .borrow()
            .iter()
            .filter(|(key, _)| filter(key))
            .map(|(_, value)| value.clone())
            .collect();
        self.defer(move || callback(true, Some(values)));
    }

    fn load_entries_with_filter_and_options(
        &mut self,
        key_filter: &KeyFilter,
        _options: &(),
        target_prefix: &[u8],
        callback: InternalLoadCallback<SignalStorageConfigs>,
    ) {
        let values: Vec<SignalStorageConfigs> = self
            .entries
            .borrow()
            .iter()
            .filter(|(key, _)| key.starts_with(target_prefix) && key_filter(key))
            .map(|(_, value)| value.clone())
            .collect();
        self.defer(move || callback(true, Some(values)));
    }

    // The operations below are not used by the tests of this file: they report
    // failure.

    fn load_keys_and_entries(
        &mut self,
        callback: InternalLoadKeysAndEntriesCallback<SignalStorageConfigs>,
    ) {
        self.defer(move || callback(false, None));
    }

    fn load_keys_and_entries_with_filter(
        &mut self,
        _filter: &KeyFilter,
        callback: InternalLoadKeysAndEntriesCallback<SignalStorageConfigs>,
    ) {
        self.defer(move || callback(false, None));
    }

    fn load_keys_and_entries_with_filter_and_options(
        &mut self,
        _filter: &KeyFilter,
        _options: &(),
        _target_prefix: &[u8],
        callback: InternalLoadKeysAndEntriesCallback<SignalStorageConfigs>,
    ) {
        self.defer(move || callback(false, None));
    }

    fn load_keys_and_entries_in_range(
        &mut self,
        _start: &[u8],
        _end: &[u8],
        callback: InternalLoadKeysAndEntriesCallback<SignalStorageConfigs>,
    ) {
        self.defer(move || callback(false, None));
    }

    fn load_keys_and_entries_while(
        &mut self,
        _start: &[u8],
        _controller: &KeyIteratorController,
        callback: InternalLoadKeysAndEntriesCallback<SignalStorageConfigs>,
    ) {
        self.defer(move || callback(false, None));
    }

    fn load_keys(&mut self, callback: LoadKeysCallback) {
        self.defer(move || callback(false, None));
    }

    fn get_entry(&mut self, _key: &[u8], callback: InternalGetCallback<SignalStorageConfigs>) {
        self.defer(move || callback(false, None));
    }

    fn destroy(&mut self, callback: DestroyCallback) {
        self.defer(move || callback(false));
    }
}

/// The test fixture: a fake database and a clock that moves when told to.
struct Fixture {
    db: FakeDb,
    clock: TestClock,
    config: SignalStorageConfig<FakeDb>,
}

/// A fixed "now" in whole seconds since the origin.
const NOW_SECS: i64 = 13_300_000_000;

impl Fixture {
    /// `SetUpDB`: the clock is set to a fixed "now".
    fn new() -> Self {
        let db = FakeDb::default();
        let clock = TestClock::default();
        clock.set_now(now());
        let config = SignalStorageConfig::new(db.clone(), Box::new(clock.clone()));
        Fixture { db, clock, config }
    }

    /// `db_entries_` before the database is set up.
    fn with_entries(entries: SignalStorageConfigs) -> Self {
        let fixture = Fixture::new();
        fixture
            .db
            .entries
            .borrow_mut()
            .insert(DATABASE_KEY.to_vec(), entries);
        fixture
    }
}

fn now() -> Time {
    Time::from_origin(TimeDelta::from_secs(NOW_SECS))
}

/// `base::Time::ToDeltaSinceWindowsEpoch().InSeconds()`.
fn seconds(time: Time) -> i64 {
    time.since_origin().in_secs()
}

/// A UMA signal with the given start time and storage length.
fn signal(
    name: &str,
    signal_type: SignalType,
    start: Time,
    storage: TimeDelta,
) -> SignalStorageConfigProto {
    SignalStorageConfigProto {
        name_hash: Some(TestHasher.hash_metric_name(name)),
        signal_type: Some(signal_type),
        collection_start_time_s: Some(seconds(start)),
        storage_length_s: Some(storage.in_secs()),
        ..Default::default()
    }
}

/// The result of a callback: `Some(value)` once the callback has run.
#[derive(Clone, Default)]
struct Outcome(Rc<RefCell<Option<bool>>>);

impl Outcome {
    fn callback(&self) -> Box<dyn FnOnce(bool)> {
        let result = self.0.clone();
        Box::new(move |value| *result.borrow_mut() = Some(value))
    }

    fn get(&self) -> Option<bool> {
        *self.0.borrow()
    }
}

/// A model with a UMA user action feature and a SQL feature on a UKM event.
fn model_with(
    signal_storage_length: i64,
    min_signal_collection_length: i64,
) -> SegmentationModelMetadata {
    SegmentationModelMetadata {
        time_unit: Some(TimeUnit::DAY),
        signal_storage_length: Some(signal_storage_length),
        min_signal_collection_length: Some(min_signal_collection_length),
        ..Default::default()
    }
}

fn user_action_feature() -> UMAFeature {
    UMAFeature {
        r#type: Some(SignalType::USER_ACTION),
        name_hash: Some(TestHasher.hash_metric_name("some user action")),
        bucket_count: Some(1),
        tensor_length: Some(1),
        aggregation: Some(Aggregation::COUNT),
        ..Default::default()
    }
}

/// The SQL feature that reads the UKM metric `metric` of the event `event`.
fn sql_feature(event: &str, metric: &str) -> SqlFeature {
    use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SignalFilterConfig;
    use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SignalFilterConfig_UkmEvent;
    SqlFeature {
        sql: Some("sql".to_owned()),
        signal_filter: Some(SignalFilterConfig {
            ukm_events: vec![SignalFilterConfig_UkmEvent {
                event_hash: Some(TestHasher.hash_metric_name(event)),
                metric_hash_filter: vec![TestHasher.hash_metric_name(metric)],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn check_meets_signal_collection_requirement_with_multiple_models() {
    let mut fixture = Fixture::new();
    let mut metadata = model_with(2, 2);
    let mut metadata2 = model_with(6, 4);

    // Add a user action feature to the both models.
    metadata.input_features.push(InputFeature {
        Feature: Some(InputFeature_FeatureOneof::UmaFeature(user_action_feature())),
        ..Default::default()
    });
    metadata2.input_features.push(InputFeature {
        Feature: Some(InputFeature_FeatureOneof::UmaFeature(user_action_feature())),
        ..Default::default()
    });

    // Add a sql feature to both models.
    metadata.input_features.push(InputFeature {
        Feature: Some(InputFeature_FeatureOneof::SqlFeature(sql_feature(
            "some event",
            "some metric",
        ))),
        ..Default::default()
    });
    metadata2.input_features.push(InputFeature {
        Feature: Some(InputFeature_FeatureOneof::SqlFeature(sql_feature(
            "some event",
            "some metric",
        ))),
        ..Default::default()
    });

    let name_hash = TestHasher.hash_metric_name("some user action");
    let event_hash = TestHasher.hash_metric_name("some event");
    let metric_hash = TestHasher.hash_metric_name("some metric");

    // Start with an empty DB: the init callback reports success, and the DB
    // stays empty.
    let init_result = Outcome::default();
    fixture.config.init_and_load(init_result.callback());
    fixture.db.run_pending();
    assert_eq!(init_result.get(), Some(true));

    // The DB should be empty before the model is added.
    assert_eq!(fixture.db.len(), 0);

    // Add the model.
    assert!(!fixture
        .config
        .meets_signal_collection_requirement(&metadata, false, hasher()));
    fixture
        .config
        .on_signal_collection_started(&metadata, hasher());
    fixture.db.run_pending();

    // Verify that the DB has now a top level entry.
    assert_eq!(fixture.db.len(), 1);
    let config = fixture.db.entry("config").expect("entry");
    assert_eq!(config.signals.len(), 2);

    // Verify that DB has a signal entry with correct storage and collection start
    // time.
    let signal_config = &config.signals[0];
    assert_eq!(signal_config.name_hash(), name_hash);
    assert_eq!(signal_config.signal_type(), SignalType::USER_ACTION);
    assert_eq!(
        signal_config.storage_length_s(),
        TimeDelta::from_days(2).in_secs()
    );
    assert_ne!(signal_config.collection_start_time_s(), 0);

    let signal_config2 = &config.signals[1];
    assert_eq!(signal_config2.name_hash(), metric_hash);
    assert_eq!(signal_config2.event_hash(), event_hash);
    assert_eq!(signal_config2.signal_type(), SignalType::UKM_EVENT);
    assert_eq!(
        signal_config2.storage_length_s(),
        TimeDelta::from_days(2).in_secs()
    );
    assert_ne!(signal_config2.collection_start_time_s(), 0);

    // Add the second model. It should do a overwrite of previous value.
    fixture
        .config
        .on_signal_collection_started(&metadata2, hasher());
    fixture.db.run_pending();

    // Verify DB size.
    assert_eq!(fixture.db.len(), 1);
    let config = fixture.db.entry("config").expect("entry");
    assert_eq!(config.signals.len(), 2);

    // Verify that DB has a signal entry with correct storage and collection start
    // time.
    let signal_config = &config.signals[0];
    assert_eq!(signal_config.name_hash(), name_hash);
    assert_eq!(signal_config.signal_type(), SignalType::USER_ACTION);
    assert_eq!(
        signal_config.storage_length_s(),
        TimeDelta::from_days(6).in_secs()
    );
    assert_ne!(signal_config.collection_start_time_s(), 0);

    let signal_config2 = &config.signals[1];
    assert_eq!(signal_config2.name_hash(), metric_hash);
    assert_eq!(signal_config2.event_hash(), event_hash);
    assert_eq!(signal_config2.signal_type(), SignalType::UKM_EVENT);
    assert_eq!(
        signal_config2.storage_length_s(),
        TimeDelta::from_days(6).in_secs()
    );
    assert_ne!(signal_config2.collection_start_time_s(), 0);

    // Signal collection shouldn't satisfy.
    assert!(!fixture
        .config
        .meets_signal_collection_requirement(&metadata, false, hasher()));

    // Advance clock by 1 day. Start collection. Signal collection still won't
    // satisfy.
    fixture.clock.advance(TimeDelta::from_days(1));
    assert!(!fixture
        .config
        .meets_signal_collection_requirement(&metadata, false, hasher()));
    assert!(!fixture
        .config
        .meets_signal_collection_requirement(&metadata2, false, hasher()));

    // Advance clock by 2 days. Signal collection should be sufficient for the
    // first model.
    fixture.clock.advance(TimeDelta::from_days(2));
    assert!(fixture
        .config
        .meets_signal_collection_requirement(&metadata, false, hasher()));

    // The second model shouldn't satisfy yet.
    assert!(!fixture
        .config
        .meets_signal_collection_requirement(&metadata2, false, hasher()));

    // Advance clock by 3 days. Signal collection should be sufficient for second
    // model as well.
    fixture.clock.advance(TimeDelta::from_days(3));
    assert!(fixture
        .config
        .meets_signal_collection_requirement(&metadata, false, hasher()));
    assert!(fixture
        .config
        .meets_signal_collection_requirement(&metadata2, false, hasher()));

    // Add the model several times. DB shouldn't change.
    fixture
        .config
        .on_signal_collection_started(&metadata, hasher());
    let config = fixture.db.entry("config").expect("entry");
    let signal_config = &config.signals[0];
    assert_eq!(signal_config.name_hash(), name_hash);
    assert_eq!(signal_config.signal_type(), SignalType::USER_ACTION);
    assert_eq!(
        signal_config.storage_length_s(),
        TimeDelta::from_days(6).in_secs()
    );
    assert_ne!(signal_config.collection_start_time_s(), 0);

    let signal_config2 = &config.signals[1];
    assert_eq!(signal_config2.name_hash(), metric_hash);
    assert_eq!(signal_config2.event_hash(), event_hash);
    assert_eq!(signal_config2.signal_type(), SignalType::UKM_EVENT);
    assert_eq!(
        signal_config2.storage_length_s(),
        TimeDelta::from_days(6).in_secs()
    );
    assert_ne!(signal_config2.collection_start_time_s(), 0);
}

#[test]
fn cleanup_signals() {
    // Set up DB with three signals. One expired, one unknown, and one valid.
    let now = now();
    let mut config = SignalStorageConfigs::default();
    // Expired.
    config.signals.push(signal(
        "1",
        SignalType::HISTOGRAM_VALUE,
        now - TimeDelta::from_days(3),
        TimeDelta::from_days(2),
    ));
    // Expired UKM signal.
    config.signals.push(SignalStorageConfigProto {
        name_hash: Some(TestHasher.hash_metric_name("4")),
        signal_type: Some(SignalType::UKM_EVENT),
        event_hash: Some(TestHasher.hash_metric_name("4")),
        collection_start_time_s: Some(seconds(now - TimeDelta::from_days(3))),
        storage_length_s: Some(TimeDelta::from_days(2).in_secs()),
        ..Default::default()
    });
    // Unknown.
    config.signals.push(signal(
        "2",
        SignalType::HISTOGRAM_VALUE,
        now - TimeDelta::from_days(3),
        TimeDelta::from_days(5),
    ));
    // Known.
    config.signals.push(signal(
        "3",
        SignalType::HISTOGRAM_VALUE,
        now - TimeDelta::from_days(3),
        TimeDelta::from_days(5),
    ));

    // Initialize non-empty DB.
    let mut fixture = Fixture::with_entries(config);
    let init_result = Outcome::default();
    fixture.config.init_and_load(init_result.callback());
    fixture.db.run_pending();
    assert_eq!(init_result.get(), Some(true));
    assert_eq!(fixture.db.len(), 1);

    // Run cleanup to find expired signals.
    let known_signals = BTreeSet::new();
    let mut result: Vec<CleanupItem> = Vec::new();
    fixture
        .config
        .get_signals_for_cleanup(&known_signals, &mut result);
    assert_eq!(result.len(), 2);
    assert_eq!(result[0].name_hash, TestHasher.hash_metric_name("1"));
    assert_eq!(result[0].event_hash, 0);
    assert_eq!(result[0].signal_type, SignalType::HISTOGRAM_VALUE);
    assert_eq!(result[1].name_hash, TestHasher.hash_metric_name("4"));
    assert_eq!(result[1].event_hash, TestHasher.hash_metric_name("4"));
    assert_eq!(result[1].signal_type, SignalType::UKM_EVENT);

    // Run cleanup to find expired and unknown signals.
    result.clear();
    let known_signals: BTreeSet<(u64, SignalType)> = [
        (
            TestHasher.hash_metric_name("1"),
            SignalType::HISTOGRAM_VALUE,
        ),
        (
            TestHasher.hash_metric_name("3"),
            SignalType::HISTOGRAM_VALUE,
        ),
    ]
    .into_iter()
    .collect();
    fixture
        .config
        .get_signals_for_cleanup(&known_signals, &mut result);
    assert_eq!(result.len(), 3);
    assert_eq!(result[0].name_hash, TestHasher.hash_metric_name("1"));
    assert_eq!(result[0].event_hash, 0);
    assert_eq!(result[0].signal_type, SignalType::HISTOGRAM_VALUE);
    assert_eq!(result[1].name_hash, TestHasher.hash_metric_name("4"));
    assert_eq!(result[1].event_hash, TestHasher.hash_metric_name("4"));
    assert_eq!(result[1].signal_type, SignalType::UKM_EVENT);
    assert_eq!(result[2].name_hash, TestHasher.hash_metric_name("2"));
    assert_eq!(result[2].event_hash, 0);
    assert_eq!(result[2].signal_type, SignalType::HISTOGRAM_VALUE);

    // Cleanup the signals from this DB. The collection start time should be
    // updated.
    fixture.config.update_signals_for_cleanup(&result);
    fixture.db.run_pending();
    let stored = fixture.db.entry("config").expect("entry");
    assert_eq!(
        stored.signals[0].collection_start_time_s(),
        seconds(now - TimeDelta::from_days(2))
    );
    assert_eq!(
        stored.signals[1].collection_start_time_s(),
        seconds(now - TimeDelta::from_days(2))
    );
}

/// `GetEarliestCollectionStartTime()` returns `None` when the database has no
/// recorded signals.
#[test]
fn get_earliest_collection_start_time_empty_db() {
    let mut fixture = Fixture::new();
    fixture.config.init_and_load(Box::new(|_| {}));
    fixture.db.run_pending();
    assert_eq!(fixture.config.get_earliest_collection_start_time(), None);
}

/// `GetEarliestCollectionStartTime()` ignores UKM signals and zero timestamps
/// and returns the earliest non-UKM signal collection start time.
#[test]
fn get_earliest_collection_start_time() {
    let now = now();
    let day_10_ago = now - TimeDelta::from_days(10);
    let day_5_ago = now - TimeDelta::from_days(5);
    let day_2_ago = now - TimeDelta::from_days(2);

    let mut config = SignalStorageConfigs::default();
    // UKM signal with the earliest timestamp should be ignored.
    config.signals.push(SignalStorageConfigProto {
        name_hash: Some(TestHasher.hash_metric_name("ukm")),
        event_hash: Some(TestHasher.hash_metric_name("event")),
        signal_type: Some(SignalType::UKM_EVENT),
        collection_start_time_s: Some(seconds(day_10_ago)),
        ..Default::default()
    });
    // UMA signal with unset/zero start time should be ignored.
    config.signals.push(SignalStorageConfigProto {
        name_hash: Some(TestHasher.hash_metric_name("unset")),
        signal_type: Some(SignalType::HISTOGRAM_VALUE),
        collection_start_time_s: Some(0),
        ..Default::default()
    });
    // Two valid UMA signals; the older one (5 days ago) should be returned.
    config.signals.push(SignalStorageConfigProto {
        name_hash: Some(TestHasher.hash_metric_name("newer")),
        signal_type: Some(SignalType::USER_ACTION),
        collection_start_time_s: Some(seconds(day_2_ago)),
        ..Default::default()
    });
    config.signals.push(SignalStorageConfigProto {
        name_hash: Some(TestHasher.hash_metric_name("older")),
        signal_type: Some(SignalType::HISTOGRAM_ENUM),
        collection_start_time_s: Some(seconds(day_5_ago)),
        ..Default::default()
    });

    let mut fixture = Fixture::with_entries(config);
    fixture.config.init_and_load(Box::new(|_| {}));
    fixture.db.run_pending();
    assert_eq!(
        fixture.config.get_earliest_collection_start_time(),
        Some(day_5_ago)
    );
}
