#![allow(clippy::field_reassign_with_default)]
// The tests set proto fields one by one, as the C++ tests do.

// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `metadata_utils`, from `metadata_utils_unittest.cc`.
//!
//! The C++ tests call `base::HashMetricName`. Here the tests use a stand-in
//! hash, `TestHasher`, for both the names and the hashes they set. The tests
//! compare hashes only with each other, so the values do not matter.

use std::collections::{BTreeMap, BTreeSet};

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::segmentation_platform::internal::proto::model_prediction::SegmentInfo;
use chromium_proto::components::segmentation_platform::public::proto::aggregation::Aggregation;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::{
    CurrentVersion, CustomInput, CustomInput_FillPolicy, InputFeature, InputFeature_FeatureOneof,
    ModelSource, SegmentationModelMetadata, SegmentationModelMetadata_DiscreteMapping_Entry,
    SqlFeature, SqlFeature_BindValue, SqlFeature_BindValue_ParamType, TrainingOutput,
    TrainingOutput_OutputOneof, TrainingOutputs, UMAFeature, UMAOutput,
};
use chromium_proto::components::segmentation_platform::public::proto::output_config::{
    OutputConfig, Predictor, Predictor_MultiClassClassifier, Predictor_PredictorTypeOneof, TimeUnit,
};
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
use components_segmentation_platform_s1::internal::database::ukm_types::IndexedTensors;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::{
    features, MetadataWriter, MetricNameHasher,
};
use components_segmentation_platform_s2::internal::database::signal_key::Kind;

use super::*;
use crate::internal::metadata::metadata_utils::ValidationResult as V;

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

/// `base::Time::FromDeltaSinceWindowsEpoch(...)` with a microsecond value.
fn time_from_micros(micros: i64) -> Time {
    Time::from_origin(TimeDelta::from_micros(micros))
}

/// `AddDiscreteMapping` of the C++ test.
fn add_discrete_mapping(
    metadata: &mut SegmentationModelMetadata,
    mappings: &[(f32, f32)],
    discrete_mapping_key: &str,
) {
    let mapping = metadata
        .discrete_mappings
        .entry(discrete_mapping_key.to_owned())
        .or_default();
    for &(min_result, rank) in mappings {
        mapping
            .entries
            .push(SegmentationModelMetadata_DiscreteMapping_Entry {
                min_result: Some(min_result),
                rank: Some(i64::from(rank as i32)),
                ..Default::default()
            });
    }
}

#[test]
fn test_segment_info_validation() {
    let mut segment_info = SegmentInfo::default();
    assert_eq!(validate_segment_info(&segment_info), V::SegmentIDNotFound);

    segment_info.segment_id = Some(SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB);
    assert_eq!(validate_segment_info(&segment_info), V::MetadataNotFound);

    // The rest of this test verifies that at least some metadata is verified.
    let metadata = segment_info
        .model_metadata
        .get_or_insert_with(Default::default);
    metadata.time_unit = Some(TimeUnit::UNKNOWN_TIME_UNIT);
    assert_eq!(validate_segment_info(&segment_info), V::TimeUnitInvald);

    segment_info
        .model_metadata
        .get_or_insert_with(Default::default)
        .time_unit = Some(TimeUnit::DAY);
    assert_eq!(validate_segment_info(&segment_info), V::ValidationSuccess);
    assert!(!segment_info.has_model_source());

    segment_info.model_source = Some(ModelSource::DEFAULT_MODEL_SOURCE);
    assert_eq!(
        segment_info.model_source(),
        ModelSource::DEFAULT_MODEL_SOURCE
    );
}

#[test]
fn test_default_metadata_is_invalid() {
    let empty = SegmentationModelMetadata::default();
    assert_eq!(validate_metadata(&empty), V::TimeUnitInvald);
}

#[test]
fn test_metadata_validation() {
    let mut metadata = SegmentationModelMetadata::default();
    metadata.time_unit = Some(TimeUnit::UNKNOWN_TIME_UNIT);
    assert_eq!(validate_metadata(&metadata), V::TimeUnitInvald);

    metadata.time_unit = Some(TimeUnit::DAY);
    assert_eq!(validate_metadata(&metadata), V::ValidationSuccess);

    let version_info = metadata.version_info.get_or_insert_with(Default::default);
    version_info.metadata_min_version = Some(CurrentVersion::METADATA_VERSION.0 + 1);
    assert_eq!(validate_metadata(&metadata), V::VersionNotSupported);
}

#[test]
fn test_metadata_uma_feature_validation() {
    let mut feature = UMAFeature::default();
    assert_eq!(
        validate_metadata_uma_feature(&feature, hasher()),
        V::SignalTypeInvalid
    );

    feature.r#type = Some(SignalType::UNKNOWN_SIGNAL_TYPE);
    assert_eq!(
        validate_metadata_uma_feature(&feature, hasher()),
        V::SignalTypeInvalid
    );

    feature.r#type = Some(SignalType::UKM_EVENT);
    assert_eq!(
        validate_metadata_uma_feature(&feature, hasher()),
        V::SignalTypeInvalid
    );

    // name not required for USER_ACTION.
    feature.r#type = Some(SignalType::USER_ACTION);
    assert_eq!(
        validate_metadata_uma_feature(&feature, hasher()),
        V::FeatureNameHashNotFound
    );

    feature.r#type = Some(SignalType::HISTOGRAM_ENUM);
    assert_eq!(
        validate_metadata_uma_feature(&feature, hasher()),
        V::FeatureNameNotFound
    );

    feature.r#type = Some(SignalType::HISTOGRAM_VALUE);
    assert_eq!(
        validate_metadata_uma_feature(&feature, hasher()),
        V::FeatureNameNotFound
    );

    feature.name = Some("test name".to_owned());
    assert_eq!(
        validate_metadata_uma_feature(&feature, hasher()),
        V::FeatureNameHashNotFound
    );

    feature.name_hash = Some(hasher().hash_metric_name("not the correct name"));
    assert_eq!(
        validate_metadata_uma_feature(&feature, hasher()),
        V::FeatureNameHashDoesNotMatchName
    );

    feature.name_hash = Some(hasher().hash_metric_name("test name"));
    assert_eq!(
        validate_metadata_uma_feature(&feature, hasher()),
        V::FeatureAggregationNotFound
    );

    feature.aggregation = Some(Aggregation::COUNT);
    // No bucket_count or tensor_length is valid.
    assert_eq!(
        validate_metadata_uma_feature(&feature, hasher()),
        V::ValidationSuccess
    );

    feature.bucket_count = Some(456);
    // Aggregation=COUNT requires tensor length = 1.
    assert_eq!(
        validate_metadata_uma_feature(&feature, hasher()),
        V::FeatureTensorLengthInvalid
    );

    let tensor_length_1 = [
        Aggregation::COUNT,
        Aggregation::COUNT_BOOLEAN,
        Aggregation::BUCKETED_COUNT_BOOLEAN_TRUE_COUNT,
        Aggregation::SUM,
        Aggregation::SUM_BOOLEAN,
        Aggregation::BUCKETED_SUM_BOOLEAN_TRUE_COUNT,
    ];
    let tensor_length_bucket_count = [
        Aggregation::BUCKETED_COUNT,
        Aggregation::BUCKETED_COUNT_BOOLEAN,
        Aggregation::BUCKETED_CUMULATIVE_COUNT,
        Aggregation::BUCKETED_SUM,
        Aggregation::BUCKETED_SUM_BOOLEAN,
        Aggregation::BUCKETED_CUMULATIVE_SUM,
    ];
    for aggregation in tensor_length_1 {
        feature.aggregation = Some(aggregation);
        // If bucket count is 0, do not use for output, i.e. tensor_length should be
        // 0.
        feature.bucket_count = Some(0);
        feature.tensor_length = Some(1);
        assert_eq!(
            validate_metadata_uma_feature(&feature, hasher()),
            V::FeatureTensorLengthInvalid
        );
        feature.tensor_length = Some(0);
        assert_eq!(
            validate_metadata_uma_feature(&feature, hasher()),
            V::ValidationSuccess
        );
        // Tensor length should otherwise always be 1 for this aggregation type.
        feature.bucket_count = Some(456);
        feature.tensor_length = Some(10);
        assert_eq!(
            validate_metadata_uma_feature(&feature, hasher()),
            V::FeatureTensorLengthInvalid
        );
        feature.bucket_count = Some(456);
        feature.tensor_length = Some(1);
        assert_eq!(
            validate_metadata_uma_feature(&feature, hasher()),
            V::ValidationSuccess
        );
    }

    for aggregation in tensor_length_bucket_count {
        feature.aggregation = Some(aggregation);
        // If bucket count is 0, do not use for output, i.e. tensor_length should be
        // 0.
        feature.bucket_count = Some(0);
        feature.tensor_length = Some(1);
        assert_eq!(
            validate_metadata_uma_feature(&feature, hasher()),
            V::FeatureTensorLengthInvalid
        );
        feature.tensor_length = Some(0);
        assert_eq!(
            validate_metadata_uma_feature(&feature, hasher()),
            V::ValidationSuccess
        );
        // Tensor length should otherwise always be equal to bucket_count for this
        // aggregation type.
        feature.bucket_count = Some(456);
        feature.tensor_length = Some(1);
        assert_eq!(
            validate_metadata_uma_feature(&feature, hasher()),
            V::FeatureTensorLengthInvalid
        );
        feature.bucket_count = Some(456);
        feature.tensor_length = Some(456);
        assert_eq!(
            validate_metadata_uma_feature(&feature, hasher()),
            V::ValidationSuccess
        );
    }
}

#[test]
fn test_metadata_sql_feature_validation() {
    // Sql feature with no sql query string is invalid.
    let mut sql_feature = SqlFeature::default();
    assert_eq!(
        validate_metadata_sql_feature(&sql_feature),
        V::FeatureSqlQueryEmpty
    );

    sql_feature.sql = Some("sql query".to_owned());
    assert_eq!(
        validate_metadata_sql_feature(&sql_feature),
        V::ValidationSuccess
    );

    // Sql feature with a bind value with no value is invalid.
    sql_feature.bind_values.push(SqlFeature_BindValue {
        param_type: Some(SqlFeature_BindValue_ParamType::BOOL),
        ..Default::default()
    });
    assert_eq!(
        validate_metadata_sql_feature(&sql_feature),
        V::FeatureBindValuesInvalid
    );

    sql_feature.bind_values[0].value = Some(CustomInput::default());
    assert_eq!(
        validate_metadata_sql_feature(&sql_feature),
        V::ValidationSuccess
    );

    // Sql feature with a bind value of type unknown is invalid.
    sql_feature.bind_values[0].param_type = Some(SqlFeature_BindValue_ParamType::UNKNOWN);
    assert_eq!(
        validate_metadata_sql_feature(&sql_feature),
        V::FeatureBindValuesInvalid
    );
}

#[test]
fn test_metadata_sql_feature_tensor_length_validation() {
    // The number of "?" in the query string should be equal to the total of
    // bind_value's tensor_length.
    let mut sql_feature = SqlFeature {
        sql: Some("one bind_value ? ? ?".to_owned()),
        ..Default::default()
    };
    assert_eq!(
        validate_metadata_sql_feature(&sql_feature),
        V::FeatureBindValuesInvalid
    );

    // Add a bind_value with tensor length of 1.
    sql_feature.bind_values.push(SqlFeature_BindValue {
        param_type: Some(SqlFeature_BindValue_ParamType::BOOL),
        value: Some(CustomInput {
            tensor_length: Some(1),
            default_value: vec![0.0],
            ..Default::default()
        }),
        ..Default::default()
    });

    // Add a bind_value with tensor length of 2.
    sql_feature.bind_values.push(SqlFeature_BindValue {
        param_type: Some(SqlFeature_BindValue_ParamType::BOOL),
        value: Some(CustomInput {
            tensor_length: Some(2),
            default_value: vec![0.0, 0.0],
            ..Default::default()
        }),
        ..Default::default()
    });
    assert_eq!(
        validate_metadata_sql_feature(&sql_feature),
        V::ValidationSuccess
    );
}

#[test]
fn test_metadata_custom_input_validation() {
    // Empty custom input has tensor length of 0 and result in a valid input
    // tensor of length 0.
    let mut custom_input = CustomInput::default();
    assert_eq!(
        validate_metadata_custom_input(&custom_input),
        V::ValidationSuccess
    );

    // When fill policy is unknown, the custom input is invalid if the default
    // value list size is smaller than the input tensor length.
    custom_input.tensor_length = Some(1);
    assert_eq!(
        validate_metadata_custom_input(&custom_input),
        V::CustomInputInvalid
    );

    custom_input.default_value.push(0.0);
    assert_eq!(
        validate_metadata_custom_input(&custom_input),
        V::ValidationSuccess
    );

    // When default value is filled, tensor length must be smaller or equal than
    // the default value list size.
    custom_input.fill_policy = Some(CustomInput_FillPolicy::FILL_PREDICTION_TIME);
    custom_input.tensor_length = Some(2);
    assert_eq!(
        validate_metadata_custom_input(&custom_input),
        V::CustomInputInvalid
    );

    custom_input.tensor_length = Some(1);
    assert_eq!(
        validate_metadata_custom_input(&custom_input),
        V::ValidationSuccess
    );
}

/// A segment info with an output config whose predictor is a multi-class
/// classifier, as in the C++ tests.
fn segment_info_with_multi_class(
    configure: impl FnOnce(&mut Predictor_MultiClassClassifier),
) -> SegmentInfo {
    let mut segment_info = SegmentInfo {
        segment_id: Some(SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB),
        ..Default::default()
    };
    let metadata = segment_info
        .model_metadata
        .get_or_insert_with(Default::default);
    metadata.time_unit = Some(TimeUnit::DAY);
    let mut multi_class = Predictor_MultiClassClassifier::default();
    configure(&mut multi_class);
    metadata.output_config = Some(OutputConfig {
        predictor: Some(Predictor {
            PredictorType: Some(Predictor_PredictorTypeOneof::MultiClassClassifier(
                multi_class,
            )),
            ..Default::default()
        }),
        ..Default::default()
    });
    segment_info
}

#[test]
fn test_validate_multi_class_classifier_with_no_classes() {
    let segment_info = segment_info_with_multi_class(|_| {});
    assert_eq!(
        validate_segment_info_metadata_and_features(&segment_info, hasher()),
        V::MultiClassClassifierHasNoLabels
    );
}

#[test]
fn test_validate_multi_class_classifier_with_both_threshold_types() {
    let segment_info = segment_info_with_multi_class(|classifier| {
        classifier.class_labels.push("Foo".to_owned());
        classifier.class_labels.push("Bar".to_owned());
        // Either 'threshold' or 'class_thresholds' should be set, but not both.
        classifier.threshold = Some(0.5);
        classifier.class_thresholds.push(0.1);
        classifier.class_thresholds.push(0.2);
    });
    assert_eq!(
        validate_segment_info_metadata_and_features(&segment_info, hasher()),
        V::MultiClassClassifierUsesBothThresholdTypes
    );
}

#[test]
fn test_validate_multi_class_classifier_with_class_threshold_count_mismatch() {
    let segment_info = segment_info_with_multi_class(|classifier| {
        classifier.class_labels.push("Foo".to_owned());
        classifier.class_labels.push("Bar".to_owned());
        classifier.class_labels.push("Baz".to_owned());
        // There are 3 'class_labels' but only 2 'class_thresholds', both should have
        // the same count.
        classifier.class_thresholds.push(0.1);
        classifier.class_thresholds.push(0.2);
    });
    assert_eq!(
        validate_segment_info_metadata_and_features(&segment_info, hasher()),
        V::MultiClassClassifierClassAndThresholdCountMismatch
    );
}

#[test]
fn test_validate_multi_class_classifier_successfully() {
    let segment_info = segment_info_with_multi_class(|classifier| {
        classifier.class_labels.push("Foo".to_owned());
        classifier.class_labels.push("Bar".to_owned());
        classifier.class_thresholds.push(0.1);
        classifier.class_thresholds.push(0.2);
    });
    assert_eq!(
        validate_segment_info_metadata_and_features(&segment_info, hasher()),
        V::ValidationSuccess
    );
}

#[test]
fn test_set_feature_name_hashes_from_name() {
    // No crashes should happen if there are no features.
    let mut empty = SegmentationModelMetadata::default();
    set_feature_name_hashes_from_name(&mut empty, hasher());

    // Ensure that the name hash is overwritten.
    let mut one_feature_both_set = SegmentationModelMetadata::default();
    one_feature_both_set.features.push(UMAFeature {
        name: Some("both set".to_owned()),
        name_hash: Some(hasher().hash_metric_name("both set")),
        ..Default::default()
    });
    set_feature_name_hashes_from_name(&mut one_feature_both_set, hasher());
    assert_eq!(one_feature_both_set.features.len(), 1);
    assert_eq!(one_feature_both_set.features[0].name(), "both set");
    assert_eq!(
        one_feature_both_set.features[0].name_hash(),
        hasher().hash_metric_name("both set")
    );

    // Ensure that the name hash is overwritten if it is incorrect.
    let mut one_feature_both_set_hash_incorrect = SegmentationModelMetadata::default();
    one_feature_both_set_hash_incorrect
        .features
        .push(UMAFeature {
            name: Some("both set".to_owned()),
            name_hash: Some(hasher().hash_metric_name("INCORRECT NAME HASH")),
            ..Default::default()
        });
    set_feature_name_hashes_from_name(&mut one_feature_both_set_hash_incorrect, hasher());
    assert_eq!(one_feature_both_set_hash_incorrect.features.len(), 1);
    assert_eq!(
        one_feature_both_set_hash_incorrect.features[0].name(),
        "both set"
    );
    assert_eq!(
        one_feature_both_set_hash_incorrect.features[0].name_hash(),
        hasher().hash_metric_name("both set")
    );

    // Ensure that the name hash is set from the name.
    let mut one_feature_name_set = SegmentationModelMetadata::default();
    one_feature_name_set.features.push(UMAFeature {
        name: Some("only name set".to_owned()),
        ..Default::default()
    });
    set_feature_name_hashes_from_name(&mut one_feature_name_set, hasher());
    assert_eq!(one_feature_name_set.features.len(), 1);
    assert_eq!(one_feature_name_set.features[0].name(), "only name set");
    assert_eq!(
        one_feature_name_set.features[0].name_hash(),
        hasher().hash_metric_name("only name set")
    );

    // Name hash should be overwritten with the hash of the empty string in the
    // case of only the name hash having been set.
    let mut one_feature_name_hash_set = SegmentationModelMetadata::default();
    one_feature_name_hash_set.features.push(UMAFeature {
        name_hash: Some(hasher().hash_metric_name("only name hash set")),
        ..Default::default()
    });
    set_feature_name_hashes_from_name(&mut one_feature_name_hash_set, hasher());
    assert_eq!(one_feature_name_hash_set.features.len(), 1);
    assert_eq!(one_feature_name_hash_set.features[0].name(), "");
    assert_eq!(
        one_feature_name_hash_set.features[0].name_hash(),
        hasher().hash_metric_name("")
    );

    // When neither name nor name hash is set, we should still overwrite the name
    // hash with the hash of the empty string.
    let mut one_feature_nothing_set = SegmentationModelMetadata::default();
    // Add feature and set a different field to ensure it is added.
    one_feature_nothing_set.features.push(UMAFeature {
        r#type: Some(SignalType::USER_ACTION),
        ..Default::default()
    });
    set_feature_name_hashes_from_name(&mut one_feature_nothing_set, hasher());
    assert_eq!(one_feature_nothing_set.features.len(), 1);
    assert_eq!(one_feature_nothing_set.features[0].name(), "");
    assert_eq!(
        one_feature_nothing_set.features[0].name_hash(),
        hasher().hash_metric_name("")
    );

    // Ensure that the name hash is set for all features.
    let mut multiple_features = SegmentationModelMetadata::default();
    multiple_features.features.push(UMAFeature {
        name: Some("first multi".to_owned()),
        ..Default::default()
    });
    multiple_features.features.push(UMAFeature {
        name: Some("second multi".to_owned()),
        ..Default::default()
    });
    set_feature_name_hashes_from_name(&mut multiple_features, hasher());
    assert_eq!(multiple_features.features.len(), 2);
    assert_eq!(multiple_features.features[0].name(), "first multi");
    assert_eq!(
        multiple_features.features[0].name_hash(),
        hasher().hash_metric_name("first multi")
    );
    assert_eq!(multiple_features.features[1].name(), "second multi");
    assert_eq!(
        multiple_features.features[1].name_hash(),
        hasher().hash_metric_name("second multi")
    );
}

/// A fixed "now" for the time tests, in microseconds since the origin.
const NOW_MICROS: i64 = 13_300_000_000_000_000;

fn now() -> Time {
    time_from_micros(NOW_MICROS)
}

#[test]
fn test_has_fresh_results() {
    let now = now();
    let mut segment_info = SegmentInfo::default();
    // No result.
    assert!(!has_fresh_results(&segment_info, now));

    let metadata = segment_info
        .model_metadata
        .get_or_insert_with(Default::default);
    metadata.result_time_to_live = Some(1);
    metadata.time_unit = Some(TimeUnit::DAY);

    // Stale results.
    let prediction_result = segment_info
        .prediction_result
        .get_or_insert_with(Default::default);
    let result_time = now - TimeDelta::from_days(3);
    prediction_result.timestamp_us = Some(result_time.since_origin().in_micros());
    assert!(!has_fresh_results(&segment_info, now));

    // Fresh results.
    let result_time = now - TimeDelta::from_hours(2);
    segment_info
        .prediction_result
        .get_or_insert_with(Default::default)
        .timestamp_us = Some(result_time.since_origin().in_micros());
    assert!(has_fresh_results(&segment_info, now));
}

#[test]
fn test_has_expired_or_unavailable_result() {
    let mut segment_info = SegmentInfo::default();
    let metadata = segment_info
        .model_metadata
        .get_or_insert_with(Default::default);
    metadata.result_time_to_live = Some(7);
    metadata.time_unit = Some(TimeUnit::DAY);
    let now = now();

    // No result.
    assert!(has_expired_or_unavailable_result(&segment_info, now));

    // Unexpired result.
    let result_time = now - TimeDelta::from_days(3);
    let prediction_result = segment_info
        .prediction_result
        .get_or_insert_with(Default::default);
    prediction_result.timestamp_us = Some(result_time.since_origin().in_micros());
    prediction_result.result.push(1.0);
    assert!(!has_expired_or_unavailable_result(&segment_info, now));

    // Expired result.
    let result_time = now - TimeDelta::from_days(30);
    segment_info
        .prediction_result
        .get_or_insert_with(Default::default)
        .timestamp_us = Some(result_time.since_origin().in_micros());
    assert!(has_expired_or_unavailable_result(&segment_info, now));
}

#[test]
fn test_get_time_unit() {
    let mut metadata = SegmentationModelMetadata::default();
    metadata.time_unit = Some(TimeUnit::DAY);
    assert_eq!(TimeDelta::from_days(1), get_time_unit(&metadata));
    metadata.time_unit = Some(TimeUnit::HOUR);
    assert_eq!(TimeDelta::from_hours(1), get_time_unit(&metadata));
    metadata.time_unit = Some(TimeUnit::MINUTE);
    assert_eq!(TimeDelta::from_minutes(1), get_time_unit(&metadata));
    metadata.time_unit = Some(TimeUnit::SECOND);
    assert_eq!(TimeDelta::from_secs(1), get_time_unit(&metadata));
    metadata.time_unit = Some(TimeUnit::WEEK);
    assert_eq!(TimeDelta::from_days(7), get_time_unit(&metadata));
    metadata.time_unit = Some(TimeUnit::MONTH);
    assert_eq!(TimeDelta::from_days(30), get_time_unit(&metadata));
    metadata.time_unit = Some(TimeUnit::YEAR);
    assert_eq!(TimeDelta::from_days(365), get_time_unit(&metadata));
}

#[test]
fn test_signal_type_to_signal_kind() {
    assert_eq!(
        Kind::UserAction,
        signal_type_to_signal_kind(SignalType::USER_ACTION)
    );
    assert_eq!(
        Kind::HistogramEnum,
        signal_type_to_signal_kind(SignalType::HISTOGRAM_ENUM)
    );
    assert_eq!(
        Kind::HistogramValue,
        signal_type_to_signal_kind(SignalType::HISTOGRAM_VALUE)
    );
    assert_eq!(
        Kind::Unknown,
        signal_type_to_signal_kind(SignalType::UNKNOWN_SIGNAL_TYPE)
    );
}

#[test]
fn test_signal_kind_to_signal_type() {
    assert_eq!(
        SignalType::USER_ACTION,
        signal_kind_to_signal_type(Kind::UserAction)
    );
    assert_eq!(
        SignalType::HISTOGRAM_ENUM,
        signal_kind_to_signal_type(Kind::HistogramEnum)
    );
    assert_eq!(
        SignalType::HISTOGRAM_VALUE,
        signal_kind_to_signal_type(Kind::HistogramValue)
    );
    assert_eq!(
        SignalType::UNKNOWN_SIGNAL_TYPE,
        signal_kind_to_signal_type(Kind::Unknown)
    );
}

#[test]
fn test_check_discrete_mapping() {
    let mut metadata = SegmentationModelMetadata::default();
    let segmentation_key = "some_key";
    let mapping = [(0.2_f32, 1.0_f32), (0.5, 3.0), (0.7, 4.0)];
    add_discrete_mapping(&mut metadata, &mapping, segmentation_key);
    assert_eq!(
        0.0,
        convert_to_discrete_score(segmentation_key, 0.1, &metadata)
    );
    assert_eq!(
        1.0,
        convert_to_discrete_score(segmentation_key, 0.4, &metadata)
    );
    assert_eq!(
        3.0,
        convert_to_discrete_score(segmentation_key, 0.5, &metadata)
    );
    assert_eq!(
        3.0,
        convert_to_discrete_score(segmentation_key, 0.6, &metadata)
    );
    assert_eq!(
        4.0,
        convert_to_discrete_score(segmentation_key, 0.9, &metadata)
    );
}

#[test]
fn test_check_discrete_mapping_in_non_ascending_order() {
    let mut metadata = SegmentationModelMetadata::default();
    let segmentation_key = "some_key";
    let mapping = [(0.2_f32, 1.0_f32), (0.7, 4.0), (0.5, 3.0)];
    add_discrete_mapping(&mut metadata, &mapping, segmentation_key);
    assert_eq!(
        0.0,
        convert_to_discrete_score(segmentation_key, 0.1, &metadata)
    );
    assert_eq!(
        1.0,
        convert_to_discrete_score(segmentation_key, 0.4, &metadata)
    );
    assert_eq!(
        3.0,
        convert_to_discrete_score(segmentation_key, 0.5, &metadata)
    );
    assert_eq!(
        3.0,
        convert_to_discrete_score(segmentation_key, 0.6, &metadata)
    );
    assert_eq!(
        4.0,
        convert_to_discrete_score(segmentation_key, 0.9, &metadata)
    );
}

#[test]
fn test_check_missing_discrete_mapping() {
    let metadata = SegmentationModelMetadata::default();
    let segmentation_key = "some_key";
    // Any value should result in the input score, since no mapping exists.
    assert!((convert_to_discrete_score(segmentation_key, 0.9, &metadata) - 0.9).abs() < 0.01);
}

#[test]
fn test_check_default_discrete_mapping() {
    let segmentation_key = "some_key";
    let mapping_specific = [(0.2_f32, 1.0_f32), (0.5, 3.0), (0.7, 4.0)];
    let mapping_default = [(0.2_f32, 5.0_f32), (0.5, 6.0), (0.7, 7.0)];
    let mut metadata = SegmentationModelMetadata::default();
    add_discrete_mapping(&mut metadata, &mapping_specific, segmentation_key);
    add_discrete_mapping(&mut metadata, &mapping_default, "my-default");

    // No valid mapping should be found since there is no default mapping, returns
    // the score.
    assert!((convert_to_discrete_score("non-existing-key", 0.6, &metadata) - 0.6).abs() < 0.01);

    metadata.default_discrete_mapping = Some("my-default".to_owned());
    // Should now use the default values instead of the one from the
    // one in the configuration key.
    assert!((convert_to_discrete_score("non-existing-key", 0.6, &metadata) - 6.0).abs() < 0.01);
}

#[test]
fn test_check_missing_default_discrete_mapping() {
    let mut metadata = SegmentationModelMetadata::default();
    let mapping_default = [(0.2_f32, 5.0_f32), (0.5, 6.0), (0.7, 7.0)];
    add_discrete_mapping(&mut metadata, &mapping_default, "my-default");
    metadata.default_discrete_mapping = Some("not-my-default".to_owned());

    // Should not find 'not-my-default' mapping, since it is registered as
    // 'my-default', so we should get the score as default value.
    assert!((convert_to_discrete_score("non-existing-key", 0.6, &metadata) - 0.6).abs() < 0.01);
}

#[test]
fn test_segmetation_model_metadata_to_string() {
    let mut metadata = SegmentationModelMetadata::default();
    assert!(segmetation_model_metadata_to_string(&metadata).is_empty());

    let feature = UMAFeature {
        r#type: Some(SignalType::UNKNOWN_SIGNAL_TYPE),
        name: Some("test name".to_owned()),
        aggregation: Some(Aggregation::COUNT),
        bucket_count: Some(456),
        ..Default::default()
    };
    metadata.features.push(feature.clone());
    let expected = "feature:{type:UNKNOWN_SIGNAL_TYPE, name:test name, bucket_count:456, \
                    aggregation:COUNT}";
    assert_eq!(segmetation_model_metadata_to_string(&metadata), expected);

    metadata.bucket_duration = Some(10);
    metadata.min_signal_collection_length = Some(7);
    assert_eq!(
        segmetation_model_metadata_to_string(&metadata),
        format!("{expected}, bucket_duration:10, min_signal_collection_length:7")
    );
}

/// `GetAllUmaFeatures` copies the features of `model_metadata`.
#[test]
fn test_get_all_uma_features() {
    let mut model_metadata = SegmentationModelMetadata::default();
    model_metadata.features.push(UMAFeature {
        name: Some("feature1".to_owned()),
        ..Default::default()
    });
    model_metadata.features.push(UMAFeature {
        name: Some("feature2".to_owned()),
        ..Default::default()
    });
    let expected = get_all_uma_features(&model_metadata, false);
    assert_eq!(model_metadata.features.len(), expected.len());
    for (feature, copy) in model_metadata.features.iter().zip(&expected) {
        assert_eq!(feature.name(), copy.name());
    }
}

#[test]
fn test_get_all_uma_features_with_input_features() {
    let mut model_metadata = SegmentationModelMetadata::default();
    // Adds two inputs.
    model_metadata.input_features.push(InputFeature {
        Feature: Some(InputFeature_FeatureOneof::UmaFeature(UMAFeature {
            name: Some("feature1".to_owned()),
            ..Default::default()
        })),
        ..Default::default()
    });
    model_metadata.input_features.push(InputFeature {
        Feature: Some(InputFeature_FeatureOneof::UmaFeature(UMAFeature {
            name: Some("feature2".to_owned()),
            ..Default::default()
        })),
        ..Default::default()
    });
    // Adds one output.
    model_metadata.training_outputs = Some(TrainingOutputs {
        outputs: vec![TrainingOutput {
            output: Some(TrainingOutput_OutputOneof::UmaOutput(UMAOutput {
                uma_feature: Some(UMAFeature {
                    name: Some("output".to_owned()),
                    ..Default::default()
                }),
                ..Default::default()
            })),
            ..Default::default()
        }],
        ..Default::default()
    });

    let expected = get_all_uma_features(&model_metadata, false);
    // Verifies that only all the inputs are included.
    assert_eq!(model_metadata.input_features.len(), expected.len());
    for (input, copy) in model_metadata.input_features.iter().zip(&expected) {
        if input.has_uma_feature() {
            assert_eq!(input.uma_feature().name(), copy.name());
        }
    }
}

#[test]
fn test_get_all_uma_features_with_uma_output() {
    let mut model_metadata = SegmentationModelMetadata::default();
    model_metadata.training_outputs = Some(TrainingOutputs {
        outputs: vec![TrainingOutput {
            output: Some(TrainingOutput_OutputOneof::UmaOutput(UMAOutput {
                uma_feature: Some(UMAFeature {
                    name: Some("output".to_owned()),
                    ..Default::default()
                }),
                ..Default::default()
            })),
            ..Default::default()
        }],
        ..Default::default()
    });
    let expected = get_all_uma_features(&model_metadata, true);
    assert_eq!(expected.len(), 1);
    assert_eq!(expected[0].name(), "output");
}

/// Bind arguments of the SQL inputs, as `static` data for `BindValues`.
static SQL_BIND_ARGS_1: [(&str, &str); 1] = [("name", "sql_input_1")];
static SQL_BIND_ARGS_2: [(&str, &str); 1] = [("name", "sql_input_2")];

static SQL_BIND_VALUES: [(SqlFeature_BindValue_ParamType, features::CustomInput); 2] = [
    (
        SqlFeature_BindValue_ParamType::DOUBLE,
        features::CustomInput {
            tensor_length: 1,
            fill_policy: CustomInput_FillPolicy::FILL_FROM_INPUT_CONTEXT,
            default_value: features::DefaultValue::NotSet,
            name: None,
            args: &SQL_BIND_ARGS_1,
        },
    ),
    (
        SqlFeature_BindValue_ParamType::BOOL,
        features::CustomInput {
            tensor_length: 2,
            fill_policy: CustomInput_FillPolicy::FILL_FROM_INPUT_CONTEXT,
            default_value: features::DefaultValue::NotSet,
            name: None,
            args: &SQL_BIND_ARGS_2,
        },
    ),
];

#[test]
fn test_get_input_keys_for_metadata() {
    const SQL_QUERY: &str = "some sql query with three bind value ? ? ?";
    let mut metadata = SegmentationModelMetadata::default();
    {
        let mut writer = MetadataWriter::new(&mut metadata, hasher());
        let feature = features::SqlFeature {
            sql: SQL_QUERY,
            events: &[],
        };
        writer.add_sql_feature_with_bind_values(&feature, &SQL_BIND_VALUES);
        writer.add_from_input_context("input_id", "custom_input1");
        writer.add_from_input_context("input_id", "custom_input2");
    }

    let all_inputs = get_input_keys_for_metadata(&metadata);
    let expected: BTreeSet<String> = [
        "sql_input_1",
        "sql_input_2",
        "custom_input1",
        "custom_input2",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    assert_eq!(all_inputs, expected);
}

#[test]
fn test_config_uses_legacy_output() {
    use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId as Id;
    use components_segmentation_platform_s1::public::config::{Config, SegmentMetadata};

    let make_config = |segment_id: SegmentId| {
        let mut config = Config {
            segmentation_key: "test_key".to_owned(),
            segmentation_uma_name: "uma_name".to_owned(),
            segment_selection_ttl: TimeDelta::from_days(1),
            unknown_selection_ttl: TimeDelta::from_days(1),
            segments: BTreeMap::new(),
            auto_execute_and_cache: false,
            input_delegates: BTreeMap::new(),
            is_boolean_segment: false,
        };
        config
            .segments
            .insert(segment_id, Box::new(SegmentMetadata::new("uma_name")));
        config
    };

    let config = make_config(Id::OPTIMIZATION_TARGET_SEGMENTATION_FEED_USER);
    assert!(!config_uses_legacy_output(&config));
    let config = make_config(Id::OPTIMIZATION_TARGET_SEGMENTATION_SEARCH_USER);
    assert!(!config_uses_legacy_output(&config));
}

#[test]
fn test_validate_metadata_and_features() {
    let mut metadata = SegmentationModelMetadata::default();
    metadata.time_unit = Some(TimeUnit::UNKNOWN_TIME_UNIT);
    assert_eq!(
        validate_metadata_and_features(&metadata, hasher()),
        V::TimeUnitInvald
    );

    metadata.time_unit = Some(TimeUnit::DAY);
    assert_eq!(
        validate_metadata_and_features(&metadata, hasher()),
        V::ValidationSuccess
    );

    // Verify adding a single features adds new requirements.
    metadata.features.push(UMAFeature::default());
    assert_eq!(
        validate_metadata_and_features(&metadata, hasher()),
        V::SignalTypeInvalid
    );

    // Fully flesh out an example feature and verify validation starts working
    // again.
    let feature1 = &mut metadata.features[0];
    feature1.r#type = Some(SignalType::USER_ACTION);
    feature1.name_hash = Some(hasher().hash_metric_name("some user action"));
    feature1.aggregation = Some(Aggregation::COUNT);
    feature1.bucket_count = Some(1);
    feature1.tensor_length = Some(1);
    assert_eq!(
        validate_metadata_and_features(&metadata, hasher()),
        V::ValidationSuccess
    );

    // Verify adding another feature adds new requirements again.
    metadata.features.push(UMAFeature::default());
    assert_eq!(
        validate_metadata_and_features(&metadata, hasher()),
        V::SignalTypeInvalid
    );

    // Fully flesh out the second feature and verify validation starts working
    // again.
    let feature2 = &mut metadata.features[1];
    feature2.r#type = Some(SignalType::HISTOGRAM_VALUE);
    feature2.name = Some("some histogram".to_owned());
    feature2.name_hash = Some(hasher().hash_metric_name("some histogram"));
    feature2.aggregation = Some(Aggregation::BUCKETED_COUNT);
    feature2.bucket_count = Some(2);
    feature2.tensor_length = Some(2);
    assert_eq!(
        validate_metadata_and_features(&metadata, hasher()),
        V::ValidationSuccess
    );
}

#[test]
fn test_validate_metadata_and_input_features() {
    let mut metadata = SegmentationModelMetadata::default();
    metadata.time_unit = Some(TimeUnit::DAY);
    assert_eq!(
        validate_metadata_and_features(&metadata, hasher()),
        V::ValidationSuccess
    );

    // Verify adding a single input feature adds new requirements.
    metadata.input_features.push(InputFeature::default());
    assert_eq!(
        validate_metadata_and_features(&metadata, hasher()),
        V::FeatureListInvalid
    );

    metadata.input_features[0].Feature =
        Some(InputFeature_FeatureOneof::UmaFeature(UMAFeature::default()));
    assert_eq!(
        validate_metadata_and_features(&metadata, hasher()),
        V::SignalTypeInvalid
    );

    // Fully flesh out an example input feature and verify validation starts
    // working again.
    if let Some(InputFeature_FeatureOneof::UmaFeature(feature1)) =
        &mut metadata.input_features[0].Feature
    {
        feature1.r#type = Some(SignalType::USER_ACTION);
        feature1.name_hash = Some(hasher().hash_metric_name("some user action"));
        feature1.aggregation = Some(Aggregation::COUNT);
        feature1.bucket_count = Some(1);
        feature1.tensor_length = Some(1);
    }
    assert_eq!(
        validate_metadata_and_features(&metadata, hasher()),
        V::ValidationSuccess
    );

    // Verify adding another feature adds new requirements again.
    metadata.input_features.push(InputFeature {
        Feature: Some(InputFeature_FeatureOneof::UmaFeature(UMAFeature::default())),
        ..Default::default()
    });
    assert_eq!(
        validate_metadata_and_features(&metadata, hasher()),
        V::SignalTypeInvalid
    );

    // Fully flesh out the second feature and verify validation starts working
    // again.
    if let Some(InputFeature_FeatureOneof::UmaFeature(feature2)) =
        &mut metadata.input_features[1].Feature
    {
        feature2.r#type = Some(SignalType::HISTOGRAM_VALUE);
        feature2.name = Some("some histogram".to_owned());
        feature2.name_hash = Some(hasher().hash_metric_name("some histogram"));
        feature2.aggregation = Some(Aggregation::BUCKETED_COUNT);
        feature2.bucket_count = Some(2);
        feature2.tensor_length = Some(2);
    }
    assert_eq!(
        validate_metadata_and_features(&metadata, hasher()),
        V::ValidationSuccess
    );

    // Verify that sql_feature is validated with ValidateMetadataSqlFeature.
    metadata.input_features.push(InputFeature {
        Feature: Some(InputFeature_FeatureOneof::SqlFeature(SqlFeature::default())),
        ..Default::default()
    });
    assert_eq!(
        validate_metadata_and_features(&metadata, hasher()),
        V::FeatureSqlQueryEmpty
    );

    if let Some(InputFeature_FeatureOneof::SqlFeature(sql)) =
        &mut metadata.input_features[2].Feature
    {
        sql.sql = Some("SELECT COUNT(*) FROM metrics WHERE param = ?".to_owned());
    }
    assert_eq!(
        validate_metadata_and_features(&metadata, hasher()),
        V::FeatureBindValuesInvalid
    );

    if let Some(InputFeature_FeatureOneof::SqlFeature(sql)) =
        &mut metadata.input_features[2].Feature
    {
        sql.sql = Some("SELECT COUNT(*) FROM metrics".to_owned());
    }
    assert_eq!(
        validate_metadata_and_features(&metadata, hasher()),
        V::ValidationSuccess
    );

    // Verify that setting both features and input_features list is invalid.
    metadata.features.push(UMAFeature {
        r#type: Some(SignalType::HISTOGRAM_VALUE),
        name: Some("some other histogram".to_owned()),
        name_hash: Some(hasher().hash_metric_name("some other histogram")),
        aggregation: Some(Aggregation::BUCKETED_COUNT),
        bucket_count: Some(2),
        tensor_length: Some(2),
        ..Default::default()
    });
    assert_eq!(
        validate_metadata_and_features(&metadata, hasher()),
        V::FeatureListInvalid
    );
}

#[test]
fn test_metadata_indexed_tensors_validation() {
    // Empty indexed tensors are valid.
    let mut tensor: IndexedTensors = BTreeMap::new();
    assert_eq!(validate_indexed_tensors(&tensor, 0), V::ValidationSuccess);

    // Not continuously indexed tensors are invalid.
    let value: Vec<_> = Vec::new();
    tensor.insert(0, value.clone());
    tensor.insert(1, value.clone());
    tensor.insert(3, value.clone());
    assert_eq!(
        validate_indexed_tensors(&tensor, tensor.len()),
        V::IndexedTensorsInvalid
    );

    tensor.insert(2, value.clone());
    assert_eq!(
        validate_indexed_tensors(&tensor, tensor.len()),
        V::ValidationSuccess
    );

    // The tensor size should match the expected tensor size.
    assert_eq!(
        validate_indexed_tensors(&tensor, tensor.len() - 1),
        V::IndexedTensorsInvalid
    );
}

#[test]
fn test_validate_segement_info_metadata_and_features() {
    let mut segment_info = SegmentInfo::default();
    assert_eq!(
        validate_segment_info_metadata_and_features(&segment_info, hasher()),
        V::SegmentIDNotFound
    );

    segment_info.segment_id = Some(SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB);
    assert_eq!(
        validate_segment_info_metadata_and_features(&segment_info, hasher()),
        V::MetadataNotFound
    );

    let metadata = segment_info
        .model_metadata
        .get_or_insert_with(Default::default);
    metadata.time_unit = Some(TimeUnit::DAY);
    assert_eq!(
        validate_segment_info_metadata_and_features(&segment_info, hasher()),
        V::ValidationSuccess
    );

    // Verify adding a single features adds new requirements.
    let metadata = segment_info
        .model_metadata
        .get_or_insert_with(Default::default);
    metadata.features.push(UMAFeature::default());
    assert_eq!(
        validate_segment_info_metadata_and_features(&segment_info, hasher()),
        V::SignalTypeInvalid
    );

    // Fully flesh out an example feature and verify validation starts working
    // again.
    let feature1 = &mut segment_info
        .model_metadata
        .get_or_insert_with(Default::default)
        .features[0];
    feature1.r#type = Some(SignalType::USER_ACTION);
    feature1.name_hash = Some(hasher().hash_metric_name("some user action"));
    feature1.aggregation = Some(Aggregation::COUNT);
    feature1.bucket_count = Some(1);
    feature1.tensor_length = Some(1);
    assert_eq!(
        validate_segment_info_metadata_and_features(&segment_info, hasher()),
        V::ValidationSuccess
    );
}

/// A repeated float and an optional float with the same field number are
/// encoded the same way, so the old optional message can read the new one.
#[test]
fn validating_prediction_result_optional_vs_repeated() {
    use chromium_proto::components::segmentation_platform::internal::proto::model_prediction::LegacyPredictionResultForTesting;
    use chromium_proto::wire::Message as _;

    // Serialised string for optional float result = 0.8.
    let legacy_result = LegacyPredictionResultForTesting {
        result: Some(0.8),
        ..Default::default()
    };
    let serialised_result_without_repeated = legacy_result.encode();

    // Serialised string for repeated float result = {0.8}.
    let mut segment_info = SegmentInfo::default();
    segment_info
        .prediction_result
        .get_or_insert_with(Default::default)
        .result
        .push(0.8);
    let serialised_result_with_repeated = segment_info.prediction_result().encode();
    assert_eq!(
        serialised_result_without_repeated,
        serialised_result_with_repeated
    );

    // Deserialising the serialised string back.
    let result = PredictionResult::decode(&serialised_result_without_repeated)
        .expect("the bytes are a valid PredictionResult");
    assert_eq!(result.result, vec![0.8_f32]);
}
