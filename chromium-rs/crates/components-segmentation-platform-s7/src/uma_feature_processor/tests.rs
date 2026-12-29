// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `uma_feature_processor_unittest.cc`.
//!
//! The C++ fixture runs every test twice: with the UMA data read from the
//! SQL database and without it. Only the second run is ported. The first one
//! needs `UkmDatabaseImpl`, which runs the SQL queries; its implementation
//! file is in no slice, so it cannot run here.
//!
//! The fixture uses a fake signal database that keeps the samples in memory,
//! in place of `SignalDatabaseImpl` (leveldb). The aggregation is
//! `FeatureAggregatorImpl`, ported in this crate, so the expected values are
//! the ones of the C++ test.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics_hashes::hash_metric_name;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::segmentation_platform::public::proto::aggregation::Aggregation;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::{
    InputFeature_FeatureOneof, SegmentationModelMetadata,
};
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
use components_segmentation_platform_s1::internal::database::ukm_types::IndexedTensors;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::features::UMAFeature;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::MetadataWriter;
use components_segmentation_platform_s2::internal::database::signal_database::{
    DbEntry, EntriesCallback, SignalDatabase, SuccessCallback,
};
use components_segmentation_platform_s2::internal::database::ukm_database::UkmDatabase;
use components_segmentation_platform_s2::public::features::{
    SEGMENTATION_PLATFORM_SIGNAL_DB_CACHE, SEGMENTATION_PLATFORM_UMA_FROM_SQL_DB,
};
use components_segmentation_platform_s5::segmentation_platform::internal::execution::processing::feature_aggregator::FeatureAggregator;
use components_variations_s4::feature_processor_state::FeatureProcessorState;

use super::{BaseMetricNameHasher, Data, UmaFeatureProcessor, UmaStorage};
use crate::feature_aggregator_impl::FeatureAggregatorImpl;
use crate::signal_sample_view::Query;

const PROFILE_ID: &str = "1";

/// `FakeSignalDatabase`: the samples in memory. The callbacks of the reads
/// wait in `pending`, as the callbacks of the real database run later, so
/// that a callback never runs while the database is borrowed.
struct FakeSignalDatabase {
    now: Time,
    entries: Vec<DbEntry>,
    pending: VecDeque<(Vec<DbEntry>, EntriesCallback)>,
}

impl SignalDatabase for FakeSignalDatabase {
    fn initialize(&mut self, callback: SuccessCallback) {
        callback(true);
    }

    fn write_sample(
        &mut self,
        signal_type: SignalType,
        name_hash: u64,
        value: Option<i32>,
        callback: SuccessCallback,
    ) {
        self.entries.push(DbEntry {
            r#type: signal_type,
            name_hash,
            time: self.now,
            value: value.unwrap_or(0),
        });
        callback(true);
    }

    fn get_samples(
        &mut self,
        signal_type: SignalType,
        name_hash: u64,
        start_time: Time,
        end_time: Time,
        callback: EntriesCallback,
    ) {
        let query = Query::new(signal_type, name_hash, start_time, end_time, Vec::new());
        let matching: Vec<DbEntry> = self
            .entries
            .iter()
            .filter(|entry| query.is_feature_matching(entry))
            .cloned()
            .collect();
        self.pending.push_back((matching, callback));
    }

    fn get_all_samples(&mut self) -> Option<&[DbEntry]> {
        if self.entries.is_empty() {
            None
        } else {
            Some(&self.entries)
        }
    }

    fn delete_samples(
        &mut self,
        signal_type: SignalType,
        name_hash: u64,
        end_time: Time,
        callback: SuccessCallback,
    ) {
        self.entries.retain(|entry| {
            !(entry.r#type == signal_type && entry.name_hash == name_hash && entry.time < end_time)
        });
        callback(true);
    }

    fn compact_samples_for_day(
        &mut self,
        _signal_type: SignalType,
        _name_hash: u64,
        _time: Time,
        callback: SuccessCallback,
    ) {
        callback(true);
    }
}

/// The storage of the fixture. It has no UKM database.
struct FakeStorage {
    signal_database: Rc<RefCell<FakeSignalDatabase>>,
}

impl UmaStorage for FakeStorage {
    fn signal_database(&self) -> Rc<RefCell<dyn SignalDatabase>> {
        self.signal_database.clone()
    }

    fn ukm_database(&self) -> Option<Rc<RefCell<dyn UkmDatabase>>> {
        None
    }
}

/// `UmaFeatureProcessorTest`: the database, its storage and the clock.
struct Fixture {
    now: Time,
    database: Rc<RefCell<FakeSignalDatabase>>,
    storage: Rc<dyn UmaStorage>,
}

impl Fixture {
    fn new() -> Self {
        let now = Time::UNIX_EPOCH + TimeDelta::from_days(1000);
        let database = Rc::new(RefCell::new(FakeSignalDatabase {
            now,
            entries: Vec::new(),
            pending: VecDeque::new(),
        }));
        let storage: Rc<dyn UmaStorage> = Rc::new(FakeStorage {
            signal_database: database.clone(),
        });
        Self {
            now,
            database,
            storage,
        }
    }

    /// `WriteSample`: the sample goes to the signal database.
    fn write_sample(&self, signal_type: SignalType, name: &str, value: i32) {
        self.database.borrow_mut().write_sample(
            signal_type,
            hash_metric_name(name),
            Some(value),
            Box::new(|_| {}),
        );
    }

    /// `AddSignalsToDb`.
    fn add_signals_to_db(&self) {
        self.write_sample(SignalType::HISTOGRAM_ENUM, "EnumRecorded4Times", 0);
        self.write_sample(SignalType::HISTOGRAM_VALUE, "EnumRecorded4Times", 0);
        self.write_sample(SignalType::HISTOGRAM_ENUM, "EnumRecorded4Times", 0);
        self.write_sample(SignalType::HISTOGRAM_VALUE, "EnumRecorded4Times", 0);
        self.write_sample(SignalType::HISTOGRAM_ENUM, "EnumRecorded4Times", 1);
        self.write_sample(SignalType::HISTOGRAM_VALUE, "EnumRecorded4Times", 1);
        self.write_sample(SignalType::HISTOGRAM_ENUM, "EnumRecorded4Times", 2);
        self.write_sample(SignalType::HISTOGRAM_VALUE, "EnumRecorded4Times", 2);
        self.write_sample(SignalType::USER_ACTION, "UserActionTwice", 0);
        self.write_sample(SignalType::USER_ACTION, "UserActionTwice", 0);
        self.write_sample(SignalType::USER_ACTION, "UserActionOnce", 0);
        self.write_sample(SignalType::HISTOGRAM_VALUE, "ValueHistogram", 34);
        self.write_sample(SignalType::HISTOGRAM_VALUE, "ValueHistogram", 85);
        self.write_sample(SignalType::HISTOGRAM_VALUE, "ValueHistogram", 1800);
    }

    /// `ExpectProcessResult(use_sql_database = false, metadata, expected)`.
    fn expect_process_result(&self, metadata: &SegmentationModelMetadata, expected: &[f32]) {
        // The SQL flag is off, the signal database cache is on, as in the
        // fixture of the C++ test.
        let mut feature_list = FeatureList::default();
        feature_list.set_enabled(&SEGMENTATION_PLATFORM_SIGNAL_DB_CACHE, true);
        feature_list.set_enabled(&SEGMENTATION_PLATFORM_UMA_FROM_SQL_DB, false);

        let mut uma_features = BTreeMap::new();
        for (i, input) in metadata.input_features.iter().enumerate() {
            assert!(matches!(
                input.Feature,
                Some(InputFeature_FeatureOneof::UmaFeature(_))
            ));
            uma_features.insert(
                i32::try_from(i).unwrap_or(i32::MAX),
                Data::from_input(input.clone()),
            );
        }

        let aggregator: Rc<dyn FeatureAggregator> = Rc::new(FeatureAggregatorImpl::new());
        let mut processor = UmaFeatureProcessor::new(
            uma_features,
            &self.storage,
            PROFILE_ID,
            aggregator,
            self.now,
            Time::default(),
            TimeDelta::from_days(1),
            SegmentId::CROSS_DEVICE_USER_SEGMENT,
            false,
            &feature_list,
        );

        let mut state = FeatureProcessorState::new();
        let queue = Rc::new(TaskQueue::default());
        let received: Rc<RefCell<Option<IndexedTensors>>> = Rc::new(RefCell::new(None));
        let sink = received.clone();
        processor.process_state(
            &mut state,
            queue.clone(),
            Box::new(move |tensors| {
                *sink.borrow_mut() = Some(tensors);
            }),
        );
        queue.run_until_idle();

        let result = received
            .borrow_mut()
            .take()
            .expect("the callback of the processor ran");
        assert_eq!(expected.len(), result.len());
        for (i, want) in expected.iter().enumerate() {
            let key = i32::try_from(i).unwrap_or(i32::MAX);
            let tensor = result.get(&key).expect("every feature has a tensor");
            assert_eq!(tensor.len(), 1);
            assert!((tensor[0].float_val - want).abs() < 0.001);
        }
        assert!(!state.error());
    }
}

/// The metadata with the UMA features as input features, written with the
/// metadata writer.
fn metadata_with(features: &[UMAFeature]) -> SegmentationModelMetadata {
    let mut metadata = SegmentationModelMetadata::default();
    let hasher = BaseMetricNameHasher;
    let mut writer = MetadataWriter::new(&mut metadata, &hasher);
    writer.add_uma_features(features, false);
    metadata
}

const ENUM_RECORDED_4_TIMES: UMAFeature =
    UMAFeature::from_enum_histogram("EnumRecorded4Times", 28, &[0, 1]);
const ENUM_RECORDED_4_TIMES_AS_VALUE: UMAFeature =
    UMAFeature::from_value_histogram("EnumRecorded4Times", 28, Aggregation::COUNT, &[]);
const USER_ACTION_TWICE: UMAFeature = UMAFeature::from_user_action("UserActionTwice", 28);
const USER_ACTION_ONCE: UMAFeature = UMAFeature::from_user_action("UserActionOnce", 28);
const VALUE_HISTOGRAM: UMAFeature =
    UMAFeature::from_value_histogram("ValueHistogram", 28, Aggregation::SUM, &[]);
const ENUM_HISTOGRAM_NOT_RECORDED: UMAFeature =
    UMAFeature::from_enum_histogram("EnumHistogramNotRecorded", 28, &[0, 1]);
const USER_ACTION_NOT_RECORDED: UMAFeature =
    UMAFeature::from_user_action("UserActionNotRecorded", 28);
const ENUM_VALUE_NOT_RECORDED: UMAFeature =
    UMAFeature::from_enum_histogram("EnumRecorded4Times", 28, &[4]);

const UMA_FEATURES: [UMAFeature; 7] = [
    ENUM_RECORDED_4_TIMES,
    ENUM_RECORDED_4_TIMES_AS_VALUE,
    USER_ACTION_TWICE,
    USER_ACTION_ONCE,
    VALUE_HISTOGRAM,
    ENUM_HISTOGRAM_NOT_RECORDED,
    USER_ACTION_NOT_RECORDED,
];

#[test]
fn process_enum_feature() {
    let fixture = Fixture::new();
    fixture.add_signals_to_db();
    let metadata = metadata_with(&[ENUM_RECORDED_4_TIMES]);
    fixture.expect_process_result(&metadata, &[3.0]);
}

#[test]
fn process_enum_with_unrecorded_values() {
    let fixture = Fixture::new();
    fixture.add_signals_to_db();
    let metadata = metadata_with(&[ENUM_VALUE_NOT_RECORDED]);
    fixture.expect_process_result(&metadata, &[0.0]);
}

#[test]
fn process_user_action() {
    let fixture = Fixture::new();
    fixture.add_signals_to_db();
    let metadata = metadata_with(&[USER_ACTION_TWICE]);
    fixture.expect_process_result(&metadata, &[2.0]);
}

#[test]
fn process_value() {
    let fixture = Fixture::new();
    fixture.add_signals_to_db();
    let metadata = metadata_with(&[VALUE_HISTOGRAM]);
    fixture.expect_process_result(&metadata, &[1919.0]);
}

#[test]
fn process_with_no_data() {
    let fixture = Fixture::new();
    let metadata = metadata_with(&UMA_FEATURES);
    fixture.expect_process_result(&metadata, &[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
}

#[test]
fn process_with_database() {
    let fixture = Fixture::new();
    fixture.add_signals_to_db();
    let metadata = metadata_with(&UMA_FEATURES);
    fixture.expect_process_result(&metadata, &[3.0, 4.0, 2.0, 1.0, 1919.0, 0.0, 0.0]);
}
