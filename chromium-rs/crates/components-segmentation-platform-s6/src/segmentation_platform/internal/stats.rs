// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/stats.{h,cc}`.
//!
//! Every `Record*` function writes to the histograms of the current thread,
//! which [`histograms`] returns. The C++ writes to the global UMA system. Each
//! sample is recorded as the integer that C++ records: a boolean as 0 or 1, an
//! enum as its value, a time as milliseconds, and a float as the value that the
//! C++ converts to `int`.
//!
//! Differences from the C++:
//! - The overloads of `RecordModelExecutionResult` have different names:
//!   [`record_model_execution_result`] for the float result and
//!   [`record_model_execution_result_with_config`] for the classifier result.
//! - `RecordModelUpdateTimeDifference` takes the current time as `now`, since
//!   this crate has no clock of its own.
//! - `VLOG` messages are not written.
//! - `DCHECK_CALLED_ON_VALID_SEQUENCE` is not checked. The recorder is per
//!   thread, so it runs on one sequence.
//! - `BackgroundUmaRecorder::GetInstance` returns the recorder of the current
//!   thread. Its background sequence is a [`TaskQueue`] that the caller runs.
//! - `NOTREACHED()` is `unreachable!`. Each function that has one says so under
//!   "# Panics".

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::{
    ModelSource, SegmentationModelMetadata_OutputDescription,
};
use chromium_proto::components::segmentation_platform::public::proto::output_config::{
    OutputConfig, Predictor_PredictorTypeOneof,
};
use chromium_proto::components::segmentation_platform::public::proto::prediction_result::PredictionResult;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s1::public::constants::{
    segment_id_to_histogram_variant, ADAPTIVE_TOOLBAR_SEGMENTATION_KEY,
};
use components_segmentation_platform_s1::public::model_provider::Response;
use components_segmentation_platform_s2::internal::execution::model_execution_status::ModelExecutionStatus;
use components_segmentation_platform_s2::public::segment_selection_result::SegmentSelectionResult;
use components_segmentation_platform_s3::internal::metadata::metadata_utils::ValidationResult;
use components_segmentation_platform_s4::segmentation_platform::internal::post_processor::PostProcessor;

use crate::segmentation_platform::internal::selection::segment_result_provider::ResultState;

thread_local! {
    /// The histograms of this thread. Clones share the samples.
    static HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
}

/// Returns the histograms of this thread, which the `Record*` functions write to.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}

fn record(name: &str, sample: i64) {
    HISTOGRAMS.with(|histograms| histograms.borrow().record(name, sample));
}

/// `base::Time`-free form of the histogram time: `UmaHistogramTimes` records
/// milliseconds.
fn time_sample(duration: TimeDelta) -> i64 {
    duration.in_millis()
}

/// `base::ClampRound<int>`: rounds half away from zero, makes NaN zero, and
/// saturates to the range of `int`.
fn clamp_round(value: f32) -> i64 {
    if value.is_nan() {
        return 0;
    }
    let rounded = value.round();
    // `i32::MAX as f32` is 2^31, which is outside `int`, so the upper limit is
    // checked with `>=` before the cast.
    if rounded >= i32::MAX as f32 {
        i64::from(i32::MAX)
    } else if rounded <= i32::MIN as f32 {
        i64::from(i32::MIN)
    } else {
        rounded as i64
    }
}

/// `AdaptiveToolbarButtonVariant` in enums.xml. The `kUnknown` value is not
/// produced by any function here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AdaptiveToolbarButtonVariant {
    None = 1,
    NewTab = 2,
    Share = 3,
    Voice = 4,
}

/// `AdaptiveToolbarSegmentSwitch`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdaptiveToolbarSegmentSwitch {
    Unknown = 0,
    NoneToNewTab = 1,
    NoneToShare = 2,
    NoneToVoice = 3,
    NewTabToNone = 4,
    ShareToNone = 5,
    VoiceToNone = 6,
    NewTabToShare = 7,
    NewTabToVoice = 8,
    ShareToNewTab = 9,
    ShareToVoice = 10,
    VoiceToNewTab = 11,
    VoiceToShare = 12,
}

impl AdaptiveToolbarSegmentSwitch {
    /// `AdaptiveToolbarSegmentSwitch::kMaxValue`.
    pub const MAX_VALUE: Self = Self::VoiceToShare;
}

/// `BooleanSegmentSwitch`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BooleanSegmentSwitch {
    Unknown = 0,
    NoneToEnabled = 1,
    EnabledToNone = 2,
}

impl BooleanSegmentSwitch {
    /// `BooleanSegmentSwitch::kMaxValue`.
    pub const MAX_VALUE: Self = Self::EnabledToNone;
}

/// `SegmentationSelectionFailureReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentationSelectionFailureReason {
    DeprecatedPlatformDisabled = 0,
    SelectionAvailableInPrefs = 1,
    ServerModelDatabaseScoreNotReady = 2,
    ServerModelSignalsNotCollected = 3,
    SelectionTtlNotExpired = 4,
    AtLeastOneModelFailedExecution = 5,
    AtLeastOneModelNeedsMoreSignals = 6,
    AtLeastOneModelWithInvalidMetadata = 7,
    FailedToSaveModelResult = 8,
    InvalidSelectionResultInPrefs = 9,
    DbInitFailure = 10,
    ServerModelSegmentInfoNotAvailable = 11,
    DefaultModelSignalsNotCollected = 12,
    DefaultModelExecutionFailed = 13,
    DefaultModelSegmentInfoNotAvailable = 14,
    ServerModelExecutionFailed = 15,
    SelectionAvailableInProtoPrefs = 16,
    InvalidSelectionResultInProtoPrefs = 17,
    ProtoPrefsUpdateNotRequired = 18,
    ProtoPrefsUpdated = 19,
    ServerModelDatabaseScoreUsed = 20,
    DefaultModelExecutionScoreUsed = 21,
    ServerModelExecutionScoreUsed = 22,
    MultiOutputNotSupported = 23,
    OnDemandModelExecutionFailed = 24,
    ClassificationResultFromPrefs = 25,
    ClassificationResultNotAvailableInPrefs = 26,
    DefaultModelDatabaseScoreUsed = 27,
    DefaultModelDatabaseScoreNotReady = 28,
    CachedResultUnavailableExecutingOndemand = 29,
    OnDemandExecutionFailedReturningCachedResult = 30,
}

impl SegmentationSelectionFailureReason {
    /// `SegmentationSelectionFailureReason::kMaxValue`.
    pub const MAX_VALUE: Self = Self::OnDemandExecutionFailedReturningCachedResult;
}

/// `FeatureProcessingError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeatureProcessingError {
    UkmEngineDisabled = 0,
    UmaValidationError = 1,
    SqlValidationError = 2,
    CustomInputError = 3,
    SqlBindValuesError = 4,
    SqlQueryRunError = 5,
    ResultTensorError = 6,
    Success = 7,
}

impl FeatureProcessingError {
    /// `FeatureProcessingError::kMaxValue`.
    pub const MAX_VALUE: Self = Self::Success;
}

/// `SegmentationModelAvailability`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentationModelAvailability {
    ModelHandlerCreated = 0,
    ModelAvailable = 1,
    MetadataInvalid = 2,
    NoModelAvailable = 3,
}

impl SegmentationModelAvailability {
    /// `SegmentationModelAvailability::kMaxValue`.
    pub const MAX_VALUE: Self = Self::NoModelAvailable;
}

/// `TrainingDataCollectionEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrainingDataCollectionEvent {
    ImmediateCollectionStart = 0,
    ImmediateCollectionSuccess = 1,
    ModelInfoMissing = 2,
    MetadataValidationFailed = 3,
    GetInputTensorsFailed = 4,
    NotEnoughCollectionTime = 5,
    UkmReportingFailed = 6,
    PartialDataNotAllowed = 7,
    ContinousCollectionStart = 8,
    ContinousCollectionSuccess = 9,
    CollectAndStoreInputsSuccess = 10,
    ObservationTimeReached = 11,
    DelayedTaskPosted = 12,
    ImmediateObservationPosted = 13,
    WaitingForNonDelayedTrigger = 14,
    HistogramTriggerHit = 15,
    NoSegmentInfo = 16,
    DisallowedForRecording = 17,
    ObservationDisallowed = 18,
    TrainingDataMissing = 19,
    OnDecisionTimeTypeMistmatch = 20,
    DelayTriggerSampled = 21,
    ContinousExactPredictionTimeCollectionStart = 22,
    ContinousExactPredictionTimeCollectionSuccess = 23,
}

impl TrainingDataCollectionEvent {
    /// `TrainingDataCollectionEvent::kMaxValue`.
    pub const MAX_VALUE: Self = Self::ContinousExactPredictionTimeCollectionSuccess;
}

/// `GetOptimizationTargetOutputDescription`. Only for legacy models without a
/// return type in their metadata.
fn get_optimization_target_output_description(
    segment_id: SegmentId,
) -> SegmentationModelMetadata_OutputDescription {
    match segment_id {
        SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_VOICE
        | SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB
        | SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHARE
        | SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_DUMMY
        | SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_CHROME_START_ANDROID
        | SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_CHROME_LOW_USER_ENGAGEMENT
        | SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_FEED_USER
        | SegmentId::OPTIMIZATION_TARGET_CONTEXTUAL_PAGE_ACTION_PRICE_TRACKING
        | SegmentId::OPTIMIZATION_TARGET_WEB_APP_INSTALLATION_PROMO
        | SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_COMPOSE_PROMOTION => {
            SegmentationModelMetadata_OutputDescription::RETURN_TYPE_PROBABILITY
        }
        SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SEARCH_USER
        | SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_TABLET_PRODUCTIVITY_USER
        | SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_IOS_MODULE_RANKER
        | SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_ANDROID_HOME_MODULE_RANKER => {
            SegmentationModelMetadata_OutputDescription::RETURN_TYPE_MULTISEGMENT
        }
        _ => SegmentationModelMetadata_OutputDescription::UNKNOWN_RETURN_TYPE,
    }
}

/// `OptimizationTargetToAdaptiveToolbarButtonVariant`.
///
/// # Panics
///
/// Panics for a segment id that is not one of the adaptive toolbar targets,
/// as `NOTREACHED()` does in C++.
fn optimization_target_to_adaptive_toolbar_button_variant(
    segment_id: SegmentId,
) -> AdaptiveToolbarButtonVariant {
    match segment_id {
        SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB => AdaptiveToolbarButtonVariant::NewTab,
        SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHARE => AdaptiveToolbarButtonVariant::Share,
        SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_VOICE => AdaptiveToolbarButtonVariant::Voice,
        SegmentId::OPTIMIZATION_TARGET_UNKNOWN => AdaptiveToolbarButtonVariant::None,
        _ => unreachable!("not an adaptive toolbar target: {}", segment_id.0),
    }
}

/// `GetBooleanSegmentSwitch`.
fn get_boolean_segment_switch(
    new_selection: SegmentId,
    previous_selection: SegmentId,
) -> BooleanSegmentSwitch {
    if new_selection != SegmentId::OPTIMIZATION_TARGET_UNKNOWN
        && previous_selection == SegmentId::OPTIMIZATION_TARGET_UNKNOWN
    {
        BooleanSegmentSwitch::NoneToEnabled
    } else if new_selection == SegmentId::OPTIMIZATION_TARGET_UNKNOWN
        && previous_selection != SegmentId::OPTIMIZATION_TARGET_UNKNOWN
    {
        BooleanSegmentSwitch::EnabledToNone
    } else {
        BooleanSegmentSwitch::Unknown
    }
}

/// `GetAdaptiveToolbarSegmentSwitch`.
///
/// # Panics
///
/// Panics for a pair of selections that the C++ does not list, as
/// `NOTREACHED()` does in C++.
fn get_adaptive_toolbar_segment_switch(
    new_selection: SegmentId,
    previous_selection: SegmentId,
) -> AdaptiveToolbarSegmentSwitch {
    use AdaptiveToolbarSegmentSwitch as S;
    let none = SegmentId::OPTIMIZATION_TARGET_UNKNOWN;
    let new_tab = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB;
    let share = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHARE;
    let voice = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_VOICE;
    let result = match (previous_selection, new_selection) {
        (p, n) if p == none && n == new_tab => Some(S::NoneToNewTab),
        (p, n) if p == none && n == share => Some(S::NoneToShare),
        (p, n) if p == none && n == voice => Some(S::NoneToVoice),
        (p, n) if p == new_tab && n == none => Some(S::NewTabToNone),
        (p, n) if p == new_tab && n == share => Some(S::NewTabToShare),
        (p, n) if p == new_tab && n == voice => Some(S::NewTabToVoice),
        (p, n) if p == share && n == none => Some(S::ShareToNone),
        (p, n) if p == share && n == new_tab => Some(S::ShareToNewTab),
        (p, n) if p == share && n == voice => Some(S::ShareToVoice),
        (p, n) if p == voice && n == none => Some(S::VoiceToNone),
        (p, n) if p == voice && n == new_tab => Some(S::VoiceToNewTab),
        (p, n) if p == voice && n == share => Some(S::VoiceToShare),
        _ => None,
    };
    result.unwrap_or_else(|| {
        unreachable!(
            "no switch from {} to {}",
            previous_selection.0, new_selection.0
        )
    })
}

/// `ModelExecutionStatusToHistogramVariant`. `None` means that the execution
/// was skipped, and no duration is recorded.
fn model_execution_status_to_histogram_variant(
    status: ModelExecutionStatus,
) -> Option<&'static str> {
    match status {
        ModelExecutionStatus::Success => Some("Success"),
        ModelExecutionStatus::ExecutionError => Some("ExecutionError"),
        // Only record duration histograms when tflite model is executed. These
        // cases mean the execution was skipped.
        ModelExecutionStatus::SkippedInvalidMetadata
        | ModelExecutionStatus::SkippedModelNotReady
        | ModelExecutionStatus::SkippedHasFreshResults
        | ModelExecutionStatus::SkippedNotEnoughSignals
        | ModelExecutionStatus::SkippedResultNotExpired
        | ModelExecutionStatus::FailedToSaveResultAfterSuccess => None,
    }
}

/// `SignalTypeToHistogramVariant`.
///
/// # Panics
///
/// Panics for a signal type that is not listed, as `NOTREACHED()` does in C++.
fn signal_type_to_histogram_variant(signal_type: SignalType) -> &'static str {
    match signal_type {
        SignalType::USER_ACTION => "UserAction",
        SignalType::HISTOGRAM_ENUM => "HistogramEnum",
        SignalType::HISTOGRAM_VALUE => "HistogramValue",
        _ => unreachable!("unlisted signal type: {}", signal_type.0),
    }
}

/// `ZeroValueFraction`: the fraction of zero values, or 0 for an empty tensor.
fn zero_value_fraction(tensor: &[f32]) -> f32 {
    if tensor.is_empty() {
        return 0.0;
    }
    let zero_values = tensor.iter().filter(|&&feature| feature == 0.0).count();
    zero_values as f32 / tensor.len() as f32
}

/// `GetModelSourceAsString`. For server models the name is empty, to keep the
/// names used before.
fn get_model_source_as_string(model_source: ModelSource) -> &'static str {
    if model_source == ModelSource::DEFAULT_MODEL_SOURCE {
        "Default"
    } else {
        ""
    }
}

/// `RecordModelUpdateTimeDifference`. `model_update_time` is seconds since the
/// Windows epoch, and zero means the data was persisted before M101 and has no
/// time. `now` is the current time.
pub fn record_model_update_time_difference(
    segment_id: SegmentId,
    model_update_time: i64,
    now: Time,
) {
    // |model_update_time| might be empty for data persisted before M101.
    if model_update_time != 0 {
        let model_updated_time = Time::from_origin(TimeDelta::from_secs(model_update_time));
        record(
            &format!(
                "SegmentationPlatform.Init.ModelUpdatedTimeDifferenceInDays.{}",
                segment_id_to_histogram_variant(segment_id)
            ),
            (now - model_updated_time).in_days(),
        );
    }
}

/// `RecordSegmentSelectionComputed`.
pub fn record_segment_selection_computed(
    config: &Config,
    new_selection: SegmentId,
    previous_selection: Option<SegmentId>,
) {
    let is_adaptive_toolbar = config.segmentation_key == ADAPTIVE_TOOLBAR_SEGMENTATION_KEY;
    // Special case adaptive toolbar since it already has histograms being
    // recorded and updating names will affect current work.
    if is_adaptive_toolbar {
        record(
            "SegmentationPlatform.AdaptiveToolbar.SegmentSelection.Computed",
            optimization_target_to_adaptive_toolbar_button_variant(new_selection) as i64,
        );
    }

    let computed_hist = format!(
        "SegmentationPlatform.{}.SegmentSelection.Computed2",
        config.segmentation_uma_name
    );
    record(&computed_hist, i64::from(new_selection.0));

    let prev_segment = previous_selection.unwrap_or(SegmentId::OPTIMIZATION_TARGET_UNKNOWN);
    if prev_segment == new_selection || !config.auto_execute_and_cache {
        return;
    }

    let switched_hist = format!(
        "SegmentationPlatform.{}.SegmentSwitched",
        config.segmentation_uma_name
    );
    if is_adaptive_toolbar {
        record(
            &switched_hist,
            get_adaptive_toolbar_segment_switch(new_selection, prev_segment) as i64,
        );
    } else if config.is_boolean_segment {
        record(
            &switched_hist,
            get_boolean_segment_switch(new_selection, prev_segment) as i64,
        );
    }
    // The switched histogram is not recorded for other keys by default. The
    // client needs to write custom logic for other kinds of segments.
}

/// `RecordClassificationResultComputed`. Generic predictors are not recorded.
pub fn record_classification_result_computed(config: &Config, new_result: &PredictionResult) {
    if matches!(
        new_result.output_config().predictor().PredictorType,
        Some(Predictor_PredictorTypeOneof::GenericPredictor(_))
    ) {
        return;
    }
    let post_processor = PostProcessor::new();
    let new_result_top_label = post_processor.get_index_of_top_label(new_result);
    record(
        &format!(
            "SegmentationPlatform.{}.PostProcessing.TopLabel.Computed",
            config.segmentation_uma_name
        ),
        i64::from(new_result_top_label),
    );
}

/// `RecordClassificationResultUpdated`. Records a switch of the top label. A
/// `None` old result counts as label -2.
pub fn record_classification_result_updated(
    config: &Config,
    old_result: Option<&PredictionResult>,
    new_result: &PredictionResult,
) {
    let post_processor = PostProcessor::new();
    let new_result_top_label = post_processor.get_index_of_top_label(new_result);
    let old_result_top_label =
        old_result.map_or(-2, |old| post_processor.get_index_of_top_label(old));
    if old_result_top_label == new_result_top_label {
        return;
    }
    let switched_hist = format!(
        "SegmentationPlatform.{}.PostProcessing.TopLabel.Switched",
        config.segmentation_uma_name
    );
    // The old index is multiplied by 100 and the new index is added, so that
    // each kind of label switch has its own value. For example, for a 3-label
    // case, none -> label 0 is -200, label 1 -> label 0 is 100, and label 2 ->
    // label 1 is 201.
    let switch_value = old_result_top_label
        .wrapping_mul(100)
        .wrapping_add(new_result_top_label);
    record(&switched_hist, i64::from(switch_value));
}

/// `RecordMaintenanceCleanupSignalSuccessCount`.
pub fn record_maintenance_cleanup_signal_success_count(count: usize) {
    record(
        "SegmentationPlatform.Maintenance.CleanupSignalSuccessCount",
        count as i64,
    );
}

/// `RecordMaintenanceCompactionResult`.
pub fn record_maintenance_compaction_result(signal_type: SignalType, success: bool) {
    record(
        &format!(
            "SegmentationPlatform.Maintenance.CompactionResult.{}",
            signal_type_to_histogram_variant(signal_type)
        ),
        i64::from(success),
    );
}

/// `RecordMaintenanceSignalIdentifierCount`.
pub fn record_maintenance_signal_identifier_count(count: usize) {
    record(
        "SegmentationPlatform.Maintenance.SignalIdentifierCount",
        count as i64,
    );
}

/// `RecordModelDeliveryHasMetadata`.
pub fn record_model_delivery_has_metadata(segment_id: SegmentId, has_metadata: bool) {
    record(
        &format!(
            "SegmentationPlatform.ModelDelivery.HasMetadata.{}",
            segment_id_to_histogram_variant(segment_id)
        ),
        i64::from(has_metadata),
    );
}

/// `RecordModelDeliveryMetadataFeatureCount`.
pub fn record_model_delivery_metadata_feature_count(
    segment_id: SegmentId,
    model_source: ModelSource,
    count: usize,
) {
    record(
        &format!(
            "SegmentationPlatform.{}ModelDelivery.Metadata.FeatureCount.{}",
            get_model_source_as_string(model_source),
            segment_id_to_histogram_variant(segment_id)
        ),
        count as i64,
    );
}

/// `RecordModelDeliveryMetadataValidation`.
pub fn record_model_delivery_metadata_validation(
    segment_id: SegmentId,
    model_source: ModelSource,
    processed: bool,
    validation_result: ValidationResult,
) {
    // Should map to ValidationPhase variant string in
    // //tools/metrics/histograms/metadata/segmentation_platform/histograms.xml.
    let validation_phase = if processed { "Processed" } else { "Incoming" };
    record(
        &format!(
            "SegmentationPlatform.{}ModelDelivery.Metadata.Validation.{}.{}",
            get_model_source_as_string(model_source),
            validation_phase,
            segment_id_to_histogram_variant(segment_id)
        ),
        validation_result as i64,
    );
}

/// `RecordModelDeliveryReceived`.
pub fn record_model_delivery_received(segment_id: SegmentId, model_source: ModelSource) {
    record(
        &format!(
            "SegmentationPlatform.{}ModelDelivery.Received",
            get_model_source_as_string(model_source)
        ),
        i64::from(segment_id.0),
    );
}

/// `RecordModelDeliverySaveResult`.
pub fn record_model_delivery_save_result(
    segment_id: SegmentId,
    model_source: ModelSource,
    success: bool,
) {
    record(
        &format!(
            "SegmentationPlatform.{}ModelDelivery.SaveResult.{}",
            get_model_source_as_string(model_source),
            segment_id_to_histogram_variant(segment_id)
        ),
        i64::from(success),
    );
}

/// `RecordModelDeliveryDeleteResult`.
pub fn record_model_delivery_delete_result(
    segment_id: SegmentId,
    model_source: ModelSource,
    success: bool,
) {
    record(
        &format!(
            "SegmentationPlatform.{}ModelDelivery.DeleteResult.{}",
            get_model_source_as_string(model_source),
            segment_id_to_histogram_variant(segment_id)
        ),
        i64::from(success),
    );
}

/// `RecordModelDeliverySegmentIdMatches`.
pub fn record_model_delivery_segment_id_matches(
    segment_id: SegmentId,
    model_source: ModelSource,
    matches: bool,
) {
    record(
        &format!(
            "SegmentationPlatform.{}ModelDelivery.SegmentIdMatches.{}",
            get_model_source_as_string(model_source),
            segment_id_to_histogram_variant(segment_id)
        ),
        i64::from(matches),
    );
}

/// `RecordModelExecutionDurationFeatureProcessing`.
pub fn record_model_execution_duration_feature_processing(
    segment_id: SegmentId,
    duration: TimeDelta,
) {
    record(
        &format!(
            "SegmentationPlatform.ModelExecution.Duration.FeatureProcessing.{}",
            segment_id_to_histogram_variant(segment_id)
        ),
        time_sample(duration),
    );
}

/// `RecordModelExecutionDurationModel`.
pub fn record_model_execution_duration_model(
    segment_id: SegmentId,
    success: bool,
    duration: TimeDelta,
) {
    let status = if success {
        ModelExecutionStatus::Success
    } else {
        ModelExecutionStatus::ExecutionError
    };
    let Some(status_variant) = model_execution_status_to_histogram_variant(status) else {
        return;
    };
    record(
        &format!(
            "SegmentationPlatform.ModelExecution.Duration.Model.{}.{}",
            segment_id_to_histogram_variant(segment_id),
            status_variant
        ),
        time_sample(duration),
    );
}

/// `RecordModelExecutionDurationTotal`.
pub fn record_model_execution_duration_total(
    segment_id: SegmentId,
    status: ModelExecutionStatus,
    duration: TimeDelta,
) {
    let Some(status_variant) = model_execution_status_to_histogram_variant(status) else {
        return;
    };
    record(
        &format!(
            "SegmentationPlatform.ModelExecution.Duration.Total.{}.{}",
            segment_id_to_histogram_variant(segment_id),
            status_variant
        ),
        time_sample(duration),
    );
}

/// `RecordClassificationRequestTotalDuration`.
pub fn record_classification_request_total_duration(config: &Config, duration: TimeDelta) {
    record(
        &format!(
            "SegmentationPlatform.ClassificationRequest.TotalDuration2.{}",
            config.segmentation_uma_name
        ),
        time_sample(duration),
    );
}

/// `RecordOnDemandSegmentSelectionDuration`. The result is not recorded
/// separately: only the "Any" histogram is written, as in the C++.
pub fn record_on_demand_segment_selection_duration(
    config: &Config,
    _result: &SegmentSelectionResult,
    duration: TimeDelta,
) {
    let histogram_prefix = format!(
        "SegmentationPlatform.SegmentSelectionOnDemand.Duration.{}",
        config.segmentation_uma_name
    );
    record(&format!("{histogram_prefix}Any"), time_sample(duration));
}

/// `RecordModelExecutionResult` for a float result. The return type of the
/// model decides how the score is scaled.
pub fn record_model_execution_result(
    segment_id: SegmentId,
    result: f32,
    return_type: SegmentationModelMetadata_OutputDescription,
) {
    let return_type =
        if return_type == SegmentationModelMetadata_OutputDescription::UNKNOWN_RETURN_TYPE {
            get_optimization_target_output_description(segment_id)
        } else {
            return_type
        };
    let name = format!(
        "SegmentationPlatform.ModelExecution.Result.{}",
        segment_id_to_histogram_variant(segment_id)
    );
    if return_type == SegmentationModelMetadata_OutputDescription::RETURN_TYPE_MULTISEGMENT {
        // This type of model returns a score between 0 and 100.
        record(&name, clamp_round(result));
    } else if return_type == SegmentationModelMetadata_OutputDescription::RETURN_TYPE_INTEGER {
        // This type of model returns an unbounded float score.
        record(&name, i64::from(result as i32));
    } else {
        // All other models return a score between 0 and 1.
        record(&name, (result * 100.0) as i64);
    }
}

/// `RecordModelExecutionResult` for the output of a model, with its output
/// config.
///
/// # Panics
///
/// Panics when the predictor type of `output_config` is not set, as
/// `NOTREACHED()` does in C++.
pub fn record_model_execution_result_with_config(
    segment_id: SegmentId,
    result: &Response,
    output_config: &OutputConfig,
) {
    use Predictor_PredictorTypeOneof as P;
    // Only for binary and multi-class classifier, we treat the score as a
    // probability score and multiply by 100. For others, it's kept as is.
    let is_probability_score = match output_config.predictor().PredictorType {
        Some(P::BinaryClassifier(_)) | Some(P::MultiClassClassifier(_)) => true,
        Some(P::BinnedClassifier(_)) | Some(P::Regressor(_)) | Some(P::GenericPredictor(_)) => {
            false
        }
        None => unreachable!("the predictor type of the output config is not set"),
    };
    for (i, &score) in result.iter().enumerate() {
        let histogram_name = format!(
            "SegmentationPlatform.ModelExecution.Result.{}.{}",
            i,
            segment_id_to_histogram_variant(segment_id)
        );
        let scaled_model_score = if is_probability_score {
            clamp_round(score * 100.0)
        } else {
            clamp_round(score)
        };
        // The scaled histogram keeps its established name, and the raw and
        // scaled-by-100 histograms are added beside it, as in the C++.
        record(&histogram_name, scaled_model_score);
        record(&format!("{histogram_name}.Raw"), clamp_round(score));
        record(
            &format!("{histogram_name}.Scaled100"),
            clamp_round(score * 100.0),
        );
    }
}

/// `RecordModelExecutionSaveResult`.
pub fn record_model_execution_save_result(segment_id: SegmentId, success: bool) {
    record(
        &format!(
            "SegmentationPlatform.ModelExecution.SaveResult.{}",
            segment_id_to_histogram_variant(segment_id)
        ),
        i64::from(success),
    );
}

/// `RecordModelExecutionStatus`.
pub fn record_model_execution_status(
    segment_id: SegmentId,
    default_provider: bool,
    status: ModelExecutionStatus,
) {
    let name = if default_provider {
        format!(
            "SegmentationPlatform.ModelExecution.DefaultProvider.Status.{}",
            segment_id_to_histogram_variant(segment_id)
        )
    } else {
        format!(
            "SegmentationPlatform.ModelExecution.Status.{}",
            segment_id_to_histogram_variant(segment_id)
        )
    };
    record(&name, status as i64);
}

/// `RecordModelExecutionZeroValuePercent`. The sample is added through the
/// [`BackgroundUmaRecorder`], so it is written when the recorder flushes.
pub fn record_model_execution_zero_value_percent(segment_id: SegmentId, tensor: &[f32]) {
    let name = format!(
        "SegmentationPlatform.ModelExecution.ZeroValuePercent.{}",
        segment_id_to_histogram_variant(segment_id)
    );
    // The C++ converts the float percentage to `int` when it is bound.
    let value = (zero_value_fraction(tensor) * 100.0) as i64;
    BackgroundUmaRecorder::get_instance().add_metric(Box::new(move || {
        record(&name, value);
    }));
}

/// `RecordSignalDatabaseGetSamplesDatabaseEntryCount`.
pub fn record_signal_database_get_samples_database_entry_count(count: usize) {
    record(
        "SegmentationPlatform.SignalDatabase.GetSamples.DatabaseEntryCount",
        count as i64,
    );
}

/// `RecordSignalDatabaseGetSamplesResult`.
pub fn record_signal_database_get_samples_result(success: bool) {
    record(
        "SegmentationPlatform.SignalDatabase.GetSamples.Result",
        i64::from(success),
    );
}

/// `RecordSignalDatabaseGetSamplesSampleCount`.
pub fn record_signal_database_get_samples_sample_count(count: usize) {
    record(
        "SegmentationPlatform.SignalDatabase.GetSamples.SampleCount",
        count as i64,
    );
}

/// `RecordSegmentInfoDatabaseUpdateEntriesResult`.
pub fn record_segment_info_database_update_entries_result(segment_id: SegmentId, success: bool) {
    record(
        &format!(
            "SegmentationPlatform.SegmentInfoDatabase.ProtoDBUpdateResult.{}",
            segment_id_to_histogram_variant(segment_id)
        ),
        i64::from(success),
    );
}

/// `RecordSignalsListeningCount`: the user actions, and the histograms with
/// their signal type.
pub fn record_signals_listening_count(
    user_actions: &BTreeSet<u64>,
    histograms: &BTreeSet<(String, SignalType)>,
) {
    let user_action_count = user_actions.len() as i64;
    let mut histogram_enum_count: i64 = 0;
    let mut histogram_value_count: i64 = 0;
    for (_, signal_type) in histograms {
        if *signal_type == SignalType::HISTOGRAM_ENUM {
            histogram_enum_count += 1;
        }
        if *signal_type == SignalType::HISTOGRAM_VALUE {
            histogram_value_count += 1;
        }
    }
    record(
        &format!(
            "SegmentationPlatform.Signals.ListeningCount.{}",
            signal_type_to_histogram_variant(SignalType::USER_ACTION)
        ),
        user_action_count,
    );
    record(
        &format!(
            "SegmentationPlatform.Signals.ListeningCount.{}",
            signal_type_to_histogram_variant(SignalType::HISTOGRAM_ENUM)
        ),
        histogram_enum_count,
    );
    record(
        &format!(
            "SegmentationPlatform.Signals.ListeningCount.{}",
            signal_type_to_histogram_variant(SignalType::HISTOGRAM_VALUE)
        ),
        histogram_value_count,
    );
}

/// `RecordSegmentSelectionFailure`.
pub fn record_segment_selection_failure(
    config: &Config,
    reason: SegmentationSelectionFailureReason,
) {
    record(
        &format!(
            "SegmentationPlatform.SelectionFailedReason.{}",
            config.segmentation_uma_name
        ),
        reason as i64,
    );
}

/// `FeatureProcessingErrorToString`. The success value is "Other", as in the
/// C++ `default` case.
pub fn feature_processing_error_to_string(error: FeatureProcessingError) -> &'static str {
    match error {
        FeatureProcessingError::UkmEngineDisabled => "UkmEngineDisabled",
        FeatureProcessingError::UmaValidationError => "UmaValidationError",
        FeatureProcessingError::SqlValidationError => "SqlValidationError",
        FeatureProcessingError::CustomInputError => "CustomInputError",
        FeatureProcessingError::SqlBindValuesError => "SqlBindValuesError",
        FeatureProcessingError::SqlQueryRunError => "SqlQueryRunError",
        FeatureProcessingError::ResultTensorError => "ResultTensorError",
        FeatureProcessingError::Success => "Other",
    }
}

/// `RecordFeatureProcessingError`.
pub fn record_feature_processing_error(segment_id: SegmentId, error: FeatureProcessingError) {
    record(
        &format!(
            "SegmentationPlatform.FeatureProcessing.Error.{}",
            segment_id_to_histogram_variant(segment_id)
        ),
        error as i64,
    );
}

/// `RecordModelAvailability`.
pub fn record_model_availability(
    segment_id: SegmentId,
    availability: SegmentationModelAvailability,
) {
    record(
        &format!(
            "SegmentationPlatform.ModelAvailability.{}",
            segment_id_to_histogram_variant(segment_id)
        ),
        availability as i64,
    );
}

/// `RecordTooManyInputTensors`.
pub fn record_too_many_input_tensors(tensor_size: i32) {
    record(
        "SegmentationPlatform.StructuredMetrics.TooManyTensors.Count",
        i64::from(tensor_size),
    );
}

/// `TrainingDataCollectionEventToErrorMsg`.
pub fn training_data_collection_event_to_error_msg(
    event: TrainingDataCollectionEvent,
) -> &'static str {
    use TrainingDataCollectionEvent as E;
    match event {
        E::ImmediateCollectionStart => "Immediate Collection Start",
        E::ImmediateCollectionSuccess => "Immediate Collection Success",
        E::ModelInfoMissing => "Model Info Missing",
        E::MetadataValidationFailed => "Metadata Validation Failed",
        E::GetInputTensorsFailed => "Get Input Tensors Failed",
        E::NotEnoughCollectionTime => "Not Enough Collection Time",
        E::UkmReportingFailed => "UKM Reporting Failed",
        E::PartialDataNotAllowed => "Partial Data Not Allowed",
        E::ContinousCollectionStart => "Continuous Collection Start",
        E::ContinousCollectionSuccess => "Continuous Collection Success",
        E::CollectAndStoreInputsSuccess => "Collect and Store Inputs Success",
        E::ObservationTimeReached => "Observation Time Reached",
        E::DelayedTaskPosted => "Delayed Task Posted",
        E::ImmediateObservationPosted => "Immediate Observation Posted",
        E::WaitingForNonDelayedTrigger => "Waiting for Non Delayed Trigger",
        E::HistogramTriggerHit => "Histogram Trigger Hit",
        E::NoSegmentInfo => "No Segment Info",
        E::DisallowedForRecording => "Disallowed for Recording",
        E::ObservationDisallowed => "Observation Disallowed",
        E::TrainingDataMissing => "Training Data Missing",
        E::OnDecisionTimeTypeMistmatch => "On Decision Time Type Mismatch",
        E::DelayTriggerSampled => "Delay Trigger Sampled",
        E::ContinousExactPredictionTimeCollectionStart => {
            "Continuous Exact Prediction Time Collection Start"
        }
        E::ContinousExactPredictionTimeCollectionSuccess => {
            "Continuous Exact Prediction Time Collection Success"
        }
    }
}

/// `RecordTrainingDataCollectionEvent`.
pub fn record_training_data_collection_event(
    segment_id: SegmentId,
    event: TrainingDataCollectionEvent,
) {
    record(
        &format!(
            "SegmentationPlatform.TrainingDataCollectionEvents.{}",
            segment_id_to_histogram_variant(segment_id)
        ),
        event as i64,
    );
}

/// `GetSuccessOrFailureReason`. This is the conversion of the result state
/// that the segment selector uses.
///
/// # Panics
///
/// Panics for [`ResultState::Unknown`], as `NOTREACHED()` does in C++.
pub fn get_success_or_failure_reason(
    result_state: ResultState,
) -> SegmentationSelectionFailureReason {
    use SegmentationSelectionFailureReason as R;
    match result_state {
        ResultState::Unknown => unreachable!("unknown result state"),
        ResultState::ServerModelDatabaseScoreUsed => R::ServerModelDatabaseScoreUsed,
        ResultState::DefaultModelDatabaseScoreUsed => R::DefaultModelDatabaseScoreUsed,
        ResultState::DefaultModelExecutionScoreUsed => R::DefaultModelExecutionScoreUsed,
        ResultState::ServerModelExecutionScoreUsed => R::ServerModelExecutionScoreUsed,
        ResultState::DefaultModelDatabaseScoreNotReady => R::DefaultModelDatabaseScoreNotReady,
        ResultState::ServerModelDatabaseScoreNotReady => R::ServerModelDatabaseScoreNotReady,
        ResultState::DefaultModelSegmentInfoNotAvailable => R::DefaultModelSegmentInfoNotAvailable,
        ResultState::ServerModelSegmentInfoNotAvailable => R::ServerModelSegmentInfoNotAvailable,
        ResultState::DefaultModelSignalsNotCollected => R::DefaultModelSignalsNotCollected,
        ResultState::ServerModelSignalsNotCollected => R::ServerModelSignalsNotCollected,
        ResultState::DefaultModelExecutionFailed => R::DefaultModelExecutionFailed,
        ResultState::ServerModelExecutionFailed => R::ServerModelExecutionFailed,
    }
}

/// `stats::BackgroundUmaRecorder`. The samples added with
/// [`add_metric`](Self::add_metric) are recorded in a batch, a few seconds
/// after the first one is added. There is one recorder per thread.
pub struct BackgroundUmaRecorder {
    add_samples: RefCell<VecDeque<Box<dyn FnOnce()>>>,
    pending_task: Cell<bool>,
    bg_task_queue: RefCell<Option<TaskQueue>>,
    weak_self: Weak<BackgroundUmaRecorder>,
}

thread_local! {
    static BACKGROUND_UMA_RECORDER: Rc<BackgroundUmaRecorder> =
        Rc::new_cyclic(|weak| BackgroundUmaRecorder::new(weak.clone()));
}

impl BackgroundUmaRecorder {
    /// Delay to collect metrics and record. It is short, so that few metrics
    /// are lost if Chrome stops.
    pub const METRICS_COLLECTION_DELAY: TimeDelta = TimeDelta::from_secs(5);

    fn new(weak_self: Weak<BackgroundUmaRecorder>) -> Self {
        BackgroundUmaRecorder {
            add_samples: RefCell::new(VecDeque::new()),
            pending_task: Cell::new(false),
            bg_task_queue: RefCell::new(None),
            weak_self,
        }
    }

    /// `BackgroundUmaRecorder::GetInstance`: the recorder of this thread.
    pub fn get_instance() -> Rc<BackgroundUmaRecorder> {
        BACKGROUND_UMA_RECORDER.with(Rc::clone)
    }

    /// `BackgroundUmaRecorder::Initialize`. Creates the background queue, once.
    pub fn initialize(&self) {
        let mut queue = self.bg_task_queue.borrow_mut();
        if queue.is_none() {
            *queue = Some(TaskQueue::default());
        }
    }

    /// `BackgroundUmaRecorder::InitializeForTesting`. `None` resets the queue,
    /// as `nullptr` does in C++.
    pub fn initialize_for_testing(&self, bg_task_queue: Option<TaskQueue>) {
        *self.bg_task_queue.borrow_mut() = bg_task_queue;
    }

    /// `BackgroundUmaRecorder::bg_task_runner_for_testing`.
    pub fn bg_task_runner_for_testing(&self) -> Option<TaskQueue> {
        self.bg_task_queue.borrow().clone()
    }

    /// `BackgroundUmaRecorder::FlushSamples`. Records all the samples that are
    /// waiting, in the order they were added, on this thread.
    pub fn flush_samples(&self) {
        let samples: VecDeque<Box<dyn FnOnce()>> = {
            let mut add_samples = self.add_samples.borrow_mut();
            self.pending_task.set(false);
            std::mem::take(&mut *add_samples)
        };
        for add_sample in samples {
            add_sample();
        }
    }

    /// `BackgroundUmaRecorder::AddMetric`. The sample is recorded in the
    /// background queue, or now if there is no queue.
    pub fn add_metric(&self, add_sample: Box<dyn FnOnce()>) {
        let queue = self.bg_task_queue.borrow().clone();
        match queue {
            Some(queue) => {
                self.add_samples.borrow_mut().push_back(add_sample);
                if !self.pending_task.get() {
                    self.pending_task.set(true);
                    let weak = self.weak_self.clone();
                    let _task = queue.post_delayed(Self::METRICS_COLLECTION_DELAY, move || {
                        if let Some(recorder) = weak.upgrade() {
                            recorder.flush_samples();
                        }
                    });
                }
            }
            None => add_sample(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
    use chromium_proto::components::segmentation_platform::public::proto::output_config::Predictor;
    use components_segmentation_platform_s1::internal::metadata::metadata_writer::{
        MetadataWriter, MetricNameHasher,
    };
    use components_segmentation_platform_s1::public::constants::{
        POWER_USER_KEY, POWER_USER_UMA_NAME,
    };
    use components_segmentation_platform_s3::internal::metadata::metadata_utils;

    use super::*;

    /// A hasher for tests. The hash is not used by the stats functions.
    struct TestHasher;

    impl MetricNameHasher for TestHasher {
        fn hash_metric_name(&self, name: &str) -> u64 {
            name.len() as u64
        }
    }

    /// The histograms of this test thread. Each test runs on its own thread, so
    /// the samples start empty.
    fn fresh_histograms() -> Histograms {
        histograms()
    }

    /// `GetTestOutputConfigForBinnedClassifier` from `post_processing_test_utils.cc`.
    fn test_output_config_for_binned_classifier() -> OutputConfig {
        let mut metadata = SegmentationModelMetadata::default();
        let hasher = TestHasher;
        let mut writer = MetadataWriter::new(&mut metadata, &hasher);
        writer.add_output_config_for_binned_classifier(
            &[
                (0.2, "Low".to_string()),
                (0.3, "Medium".to_string()),
                (0.5, "High".to_string()),
            ],
            "Underflow".to_string(),
        );
        metadata.output_config().clone()
    }

    /// `GetTestOutputConfigForMultiClassClassifier` from `post_processing_test_utils.cc`.
    fn test_output_config_for_multi_class_classifier(
        top_k_outputs: i32,
        threshold: Option<f32>,
    ) -> OutputConfig {
        let mut metadata = SegmentationModelMetadata::default();
        let hasher = TestHasher;
        let mut writer = MetadataWriter::new(&mut metadata, &hasher);
        writer.add_output_config_for_multi_class_classifier(
            &["Share", "NewTab", "Voice", "Shopping"],
            top_k_outputs,
            threshold,
        );
        metadata.output_config().clone()
    }

    /// A config for the PowerUser segment, as the binned tests use it.
    fn power_user_config() -> Config {
        Config {
            segmentation_key: POWER_USER_KEY.to_string(),
            segmentation_uma_name: POWER_USER_UMA_NAME.to_string(),
            auto_execute_and_cache: true,
            ..Default::default()
        }
    }

    fn prediction_result(scores: &[f32], output_config: &OutputConfig) -> PredictionResult {
        metadata_utils::create_prediction_result(scores, output_config, Time::UNIX_EPOCH, 1)
    }

    #[test]
    fn model_execution_zero_value_percent() {
        let histograms = fresh_histograms();
        let queue = TaskQueue::default();
        let recorder = BackgroundUmaRecorder::get_instance();
        recorder.initialize_for_testing(Some(queue.clone()));

        let name = "SegmentationPlatform.ModelExecution.ZeroValuePercent.NewTab";
        let segment = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB;
        // Each case: the tensor, the bucket it lands in, and the count of that
        // bucket after the background recorder has run. The counts add up.
        let cases: [(&[f32], i64, usize); 6] = [
            (&[], 0, 1),
            (&[0.0], 100, 1),
            (&[1.0], 0, 2),
            (&[0.0, 0.0, 0.0], 100, 2),
            (&[0.0, 2.0, 0.0], 66, 1),
            (&[1.0, 2.0, 3.0], 0, 3),
        ];
        for (tensor, bucket, expected_count) in cases {
            record_model_execution_zero_value_percent(segment, tensor);
            // The sample is written by the background recorder, after the delay.
            queue.fast_forward_by(BackgroundUmaRecorder::METRICS_COLLECTION_DELAY);
            assert_eq!(expected_count, histograms.count(name, bucket));
        }
        recorder.initialize_for_testing(None);
    }

    #[test]
    fn adaptive_toolbar_segment_switch() {
        let histograms = fresh_histograms();
        let config = Config {
            segmentation_key: ADAPTIVE_TOOLBAR_SEGMENTATION_KEY.to_string(),
            segmentation_uma_name: "AdaptiveToolbar".to_string(),
            auto_execute_and_cache: true,
            ..Default::default()
        };
        let new_tab = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB;
        let share = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHARE;
        // Share -> New tab.
        record_segment_selection_computed(&config, new_tab, Some(share));
        // None -> Share.
        record_segment_selection_computed(&config, share, None);
        // Share -> Share: no switch is recorded.
        record_segment_selection_computed(&config, share, Some(share));

        let switched = "SegmentationPlatform.AdaptiveToolbar.SegmentSwitched";
        assert_eq!(2, histograms.total(switched));
        assert_eq!(
            1,
            histograms.count(switched, AdaptiveToolbarSegmentSwitch::NoneToShare as i64)
        );
        assert_eq!(
            1,
            histograms.count(switched, AdaptiveToolbarSegmentSwitch::ShareToNewTab as i64)
        );
        assert_eq!(
            3,
            histograms.total("SegmentationPlatform.AdaptiveToolbar.SegmentSelection.Computed")
        );
    }

    #[test]
    fn segment_computed_with_multi_output() {
        let histograms = fresh_histograms();
        let config = power_user_config();
        let output_config = test_output_config_for_binned_classifier();
        let result_low = prediction_result(&[0.2], &output_config);
        let result_medium = prediction_result(&[0.3], &output_config);
        let result_high = prediction_result(&[0.8], &output_config);
        record_classification_result_computed(&config, &result_low);
        record_classification_result_computed(&config, &result_medium);
        record_classification_result_computed(&config, &result_high);
        let name = "SegmentationPlatform.PowerUser.PostProcessing.TopLabel.Computed";
        assert_eq!(3, histograms.total(name));
        assert_eq!(1, histograms.count(name, 0));
        assert_eq!(1, histograms.count(name, 1));
        assert_eq!(1, histograms.count(name, 2));
    }

    #[test]
    fn segment_switch_with_multi_output() {
        let histograms = fresh_histograms();
        let config = power_user_config();
        let output_config = test_output_config_for_binned_classifier();
        let low = prediction_result(&[0.2], &output_config);
        let medium = prediction_result(&[0.3], &output_config);
        let high = prediction_result(&[0.8], &output_config);
        let name = "SegmentationPlatform.PowerUser.PostProcessing.TopLabel.Switched";

        // Low -> Low: no switched histogram.
        record_classification_result_updated(&config, Some(&low), &low);
        assert_eq!(0, histograms.total(name));

        // Verify all possible combinations in a 3-label classifier.
        record_classification_result_updated(&config, None, &low); // none -> label 0: -200
        record_classification_result_updated(&config, None, &medium); // none -> label 1: -199
        record_classification_result_updated(&config, None, &high); // none -> label 2: -198
        record_classification_result_updated(&config, Some(&low), &medium); // 0 -> 1: 1
        record_classification_result_updated(&config, Some(&low), &high); // 0 -> 2: 2
        record_classification_result_updated(&config, Some(&medium), &low); // 1 -> 0: 100
        record_classification_result_updated(&config, Some(&medium), &high); // 1 -> 2: 102
        record_classification_result_updated(&config, Some(&high), &low); // 2 -> 0: 200
        record_classification_result_updated(&config, Some(&high), &medium); // 2 -> 1: 201

        assert_eq!(9, histograms.total(name));
        for value in [-200, -199, -198, 1, 2, 100, 102, 200, 201] {
            assert_eq!(1, histograms.count(name, value), "value {value}");
        }
    }

    #[test]
    fn signals_listening_count() {
        let histograms = fresh_histograms();
        let user_actions: BTreeSet<u64> = [1, 2, 3, 4].into_iter().collect();
        let mut signal_histograms = BTreeSet::new();
        signal_histograms.insert(("hist1".to_string(), SignalType::HISTOGRAM_ENUM));
        signal_histograms.insert(("hist2".to_string(), SignalType::HISTOGRAM_ENUM));
        signal_histograms.insert(("hist3".to_string(), SignalType::HISTOGRAM_ENUM));
        signal_histograms.insert(("hist4".to_string(), SignalType::HISTOGRAM_VALUE));
        signal_histograms.insert(("hist5".to_string(), SignalType::HISTOGRAM_VALUE));
        record_signals_listening_count(&user_actions, &signal_histograms);
        assert_eq!(
            1,
            histograms.count("SegmentationPlatform.Signals.ListeningCount.UserAction", 4)
        );
        assert_eq!(
            1,
            histograms.count(
                "SegmentationPlatform.Signals.ListeningCount.HistogramEnum",
                3
            )
        );
        assert_eq!(
            1,
            histograms.count(
                "SegmentationPlatform.Signals.ListeningCount.HistogramValue",
                2
            )
        );
    }

    #[test]
    fn training_data_collection_event() {
        let histograms = fresh_histograms();
        record_training_data_collection_event(
            SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHARE,
            TrainingDataCollectionEvent::ImmediateCollectionStart,
        );
        assert_eq!(
            1,
            histograms.count("SegmentationPlatform.TrainingDataCollectionEvents.Share", 0)
        );
    }

    #[test]
    fn model_execution_result_for_each_return_type() {
        let histograms = fresh_histograms();
        // A probability is multiplied by 100.
        record_model_execution_result(
            SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_CHROME_LOW_USER_ENGAGEMENT,
            0.19,
            SegmentationModelMetadata_OutputDescription::RETURN_TYPE_PROBABILITY,
        );
        assert_eq!(
            1,
            histograms.count(
                "SegmentationPlatform.ModelExecution.Result.ChromeLowUserEngagement",
                19,
            )
        );
        // A rank is recorded as it is.
        record_model_execution_result(
            SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SEARCH_USER,
            75.0,
            SegmentationModelMetadata_OutputDescription::RETURN_TYPE_MULTISEGMENT,
        );
        assert_eq!(
            1,
            histograms.count("SegmentationPlatform.ModelExecution.Result.SearchUser", 75)
        );
        // An unbounded float is recorded as an int.
        record_model_execution_result(
            SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHARE,
            75.6,
            SegmentationModelMetadata_OutputDescription::RETURN_TYPE_INTEGER,
        );
        assert_eq!(
            1,
            histograms.count("SegmentationPlatform.ModelExecution.Result.Share", 75)
        );
    }

    #[test]
    fn model_execution_result_for_multi_output() {
        let histograms = fresh_histograms();
        let output_config = test_output_config_for_multi_class_classifier(2, Some(0.8));
        // A multi-class classifier is recorded with the results multiplied by 100.
        record_model_execution_result_with_config(
            SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_ADAPTIVE_TOOLBAR,
            &vec![0.4, 0.9, 0.15],
            &output_config,
        );
        let base = "SegmentationPlatform.ModelExecution.Result";
        assert_eq!(
            1,
            histograms.count(&format!("{base}.0.AdaptiveToolbar"), 40)
        );
        assert_eq!(
            1,
            histograms.count(&format!("{base}.0.AdaptiveToolbar.Raw"), 0)
        );
        assert_eq!(
            1,
            histograms.count(&format!("{base}.0.AdaptiveToolbar.Scaled100"), 40)
        );
        assert_eq!(
            1,
            histograms.count(&format!("{base}.1.AdaptiveToolbar"), 90)
        );
        assert_eq!(
            1,
            histograms.count(&format!("{base}.1.AdaptiveToolbar.Raw"), 1)
        );
        assert_eq!(
            1,
            histograms.count(&format!("{base}.1.AdaptiveToolbar.Scaled100"), 90)
        );
        assert_eq!(
            1,
            histograms.count(&format!("{base}.2.AdaptiveToolbar"), 15)
        );
        assert_eq!(
            1,
            histograms.count(&format!("{base}.2.AdaptiveToolbar.Raw"), 0)
        );
        assert_eq!(
            1,
            histograms.count(&format!("{base}.2.AdaptiveToolbar.Scaled100"), 15)
        );

        // A binned classifier is recorded as it is.
        let binned = {
            let mut metadata = SegmentationModelMetadata::default();
            let hasher = TestHasher;
            let mut writer = MetadataWriter::new(&mut metadata, &hasher);
            writer.add_output_config_for_binned_classifier(
                &[(0.2, "low".to_string()), (0.3, "high".to_string())],
                "none".to_string(),
            );
            metadata.output_config().clone()
        };
        record_model_execution_result_with_config(
            SegmentId::POWER_USER_SEGMENT,
            &vec![5.0],
            &binned,
        );
        assert_eq!(
            1,
            histograms.count(&format!("{base}.0.PowerUserSegment"), 5)
        );
        assert_eq!(
            1,
            histograms.count(&format!("{base}.0.PowerUserSegment.Raw"), 5)
        );
        // Binned classifiers output integers > 1, so the Scaled100 metric is 500.
        assert_eq!(
            1,
            histograms.count(&format!("{base}.0.PowerUserSegment.Scaled100"), 500)
        );
    }

    #[test]
    fn segment_id_to_histogram_variant_names() {
        assert_eq!(
            "CrossDeviceUserSegment",
            segment_id_to_histogram_variant(SegmentId::CROSS_DEVICE_USER_SEGMENT)
        );
        assert_eq!(
            "NewTab",
            segment_id_to_histogram_variant(SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB)
        );
        assert_eq!(
            "WebAppInstallationPromo",
            segment_id_to_histogram_variant(
                SegmentId::OPTIMIZATION_TARGET_WEB_APP_INSTALLATION_PROMO
            )
        );
        assert_eq!(
            "Other",
            segment_id_to_histogram_variant(SegmentId::OPTIMIZATION_TARGET_UNKNOWN)
        );
    }

    #[test]
    fn classification_request_total_duration() {
        let histograms = fresh_histograms();
        let config = Config {
            segmentation_key: "device_switcher".to_string(),
            segmentation_uma_name: "DeviceSwitcher".to_string(),
            ..Default::default()
        };
        record_classification_request_total_duration(&config, TimeDelta::from_secs(45));
        assert_eq!(
            vec![45_000],
            histograms.samples(
                "SegmentationPlatform.ClassificationRequest.TotalDuration2.DeviceSwitcher"
            )
        );
    }

    #[test]
    fn background_recorder_recording() {
        let queue = TaskQueue::default();
        let recorder = BackgroundUmaRecorder::get_instance();
        recorder.initialize_for_testing(Some(queue.clone()));

        let counter = Rc::new(Cell::new(0));
        let add_count = {
            let counter = counter.clone();
            move || counter.set(counter.get() + 1)
        };
        recorder.add_metric(Box::new(add_count.clone()));
        recorder.add_metric(Box::new(add_count));
        // The metrics are not recorded yet.
        assert_eq!(0, counter.get());

        // The metrics are recorded after the delay, and the count is 2.
        queue.fast_forward_by(BackgroundUmaRecorder::METRICS_COLLECTION_DELAY);
        assert_eq!(2, counter.get());
        recorder.initialize_for_testing(None);
    }

    #[test]
    fn clamp_round_saturates_to_int() {
        assert_eq!(0, clamp_round(f32::NAN));
        assert_eq!(3, clamp_round(2.5));
        assert_eq!(-3, clamp_round(-2.5));
        // Values beyond the range of `int` saturate to its limits, not to 2^31.
        assert_eq!(i64::from(i32::MAX), clamp_round(3.0e9));
        assert_eq!(i64::from(i32::MAX), clamp_round(f32::INFINITY));
        assert_eq!(i64::from(i32::MIN), clamp_round(-3.0e9));
        assert_eq!(i64::from(i32::MIN), clamp_round(f32::NEG_INFINITY));
    }

    #[test]
    fn model_execution_result_with_config_saturates_regressor_score() {
        let histograms = fresh_histograms();
        // A regressor is recorded as it is, and a huge score saturates to `int`.
        let output_config = OutputConfig {
            predictor: Some(Predictor {
                PredictorType: Some(Predictor_PredictorTypeOneof::Regressor(Default::default())),
                ..Default::default()
            }),
            ..Default::default()
        };
        record_model_execution_result_with_config(
            SegmentId::POWER_USER_SEGMENT,
            &vec![3.0e9],
            &output_config,
        );
        assert_eq!(
            1,
            histograms.count(
                "SegmentationPlatform.ModelExecution.Result.0.PowerUserSegment",
                i64::from(i32::MAX)
            )
        );
    }

    #[test]
    #[should_panic]
    fn model_execution_result_with_config_panics_without_predictor_type() {
        record_model_execution_result_with_config(
            SegmentId::POWER_USER_SEGMENT,
            &vec![0.5],
            &OutputConfig::default(),
        );
    }
}
