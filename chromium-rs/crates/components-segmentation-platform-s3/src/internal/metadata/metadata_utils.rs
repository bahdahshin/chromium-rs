// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/metadata/metadata_utils.{h,cc}`.
//!
//! `base::HashMetricName` is taken as the trait
//! [`MetricNameHasher`](components_segmentation_platform_s1::internal::metadata::metadata_writer::MetricNameHasher),
//! which the caller passes in.

use std::collections::BTreeSet;

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::segmentation_platform::internal::proto::client_results::ClientResult;
use chromium_proto::components::segmentation_platform::public::proto::aggregation::Aggregation;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::{
    CustomInput, CustomInput_FillPolicy, InputFeature, SegmentationModelMetadata,
    SegmentationModelMetadata_DiscreteMapping, SqlFeature, SqlFeature_BindValue_ParamType,
    UMAFeature,
};
use chromium_proto::components::segmentation_platform::public::proto::output_config::{
    OutputConfig, Predictor_BinaryClassifier, Predictor_BinnedClassifier,
    Predictor_MultiClassClassifier, TimeUnit,
};
use chromium_proto::components::segmentation_platform::public::proto::prediction_result::PredictionResult;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
use components_segmentation_platform_s1::internal::database::ukm_types::IndexedTensors;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::MetricNameHasher;
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s2::internal::database::signal_key::Kind;

/// Keep up to date with SegmentationPlatformValidationResult in
/// //tools/metrics/histograms/enums.xml.
///
/// The `k` prefix of the C++ names is dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidationResult {
    ValidationSuccess = 0,
    SegmentIDNotFound = 1,
    MetadataNotFound = 2,
    TimeUnitInvald = 3,
    SignalTypeInvalid = 4,
    FeatureNameNotFound = 5,
    FeatureNameHashNotFound = 6,
    FeatureAggregationNotFound = 7,
    FeatureTensorLengthInvalid = 8,
    FeatureNameHashDoesNotMatchName = 9,
    VersionNotSupported = 10,
    FeatureListInvalid = 11,
    CustomInputInvalid = 12,
    FeatureSqlQueryEmpty = 13,
    FeatureBindValuesInvalid = 14,
    IndexedTensorsInvalid = 15,
    MultiClassClassifierHasNoLabels = 16,
    MultiClassClassifierUsesBothThresholdTypes = 17,
    MultiClassClassifierClassAndThresholdCountMismatch = 18,
    DefaultTtlIsMissing = 19,
    PredictionTtlTimeUnitInvalid = 20,
    GenericPredictorMissingLabels = 21,
    BinaryClassifierEmptyLabels = 22,
    BinnedClassifierEmptyLabels = 23,
    BinnedClassifierBinsUnsorted = 24,
    PredictorTypeMissing = 25,
    DiscreteMappingAndOutputConfigFound = 26,
}

/// `kMaxValue`.
pub const MAX_VALUE: ValidationResult = ValidationResult::DiscreteMappingAndOutputConfigFound;

/// Returns the expected tensor length of a UMA feature. `None` is returned
/// for an aggregation that the C++ does not list (`NOTREACHED`).
fn get_expected_tensor_length(feature: &UMAFeature) -> Option<u64> {
    match feature.aggregation() {
        Aggregation::COUNT
        | Aggregation::COUNT_BOOLEAN
        | Aggregation::BUCKETED_COUNT_BOOLEAN_TRUE_COUNT
        | Aggregation::SUM
        | Aggregation::SUM_BOOLEAN
        | Aggregation::BUCKETED_SUM_BOOLEAN_TRUE_COUNT => {
            Some(if feature.bucket_count() == 0 { 0 } else { 1 })
        }
        Aggregation::BUCKETED_COUNT
        | Aggregation::BUCKETED_COUNT_BOOLEAN
        | Aggregation::BUCKETED_CUMULATIVE_COUNT
        | Aggregation::BUCKETED_SUM
        | Aggregation::BUCKETED_SUM_BOOLEAN
        | Aggregation::BUCKETED_CUMULATIVE_SUM => Some(feature.bucket_count()),
        Aggregation::LATEST_OR_DEFAULT => Some(1),
        _ => None,
    }
}

/// `FeatureToString`.
fn feature_to_string(feature: &UMAFeature) -> String {
    let mut result = String::new();
    if feature.has_type() {
        result.push_str("type:");
        result.push_str(feature.r#type().name());
        result.push_str(", ");
    }
    if feature.has_name() {
        result.push_str("name:");
        result.push_str(feature.name());
        result.push_str(", ");
    }
    if feature.has_name_hash() {
        result.push_str(&format!("name_hash:0x{:x}, ", feature.name_hash()));
    }
    if feature.has_bucket_count() {
        result.push_str(&format!("bucket_count:{}, ", feature.bucket_count()));
    }
    if feature.has_tensor_length() {
        result.push_str(&format!("tensor_length:{}, ", feature.tensor_length()));
    }
    if feature.has_aggregation() {
        result.push_str("aggregation:");
        result.push_str(feature.aggregation().name());
    }
    strip_trailing_separator(&mut result);
    result
}

/// Removes a trailing ", " as `base::EndsWith` plus `resize` do in C++.
fn strip_trailing_separator(result: &mut String) {
    if result.ends_with(", ") {
        let len = result.len() - 2;
        result.truncate(len);
    }
}

/// `ValidateBinaryClassifier`.
fn validate_binary_classifier(classifier: &Predictor_BinaryClassifier) -> ValidationResult {
    if classifier.positive_label().is_empty() || classifier.negative_label().is_empty() {
        return ValidationResult::BinaryClassifierEmptyLabels;
    }
    ValidationResult::ValidationSuccess
}

/// `ValidateBinnedClassifier`.
fn validate_binned_classifier(classifier: &Predictor_BinnedClassifier) -> ValidationResult {
    let mut prev = f32::MIN;
    for bin in &classifier.bins {
        if bin.label().is_empty() {
            return ValidationResult::BinnedClassifierEmptyLabels;
        }
        if bin.min_range() < prev {
            return ValidationResult::BinnedClassifierBinsUnsorted;
        }
        prev = bin.min_range();
    }
    ValidationResult::ValidationSuccess
}

/// `ValidateSegmentInfo`.
pub fn validate_segment_info(
    segment_info: &chromium_proto::components::segmentation_platform::internal::proto::model_prediction::SegmentInfo,
) -> ValidationResult {
    if segment_info.segment_id() == SegmentId::OPTIMIZATION_TARGET_UNKNOWN {
        return ValidationResult::SegmentIDNotFound;
    }

    if !segment_info.has_model_metadata() {
        return ValidationResult::MetadataNotFound;
    }

    validate_metadata(segment_info.model_metadata())
}

/// `ValidateMetadata`.
pub fn validate_metadata(model_metadata: &SegmentationModelMetadata) -> ValidationResult {
    use chromium_proto::components::segmentation_platform::public::proto::model_metadata::CurrentVersion;

    if i64::from(CurrentVersion::METADATA_VERSION.0)
        < i64::from(model_metadata.version_info().metadata_min_version())
    {
        return ValidationResult::VersionNotSupported;
    }

    if model_metadata.time_unit() == TimeUnit::UNKNOWN_TIME_UNIT {
        return ValidationResult::TimeUnitInvald;
    }

    if !model_metadata.features.is_empty() && !model_metadata.input_features.is_empty() {
        return ValidationResult::FeatureListInvalid;
    }

    if model_metadata.has_output_config() && !model_metadata.discrete_mappings.is_empty() {
        return ValidationResult::DiscreteMappingAndOutputConfigFound;
    }

    if model_metadata.has_output_config() {
        let output_config_result = validate_output_config(model_metadata.output_config());
        if output_config_result != ValidationResult::ValidationSuccess {
            return output_config_result;
        }
    }

    ValidationResult::ValidationSuccess
}

/// `ValidateMetadataUmaFeature`.
pub fn validate_metadata_uma_feature(
    feature: &UMAFeature,
    hasher: &dyn MetricNameHasher,
) -> ValidationResult {
    if feature.r#type() == SignalType::UNKNOWN_SIGNAL_TYPE
        || feature.r#type() == SignalType::UKM_EVENT
    {
        return ValidationResult::SignalTypeInvalid;
    }

    if (feature.r#type() == SignalType::HISTOGRAM_ENUM
        || feature.r#type() == SignalType::HISTOGRAM_VALUE)
        && feature.name().is_empty()
    {
        return ValidationResult::FeatureNameNotFound;
    }

    if feature.name_hash() == 0 {
        return ValidationResult::FeatureNameHashNotFound;
    }

    if !feature.name().is_empty() && hasher.hash_metric_name(feature.name()) != feature.name_hash()
    {
        return ValidationResult::FeatureNameHashDoesNotMatchName;
    }

    if feature.aggregation() == Aggregation::UNKNOWN {
        return ValidationResult::FeatureAggregationNotFound;
    }

    // A value that is not in the list is reported like an unknown aggregation.
    match get_expected_tensor_length(feature) {
        Some(expected) if expected == feature.tensor_length() => {}
        Some(_) => return ValidationResult::FeatureTensorLengthInvalid,
        None => return ValidationResult::FeatureAggregationNotFound,
    }

    ValidationResult::ValidationSuccess
}

/// `ValidateMetadataSqlFeature`.
pub fn validate_metadata_sql_feature(feature: &SqlFeature) -> ValidationResult {
    if feature.sql().is_empty() {
        return ValidationResult::FeatureSqlQueryEmpty;
    }

    let mut total_tensor_length: i64 = 0;
    for bind_value in &feature.bind_values {
        if !bind_value.has_value()
            || bind_value.param_type() == SqlFeature_BindValue_ParamType::UNKNOWN
            || validate_metadata_custom_input(bind_value.value())
                != ValidationResult::ValidationSuccess
        {
            return ValidationResult::FeatureBindValuesInvalid;
        }
        total_tensor_length += i64::from(bind_value.value().tensor_length());
    }

    let question_marks = feature.sql().bytes().filter(|&b| b == b'?').count();
    if total_tensor_length != i64::try_from(question_marks).unwrap_or(i64::MAX) {
        return ValidationResult::FeatureBindValuesInvalid;
    }

    ValidationResult::ValidationSuccess
}

/// `ValidateMetadataCustomInput`.
pub fn validate_metadata_custom_input(custom_input: &CustomInput) -> ValidationResult {
    let default_value_size = i64::try_from(custom_input.default_value.len()).unwrap_or(i64::MAX);
    if custom_input.fill_policy() == CustomInput_FillPolicy::UNKNOWN_FILL_POLICY {
        // If the current fill policy is not supported or not filled, we must use
        // the given default value list, therefore the default value list must
        // provide enough input values as specified by tensor length.
        if i64::from(custom_input.tensor_length()) > default_value_size {
            return ValidationResult::CustomInputInvalid;
        }
    } else if default_value_size != 0 {
        // The default value should be longer than the tensor length.
        if i64::from(custom_input.tensor_length()) > default_value_size {
            return ValidationResult::CustomInputInvalid;
        }
    }
    ValidationResult::ValidationSuccess
}

/// `ValidateMetadataAndFeatures`.
pub fn validate_metadata_and_features(
    model_metadata: &SegmentationModelMetadata,
    hasher: &dyn MetricNameHasher,
) -> ValidationResult {
    let metadata_result = validate_metadata(model_metadata);
    if metadata_result != ValidationResult::ValidationSuccess {
        return metadata_result;
    }

    if model_metadata.has_output_config() {
        let output_config_result = validate_output_config(model_metadata.output_config());
        if output_config_result != ValidationResult::ValidationSuccess {
            return output_config_result;
        }
    }

    for feature in &model_metadata.features {
        let feature_result = validate_metadata_uma_feature(feature, hasher);
        if feature_result != ValidationResult::ValidationSuccess {
            return feature_result;
        }
    }

    for feature in &model_metadata.input_features {
        if feature.has_uma_feature() {
            let feature_result = validate_metadata_uma_feature(feature.uma_feature(), hasher);
            if feature_result != ValidationResult::ValidationSuccess {
                return feature_result;
            }
        } else if feature.has_custom_input() {
            let feature_result = validate_metadata_custom_input(feature.custom_input());
            if feature_result != ValidationResult::ValidationSuccess {
                return feature_result;
            }
        } else if feature.has_sql_feature() {
            let feature_result = validate_metadata_sql_feature(feature.sql_feature());
            if feature_result != ValidationResult::ValidationSuccess {
                return feature_result;
            }
        } else {
            return ValidationResult::FeatureListInvalid;
        }
    }

    ValidationResult::ValidationSuccess
}

/// `ValidateIndexedTensors`. The keys are `0..expected_size`, converted to
/// `FeatureIndex` (`i32`) by truncation as the C++ implicit conversion does.
pub fn validate_indexed_tensors(tensor: &IndexedTensors, expected_size: usize) -> ValidationResult {
    if tensor.len() != expected_size {
        return ValidationResult::IndexedTensorsInvalid;
    }
    for i in 0..tensor.len() {
        // Truncation to the key type, as the C++ implicit conversion does.
        #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
        let key = i as i32;
        if !tensor.contains_key(&key) {
            return ValidationResult::IndexedTensorsInvalid;
        }
    }
    ValidationResult::ValidationSuccess
}

/// `ValidateSegmentInfoMetadataAndFeatures`.
pub fn validate_segment_info_metadata_and_features(
    segment_info: &chromium_proto::components::segmentation_platform::internal::proto::model_prediction::SegmentInfo,
    hasher: &dyn MetricNameHasher,
) -> ValidationResult {
    let segment_info_result = validate_segment_info(segment_info);
    if segment_info_result != ValidationResult::ValidationSuccess {
        return segment_info_result;
    }

    validate_metadata_and_features(segment_info.model_metadata(), hasher)
}

/// `ValidateOutputConfig`.
pub fn validate_output_config(output_config: &OutputConfig) -> ValidationResult {
    if !output_config.has_predictor() {
        return ValidationResult::PredictorTypeMissing;
    }
    let predictor = output_config.predictor();
    if predictor.has_generic_predictor() && predictor.generic_predictor().output_labels.is_empty() {
        return ValidationResult::GenericPredictorMissingLabels;
    }
    if predictor.has_binary_classifier() {
        let result = validate_binary_classifier(predictor.binary_classifier());
        if result != ValidationResult::ValidationSuccess {
            return result;
        }
    }
    if predictor.has_binned_classifier() {
        let result = validate_binned_classifier(predictor.binned_classifier());
        if result != ValidationResult::ValidationSuccess {
            return result;
        }
    }
    if predictor.has_multi_class_classifier() {
        let result = validate_multi_class_classifier(predictor.multi_class_classifier());
        if result != ValidationResult::ValidationSuccess {
            return result;
        }
    }

    if output_config.has_predicted_result_ttl() {
        let result_ttl = output_config.predicted_result_ttl();
        if !result_ttl.has_default_ttl() {
            return ValidationResult::DefaultTtlIsMissing;
        }
        if result_ttl.time_unit() == TimeUnit::UNKNOWN_TIME_UNIT {
            return ValidationResult::PredictionTtlTimeUnitInvalid;
        }
    }

    ValidationResult::ValidationSuccess
}

/// `ValidateMultiClassClassifier`.
pub fn validate_multi_class_classifier(
    multi_class_classifier: &Predictor_MultiClassClassifier,
) -> ValidationResult {
    if multi_class_classifier.class_labels.is_empty() {
        return ValidationResult::MultiClassClassifierHasNoLabels;
    }

    if multi_class_classifier.threshold.is_some()
        && !multi_class_classifier.class_thresholds.is_empty()
    {
        return ValidationResult::MultiClassClassifierUsesBothThresholdTypes;
    }

    if !multi_class_classifier.class_thresholds.is_empty()
        && multi_class_classifier.class_thresholds.len()
            != multi_class_classifier.class_labels.len()
    {
        return ValidationResult::MultiClassClassifierClassAndThresholdCountMismatch;
    }

    ValidationResult::ValidationSuccess
}

/// `SetFeatureNameHashesFromName`. Mutates the metadata that is passed in.
pub fn set_feature_name_hashes_from_name(
    model_metadata: &mut SegmentationModelMetadata,
    hasher: &dyn MetricNameHasher,
) {
    for feature in &mut model_metadata.features {
        let hash = hasher.hash_metric_name(feature.name());
        feature.name_hash = Some(hash);
    }
}

/// `HasExpiredOrUnavailableResult`.
pub fn has_expired_or_unavailable_result(
    segment_info: &chromium_proto::components::segmentation_platform::internal::proto::model_prediction::SegmentInfo,
    now: Time,
) -> bool {
    if !segment_info.has_prediction_result() {
        return true;
    }
    if segment_info.prediction_result().result.is_empty() {
        return true;
    }

    let last_result_timestamp = Time::from_origin(TimeDelta::from_micros(
        segment_info.prediction_result().timestamp_us(),
    ));

    let result_ttl = get_time_unit_times(
        segment_info.model_metadata().result_time_to_live(),
        segment_info.model_metadata(),
    );

    last_result_timestamp + result_ttl < now
}

/// `HasFreshResults`.
pub fn has_fresh_results(
    segment_info: &chromium_proto::components::segmentation_platform::internal::proto::model_prediction::SegmentInfo,
    now: Time,
) -> bool {
    if !segment_info.has_prediction_result() {
        return false;
    }

    let metadata = segment_info.model_metadata();
    let last_result_timestamp = Time::from_origin(TimeDelta::from_micros(
        segment_info.prediction_result().timestamp_us(),
    ));
    let result_ttl = get_time_unit_times(metadata.result_time_to_live(), metadata);

    now - last_result_timestamp < result_ttl
}

/// `metadata.result_time_to_live() * GetTimeUnit(metadata)` (`int64 * TimeDelta`).
fn get_time_unit_times(count: i64, model_metadata: &SegmentationModelMetadata) -> TimeDelta {
    get_time_unit(model_metadata).mul(count)
}

/// `GetTimeUnit`.
pub fn get_time_unit(model_metadata: &SegmentationModelMetadata) -> TimeDelta {
    convert_to_time_delta(model_metadata.time_unit())
}

/// `ConvertToTimeDelta`. The C++ `NOTREACHED` for `UNKNOWN_TIME_UNIT` and other
/// values gives the zero delta here.
pub fn convert_to_time_delta(time_unit: TimeUnit) -> TimeDelta {
    match time_unit {
        TimeUnit::YEAR => TimeDelta::from_days(365),
        TimeUnit::MONTH => TimeDelta::from_days(30),
        TimeUnit::WEEK => TimeDelta::from_days(7),
        TimeUnit::DAY => TimeDelta::from_days(1),
        TimeUnit::HOUR => TimeDelta::from_hours(1),
        TimeUnit::MINUTE => TimeDelta::from_minutes(1),
        TimeUnit::SECOND => TimeDelta::from_secs(1),
        _ => TimeDelta::from_micros(0),
    }
}

/// `SignalTypeToSignalKind`. Values that the C++ does not list fall off the
/// end of the function there; they are `Unknown` here.
pub fn signal_type_to_signal_kind(signal_type: SignalType) -> Kind {
    match signal_type {
        SignalType::USER_ACTION => Kind::UserAction,
        SignalType::HISTOGRAM_ENUM => Kind::HistogramEnum,
        SignalType::HISTOGRAM_VALUE => Kind::HistogramValue,
        _ => Kind::Unknown,
    }
}

/// `SignalKindToSignalType`.
pub fn signal_kind_to_signal_type(kind: Kind) -> SignalType {
    match kind {
        Kind::UserAction => SignalType::USER_ACTION,
        Kind::HistogramEnum => SignalType::HISTOGRAM_ENUM,
        Kind::HistogramValue => SignalType::HISTOGRAM_VALUE,
        Kind::Unknown => SignalType::UNKNOWN_SIGNAL_TYPE,
    }
}

/// `ConvertToDiscreteScore`.
pub fn convert_to_discrete_score(
    mapping_key: &str,
    input_score: f32,
    metadata: &SegmentationModelMetadata,
) -> f32 {
    let mapping: &SegmentationModelMetadata_DiscreteMapping =
        match metadata.discrete_mappings.get(mapping_key) {
            Some(mapping) => mapping,
            None => match metadata
                .discrete_mappings
                .get(metadata.default_discrete_mapping())
            {
                Some(mapping) => mapping,
                None => return input_score,
            },
        };

    // Iterate over the entries and find the largest entry whose min result is
    // equal to or less than the input. `numeric_limits<float>::min()` is the
    // smallest positive normal value, not the lowest value.
    let mut discrete_result: i32 = 0;
    let mut largest_score_below_input_score = f32::MIN_POSITIVE;
    for entry in &mapping.entries {
        if entry.min_result() <= input_score && entry.min_result() > largest_score_below_input_score
        {
            largest_score_below_input_score = entry.min_result();
            // The rank is an int64 in the proto and an int in C++.
            #[allow(clippy::cast_possible_truncation)]
            {
                discrete_result = entry.rank() as i32;
            }
        }
    }

    discrete_result as f32
}

/// `SegmetationModelMetadataToString` (sic).
pub fn segmetation_model_metadata_to_string(model_metadata: &SegmentationModelMetadata) -> String {
    let mut result = String::new();
    for feature in &model_metadata.features {
        result.push_str("feature:{");
        result.push_str(&feature_to_string(feature));
        result.push_str("}, ");
    }
    if model_metadata.has_time_unit() {
        result.push_str("time_unit:");
        result.push_str(model_metadata.time_unit().name());
        result.push_str(", ");
    }
    if model_metadata.has_bucket_duration() {
        result.push_str(&format!(
            "bucket_duration:{}, ",
            model_metadata.bucket_duration()
        ));
    }
    if model_metadata.has_signal_storage_length() {
        result.push_str(&format!(
            "signal_storage_length:{}, ",
            model_metadata.signal_storage_length()
        ));
    }
    if model_metadata.has_min_signal_collection_length() {
        result.push_str(&format!(
            "min_signal_collection_length:{}, ",
            model_metadata.min_signal_collection_length()
        ));
    }
    if model_metadata.has_result_time_to_live() {
        result.push_str(&format!(
            "result_time_to_live:{}, ",
            model_metadata.result_time_to_live()
        ));
    }
    if model_metadata.has_upload_tensors() {
        result.push_str(&format!(
            "upload_tensors: {}",
            model_metadata.upload_tensors()
        ));
    }

    strip_trailing_separator(&mut result);
    result
}

/// `VisitAllUmaFeatures`. `visit` is called for each UMA feature in the same
/// order as in C++.
pub fn visit_all_uma_features(
    model_metadata: &SegmentationModelMetadata,
    include_outputs: bool,
    visit: &mut dyn FnMut(&UMAFeature),
) {
    for feature in &model_metadata.features {
        visit(feature);
    }

    // Add training/inference inputs.
    for feature in &model_metadata.input_features {
        if feature.has_uma_feature() {
            visit(feature.uma_feature());
        }
    }

    // Add training/inference outputs.
    if include_outputs {
        for output in &model_metadata.training_outputs().outputs {
            debug_assert!(
                output.has_uma_output(),
                "Currently only support UMA output."
            );
            if output.has_uma_output() {
                visit(output.uma_output().uma_feature());
            }
        }
    }

    // Add uma trigger features.
    if model_metadata.training_outputs().has_trigger_config() {
        let training_config = model_metadata.training_outputs().trigger_config();
        for trigger in &training_config.observation_trigger {
            if trigger.has_uma_trigger() && trigger.uma_trigger().has_uma_feature() {
                visit(trigger.uma_trigger().uma_feature());
            }
        }
    }
}

/// `GetAllUmaFeatures`. Copies the features.
pub fn get_all_uma_features(
    model_metadata: &SegmentationModelMetadata,
    include_outputs: bool,
) -> Vec<UMAFeature> {
    let mut features = Vec::new();
    visit_all_uma_features(model_metadata, include_outputs, &mut |feature| {
        features.push(feature.clone());
    });
    features
}

/// `CreatePredictionResult`.
pub fn create_prediction_result(
    model_scores: &[f32],
    output_config: &OutputConfig,
    timestamp: Time,
    model_version: i64,
) -> PredictionResult {
    let mut result = PredictionResult::default();
    result.result.extend_from_slice(model_scores);
    if output_config.has_predictor() {
        result.output_config = Some(output_config.clone());
    }
    result.timestamp_us = Some(timestamp.since_origin().in_micros());
    result.model_version = Some(model_version);
    result
}

/// `CreateClientResultFromPredResult`.
pub fn create_client_result_from_pred_result(
    pred_result: PredictionResult,
    timestamp: Time,
) -> ClientResult {
    ClientResult {
        client_result: Some(pred_result),
        timestamp_us: Some(timestamp.since_origin().in_micros()),
        ..Default::default()
    }
}

/// `GetInputKeyForInputContextCustomInput`.
pub fn get_input_key_for_input_context_custom_input(custom_input: &CustomInput) -> String {
    debug_assert_eq!(
        custom_input.fill_policy(),
        CustomInput_FillPolicy::FILL_FROM_INPUT_CONTEXT
    );
    match custom_input.additional_args.get("name") {
        Some(input_name) => input_name.clone(),
        None => custom_input.name().to_owned(),
    }
}

/// `GetInputKeysForMetadata`.
pub fn get_input_keys_for_metadata(metadata: &SegmentationModelMetadata) -> BTreeSet<String> {
    let mut input_keys = BTreeSet::new();
    for feature in &metadata.input_features {
        collect_input_keys(feature, &mut input_keys);
    }
    input_keys
}

/// The part of `GetInputKeysForMetadata` for one input feature.
fn collect_input_keys(feature: &InputFeature, input_keys: &mut BTreeSet<String>) {
    if feature.has_custom_input() {
        // This only gets keys needed for FILL_FROM_INPUT_CONTEXT, consider adding
        // other data sources keys.
        if feature.custom_input().fill_policy() == CustomInput_FillPolicy::FILL_FROM_INPUT_CONTEXT {
            input_keys.insert(get_input_key_for_input_context_custom_input(
                feature.custom_input(),
            ));
        }
    } else if feature.has_sql_feature() {
        for bind_value in &feature.sql_feature().bind_values {
            input_keys.insert(get_input_key_for_input_context_custom_input(
                bind_value.value(),
            ));
        }
    }
}

/// `ConfigUsesLegacyOutput`.
pub fn config_uses_legacy_output(config: &Config) -> bool {
    config
        .segments
        .keys()
        .next()
        .is_some_and(|segment_id| segment_uses_legacy_output(*segment_id))
}

/// `SegmentUsesLegacyOutput`. Segments listed here do not support multi
/// output and use the legacy output.
pub fn segment_uses_legacy_output(segment_id: SegmentId) -> bool {
    [
        SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB,
        SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHARE,
        SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_VOICE,
    ]
    .contains(&segment_id)
}

#[cfg(test)]
mod tests;
