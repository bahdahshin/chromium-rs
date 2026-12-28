// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/segmentation_ukm_helper.{h,cc}`.
//!
//! The helper records the model executions and the training data of the
//! segments in UKM. The C++ is a singleton that reads the feature parameters
//! and the local state when it is used. Here the caller owns the helper, and
//! it passes the [`FeatureList`] to the calls that read a feature, and the
//! [`LocalStateHelper`] to [`SegmentationUkmHelper::allowed_to_upload_data`].
//! Recorded entries go to the UKM recorder that
//! `services_network_s8::...::ukm_recorder::get()` returns, as in C++.
//!
//! ## Differences from the C++
//!
//! - There is no `GetInstance()`. The C++ `base::NoDestructor` singleton is
//!   replaced by a value the caller creates with [`SegmentationUkmHelper::new`].
//! - `base::RandIntInclusive` is [`chromium_base::token::SystemRandom::int_in`].
//! - The metric names of the generated `Segmentation_ModelExecution` builder
//!   are written here as text: `OptimizationTarget`, `ModelVersion`, `Input0`
//!   to `Input49`, `PredictionResult1` to `PredictionResult10`,
//!   `ActualResult` and `ActualResult2` to `ActualResult10`, `OutputDelaySec`
//!   and `SelectionResult`. The event name is `Segmentation.ModelExecution`.
//!   The generated header and the UKM XML that names the event and its
//!   metrics are not in the source tree, so these names are not compared with
//!   them.
//! - The `VLOG(1)` line is built and dropped; no log is written.

use std::cell::RefCell;

use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::token::{Random, SystemRandom};
use chromium_proto::components::segmentation_platform::internal::proto::model_prediction::SegmentInfo;
use chromium_proto::components::segmentation_platform::public::proto::prediction_result::PredictionResult;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use components_segmentation_platform_s1::public::constants::MODEL_EXECUTION_SAMPLING_RATE_KEY;
use components_segmentation_platform_s2::internal::constants::SEGMENTATION_UKM_MOST_RECENT_ALLOWED_TIME_KEY;
use components_segmentation_platform_s2::internal::selection::segmentation_result_prefs::SelectedSegment;
use components_segmentation_platform_s2::public::features::{
    SEGMENTATION_DEFAULT_REPORTING_SEGMENTS, SEGMENTATION_PLATFORM_MODEL_EXECUTION_SAMPLING,
};
use components_segmentation_platform_s2::public::local_state_helper::LocalStateHelper;
use components_segmentation_platform_s6::segmentation_platform::internal::stats;
use services_metrics_s1::ukm_source_id::{no_url_source_id, SourceId, INVALID_SOURCE_ID};
use services_network_s8::metrics::public::cpp::ukm_entry_builder::UkmEntryBuilder;
use services_network_s8::metrics::public::cpp::ukm_recorder;

/// The UKM event of the model executions, `Segmentation_ModelExecution`.
const MODEL_EXECUTION_EVENT: &str = "Segmentation.ModelExecution";

/// The number of input metrics, `kSegmentationUkmInputMethods.size()`.
const INPUT_METRIC_COUNT: usize = 50;

/// The number of prediction result metrics, `kSegmentationUkmPredictionResultMethods.size()`.
const PREDICTION_RESULT_METRIC_COUNT: usize = 10;

/// The number of actual result (output) metrics, `kSegmentationUkmOutputMethods.size()`.
const ACTUAL_RESULT_METRIC_COUNT: usize = 10;

/// 1 out of 100 model executions is reported.
const DEFAULT_MODEL_EXECUTION_SAMPLING_RATE: i32 = 100;

/// The segments that upload their tensors by default, when the feature
/// `SEGMENTATION_DEFAULT_REPORTING_SEGMENTS` is on. The models of these
/// segments are to move to the `upload_tensors` metadata, as the C++ notes.
const DEFAULT_ALLOWED_SEGMENT_IDS: [SegmentId; 4] = [
    SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB,
    SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHARE,
    SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_VOICE,
    SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_DUMMY,
];

/// `GetModelExecutionSamplingRate()`: the parameter of the feature, or the
/// default when it is missing or is not a number.
fn get_model_execution_sampling_rate(feature_list: &FeatureList) -> i32 {
    feature_list
        .param(
            &SEGMENTATION_PLATFORM_MODEL_EXECUTION_SAMPLING,
            MODEL_EXECUTION_SAMPLING_RATE_KEY,
        )
        .and_then(|value| value.parse::<i32>().ok())
        .unwrap_or(DEFAULT_MODEL_EXECUTION_SAMPLING_RATE)
}

/// `base::Time::Now()`, as the other ports take it from the system clock.
fn time_now() -> Time {
    let since_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// `GetDebugString(input_tensor, outputs)`: the text of the `VLOG` of the
/// training data.
fn get_debug_string(input_tensor: &[f32], outputs: &[f32]) -> String {
    let mut out = String::from("Inputs: ");
    for (j, value) in input_tensor.iter().enumerate() {
        out.push_str(&format!("{j}:{value} "));
    }
    out.push_str(" Outputs: ");
    for (j, value) in outputs.iter().enumerate() {
        out.push_str(&format!("{j}:{value} "));
    }
    out
}

/// `Segmentation_ModelExecution`: the builder of the model execution event,
/// with the setters of the generated class.
struct ModelExecutionBuilder {
    builder: UkmEntryBuilder,
}

impl ModelExecutionBuilder {
    /// `Segmentation_ModelExecution(source_id)`.
    fn new(source_id: SourceId) -> Self {
        Self {
            builder: UkmEntryBuilder::new(source_id, MODEL_EXECUTION_EVENT),
        }
    }

    /// `SetOptimizationTarget(value)`.
    fn set_optimization_target(&mut self, value: i64) -> &mut Self {
        self.builder.set_metric("OptimizationTarget", value);
        self
    }

    /// `SetModelVersion(value)`.
    fn set_model_version(&mut self, value: i64) -> &mut Self {
        self.builder.set_metric("ModelVersion", value);
        self
    }

    /// `SetInput<index>(value)`.
    fn set_input(&mut self, index: usize, value: i64) -> &mut Self {
        self.builder.set_metric(&format!("Input{index}"), value);
        self
    }

    /// `SetPredictionResult<index + 1>(value)`.
    fn set_prediction_result(&mut self, index: usize, value: i64) -> &mut Self {
        self.builder
            .set_metric(&format!("PredictionResult{}", index + 1), value);
        self
    }

    /// `SetActualResult` for index 0, `SetActualResult<index + 1>` after.
    fn set_actual_result(&mut self, index: usize, value: i64) -> &mut Self {
        let name = if index == 0 {
            "ActualResult".to_owned()
        } else {
            format!("ActualResult{}", index + 1)
        };
        self.builder.set_metric(&name, value);
        self
    }

    /// `SetOutputDelaySec(value)`.
    fn set_output_delay_sec(&mut self, value: i64) -> &mut Self {
        self.builder.set_metric("OutputDelaySec", value);
        self
    }

    /// `SetSelectionResult(value)`.
    fn set_selection_result(&mut self, value: i64) -> &mut Self {
        self.builder.set_metric("SelectionResult", value);
        self
    }

    /// `Record(UkmRecorder::Get())`.
    fn record(&mut self) {
        let recorder = ukm_recorder::get();
        self.builder.record(recorder.as_deref());
    }
}

thread_local! {
    /// The helper of this thread, for `GetInstance()`. It has the sampling rate
    /// of the default feature list, which is the default rate.
    static INSTANCE: RefCell<SegmentationUkmHelper> =
        RefCell::new(SegmentationUkmHelper::new(&FeatureList::default()));
}

/// `SegmentationUkmHelper`: records the model executions and the training data
/// of the segments in UKM.
#[derive(Clone, Copy, Debug)]
pub struct SegmentationUkmHelper {
    /// `sampling_rate_`: one out of this many executions is recorded. Zero
    /// records none.
    sampling_rate: i32,
}

impl SegmentationUkmHelper {
    /// `SegmentationUkmHelper()`: reads the sampling rate of `feature_list`.
    pub fn new(feature_list: &FeatureList) -> Self {
        let mut helper = Self { sampling_rate: 0 };
        helper.initialize(feature_list);
        helper
    }

    /// `GetInstance()`: calls `f` with the helper of this thread. The C++ helper
    /// of the process is replaced by one per thread.
    pub fn get_instance<R>(f: impl FnOnce(&SegmentationUkmHelper) -> R) -> R {
        INSTANCE.with(|instance| f(&instance.borrow()))
    }

    /// `Initialize()`: reads the sampling rate again.
    pub fn initialize(&mut self, feature_list: &FeatureList) {
        self.sampling_rate = get_model_execution_sampling_rate(feature_list);
        debug_assert!(self.sampling_rate >= 0);
    }

    /// `RecordModelExecutionResult(segment_id, model_version, input_tensor,
    /// results)`, and returns the UKM source ID, which is the one without a URL
    /// when the execution is recorded, and the invalid one when the inputs do
    /// not fit in the event.
    ///
    /// # Panics
    ///
    /// Panics when there are more results than prediction result metrics. The
    /// C++ CHECKs this.
    pub fn record_model_execution_result(
        &self,
        segment_id: SegmentId,
        model_version: i64,
        input_tensor: &[f32],
        results: &[f32],
    ) -> SourceId {
        let source_id = no_url_source_id();

        // Do some sampling before sending out UKM.
        if self.sampling_rate == 0 {
            return source_id;
        }
        if SystemRandom.int_in(1, self.sampling_rate) > 1 {
            return source_id;
        }

        let mut execution_result = ModelExecutionBuilder::new(source_id);

        // Add inputs to ukm message.
        if !Self::add_inputs_to_ukm(
            &mut execution_result,
            segment_id,
            model_version,
            input_tensor,
        ) {
            return INVALID_SOURCE_ID;
        }

        Self::add_prediction_result_to_ukm_model_execution(&mut execution_result, results);
        execution_result.record();
        source_id
    }

    /// `RecordTrainingData(segment_id, model_version, ukm_source_id,
    /// input_tensor, outputs, output_indexes, prediction_result,
    /// selected_segment)`. It returns the UKM source ID of the recorded data,
    /// or the invalid one when nothing is recorded.
    ///
    /// # Panics
    ///
    /// Panics when there are more prediction results than prediction result
    /// metrics, as [`SegmentationUkmHelper::record_model_execution_result`].
    #[allow(clippy::too_many_arguments)]
    pub fn record_training_data(
        &self,
        segment_id: SegmentId,
        model_version: i64,
        ukm_source_id: SourceId,
        input_tensor: &[f32],
        outputs: &[f32],
        output_indexes: &[i32],
        prediction_result: Option<&PredictionResult>,
        selected_segment: Option<&SelectedSegment>,
    ) -> SourceId {
        let source_id = if ukm_source_id != INVALID_SOURCE_ID {
            ukm_source_id
        } else {
            no_url_source_id()
        };

        let mut execution_result = ModelExecutionBuilder::new(source_id);

        if !Self::add_inputs_to_ukm(
            &mut execution_result,
            segment_id,
            model_version,
            input_tensor,
        ) {
            return INVALID_SOURCE_ID;
        }

        if !Self::add_outputs_to_ukm(&mut execution_result, outputs, output_indexes) {
            return INVALID_SOURCE_ID;
        }

        if let Some(prediction) = prediction_result {
            if !prediction.result.is_empty() {
                Self::add_prediction_result_to_ukm_model_execution(
                    &mut execution_result,
                    &prediction.result,
                );
                let timestamp_us = prediction.timestamp_us.unwrap_or(0);
                let prediction_time = Time::from_origin(TimeDelta::from_micros(timestamp_us));
                execution_result.set_output_delay_sec((time_now() - prediction_time).in_secs());
            }
        }

        if let Some(selected) = selected_segment {
            execution_result.set_selection_result(i64::from(selected.segment_id.0));
            execution_result.set_output_delay_sec((time_now() - selected.selection_time).in_secs());
        }

        // The C++ `VLOG(1)` line. No log sink is written here, so the text is
        // built and dropped.
        let _ = get_debug_string(input_tensor, outputs);
        execution_result.record();
        source_id
    }

    /// `IsUploadRequested(segment_info)`: the segment uploads its tensors when
    /// its metadata says so, or when it is a default reporting segment and that
    /// feature is on in `feature_list`.
    pub fn is_upload_requested(
        &self,
        feature_list: &FeatureList,
        segment_info: &SegmentInfo,
    ) -> bool {
        let upload_tensors = segment_info
            .model_metadata
            .as_ref()
            .and_then(|metadata| metadata.upload_tensors)
            .unwrap_or(false);
        let segment_id = segment_info.segment_id.unwrap_or_default();
        upload_tensors
            || (feature_list.is_enabled(&SEGMENTATION_DEFAULT_REPORTING_SEGMENTS)
                && DEFAULT_ALLOWED_SEGMENT_IDS.contains(&segment_id))
    }

    /// `FloatToInt64(f)`: the bits of `f` as an IEEE 754 double, read as an
    /// int64.
    pub fn float_to_int64(f: f32) -> i64 {
        // Encode the float number in IEEE754 double precision.
        f64::from(f).to_bits() as i64
    }

    /// `AllowedToUploadData(signal_storage_length, clock)`: true when the user
    /// granted the consent at least `signal_storage_length` before now. The
    /// consent time is in `local_state`. It is false when the time is not set.
    pub fn allowed_to_upload_data(
        local_state: &dyn LocalStateHelper,
        signal_storage_length: TimeDelta,
        clock: &dyn Clock,
    ) -> bool {
        let most_recent_allowed =
            local_state.get_pref_time(SEGMENTATION_UKM_MOST_RECENT_ALLOWED_TIME_KEY);

        // If the local state is never set, return false.
        if most_recent_allowed.is_null() || most_recent_allowed == Time::MAX {
            return false;
        }

        most_recent_allowed + signal_storage_length < clock.now()
    }

    /// `AddPredictionResultToUkmModelExecution`.
    fn add_prediction_result_to_ukm_model_execution(
        model_execution: &mut ModelExecutionBuilder,
        results: &[f32],
    ) {
        assert!(
            results.len() <= PREDICTION_RESULT_METRIC_COUNT,
            "more prediction results than the UKM event has"
        );
        for (i, result) in results.iter().enumerate() {
            model_execution.set_prediction_result(i, Self::float_to_int64(*result));
        }
    }

    /// `AddInputsToUkm`: false, and nothing else is recorded, when there are
    /// too many input tensors.
    fn add_inputs_to_ukm(
        ukm_builder: &mut ModelExecutionBuilder,
        segment_id: SegmentId,
        model_version: i64,
        input_tensor: &[f32],
    ) -> bool {
        if input_tensor.len() > INPUT_METRIC_COUNT {
            // Don't record UKM if there are too many tensors.
            stats::record_too_many_input_tensors(
                i32::try_from(input_tensor.len()).unwrap_or(i32::MAX),
            );
            return false;
        }

        ukm_builder
            .set_optimization_target(i64::from(segment_id.0))
            .set_model_version(model_version);
        for (i, value) in input_tensor.iter().enumerate() {
            ukm_builder.set_input(i, Self::float_to_int64(*value));
        }
        true
    }

    /// `AddOutputsToUkm`: each output goes to the metric of its index. False,
    /// and nothing is recorded, when the sizes differ or an index is out of
    /// range.
    fn add_outputs_to_ukm(
        ukm_builder: &mut ModelExecutionBuilder,
        outputs: &[f32],
        output_indexes: &[i32],
    ) -> bool {
        debug_assert!(!outputs.is_empty());
        if outputs.len() != output_indexes.len() {
            return false;
        }

        if outputs.len() > ACTUAL_RESULT_METRIC_COUNT {
            return false;
        }

        for (value, index) in outputs.iter().zip(output_indexes) {
            // A negative index is not a valid index, as the C++ conversion to
            // size_t makes it too large.
            let Ok(index) = usize::try_from(*index) else {
                return false;
            };
            if index >= ACTUAL_RESULT_METRIC_COUNT {
                return false;
            }
            ukm_builder.set_actual_result(index, Self::float_to_int64(*value));
        }
        true
    }
}

#[cfg(test)]
mod tests;
