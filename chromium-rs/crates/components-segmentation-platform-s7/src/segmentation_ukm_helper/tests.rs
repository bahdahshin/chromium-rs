// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `segmentation_ukm_helper_unittest.cc`.
//!
//! The C++ tests read the recorded entries with `ukm::TestAutoSetUkmRecorder`.
//! Here the entries go to [`FakeUkmRecorder`], which the UKM recorder
//! hook of `services-network-s8` returns. The local state is
//! [`FakeLocalState`], which keeps the pref times in memory.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics_hashes::hash_metric_name;
use chromium_base::observers::ObserverList;
use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use chromium_mojom::services::metrics::public::mojom::ukm_interface::UkmEntry;
use chromium_proto::components::segmentation_platform::internal::proto::model_prediction::SegmentInfo;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
use chromium_proto::components::segmentation_platform::public::proto::prediction_result::PredictionResult;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use components_prefs_s2::pref_service::PrefService;
use components_segmentation_platform_s1::public::constants::MODEL_EXECUTION_SAMPLING_RATE_KEY;
use components_segmentation_platform_s2::internal::constants::SEGMENTATION_UKM_MOST_RECENT_ALLOWED_TIME_KEY;
use components_segmentation_platform_s2::internal::selection::segmentation_result_prefs::SelectedSegment;
use components_segmentation_platform_s2::public::features::{
    SEGMENTATION_DEFAULT_REPORTING_SEGMENTS, SEGMENTATION_PLATFORM_MODEL_EXECUTION_SAMPLING,
};
use components_segmentation_platform_s2::public::local_state_helper::LocalStateHelper;
use components_segmentation_platform_s6::segmentation_platform::internal::stats::histograms;
use services_metrics_s1::ukm_source_id::{no_url_source_id, SourceId, INVALID_SOURCE_ID};
use services_network_s8::metrics::public::cpp::ukm_recorder::{
    self, AppType, Observer, UkmRecorder,
};
use services_tracing_s4::ukm_source::NavigationData;

use super::SegmentationUkmHelper;

/// The number of microseconds of a time since the Windows epoch.
fn micros(time: Time) -> i64 {
    time.since_origin().in_micros()
}

/// `GetPredictionResult(prediction_time)`.
fn prediction_result(prediction_time: Option<Time>) -> PredictionResult {
    PredictionResult {
        result: vec![0.5, 0.4],
        timestamp_us: prediction_time.map(micros),
        ..Default::default()
    }
}

/// `CreateTestSegmentInfo(segment_id, upload_tensors)`.
fn segment_info(segment_id: SegmentId, upload_tensors: bool) -> SegmentInfo {
    SegmentInfo {
        segment_id: Some(segment_id),
        model_metadata: Some(SegmentationModelMetadata {
            upload_tensors: Some(upload_tensors),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// `ukm::TestAutoSetUkmRecorder`: the recorded entries, by event and metric.
struct FakeUkmRecorder {
    observers: ObserverList<dyn Observer>,
    entries: RefCell<Vec<UkmEntry>>,
}

impl FakeUkmRecorder {
    fn new() -> Self {
        Self {
            observers: ObserverList::default(),
            entries: RefCell::new(Vec::new()),
        }
    }

    /// `GetEntriesByName(entry_name)`.
    fn entries_by_name(&self, name: &str) -> Vec<UkmEntry> {
        let hash = hash_metric_name(name);
        self.entries
            .borrow()
            .iter()
            .filter(|entry| entry.event_hash == hash)
            .cloned()
            .collect()
    }
}

impl UkmRecorder for FakeUkmRecorder {
    fn observers(&self) -> &ObserverList<dyn Observer> {
        &self.observers
    }

    fn add_entry(&self, entry: Box<UkmEntry>) {
        self.entries.borrow_mut().push(*entry);
    }

    fn record_web_dx_features(
        &self,
        _source_id: SourceId,
        _features: &std::collections::BTreeSet<i32>,
        _max_feature_value: usize,
    ) {
    }

    fn update_source_url(&self, _source_id: SourceId, _url: &url_s2::gurl::GURL) {}

    fn update_app_url(&self, _source_id: SourceId, _url: &url_s2::gurl::GURL, _app_type: AppType) {}

    fn record_navigation(&self, _source_id: SourceId, _navigation_data: &NavigationData) {}

    fn mark_source_for_deletion(&self, _source_id: SourceId) {}
}

/// `LocalStateHelper` with the pref times in memory.
#[derive(Default)]
struct FakeLocalState {
    times: HashMap<String, Time>,
}

impl LocalStateHelper for FakeLocalState {
    fn initialize(&mut self, _local_state: Rc<PrefService>) {}

    fn set_pref_time(&mut self, pref_name: &str, time: Time) {
        self.times.insert(pref_name.to_owned(), time);
    }

    fn get_pref_time(&self, pref_name: &str) -> Time {
        self.times.get(pref_name).copied().unwrap_or_default()
    }

    fn get_local_state_prefs(&self) -> Option<Rc<PrefService>> {
        None
    }
}

/// The fixture of `SegmentationUkmHelperTest`: the recorder of the test and the
/// feature list, which the helper reads.
struct Fixture {
    recorder: Rc<FakeUkmRecorder>,
    feature_list: FeatureList,
}

impl Fixture {
    fn new() -> Self {
        let recorder = Rc::new(FakeUkmRecorder::new());
        ukm_recorder::set_delegating_recorder(Some(recorder.clone()));
        Self {
            recorder,
            feature_list: FeatureList::default(),
        }
    }

    /// `SetSamplingRate(sampling_rate)`: the helper is initialized again.
    fn set_sampling_rate(&mut self, sampling_rate: i32) -> SegmentationUkmHelper {
        self.feature_list
            .set_enabled(&SEGMENTATION_PLATFORM_MODEL_EXECUTION_SAMPLING, true);
        self.feature_list.set_param(
            &SEGMENTATION_PLATFORM_MODEL_EXECUTION_SAMPLING,
            MODEL_EXECUTION_SAMPLING_RATE_KEY,
            &sampling_rate.to_string(),
        );
        SegmentationUkmHelper::new(&self.feature_list)
    }

    /// `ExpectUkmMetrics(entry_name, keys, values, source_id)`.
    fn expect_ukm_metrics(
        &self,
        entry_name: &str,
        keys: &[&str],
        values: &[i64],
        source_id: SourceId,
    ) {
        let entries = self.recorder.entries_by_name(entry_name);
        assert_eq!(1, entries.len());
        for entry in &entries {
            if source_id != INVALID_SOURCE_ID {
                assert_eq!(entry.source_id, source_id);
            }
            assert_eq!(keys.len(), values.len());
            for (key, value) in keys.iter().zip(values) {
                assert_eq!(entry.metrics.get(&hash_metric_name(key)), Some(value));
            }
        }
    }
}

const ENTRY: &str = "Segmentation.ModelExecution";

fn new_tab() -> i64 {
    i64::from(SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB.0)
}

fn f2i(value: f32) -> i64 {
    SegmentationUkmHelper::float_to_int64(value)
}

/// Tests that basic execution results recording works properly.
#[test]
fn test_execution_result_reporting() {
    let mut fixture = Fixture::new();
    let helper = fixture.set_sampling_rate(1);

    // Allow results for OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB to be recorded.
    let input_tensors = [0.1, 0.7, 0.8, 0.5];
    helper.record_model_execution_result(
        SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB,
        101,
        &input_tensors,
        &[0.6, 0.3],
    );

    fixture.expect_ukm_metrics(
        ENTRY,
        &[
            "OptimizationTarget",
            "ModelVersion",
            "Input0",
            "Input1",
            "Input2",
            "Input3",
            "PredictionResult1",
            "PredictionResult2",
        ],
        &[
            new_tab(),
            101,
            f2i(0.1),
            f2i(0.7),
            f2i(0.8),
            f2i(0.5),
            f2i(0.6),
            f2i(0.3),
        ],
        INVALID_SOURCE_ID,
    );
}

/// Tests that execution results recording are disabled if sampling rate is 0.
#[test]
fn test_execution_result_reporting_with_zero_sampling() {
    let mut fixture = Fixture::new();
    let helper = fixture.set_sampling_rate(0);

    let input_tensors = [0.1, 0.7, 0.8, 0.5];
    assert_eq!(
        helper.record_model_execution_result(
            SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB,
            101,
            &input_tensors,
            &[0.6, 0.3],
        ),
        no_url_source_id()
    );
}

/// Tests that the training data collection recording works properly.
#[test]
fn test_training_data_collection_reporting() {
    let fixture = Fixture::new();
    let input_tensors = [0.1];
    let outputs = [1.0, 0.0];
    let output_indexes = [2, 3];
    let selection_time = super::time_now() - TimeDelta::from_secs(10);
    let selected_segment = SelectedSegment {
        segment_id: SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB,
        rank: None,
        selection_time,
        in_use: false,
    };

    SegmentationUkmHelper::new(&fixture.feature_list).record_training_data(
        SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB,
        101,
        55,
        &input_tensors,
        &outputs,
        &output_indexes,
        Some(&prediction_result(Some(selection_time))),
        Some(&selected_segment),
    );

    fixture.expect_ukm_metrics(
        ENTRY,
        &[
            "OptimizationTarget",
            "ModelVersion",
            "Input0",
            "ActualResult3",
            "ActualResult4",
            "PredictionResult1",
            "PredictionResult2",
            "SelectionResult",
            "OutputDelaySec",
        ],
        &[
            new_tab(),
            101,
            f2i(0.1),
            f2i(1.0),
            f2i(0.0),
            f2i(0.5),
            f2i(0.4),
            new_tab(),
            10,
        ],
        55,
    );
}

/// Tests tensor uploading for default allowed list.
#[test]
fn test_default_allowed_list() {
    let fixture = Fixture::new();
    let helper = SegmentationUkmHelper::new(&fixture.feature_list);

    let info = segment_info(SegmentId::OPTIMIZATION_TARGET_UNKNOWN, false);
    assert!(!helper.is_upload_requested(&fixture.feature_list, &info));

    let info = segment_info(SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB, false);
    assert!(helper.is_upload_requested(&fixture.feature_list, &info));
}

/// Tests that tensor uploading if default allowed list is disabled.
#[test]
fn test_disallow_default_allowed_list() {
    let mut fixture = Fixture::new();
    fixture
        .feature_list
        .set_enabled(&SEGMENTATION_DEFAULT_REPORTING_SEGMENTS, false);
    let helper = SegmentationUkmHelper::new(&fixture.feature_list);

    let info = segment_info(SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB, false);
    assert!(!helper.is_upload_requested(&fixture.feature_list, &info));
}

/// Tests that tensor uploading is enabled through metadata.
#[test]
fn test_upload_tensors_allowed_from_metadata() {
    let fixture = Fixture::new();
    let helper = SegmentationUkmHelper::new(&fixture.feature_list);

    let info = segment_info(SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB, true);
    assert!(helper.is_upload_requested(&fixture.feature_list, &info));
}

/// Tests that float encoding works properly.
#[test]
fn test_float_encoding() {
    // Compare the numbers with their IEEE754 binary representations in double.
    assert_eq!(
        SegmentationUkmHelper::float_to_int64(0.5),
        0x3FE0_0000_0000_0000
    );
    assert_eq!(
        SegmentationUkmHelper::float_to_int64(0.25),
        0x3FD0_0000_0000_0000
    );
    assert_eq!(
        SegmentationUkmHelper::float_to_int64(0.125),
        0x3FC0_0000_0000_0000
    );
    assert_eq!(
        SegmentationUkmHelper::float_to_int64(0.75),
        0x3FE8_0000_0000_0000
    );
    assert_eq!(
        SegmentationUkmHelper::float_to_int64(1.0),
        0x3FF0_0000_0000_0000
    );
    assert_eq!(SegmentationUkmHelper::float_to_int64(0.0), 0);
    assert_eq!(
        SegmentationUkmHelper::float_to_int64(10.0),
        0x4024_0000_0000_0000
    );
}

/// The float that an encoded int64 stands for.
fn int64_to_float(encoded: i64) -> f32 {
    f64::from_bits(encoded as u64) as f32
}

/// Tests that floats encoded can be properly decoded later.
#[test]
fn float_encode_decode() {
    for tensor in [0.1f32, 0.5, 0.88, 0.01] {
        let decoded = int64_to_float(SegmentationUkmHelper::float_to_int64(tensor));
        assert!((tensor - decoded).abs() < 1e-5);
    }
    assert_eq!(
        0.0,
        int64_to_float(SegmentationUkmHelper::float_to_int64(0.0))
    );
    assert_eq!(
        1.0,
        int64_to_float(SegmentationUkmHelper::float_to_int64(1.0))
    );
}

/// Tests that there are too many input tensors to record.
#[test]
fn too_many_input_tensors() {
    let mut fixture = Fixture::new();
    let helper = fixture.set_sampling_rate(1);
    let name = "SegmentationPlatform.StructuredMetrics.TooManyTensors.Count";
    let before = histograms().samples(name);

    let input_tensors = vec![0.1f32; 100];
    let source_id = helper.record_model_execution_result(
        SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB,
        101,
        &input_tensors,
        &[0.6],
    );

    assert_eq!(source_id, INVALID_SOURCE_ID);
    let samples = histograms().samples(name);
    assert_eq!(samples.len(), before.len() + 1);
    assert_eq!(samples.last().copied(), Some(100));
}

/// Tests output validation for `RecordTrainingData`.
#[test]
fn outputs_validation() {
    let fixture = Fixture::new();
    let helper = SegmentationUkmHelper::new(&fixture.feature_list);
    let input_tensors = [0.1];
    let outputs = [1.0, 0.0];

    // outputs, output_indexes size doesn't match.
    let source_id = helper.record_training_data(
        SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB,
        101,
        INVALID_SOURCE_ID,
        &input_tensors,
        &outputs,
        &[0],
        Some(&prediction_result(None)),
        None,
    );
    assert_eq!(source_id, INVALID_SOURCE_ID);

    // output_indexes value too large.
    let source_id = helper.record_training_data(
        SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB,
        101,
        INVALID_SOURCE_ID,
        &input_tensors,
        &outputs,
        &[100, 1000],
        Some(&prediction_result(None)),
        None,
    );
    assert_eq!(source_id, INVALID_SOURCE_ID);

    // Valid outputs.
    let source_id = helper.record_training_data(
        SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB,
        101,
        INVALID_SOURCE_ID,
        &input_tensors,
        &outputs,
        &[3, 0],
        Some(&prediction_result(None)),
        None,
    );
    assert_ne!(source_id, INVALID_SOURCE_ID);
}

#[test]
fn allowed_to_upload_data() {
    let mut local_state = FakeLocalState::default();
    let clock = TestClock::default();
    clock.set_now(super::time_now());

    // If pref is not initialized, AllowedToUploadData() always return false.
    assert!(!SegmentationUkmHelper::allowed_to_upload_data(
        &local_state,
        TimeDelta::from_secs(1),
        &clock
    ));

    local_state.set_pref_time(SEGMENTATION_UKM_MOST_RECENT_ALLOWED_TIME_KEY, clock.now());
    assert!(!SegmentationUkmHelper::allowed_to_upload_data(
        &local_state,
        TimeDelta::from_secs(1),
        &clock
    ));

    clock.advance(TimeDelta::from_secs(10));
    assert!(SegmentationUkmHelper::allowed_to_upload_data(
        &local_state,
        TimeDelta::from_secs(1),
        &clock
    ));
    assert!(!SegmentationUkmHelper::allowed_to_upload_data(
        &local_state,
        TimeDelta::from_secs(11),
        &clock
    ));
}
