// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/default_model/most_visited_tiles_user.h`
//! and `.cc`.

use chromium_base::feature::{Feature as BaseFeature, FeatureList};
use chromium_base::task::TaskQueue;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
use chromium_proto::components::segmentation_platform::public::proto::output_config::TimeUnit;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;

use components_segmentation_platform_s1::internal::metadata::metadata_writer::features::user_action;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::{
    FeaturePair, MetadataWriter, MetricNameHasher,
};
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s1::public::model_provider::{
    default_init_and_fetch_model, default_model_available, DefaultModelProvider, ExecutionCallback,
    ModelConfig, ModelProvider, ModelUpdatedCallback, Request, Response,
};

/// `kSegmentationPlatformMostVisitedTilesUser`: enabled by default.
pub const SEGMENTATION_PLATFORM_MOST_VISITED_TILES_USER: BaseFeature = BaseFeature {
    name: "SegmentationPlatformMostVisitedTilesUser",
    enabled_by_default: true,
};

/// `MvtUserBin`: the bins of the model. The value is the rank of the bin, as
/// `RANK()` gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MvtUserBin {
    High = 4,
    Medium = 3,
    Low = 2,
    None = 1,
}

/// `MostVisitedTilesUser::Feature`: the inputs of the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Feature {
    MobileNtpMostVisited = 0,
}

/// `MostVisitedTilesUser::kFeatureCount`.
pub const FEATURE_COUNT: usize = 1;

/// `kSegmentId`.
const SEGMENT_ID: SegmentId = SegmentId::MOST_VISITED_TILES_USER;
/// `kModelVersion`.
const MODEL_VERSION: i64 = 1;
/// `kSignalStorageLength`.
const SIGNAL_STORAGE_LENGTH: i32 = 28;
/// `kMinSignalCollectionLength`.
const MIN_SIGNAL_COLLECTION_LENGTH: i32 = 7;
/// `kResultTTLDays`.
const RESULT_TTL_DAYS: i64 = 7;

/// `kFeatures`.
const FEATURES: [FeaturePair<Feature>; FEATURE_COUNT] = [(
    Feature::MobileNtpMostVisited,
    user_action("MobileNTPMostVisited", 28),
)];

/// `MostVisitedTilesUser`: predicts how often the user uses the most visited
/// tiles of the new tab page.
#[derive(Debug, Default)]
pub struct MostVisitedTilesUser;

impl MostVisitedTilesUser {
    /// `MostVisitedTilesUser::kMostVisitedTilesUserKey`.
    pub const KEY: &'static str = "most_visited_tiles_user";
    /// `MostVisitedTilesUser::kMostVisitedTilesUserUmaName`.
    pub const UMA_NAME: &'static str = "MostVisitedTilesUser";

    /// `MostVisitedTilesUser::MostVisitedTilesUser`.
    pub fn new() -> Self {
        MostVisitedTilesUser
    }

    /// `MostVisitedTilesUser::GetConfig`: the config, or `None` when the
    /// feature flag is off.
    pub fn get_config(features: &FeatureList) -> Option<Box<Config>> {
        if !features.is_enabled(&SEGMENTATION_PLATFORM_MOST_VISITED_TILES_USER) {
            return None;
        }
        let mut config = Config {
            segmentation_key: Self::KEY.to_string(),
            segmentation_uma_name: Self::UMA_NAME.to_string(),
            ..Config::default()
        };
        config
            .add_segment_id_with_provider(SEGMENT_ID, Some(Box::new(MostVisitedTilesUser::new())));
        config.auto_execute_and_cache = true;
        Some(Box::new(config))
    }
}

impl ModelProvider for MostVisitedTilesUser {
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

    /// `MostVisitedTilesUser::ExecuteModelWithInput`.
    fn execute_model_with_input(
        &self,
        inputs: &Request,
        callback: ExecutionCallback,
        task_runner: &TaskQueue,
    ) {
        if inputs.len() != FEATURE_COUNT {
            task_runner.post(move || callback(&None));
            return;
        }
        // The C++ `const int` takes the value of the float by truncation.
        let mvt_usage = inputs[Feature::MobileNtpMostVisited as usize] as i32;
        let bin = if mvt_usage >= 8 {
            MvtUserBin::High
        } else if mvt_usage >= 4 {
            MvtUserBin::Medium
        } else if mvt_usage >= 1 {
            MvtUserBin::Low
        } else {
            MvtUserBin::None
        };
        let response: Response = vec![bin as i32 as f32];
        task_runner.post(move || callback(&Some(response)));
    }

    fn model_available(&self) -> bool {
        default_model_available()
    }
}

impl DefaultModelProvider for MostVisitedTilesUser {
    /// `MostVisitedTilesUser::GetModelConfig`.
    fn get_model_config(&self, hasher: &dyn MetricNameHasher) -> Box<ModelConfig> {
        let mut metadata = SegmentationModelMetadata::default();
        {
            let mut writer = MetadataWriter::new(&mut metadata, hasher);
            writer.set_default_segmentation_metadata_config(
                MIN_SIGNAL_COLLECTION_LENGTH,
                SIGNAL_STORAGE_LENGTH,
            );
            let bin = |bin: MvtUserBin, label: &str| (bin as i32 as f32, label.to_string());
            writer.add_output_config_for_binned_classifier(
                &[
                    bin(MvtUserBin::None, "None"),
                    bin(MvtUserBin::Low, "Low"),
                    bin(MvtUserBin::Medium, "Medium"),
                    bin(MvtUserBin::High, "High"),
                ],
                "None".to_string(),
            );
            writer.add_predicted_result_ttl_in_output_config(
                Vec::new(),
                RESULT_TTL_DAYS,
                TimeUnit::DAY,
            );
            writer.add_feature_set(&FEATURES);
        }
        Box::new(ModelConfig::new(metadata, MODEL_VERSION))
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::test_support::{expect_classifier_results, expect_init_and_fetch_model};

    #[test]
    fn init_and_fetch_model() {
        expect_init_and_fetch_model(&MostVisitedTilesUser::new());
    }

    #[test]
    fn execute_model_with_input() {
        let model = MostVisitedTilesUser::new();
        let metadata = expect_init_and_fetch_model(&model);
        expect_classifier_results(&model, &metadata, &[10.0], &["High"]);
        expect_classifier_results(&model, &metadata, &[4.0], &["Medium"]);
        expect_classifier_results(&model, &metadata, &[2.0], &["Low"]);
        expect_classifier_results(&model, &metadata, &[1.0], &["Low"]);
        expect_classifier_results(&model, &metadata, &[0.0], &["None"]);
    }
}
