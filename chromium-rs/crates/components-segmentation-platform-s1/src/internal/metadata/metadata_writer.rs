// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/metadata/metadata_writer.h`
//! and `metadata_writer.cc`.
//!
//! The `features` module holds the feature descriptions of the C++ header. In
//! C++ a description is a constant with pointers into static arrays. Here the
//! pointers are `&'static` slices, so `enum_ids_size` is the length of
//! `accepted_enum_ids`, and a feature with no default values has an empty
//! slice.
//!
//! The writer's functions that return a pointer to the new message in C++
//! return nothing here: the message is written to the metadata at once, and
//! nothing else can reach it.

use chromium_proto::components::segmentation_platform::public::proto::aggregation::Aggregation;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::{
    CustomInput as ProtoCustomInput, CustomInput_FillPolicy, InputFeature,
    InputFeature_FeatureOneof, SegmentationModelMetadata,
    SegmentationModelMetadata_DiscreteMapping_Entry, SignalFilterConfig,
    SignalFilterConfig_UkmEvent, SqlFeature as ProtoSqlFeature, SqlFeature_BindValue,
    SqlFeature_BindValue_ParamType, TrainingOutput, TrainingOutput_OutputOneof, TrainingOutputs,
    TrainingOutputs_TriggerConfig, TrainingOutputs_TriggerConfig_DecisionType,
    TrainingOutputs_TriggerConfig_ObservationTrigger,
    TrainingOutputs_TriggerConfig_ObservationTrigger_TriggerOneof, UMAFeature as ProtoUmaFeature,
    UMAOutput,
};
use chromium_proto::components::segmentation_platform::public::proto::output_config::{
    OutputConfig, PredictedResultTTL, Predictor, Predictor_BinaryClassifier,
    Predictor_BinnedClassifier, Predictor_BinnedClassifier_Bin, Predictor_GenericPredictor,
    Predictor_MultiClassClassifier, Predictor_PredictorTypeOneof, TimeUnit,
};
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;

use crate::internal::database::ukm_types::{UkmEventHash, UkmMetricHash};

/// `base::HashMetricName` (`base/metrics/metrics_hashes.h`). No crate has it:
/// it is a hash of the metric name, which the caller supplies.
pub trait MetricNameHasher {
    /// The 64-bit hash of a histogram or user action name.
    fn hash_metric_name(&self, name: &str) -> u64;
}

/// The feature descriptions of `metadata_writer.h`, namespace `features`.
pub mod features {
    use super::*;

    /// `features::DefaultValue`: the default values of a feature.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub enum DefaultValue {
        #[default]
        NotSet,
        /// `DefaultValue(float)`.
        Single(f32),
        /// `DefaultValue(base::span<const float>)`.
        Span(&'static [f32]),
        /// `DefaultValue(const float*, size_t)`.
        Array(&'static [f32]),
    }

    /// `features::UMAFeature`: a feature based on a UMA metric.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct UMAFeature {
        pub signal_type: SignalType,
        pub name: &'static str,
        pub bucket_count: u64,
        pub tensor_length: u64,
        pub aggregation: Aggregation,
        /// The accepted enum ids. Its length is `enum_ids_size` in C++.
        pub accepted_enum_ids: &'static [i32],
        pub default_value: DefaultValue,
    }

    impl UMAFeature {
        /// `UMAFeature::FromUserAction`.
        pub const fn from_user_action(name: &'static str, bucket_count: u64) -> Self {
            UMAFeature {
                signal_type: SignalType::USER_ACTION,
                name,
                bucket_count,
                tensor_length: 1,
                aggregation: Aggregation::COUNT,
                accepted_enum_ids: &[],
                default_value: DefaultValue::NotSet,
            }
        }

        /// `UMAFeature::FromValueHistogram`.
        pub const fn from_value_histogram(
            name: &'static str,
            bucket_count: u64,
            aggregation: Aggregation,
            default_values: &'static [f32],
        ) -> Self {
            UMAFeature {
                signal_type: SignalType::HISTOGRAM_VALUE,
                name,
                bucket_count,
                tensor_length: 1,
                aggregation,
                accepted_enum_ids: &[],
                default_value: DefaultValue::Array(default_values),
            }
        }

        /// `UMAFeature::FromEnumHistogram`.
        pub const fn from_enum_histogram(
            name: &'static str,
            bucket_count: u64,
            enum_ids: &'static [i32],
        ) -> Self {
            UMAFeature {
                signal_type: SignalType::HISTOGRAM_ENUM,
                name,
                bucket_count,
                tensor_length: 1,
                aggregation: Aggregation::COUNT,
                accepted_enum_ids: enum_ids,
                default_value: DefaultValue::NotSet,
            }
        }

        /// `UMAFeature::FromLatestOrDefaultValue`.
        pub const fn from_latest_or_default_value(
            name: &'static str,
            bucket_count: u64,
            default_value_float: f32,
        ) -> Self {
            UMAFeature {
                signal_type: SignalType::HISTOGRAM_VALUE,
                name,
                bucket_count,
                tensor_length: 1,
                aggregation: Aggregation::LATEST_OR_DEFAULT,
                accepted_enum_ids: &[],
                default_value: DefaultValue::Single(default_value_float),
            }
        }
    }

    /// `features::SqlFeature::EventAndMetrics`.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct EventAndMetrics {
        pub event_hash: UkmEventHash,
        pub metrics: &'static [UkmMetricHash],
    }

    /// `features::SqlFeature`: a feature based on a SQL query.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct SqlFeature {
        pub sql: &'static str,
        pub events: &'static [EventAndMetrics],
    }

    /// `features::CustomInput`: a feature that an input delegate fills in.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct CustomInput {
        pub tensor_length: u64,
        pub fill_policy: CustomInput_FillPolicy,
        pub default_value: DefaultValue,
        pub name: Option<&'static str>,
        /// The additional arguments, as `(key, value)` pairs.
        pub args: &'static [(&'static str, &'static str)],
    }

    /// `features::BindValueType`.
    pub type BindValueType = SqlFeature_BindValue_ParamType;

    /// `features::BindValue`: the type of a bound value, and its input.
    pub type BindValue = (BindValueType, CustomInput);

    /// `features::BindValues`.
    pub type BindValues = &'static [BindValue];

    /// `features::Feature`: exactly one of a UMA, SQL or custom input feature.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum Feature {
        Uma(UMAFeature),
        Sql(SqlFeature),
        Custom(CustomInput),
    }

    impl Feature {
        /// `Feature::FromUMAFeature`.
        pub const fn from_uma_feature(uma_feature: UMAFeature) -> Self {
            Feature::Uma(uma_feature)
        }

        /// `Feature::FromSqlFeature`.
        pub const fn from_sql_feature(sql_feature: SqlFeature) -> Self {
            Feature::Sql(sql_feature)
        }

        /// `Feature::FromCustomInput`.
        pub const fn from_custom_input(custom_input: CustomInput) -> Self {
            Feature::Custom(custom_input)
        }
    }

    /// `features::UserAction`.
    pub const fn user_action(name: &'static str, bucket_count: u64) -> Feature {
        Feature::from_uma_feature(UMAFeature::from_user_action(name, bucket_count))
    }

    /// `features::UMAEnum`: for a `std::array` or a span of enum ids.
    pub const fn uma_enum(
        name: &'static str,
        bucket_count: u64,
        enum_ids: &'static [i32],
    ) -> Feature {
        Feature::from_uma_feature(UMAFeature::from_enum_histogram(
            name,
            bucket_count,
            enum_ids,
        ))
    }

    /// `features::UMACount`.
    pub const fn uma_count(name: &'static str, bucket_count: u64) -> Feature {
        Feature::from_uma_feature(UMAFeature::from_value_histogram(
            name,
            bucket_count,
            Aggregation::COUNT,
            &[],
        ))
    }

    /// `features::InputContext`.
    pub const fn input_context(name: &'static str) -> Feature {
        Feature::from_custom_input(CustomInput {
            tensor_length: 1,
            fill_policy: CustomInput_FillPolicy::FILL_FROM_INPUT_CONTEXT,
            default_value: DefaultValue::NotSet,
            name: Some(name),
            args: &[],
        })
    }

    /// `features::LatestOrDefaultValue`.
    pub const fn latest_or_default_value(
        name: &'static str,
        bucket_count: u64,
        default_value: f32,
    ) -> Feature {
        Feature::from_uma_feature(UMAFeature::from_latest_or_default_value(
            name,
            bucket_count,
            default_value,
        ))
    }

    /// `features::UMASum`.
    pub const fn uma_sum(name: &'static str, bucket_count: u64) -> Feature {
        Feature::from_uma_feature(UMAFeature {
            signal_type: SignalType::HISTOGRAM_VALUE,
            name,
            bucket_count,
            tensor_length: 1,
            aggregation: Aggregation::SUM,
            accepted_enum_ids: &[],
            default_value: DefaultValue::NotSet,
        })
    }

    /// `features::UMAAggregate`.
    pub const fn uma_aggregate(
        name: &'static str,
        bucket_count: u64,
        aggregation: Aggregation,
    ) -> Feature {
        Feature::from_uma_feature(UMAFeature {
            signal_type: SignalType::HISTOGRAM_VALUE,
            name,
            bucket_count,
            tensor_length: 1,
            aggregation,
            accepted_enum_ids: &[],
            default_value: DefaultValue::NotSet,
        })
    }
}

pub use features::{
    BindValue, BindValueType, BindValues, CustomInput, Feature, SqlFeature, UMAFeature,
};

/// `FeaturePair<EnumType>`.
pub type FeaturePair<E> = (E, Feature);

/// `FeatureSet<EnumType>`.
pub type FeatureSet<E> = &'static [FeaturePair<E>];

/// `LabelPair<EnumType>`.
pub type LabelPair<E> = (E, &'static str);

/// `LabelSet<EnumType>`.
pub type LabelSet<E> = &'static [LabelPair<E>];

/// The values of a default value, in the proto field.
fn fill_default_values(default_value: features::DefaultValue) -> Vec<f32> {
    match default_value {
        features::DefaultValue::NotSet => Vec::new(),
        features::DefaultValue::Single(value) => vec![value],
        features::DefaultValue::Span(values) | features::DefaultValue::Array(values) => {
            values.to_vec()
        }
    }
}

/// `FillCustomInput`: the proto of a custom input feature.
fn fill_custom_input(feature: &CustomInput) -> ProtoCustomInput {
    let mut input = ProtoCustomInput {
        tensor_length: Some(feature.tensor_length as i32),
        fill_policy: Some(feature.fill_policy),
        ..ProtoCustomInput::default()
    };
    input
        .default_value
        .extend(fill_default_values(feature.default_value));
    if let Some(name) = feature.name {
        input.name = Some(name.to_string());
    }
    for (key, value) in feature.args {
        input
            .additional_args
            .insert((*key).to_string(), (*value).to_string());
    }
    input
}

/// `PopulateMultiClassClassifier`.
fn populate_multi_class_classifier<S: AsRef<str>>(
    multi_class_classifier: &mut Predictor_MultiClassClassifier,
    class_labels: &[S],
    top_k_outputs: i32,
) {
    multi_class_classifier.top_k_outputs = Some(i64::from(top_k_outputs));
    for class_label in class_labels {
        multi_class_classifier
            .class_labels
            .push(class_label.as_ref().to_string());
    }
}

/// Runs `edit` on the multi-class classifier of `predictor`. As in C++, a
/// predictor of another kind is replaced by a new multi-class classifier.
fn with_multi_class_classifier(
    predictor: &mut Predictor,
    edit: impl FnOnce(&mut Predictor_MultiClassClassifier),
) {
    if !matches!(
        predictor.PredictorType,
        Some(Predictor_PredictorTypeOneof::MultiClassClassifier(_))
    ) {
        predictor.PredictorType = Some(Predictor_PredictorTypeOneof::MultiClassClassifier(
            Predictor_MultiClassClassifier::default(),
        ));
    }
    if let Some(Predictor_PredictorTypeOneof::MultiClassClassifier(classifier)) =
        &mut predictor.PredictorType
    {
        edit(classifier);
    }
}

/// Runs `edit` on the binned classifier of `predictor`, as above.
fn with_binned_classifier(
    predictor: &mut Predictor,
    edit: impl FnOnce(&mut Predictor_BinnedClassifier),
) {
    if !matches!(
        predictor.PredictorType,
        Some(Predictor_PredictorTypeOneof::BinnedClassifier(_))
    ) {
        predictor.PredictorType = Some(Predictor_PredictorTypeOneof::BinnedClassifier(
            Predictor_BinnedClassifier::default(),
        ));
    }
    if let Some(Predictor_PredictorTypeOneof::BinnedClassifier(classifier)) =
        &mut predictor.PredictorType
    {
        edit(classifier);
    }
}

/// Utility to write the metadata proto of default models.
pub struct MetadataWriter<'a> {
    metadata: &'a mut SegmentationModelMetadata,
    hasher: &'a dyn MetricNameHasher,
}

impl<'a> MetadataWriter<'a> {
    /// `MetadataWriter::MetadataWriter`. The writer does not own `metadata`.
    pub fn new(
        metadata: &'a mut SegmentationModelMetadata,
        hasher: &'a dyn MetricNameHasher,
    ) -> Self {
        MetadataWriter { metadata, hasher }
    }

    /// The proto of a UMA feature, with its name hash and default values.
    fn uma_feature_proto(&self, feature: &UMAFeature) -> ProtoUmaFeature {
        ProtoUmaFeature {
            r#type: Some(feature.signal_type),
            name: Some(feature.name.to_string()),
            name_hash: Some(self.hasher.hash_metric_name(feature.name)),
            bucket_count: Some(feature.bucket_count),
            tensor_length: Some(feature.tensor_length),
            aggregation: Some(feature.aggregation),
            enum_ids: feature.accepted_enum_ids.to_vec(),
            default_values: fill_default_values(feature.default_value),
            ..ProtoUmaFeature::default()
        }
    }

    /// `MetadataWriter::AddUmaFeatures`: appends the features in order, as
    /// training outputs if `is_output`, and as input features otherwise.
    pub fn add_uma_features(&mut self, features: &[UMAFeature], is_output: bool) {
        for feature in features {
            let uma_feature = self.uma_feature_proto(feature);
            if is_output {
                self.metadata
                    .training_outputs
                    .get_or_insert_with(TrainingOutputs::default)
                    .outputs
                    .push(TrainingOutput {
                        output: Some(TrainingOutput_OutputOneof::UmaOutput(UMAOutput {
                            uma_feature: Some(uma_feature),
                            ..UMAOutput::default()
                        })),
                        ..TrainingOutput::default()
                    });
            } else {
                self.metadata.input_features.push(InputFeature {
                    Feature: Some(InputFeature_FeatureOneof::UmaFeature(uma_feature)),
                    ..InputFeature::default()
                });
            }
        }
    }

    /// `MetadataWriter::AddFeatures(span)`: appends the features in order.
    pub fn add_features(&mut self, features: &[Feature]) {
        for feature in features {
            match feature {
                Feature::Uma(uma_feature) => self.add_uma_features(&[*uma_feature], false),
                Feature::Sql(sql_feature) => self.add_sql_feature(sql_feature),
                Feature::Custom(custom_input) => self.add_custom_input(custom_input),
            }
        }
    }

    /// `MetadataWriter::AddFeatures(FeatureSet)`: appends the features of a set
    /// of enum-keyed features, in order.
    pub fn add_feature_set<E>(&mut self, features_set: FeatureSet<E>) {
        for (_, feature) in features_set {
            self.add_features(std::slice::from_ref(feature));
        }
    }

    /// The proto of a SQL feature without bind values.
    fn sql_feature_proto(feature: &SqlFeature) -> ProtoSqlFeature {
        let mut proto = ProtoSqlFeature {
            sql: Some(feature.sql.to_string()),
            ..ProtoSqlFeature::default()
        };
        if !feature.events.is_empty() {
            let mut signal_filter = SignalFilterConfig::default();
            for event in feature.events {
                signal_filter.ukm_events.push(SignalFilterConfig_UkmEvent {
                    event_hash: Some(event.event_hash.get_unsafe_value()),
                    metric_hash_filter: event
                        .metrics
                        .iter()
                        .map(|metric| metric.get_unsafe_value())
                        .collect(),
                    ..SignalFilterConfig_UkmEvent::default()
                });
            }
            proto.signal_filter = Some(signal_filter);
        }
        proto
    }

    /// `MetadataWriter::AddSqlFeature(feature)`: appends a SQL input feature.
    pub fn add_sql_feature(&mut self, feature: &SqlFeature) {
        self.metadata.input_features.push(InputFeature {
            Feature: Some(InputFeature_FeatureOneof::SqlFeature(
                Self::sql_feature_proto(feature),
            )),
            ..InputFeature::default()
        });
    }

    /// `MetadataWriter::AddSqlFeature(feature, bind_values)`: appends a SQL
    /// input feature with its bound values. Each bound value gets the field
    /// indexes that its tensor takes.
    pub fn add_sql_feature_with_bind_values(
        &mut self,
        feature: &SqlFeature,
        bind_values: BindValues,
    ) {
        let mut proto = Self::sql_feature_proto(feature);
        let mut index: u64 = 0;
        for (param_type, input) in bind_values {
            let mut value = SqlFeature_BindValue {
                param_type: Some(*param_type),
                ..SqlFeature_BindValue::default()
            };
            for i in index..index + input.tensor_length {
                value.bind_field_index.push(i as i32);
            }
            index += input.tensor_length;
            value.value = Some(fill_custom_input(input));
            proto.bind_values.push(value);
        }
        self.metadata.input_features.push(InputFeature {
            Feature: Some(InputFeature_FeatureOneof::SqlFeature(proto)),
            ..InputFeature::default()
        });
    }

    /// `MetadataWriter::AddCustomInput`: appends a custom input feature.
    pub fn add_custom_input(&mut self, feature: &CustomInput) {
        self.metadata.input_features.push(InputFeature {
            Feature: Some(InputFeature_FeatureOneof::CustomInput(fill_custom_input(
                feature,
            ))),
            ..InputFeature::default()
        });
    }

    /// `MetadataWriter::AddDiscreteMappingEntries`: appends the `(min_result,
    /// rank)` entries to the mapping of `key`.
    pub fn add_discrete_mapping_entries(&mut self, key: &str, mappings: &[(f32, i32)]) {
        // C++ creates the mapping of `key` only when it adds an entry.
        for (min_result, rank) in mappings {
            let discrete_mapping = self
                .metadata
                .discrete_mappings
                .entry(key.to_string())
                .or_default();
            discrete_mapping
                .entries
                .push(SegmentationModelMetadata_DiscreteMapping_Entry {
                    min_result: Some(*min_result),
                    rank: Some(i64::from(*rank)),
                    ..SegmentationModelMetadata_DiscreteMapping_Entry::default()
                });
        }
    }

    /// `MetadataWriter::AddBooleanSegmentDiscreteMapping`: the model returns 1
    /// or 0, and 1 selects the segment.
    pub fn add_boolean_segment_discrete_mapping(&mut self, key: &str) {
        let selected_rank = 1;
        let model_score = 1.0;
        self.add_discrete_mapping_entries(key, &[(model_score, selected_rank)]);
    }

    /// `MetadataWriter::AddBooleanSegmentDiscreteMappingWithSubsegments`.
    /// The C++ DCHECKs `threshold > 0` and `max_value > 1`.
    pub fn add_boolean_segment_discrete_mapping_with_subsegments(
        &mut self,
        key: &str,
        threshold: f32,
        max_value: i32,
    ) {
        debug_assert!(threshold > 0.0);
        // Should record at least 2 subsegments.
        debug_assert!(max_value > 1);
        let selected_rank = 1;
        self.add_discrete_mapping_entries(key, &[(threshold, selected_rank)]);
        let subsegment_mapping: Vec<(f32, i32)> = (1..=max_value).map(|i| (i as f32, i)).collect();
        self.add_discrete_mapping_entries(
            &format!(
                "{key}{}",
                crate::public::constants::SUBSEGMENT_DISCRETE_MAPPING_SUFFIX
            ),
            &subsegment_mapping,
        );
    }

    /// `MetadataWriter::SetSegmentationMetadataConfig`.
    pub fn set_segmentation_metadata_config(
        &mut self,
        time_unit: TimeUnit,
        bucket_duration: u64,
        signal_storage_length: i64,
        min_signal_collection_length: i64,
        result_time_to_live: i64,
    ) {
        self.metadata.time_unit = Some(time_unit);
        self.metadata.bucket_duration = Some(bucket_duration);
        self.metadata.signal_storage_length = Some(signal_storage_length);
        self.metadata.min_signal_collection_length = Some(min_signal_collection_length);
        self.metadata.result_time_to_live = Some(result_time_to_live);
    }

    /// `MetadataWriter::SetDefaultSegmentationMetadataConfig`. The C++ defaults
    /// are 7 days of collection and 28 days of storage. Callers pass them.
    pub fn set_default_segmentation_metadata_config(
        &mut self,
        min_signal_collection_length_days: i32,
        signal_storage_length_days: i32,
    ) {
        self.set_segmentation_metadata_config(
            TimeUnit::DAY,
            1,
            i64::from(signal_storage_length_days),
            i64::from(min_signal_collection_length_days),
            1,
        );
    }

    /// The output config, created if needed.
    fn output_config_mut(&mut self) -> &mut OutputConfig {
        self.metadata
            .output_config
            .get_or_insert_with(OutputConfig::default)
    }

    /// The predictor of the output config, created if needed.
    fn predictor_mut(&mut self) -> &mut Predictor {
        self.output_config_mut()
            .predictor
            .get_or_insert_with(Predictor::default)
    }

    /// `MetadataWriter::AddOutputConfigForBinaryClassifier`.
    pub fn add_output_config_for_binary_classifier(
        &mut self,
        threshold: f32,
        positive_label: &str,
        negative_label: &str,
    ) {
        let predictor = self.predictor_mut();
        if !matches!(
            predictor.PredictorType,
            Some(Predictor_PredictorTypeOneof::BinaryClassifier(_))
        ) {
            predictor.PredictorType = Some(Predictor_PredictorTypeOneof::BinaryClassifier(
                Predictor_BinaryClassifier::default(),
            ));
        }
        if let Some(Predictor_PredictorTypeOneof::BinaryClassifier(binary_classifier)) =
            &mut predictor.PredictorType
        {
            binary_classifier.threshold = Some(threshold);
            binary_classifier.positive_label = Some(positive_label.to_string());
            binary_classifier.negative_label = Some(negative_label.to_string());
        }
    }

    /// `MetadataWriter::SetIgnorePreviousModelTTLInOutputConfig`.
    pub fn set_ignore_previous_model_ttl_in_output_config(&mut self) {
        self.output_config_mut().ignore_previous_model_ttl = Some(true);
    }

    /// `MetadataWriter::AddOutputConfigForMultiClassClassifier` with the labels
    /// of a `base::span` or a vector, and an optional threshold.
    pub fn add_output_config_for_multi_class_classifier<S: AsRef<str>>(
        &mut self,
        class_labels: &[S],
        top_k_outputs: i32,
        threshold: Option<f32>,
    ) {
        with_multi_class_classifier(self.predictor_mut(), |multi_class_classifier| {
            populate_multi_class_classifier(multi_class_classifier, class_labels, top_k_outputs);
            if let Some(threshold) = threshold {
                multi_class_classifier.threshold = Some(threshold);
            }
        });
    }

    /// `MetadataWriter::AddOutputConfigForMultiClassClassifier` with a
    /// `LabelSet`. The top-k count is the number of labels.
    pub fn add_output_config_for_multi_class_classifier_from_label_set<E>(
        &mut self,
        class_labels_set: LabelSet<E>,
        threshold: Option<f32>,
    ) {
        let class_labels: Vec<&str> = class_labels_set.iter().map(|(_, label)| *label).collect();
        let top_k_outputs = class_labels.len() as i32;
        self.add_output_config_for_multi_class_classifier(&class_labels, top_k_outputs, threshold);
    }

    /// `MetadataWriter::AddOutputConfigForMultiClassClassifier` with one
    /// threshold per label. The C++ CHECKs that the two counts are equal.
    ///
    /// # Panics
    ///
    /// If `class_labels` and `per_class_thresholds` have different lengths.
    pub fn add_output_config_for_multi_class_classifier_with_thresholds<S: AsRef<str>>(
        &mut self,
        class_labels: &[S],
        top_k_outputs: i32,
        per_class_thresholds: &[f32],
    ) {
        assert_eq!(class_labels.len(), per_class_thresholds.len());
        with_multi_class_classifier(self.predictor_mut(), |multi_class_classifier| {
            populate_multi_class_classifier(multi_class_classifier, class_labels, top_k_outputs);
            multi_class_classifier
                .class_thresholds
                .extend_from_slice(per_class_thresholds);
        });
    }

    /// `MetadataWriter::AddOutputConfigForBinnedClassifier`.
    pub fn add_output_config_for_binned_classifier(
        &mut self,
        bins: &[(f32, String)],
        underflow_label: String,
    ) {
        with_binned_classifier(self.predictor_mut(), |binned_classifier| {
            binned_classifier.underflow_label = Some(underflow_label);
            for (min_range, label) in bins {
                binned_classifier.bins.push(Predictor_BinnedClassifier_Bin {
                    min_range: Some(*min_range),
                    label: Some(label.clone()),
                    ..Predictor_BinnedClassifier_Bin::default()
                });
            }
        });
    }

    /// `MetadataWriter::AddOutputConfigForGenericPredictor`: replaces the labels.
    pub fn add_output_config_for_generic_predictor(&mut self, labels: &[String]) {
        let predictor = self.predictor_mut();
        predictor.PredictorType = Some(Predictor_PredictorTypeOneof::GenericPredictor(
            Predictor_GenericPredictor {
                output_labels: labels.to_vec(),
                ..Predictor_GenericPredictor::default()
            },
        ));
    }

    /// `MetadataWriter::AddPredictedResultTTLInOutputConfig`.
    pub fn add_predicted_result_ttl_in_output_config(
        &mut self,
        top_label_to_ttl_list: Vec<(String, i64)>,
        default_ttl: i64,
        time_unit: TimeUnit,
    ) {
        let predicted_result_ttl: &mut PredictedResultTTL = self
            .output_config_mut()
            .predicted_result_ttl
            .get_or_insert_with(PredictedResultTTL::default);
        predicted_result_ttl.time_unit = Some(time_unit);
        predicted_result_ttl.default_ttl = Some(default_ttl as u64);
        for (label, ttl) in top_label_to_ttl_list {
            predicted_result_ttl
                .top_label_to_ttl_map
                .insert(label, ttl as u64);
        }
    }

    /// `MetadataWriter::AddDelayTrigger`: an on-demand training trigger that
    /// fires after `delay_sec` seconds.
    pub fn add_delay_trigger(&mut self, delay_sec: u64) {
        let config: &mut TrainingOutputs_TriggerConfig = self
            .metadata
            .training_outputs
            .get_or_insert_with(TrainingOutputs::default)
            .trigger_config
            .get_or_insert_with(TrainingOutputs_TriggerConfig::default);
        config
            .observation_trigger
            .push(TrainingOutputs_TriggerConfig_ObservationTrigger {
                trigger: Some(
                    TrainingOutputs_TriggerConfig_ObservationTrigger_TriggerOneof::DelaySec(
                        delay_sec,
                    ),
                ),
                ..TrainingOutputs_TriggerConfig_ObservationTrigger::default()
            });
        config.decision_type = Some(TrainingOutputs_TriggerConfig_DecisionType::ONDEMAND);
    }

    /// `MetadataWriter::AddFromInputContext`: a custom input read from the
    /// input context, with the argument `name` set to `additional_args_name`.
    pub fn add_from_input_context(&mut self, custom_input_name: &str, additional_args_name: &str) {
        let mut input = ProtoCustomInput {
            tensor_length: Some(1),
            fill_policy: Some(CustomInput_FillPolicy::FILL_FROM_INPUT_CONTEXT),
            name: Some(custom_input_name.to_string()),
            ..ProtoCustomInput::default()
        };
        input
            .additional_args
            .insert("name".to_string(), additional_args_name.to_string());
        self.metadata.input_features.push(InputFeature {
            Feature: Some(InputFeature_FeatureOneof::CustomInput(input)),
            ..InputFeature::default()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::features::uma_enum;
    use super::*;

    /// Hashes a name as its length: the value does not matter for the tests
    /// below, which check that the hash reaches the proto.
    struct LengthHasher;

    impl MetricNameHasher for LengthHasher {
        fn hash_metric_name(&self, name: &str) -> u64 {
            name.len() as u64
        }
    }

    #[test]
    fn uma_feature_is_written_as_an_input_feature() {
        let mut metadata = SegmentationModelMetadata::default();
        let mut writer = MetadataWriter::new(&mut metadata, &LengthHasher);
        writer.add_uma_features(&[UMAFeature::from_user_action("Abc", 14)], false);
        assert_eq!(metadata.input_features.len(), 1);
        let Some(InputFeature_FeatureOneof::UmaFeature(uma)) = &metadata.input_features[0].Feature
        else {
            panic!("expected a UMA feature");
        };
        assert_eq!(uma.r#type, Some(SignalType::USER_ACTION));
        assert_eq!(uma.name.as_deref(), Some("Abc"));
        assert_eq!(uma.name_hash, Some(3));
        assert_eq!(uma.bucket_count, Some(14));
        assert_eq!(uma.tensor_length, Some(1));
        assert_eq!(uma.aggregation, Some(Aggregation::COUNT));
        assert!(uma.enum_ids.is_empty());
        assert!(uma.default_values.is_empty());
        assert!(metadata.training_outputs.is_none());
    }

    #[test]
    fn uma_features_as_outputs_go_to_the_training_outputs() {
        let mut metadata = SegmentationModelMetadata::default();
        let mut writer = MetadataWriter::new(&mut metadata, &LengthHasher);
        writer.add_uma_features(&[UMAFeature::from_user_action("A", 1)], true);
        assert!(metadata.input_features.is_empty());
        let outputs = metadata
            .training_outputs
            .as_ref()
            .map(|training| training.outputs.len());
        assert_eq!(outputs, Some(1));
    }

    #[test]
    fn enum_histogram_keeps_its_ids_and_default_values_keep_their_order() {
        const IDS: [i32; 2] = [4, 9];
        const DEFAULTS: [f32; 2] = [0.5, 1.5];
        let mut metadata = SegmentationModelMetadata::default();
        let mut writer = MetadataWriter::new(&mut metadata, &LengthHasher);
        writer.add_features(&[uma_enum("Enum", 3, &IDS)]);
        writer.add_uma_features(
            &[UMAFeature::from_value_histogram(
                "Value",
                5,
                Aggregation::SUM,
                &DEFAULTS,
            )],
            false,
        );
        let Some(InputFeature_FeatureOneof::UmaFeature(first)) =
            &metadata.input_features[0].Feature
        else {
            panic!("expected a UMA feature");
        };
        assert_eq!(first.enum_ids, vec![4, 9]);
        assert_eq!(first.aggregation, Some(Aggregation::COUNT));
        let Some(InputFeature_FeatureOneof::UmaFeature(second)) =
            &metadata.input_features[1].Feature
        else {
            panic!("expected a UMA feature");
        };
        assert_eq!(second.default_values, vec![0.5, 1.5]);
        assert_eq!(second.aggregation, Some(Aggregation::SUM));
    }

    #[test]
    fn discrete_mapping_with_no_entries_creates_no_mapping() {
        let mut metadata = SegmentationModelMetadata::default();
        let mut writer = MetadataWriter::new(&mut metadata, &LengthHasher);
        writer.add_discrete_mapping_entries("key", &[]);
        assert!(metadata.discrete_mappings.is_empty());
    }

    #[test]
    fn boolean_segment_with_subsegments_writes_two_mappings() {
        let mut metadata = SegmentationModelMetadata::default();
        let mut writer = MetadataWriter::new(&mut metadata, &LengthHasher);
        writer.add_boolean_segment_discrete_mapping_with_subsegments("key", 0.5, 3);
        let entries = |key: &str| -> Vec<(Option<f32>, Option<i64>)> {
            metadata.discrete_mappings[key]
                .entries
                .iter()
                .map(|entry| (entry.min_result, entry.rank))
                .collect()
        };
        assert_eq!(entries("key"), vec![(Some(0.5), Some(1))]);
        assert_eq!(
            entries("key_subsegment"),
            vec![
                (Some(1.0), Some(1)),
                (Some(2.0), Some(2)),
                (Some(3.0), Some(3))
            ]
        );
    }

    #[test]
    fn boolean_segment_maps_a_score_of_one_to_rank_one() {
        let mut metadata = SegmentationModelMetadata::default();
        let mut writer = MetadataWriter::new(&mut metadata, &LengthHasher);
        writer.add_boolean_segment_discrete_mapping("key");
        let entries = &metadata.discrete_mappings["key"].entries;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].min_result, Some(1.0));
        assert_eq!(entries[0].rank, Some(1));
    }

    #[test]
    fn default_segmentation_config_uses_days() {
        let mut metadata = SegmentationModelMetadata::default();
        let mut writer = MetadataWriter::new(&mut metadata, &LengthHasher);
        writer.set_default_segmentation_metadata_config(7, 28);
        assert_eq!(metadata.time_unit, Some(TimeUnit::DAY));
        assert_eq!(metadata.bucket_duration, Some(1));
        assert_eq!(metadata.signal_storage_length, Some(28));
        assert_eq!(metadata.min_signal_collection_length, Some(7));
        assert_eq!(metadata.result_time_to_live, Some(1));
    }

    #[test]
    fn binned_classifier_keeps_bins_in_order() {
        let mut metadata = SegmentationModelMetadata::default();
        let mut writer = MetadataWriter::new(&mut metadata, &LengthHasher);
        writer.add_output_config_for_binned_classifier(
            &[(1.0, "One".to_string()), (2.0, "Two".to_string())],
            "Under".to_string(),
        );
        let Some(Predictor_PredictorTypeOneof::BinnedClassifier(binned)) = metadata
            .output_config
            .as_ref()
            .and_then(|output| output.predictor.as_ref())
            .and_then(|predictor| predictor.PredictorType.as_ref())
        else {
            panic!("expected a binned classifier");
        };
        assert_eq!(binned.underflow_label.as_deref(), Some("Under"));
        let labels: Vec<Option<&str>> =
            binned.bins.iter().map(|bin| bin.label.as_deref()).collect();
        assert_eq!(labels, vec![Some("One"), Some("Two")]);
    }

    #[test]
    fn a_new_predictor_kind_replaces_the_old_one() {
        let mut metadata = SegmentationModelMetadata::default();
        let mut writer = MetadataWriter::new(&mut metadata, &LengthHasher);
        writer.add_output_config_for_binary_classifier(0.5, "Yes", "No");
        writer.add_output_config_for_generic_predictor(&["A".to_string()]);
        let predictor = metadata
            .output_config
            .as_ref()
            .and_then(|output| output.predictor.as_ref());
        assert!(matches!(
            predictor.and_then(|p| p.PredictorType.as_ref()),
            Some(Predictor_PredictorTypeOneof::GenericPredictor(_))
        ));
    }

    #[test]
    fn predicted_result_ttl_keeps_the_last_value_of_a_label() {
        let mut metadata = SegmentationModelMetadata::default();
        let mut writer = MetadataWriter::new(&mut metadata, &LengthHasher);
        writer.add_predicted_result_ttl_in_output_config(
            vec![("a".to_string(), 3), ("a".to_string(), 5)],
            2,
            TimeUnit::DAY,
        );
        let ttl = metadata
            .output_config
            .as_ref()
            .and_then(|output| output.predicted_result_ttl.as_ref())
            .map(|ttl| (ttl.default_ttl, ttl.top_label_to_ttl_map.get("a").copied()));
        assert_eq!(ttl, Some((Some(2), Some(5))));
    }

    #[test]
    fn delay_trigger_is_on_demand() {
        let mut metadata = SegmentationModelMetadata::default();
        let mut writer = MetadataWriter::new(&mut metadata, &LengthHasher);
        writer.add_delay_trigger(0);
        let Some(config) = metadata
            .training_outputs
            .as_ref()
            .and_then(|outputs| outputs.trigger_config.as_ref())
        else {
            panic!("expected a trigger config");
        };
        assert_eq!(
            config.decision_type,
            Some(TrainingOutputs_TriggerConfig_DecisionType::ONDEMAND)
        );
        assert_eq!(config.observation_trigger.len(), 1);
    }

    #[test]
    fn input_context_feature_has_its_argument() {
        let mut metadata = SegmentationModelMetadata::default();
        let mut writer = MetadataWriter::new(&mut metadata, &LengthHasher);
        writer.add_from_input_context("custom", "arg");
        let Some(InputFeature_FeatureOneof::CustomInput(input)) =
            &metadata.input_features[0].Feature
        else {
            panic!("expected a custom input");
        };
        assert_eq!(input.name.as_deref(), Some("custom"));
        assert_eq!(input.tensor_length, Some(1));
        assert_eq!(
            input.additional_args.get("name").map(String::as_str),
            Some("arg")
        );
    }
}
