// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/default_model/low_user_engagement_model.h`
//! and `low_user_engagement_model.cc`.

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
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
use components_segmentation_platform_s1::public::constants::{
    CHROME_LOW_USER_ENGAGEMENT_SEGMENTATION_KEY, CHROME_LOW_USER_ENGAGEMENT_UMA_NAME,
    LEGACY_NEGATIVE_LABEL,
};
use components_segmentation_platform_s1::public::model_provider::{
    default_init_and_fetch_model, default_model_available, DefaultModelProvider, ExecutionCallback,
    ModelConfig, ModelProvider, ModelUpdatedCallback, Request,
};
use components_segmentation_platform_s2::public::features::SEGMENTATION_PLATFORM_LOW_ENGAGEMENT_FEATURE;

/// `kChromeStartSegmentId`.
const CHROME_START_SEGMENT_ID: SegmentId =
    SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_CHROME_LOW_USER_ENGAGEMENT;
const CHROME_START_SIGNAL_STORAGE_LENGTH: i32 = 28;
const CHROME_START_MIN_SIGNAL_COLLECTION_LENGTH: i32 = 28;
const MODEL_VERSION: i64 = 2;
/// The number of days of input the model takes.
const INPUT_DAYS: usize = 28;
/// The number of weeks in `INPUT_DAYS`.
const WEEKS: usize = 4;

/// `kChromeStartUMAFeatures`.
const CHROME_START_UMA_FEATURES: [UMAFeature; 1] = [UMAFeature {
    signal_type: SignalType::HISTOGRAM_VALUE,
    name: "Session.TotalDuration",
    bucket_count: 28,
    tensor_length: 28,
    aggregation: Aggregation::BUCKETED_COUNT,
    accepted_enum_ids: &[],
    default_value: DefaultValue::NotSet,
}];

/// `LowUserEngagementModel`: predicts whether the user is a low engagement
/// user.
#[derive(Debug, Default)]
pub struct LowUserEngagementModel;

impl LowUserEngagementModel {
    /// `LowUserEngagementModel::LowUserEngagementModel`.
    pub fn new() -> Self {
        LowUserEngagementModel
    }

    /// `LowUserEngagementModel::GetConfig`: the config, or `None` when the
    /// feature flag is off.
    pub fn get_config(features: &FeatureList) -> Option<Box<Config>> {
        if !features.is_enabled(&SEGMENTATION_PLATFORM_LOW_ENGAGEMENT_FEATURE) {
            return None;
        }
        let mut config = Config {
            segmentation_key: CHROME_LOW_USER_ENGAGEMENT_SEGMENTATION_KEY.to_string(),
            segmentation_uma_name: CHROME_LOW_USER_ENGAGEMENT_UMA_NAME.to_string(),
            ..Config::default()
        };
        config.add_segment_id_with_provider(
            CHROME_START_SEGMENT_ID,
            Some(Box::new(LowUserEngagementModel::new())),
        );
        config.auto_execute_and_cache = true;
        config.is_boolean_segment = true;
        Some(Box::new(config))
    }
}

impl ModelProvider for LowUserEngagementModel {
    fn segment_id(&self) -> SegmentId {
        CHROME_START_SEGMENT_ID
    }

    fn init_and_fetch_model(
        &self,
        hasher: &dyn MetricNameHasher,
        model_updated_callback: &ModelUpdatedCallback,
    ) {
        default_init_and_fetch_model(self, hasher, model_updated_callback);
    }

    fn execute_model_with_input(
        &self,
        inputs: &Request,
        callback: ExecutionCallback,
        task_runner: &TaskQueue,
    ) {
        // Invalid inputs.
        if inputs.len() != INPUT_DAYS {
            task_runner.post(move || callback(&None));
            return;
        }

        let mut result: f32 = 0.0;
        let mut weeks = [false; WEEKS];
        for (i, value) in inputs.iter().enumerate().take(INPUT_DAYS) {
            let week_idx = i / 7;
            weeks[week_idx] = weeks[week_idx] || *value != 0.0;
        }
        if !weeks.iter().all(|active| *active) {
            result = 1.0;
        }

        task_runner.post(move || callback(&Some(vec![result])));
    }

    fn model_available(&self) -> bool {
        default_model_available()
    }
}

impl DefaultModelProvider for LowUserEngagementModel {
    fn get_model_config(&self, hasher: &dyn MetricNameHasher) -> Box<ModelConfig> {
        let mut metadata = SegmentationModelMetadata::default();
        {
            let mut writer = MetadataWriter::new(&mut metadata, hasher);
            writer.set_default_segmentation_metadata_config(
                CHROME_START_MIN_SIGNAL_COLLECTION_LENGTH,
                CHROME_START_SIGNAL_STORAGE_LENGTH,
            );

            // Set features.
            writer.add_uma_features(&CHROME_START_UMA_FEATURES, false);

            // Set OutputConfig.
            writer.add_output_config_for_binary_classifier(
                0.5,
                CHROME_LOW_USER_ENGAGEMENT_UMA_NAME,
                LEGACY_NEGATIVE_LABEL,
            );
            writer.add_predicted_result_ttl_in_output_config(Vec::new(), 7, TimeUnit::DAY);
        }
        Box::new(ModelConfig::new(metadata, MODEL_VERSION))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embedder::default_model::test_support::{binary_label, execute, fetch};

    fn label(inputs: &[f32]) -> Option<&'static str> {
        execute(&LowUserEngagementModel::new(), inputs).map(|result| {
            binary_label(
                result[0],
                0.5,
                CHROME_LOW_USER_ENGAGEMENT_UMA_NAME,
                LEGACY_NEGATIVE_LABEL,
            )
        })
    }

    #[test]
    fn init_and_fetch_model() {
        let (segment, metadata, version) = fetch(&LowUserEngagementModel::new());
        assert_eq!(segment, CHROME_START_SEGMENT_ID);
        assert_eq!(version, MODEL_VERSION);
        assert_eq!(
            metadata.input_features.len(),
            CHROME_START_UMA_FEATURES.len()
        );
    }

    #[test]
    fn execute_model_with_input() {
        assert_eq!(execute(&LowUserEngagementModel::new(), &[]), None);

        // Low engaged users: a week without activity.
        let input = vec![0.0; INPUT_DAYS];
        assert_eq!(label(&input), Some(CHROME_LOW_USER_ENGAGEMENT_UMA_NAME));

        let mut input = vec![0.0; 21];
        input.extend(std::iter::repeat_n(1.0, 7));
        assert_eq!(label(&input), Some(CHROME_LOW_USER_ENGAGEMENT_UMA_NAME));

        // Not low engaged users: every week has activity.
        let mut input = vec![0.0; INPUT_DAYS];
        input[1] = 2.0;
        input[8] = 3.0;
        input[15] = 4.0;
        input[22] = 2.0;
        assert_eq!(label(&input), Some(LEGACY_NEGATIVE_LABEL));
    }

    #[test]
    fn config_follows_feature_flag() {
        let mut features = FeatureList::default();
        assert!(LowUserEngagementModel::get_config(&features).is_some());
        features.set_enabled(&SEGMENTATION_PLATFORM_LOW_ENGAGEMENT_FEATURE, false);
        assert!(LowUserEngagementModel::get_config(&features).is_none());
    }
}
