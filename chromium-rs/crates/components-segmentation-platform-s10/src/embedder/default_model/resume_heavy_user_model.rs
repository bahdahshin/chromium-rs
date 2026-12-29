// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/default_model/resume_heavy_user_model.h`
//! and `resume_heavy_user_model.cc`.

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
use chromium_proto::components::segmentation_platform::public::proto::output_config::TimeUnit;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;

use components_segmentation_platform_s1::internal::metadata::metadata_writer::features::{
    self, Feature,
};
use components_segmentation_platform_s1::internal::metadata::metadata_writer::{
    MetadataWriter, MetricNameHasher,
};
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s1::public::constants::{
    segment_id_to_histogram_variant, LEGACY_NEGATIVE_LABEL, RESUME_HEAVY_USER_KEY,
    RESUME_HEAVY_USER_UMA_NAME,
};
use components_segmentation_platform_s1::public::model_provider::{
    default_init_and_fetch_model, default_model_available, DefaultModelProvider, ExecutionCallback,
    ModelConfig, ModelProvider, ModelUpdatedCallback, Request,
};
use components_segmentation_platform_s2::public::features::RESUME_HEAVY_USER_SEGMENT_FEATURE;

/// `kSegmentId`.
const SEGMENT_ID: SegmentId = SegmentId::RESUME_HEAVY_USER_SEGMENT;
/// `kModelVersion`.
const MODEL_VERSION: i64 = 2;

/// The input features of the model, in the order of the C++ `Feature` enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum ResumeHeavyFeature {
    /// `kFeatureMobileBookmarkManagerOpen`.
    MobileBookmarkManagerOpen = 0,
    /// `kFeatureNewTabPageMostVisitedClicked`.
    NewTabPageMostVisitedClicked = 1,
    /// `kFeatureTabGroupCreatedOpenInNewTab`.
    TabGroupCreatedOpenInNewTab = 2,
    /// `kFeatureAndroidHistoryPageOpenItem`.
    AndroidHistoryPageOpenItem = 3,
    /// `kFeatureMobileMenuRecentTabs`.
    MobileMenuRecentTabs = 4,
}

impl ResumeHeavyFeature {
    /// `kFeatureCount`.
    pub const COUNT: usize = 5;
}

/// `kFeatures`, in the order of [`ResumeHeavyFeature`].
const FEATURES: [Feature; ResumeHeavyFeature::COUNT] = [
    features::user_action("MobileBookmarkManagerOpen", 7),
    features::user_action("NewTabPage.MostVisited.Clicked", 7),
    features::user_action("TabGroup.Created.OpenInNewTab", 7),
    features::user_action("Android.HistoryPage.OpenItem", 7),
    features::user_action("MobileMenuRecentTabs", 7),
];

/// `ResumeHeavyUserModel`: predicts whether the user resumes a workflow with
/// Chrome features.
#[derive(Debug, Default)]
pub struct ResumeHeavyUserModel;

impl ResumeHeavyUserModel {
    /// `ResumeHeavyUserModel::ResumeHeavyUserModel`.
    pub fn new() -> Self {
        ResumeHeavyUserModel
    }

    /// `ResumeHeavyUserModel::GetConfig`: the config, or `None` when the
    /// feature flag is off.
    pub fn get_config(features: &FeatureList) -> Option<Box<Config>> {
        if !features.is_enabled(&RESUME_HEAVY_USER_SEGMENT_FEATURE) {
            return None;
        }
        let mut config = Config {
            segmentation_key: RESUME_HEAVY_USER_KEY.to_string(),
            segmentation_uma_name: RESUME_HEAVY_USER_UMA_NAME.to_string(),
            ..Config::default()
        };
        config.add_segment_id_with_provider(
            SegmentId::RESUME_HEAVY_USER_SEGMENT,
            Some(Box::new(ResumeHeavyUserModel::new())),
        );
        config.auto_execute_and_cache = true;
        config.is_boolean_segment = true;
        Some(Box::new(config))
    }
}

impl ModelProvider for ResumeHeavyUserModel {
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

    fn execute_model_with_input(
        &self,
        inputs: &Request,
        callback: ExecutionCallback,
        task_runner: &TaskQueue,
    ) {
        // Invalid inputs.
        if inputs.len() != ResumeHeavyFeature::COUNT {
            task_runner.post(move || callback(&None));
            return;
        }

        // Determine if the user has used chrome features to resume workflow.
        let resumed = inputs.iter().any(|count| *count >= 2.0);
        let result: f32 = if resumed { 1.0 } else { 0.0 };

        task_runner.post(move || callback(&Some(vec![result])));
    }

    fn model_available(&self) -> bool {
        default_model_available()
    }
}

impl DefaultModelProvider for ResumeHeavyUserModel {
    fn get_model_config(&self, hasher: &dyn MetricNameHasher) -> Box<ModelConfig> {
        let mut metadata = SegmentationModelMetadata::default();
        {
            let mut writer = MetadataWriter::new(&mut metadata, hasher);
            writer.set_default_segmentation_metadata_config(7, 14);

            // Set OutputConfig.
            writer.add_output_config_for_binary_classifier(
                0.5,
                &segment_id_to_histogram_variant(SEGMENT_ID),
                LEGACY_NEGATIVE_LABEL,
            );
            writer.add_predicted_result_ttl_in_output_config(Vec::new(), 14, TimeUnit::DAY);

            // Set features.
            writer.add_features(&FEATURES);
        }
        Box::new(ModelConfig::new(metadata, MODEL_VERSION))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embedder::default_model::test_support::{binary_label, execute, fetch};

    fn label(inputs: &[f32]) -> Option<String> {
        let positive = segment_id_to_histogram_variant(SEGMENT_ID);
        execute(&ResumeHeavyUserModel::new(), inputs).map(|result| {
            binary_label(result[0], 0.5, &positive, LEGACY_NEGATIVE_LABEL).to_string()
        })
    }

    #[test]
    fn init_and_fetch_model() {
        let (segment, metadata, version) = fetch(&ResumeHeavyUserModel::new());
        assert_eq!(segment, SEGMENT_ID);
        assert_eq!(version, MODEL_VERSION);
        assert_eq!(metadata.input_features.len(), ResumeHeavyFeature::COUNT);
    }

    #[test]
    fn execute_model_with_input() {
        assert_eq!(execute(&ResumeHeavyUserModel::new(), &[]), None);

        let positive = segment_id_to_histogram_variant(SEGMENT_ID);
        let mut input = vec![0.0; ResumeHeavyFeature::COUNT];
        assert_eq!(label(&input).as_deref(), Some(LEGACY_NEGATIVE_LABEL));

        input[ResumeHeavyFeature::MobileBookmarkManagerOpen as usize] = 1.0;
        assert_eq!(label(&input).as_deref(), Some(LEGACY_NEGATIVE_LABEL));

        input[ResumeHeavyFeature::MobileBookmarkManagerOpen as usize] = 2.0;
        assert_eq!(label(&input).as_deref(), Some(positive.as_str()));

        input[ResumeHeavyFeature::MobileBookmarkManagerOpen as usize] = 0.0;
        input[ResumeHeavyFeature::NewTabPageMostVisitedClicked as usize] = 3.0;
        assert_eq!(label(&input).as_deref(), Some(positive.as_str()));
    }

    #[test]
    fn config_follows_feature_flag() {
        let mut features = FeatureList::default();
        assert!(ResumeHeavyUserModel::get_config(&features).is_some());
        features.set_enabled(&RESUME_HEAVY_USER_SEGMENT_FEATURE, false);
        assert!(ResumeHeavyUserModel::get_config(&features).is_none());
    }
}
