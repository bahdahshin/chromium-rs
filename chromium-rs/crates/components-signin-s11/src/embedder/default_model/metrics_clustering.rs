// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/default_model/metrics_clustering.{h,cc}`.

use std::time::SystemTime;

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::segmentation_platform::public::proto::aggregation::Aggregation;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
use chromium_proto::components::segmentation_platform::public::proto::output_config::TimeUnit;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;

use components_segmentation_platform_s1::internal::metadata::metadata_writer::features::{
    DefaultValue, UMAFeature,
};
use components_segmentation_platform_s1::internal::metadata::metadata_writer::{
    MetadataWriter, MetricNameHasher,
};
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s1::public::model_provider::{
    default_init_and_fetch_model, default_model_available, DefaultModelProvider, ExecutionCallback,
    ModelConfig, ModelProvider, ModelUpdatedCallback, Request, Response,
};
use components_segmentation_platform_s2::public::features::SEGMENTATION_SURVEY_PAGE;

/// `MetricsClustering::kMetricsClusteringKey`.
pub const METRICS_CLUSTERING_KEY: &str = "metrics_clustering";
/// `MetricsClustering::kMetricsClusteringUmaName`.
pub const METRICS_CLUSTERING_UMA_NAME: &str = "MetricsClustering";

/// `kSegmentId`.
const SEGMENT_ID: SegmentId = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_METRICS_CLUSTERING;
/// `kModelVersion`.
const MODEL_VERSION: i64 = 2;
/// `kSignalStorageLength`.
const SIGNAL_STORAGE_LENGTH: i32 = 28;
/// `kMinSignalCollectionLength`.
const MIN_SIGNAL_COLLECTION_LENGTH: i32 = 15;
/// `kResultTTLHours`.
const RESULT_TTL_HOURS: i64 = 1;
/// The number of days of the input histogram.
const INPUT_LENGTH: usize = 14;

/// `kUMAFeatures`: the UMA metrics that are used as input.
const UMA_FEATURES: [UMAFeature; 1] = [UMAFeature {
    signal_type: SignalType::HISTOGRAM_VALUE,
    name: "Session.TotalDuration",
    bucket_count: 14,
    tensor_length: 14,
    aggregation: Aggregation::BUCKETED_COUNT,
    accepted_enum_ids: &[],
    default_value: DefaultValue::NotSet,
}];

/// The current time, as `base::Time::Now()`: microseconds since the Windows
/// epoch, from the system clock.
fn time_now() -> Time {
    let since_unix = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    let micros = i64::try_from(since_unix.as_micros()).unwrap_or(i64::MAX);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// `MetricsClustering`: predicts whether the user belongs to the metrics
/// clustering segment.
#[derive(Debug, Default)]
pub struct MetricsClustering;

impl MetricsClustering {
    /// `MetricsClustering::MetricsClustering`.
    pub fn new() -> Self {
        MetricsClustering
    }

    /// `MetricsClustering::GetConfig`: the config, or `None` when the feature
    /// flag is off. `auto_execute_and_cache` is false for this model.
    pub fn get_config(features: &FeatureList) -> Option<Box<Config>> {
        if !features.is_enabled(&SEGMENTATION_SURVEY_PAGE) {
            return None;
        }
        let mut config = Config {
            segmentation_key: METRICS_CLUSTERING_KEY.to_string(),
            segmentation_uma_name: METRICS_CLUSTERING_UMA_NAME.to_string(),
            ..Config::default()
        };
        config.add_segment_id_with_provider(SEGMENT_ID, Some(Box::new(MetricsClustering::new())));
        config.auto_execute_and_cache = false;
        Some(Box::new(config))
    }
}

impl ModelProvider for MetricsClustering {
    fn segment_id(&self) -> SegmentId {
        SEGMENT_ID
    }

    fn init_and_fetch_model(
        &self,
        hasher: &dyn MetricNameHasher,
        model_updated_callback: &ModelUpdatedCallback,
    ) {
        default_init_and_fetch_model(self, hasher, model_updated_callback);
    }

    /// `MetricsClustering::ExecuteModelWithInput`.
    fn execute_model_with_input(
        &self,
        inputs: &Request,
        callback: ExecutionCallback,
        task_runner: &TaskQueue,
    ) {
        // Invalid inputs.
        if inputs.len() != INPUT_LENGTH {
            task_runner.post(move || callback(&None));
            return;
        }

        let day_count = inputs[..INPUT_LENGTH]
            .iter()
            .filter(|input| **input > 0.0)
            .count();
        if day_count == 0 {
            task_runner.post(move || callback(&None));
            return;
        }

        // The C++ `result.push_back(day_count)` converts the int to a float.
        let response: Response = vec![day_count as f32];
        task_runner.post(move || callback(&Some(response)));
    }

    fn model_available(&self) -> bool {
        default_model_available()
    }
}

impl DefaultModelProvider for MetricsClustering {
    /// `MetricsClustering::GetModelConfig`.
    fn get_model_config(&self, hasher: &dyn MetricNameHasher) -> Box<ModelConfig> {
        let mut metadata = SegmentationModelMetadata::default();
        {
            let mut writer = MetadataWriter::new(&mut metadata, hasher);
            writer.set_default_segmentation_metadata_config(
                MIN_SIGNAL_COLLECTION_LENGTH,
                SIGNAL_STORAGE_LENGTH,
            );
            writer.add_output_config_for_generic_predictor(&["active_count".to_string()]);
            writer.add_predicted_result_ttl_in_output_config(
                Vec::new(),
                RESULT_TTL_HOURS,
                TimeUnit::HOUR,
            );

            // Set features.
            writer.add_uma_features(&UMA_FEATURES, false);
        }

        // Use a time from last day, since metrics related to the survey opening
        // should not be included in the data.
        let prediction_time = time_now() - TimeDelta::from_days(1);
        metadata.fixed_prediction_timestamp = Some(prediction_time.since_origin().in_micros());

        Box::new(ModelConfig::new(metadata, MODEL_VERSION))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{
        execute_with_input, expect_execution_with_input, expect_init_and_fetch_model,
    };

    #[test]
    fn init_and_fetch() {
        let _metadata = expect_init_and_fetch_model(&MetricsClustering::new());
    }

    #[test]
    fn fixed_prediction_timestamp_is_from_last_day() {
        let before = time_now();
        let metadata = expect_init_and_fetch_model(&MetricsClustering::new());
        let after = time_now();
        let stamp = metadata
            .fixed_prediction_timestamp
            .expect("the metadata has a fixed prediction timestamp");
        let one_day = TimeDelta::from_days(1).in_micros();
        assert!(stamp >= before.since_origin().in_micros() - one_day);
        assert!(stamp <= after.since_origin().in_micros() - one_day);
    }

    #[test]
    fn execute_model_with_input() {
        let model = MetricsClustering::new();
        let _metadata = expect_init_and_fetch_model(&model);
        let inputs = vec![1.0; INPUT_LENGTH];
        expect_execution_with_input(&model, &inputs, Some(&[14.0][..]));
    }

    #[test]
    fn execute_model_with_input_inactive() {
        let model = MetricsClustering::new();
        let _metadata = expect_init_and_fetch_model(&model);
        let inputs = vec![0.0; INPUT_LENGTH];
        assert_eq!(execute_with_input(&model, &inputs), None);
    }
}
