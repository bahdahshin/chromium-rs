// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/default_model/feed_user_segment.h`
//! and `.cc`.

use chromium_base::feature::{FeatureList, FeatureParam};
use chromium_base::task::TaskQueue;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
use chromium_proto::components::segmentation_platform::public::proto::output_config::TimeUnit;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;

use components_segmentation_platform_s1::internal::metadata::metadata_writer::features::{
    uma_enum, user_action,
};
use components_segmentation_platform_s1::internal::metadata::metadata_writer::{
    FeaturePair, MetadataWriter, MetricNameHasher,
};
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s1::public::constants::{
    segment_id_to_histogram_variant, DEFAULT_MODEL_ENABLED_PARAM, FEED_USER_SEGMENTATION_KEY,
    FEED_USER_SEGMENT_UMA_NAME, LEGACY_NEGATIVE_LABEL,
};
use components_segmentation_platform_s1::public::model_provider::{
    default_init_and_fetch_model, default_model_available, DefaultModelProvider, ExecutionCallback,
    ModelConfig, ModelProvider, ModelUpdatedCallback, Request, Response,
};
use components_segmentation_platform_s2::public::features::SEGMENTATION_PLATFORM_FEED_SEGMENT_FEATURE;

/// `FeedUserSegment::Feature`: the inputs of the model. The value is the index
/// of the input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Feature {
    MobileNtpMostVisited = 0,
    MobileNewTabOpened = 1,
    MobileNewTabShown = 2,
    Home = 3,
    MobileMenuRecentTabs = 4,
    MobileMenuHistory = 5,
    MobileTabReturnedToCurrentTab = 6,
    FeedEngagementEngaged = 7,
    FeedEngagementSimple = 8,
    FeedEngagementInteracted = 9,
    FeedEngagementScrolled = 10,
}

/// `FeedUserSegment::kFeatureCount`.
pub const FEATURE_COUNT: usize = 11;

/// `kModelVersion`.
const MODEL_VERSION: i64 = 2;
/// `kFeedUserSegmentId`.
const FEED_USER_SEGMENT_ID: SegmentId = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_FEED_USER;
/// `kFeedUserSignalStorageLength`.
const FEED_USER_SIGNAL_STORAGE_LENGTH: i32 = 28;
/// `kFeedUserMinSignalCollectionLength`.
const FEED_USER_MIN_SIGNAL_COLLECTION_LENGTH: i32 = 7;
/// `kFeedUserSegmentSelectionTTLDays`.
const FEED_USER_SEGMENT_SELECTION_TTL_DAYS: i64 = 14;

const FEED_ENGAGEMENT_ENGAGED: [i32; 1] = [0];
const FEED_ENGAGEMENT_SIMPLE: [i32; 1] = [1];
const FEED_ENGAGEMENT_INTERACTED: [i32; 1] = [2];
const FEED_ENGAGEMENT_SCROLLED: [i32; 1] = [4];

/// `kFeedUserFeatures`.
const FEED_USER_FEATURES: [FeaturePair<Feature>; FEATURE_COUNT] = [
    (
        Feature::MobileNtpMostVisited,
        user_action("MobileNTPMostVisited", 14),
    ),
    (
        Feature::MobileNewTabOpened,
        user_action("MobileNewTabOpened", 14),
    ),
    (
        Feature::MobileNewTabShown,
        user_action("MobileNewTabShown", 14),
    ),
    (Feature::Home, user_action("Home", 14)),
    (
        Feature::MobileMenuRecentTabs,
        user_action("MobileMenuRecentTabs", 14),
    ),
    (
        Feature::MobileMenuHistory,
        user_action("MobileMenuHistory", 14),
    ),
    (
        Feature::MobileTabReturnedToCurrentTab,
        user_action("MobileTabReturnedToCurrentTab", 14),
    ),
    (
        Feature::FeedEngagementEngaged,
        uma_enum(
            "ContentSuggestions.Feed.EngagementType",
            28,
            &FEED_ENGAGEMENT_ENGAGED,
        ),
    ),
    (
        Feature::FeedEngagementSimple,
        uma_enum(
            "ContentSuggestions.Feed.EngagementType",
            28,
            &FEED_ENGAGEMENT_SIMPLE,
        ),
    ),
    (
        Feature::FeedEngagementInteracted,
        uma_enum(
            "ContentSuggestions.Feed.EngagementType",
            28,
            &FEED_ENGAGEMENT_INTERACTED,
        ),
    ),
    (
        Feature::FeedEngagementScrolled,
        uma_enum(
            "ContentSuggestions.Feed.EngagementType",
            28,
            &FEED_ENGAGEMENT_SCROLLED,
        ),
    ),
];

/// `GetFeedUserSegmentDefautlModel`: the default model, or `None` when the
/// `enable_default_model` parameter of the feature is false.
fn get_feed_user_segment_default_model(
    features: &FeatureList,
) -> Option<Box<dyn DefaultModelProvider>> {
    let enabled = FeatureParam {
        feature: &SEGMENTATION_PLATFORM_FEED_SEGMENT_FEATURE,
        name: DEFAULT_MODEL_ENABLED_PARAM,
        default: true,
    }
    .get(features);
    if !enabled {
        return None;
    }
    Some(Box::new(FeedUserSegment::new()))
}

/// `FeedUserSegment`: predicts whether the user is a feed user, from the feed
/// engagement and the user actions.
#[derive(Debug, Default)]
pub struct FeedUserSegment;

impl FeedUserSegment {
    /// `FeedUserSegment::FeedUserSegment`.
    pub fn new() -> Self {
        FeedUserSegment
    }

    /// `FeedUserSegment::GetConfig`: the config, or `None` when the feature
    /// flag is off.
    pub fn get_config(features: &FeatureList) -> Option<Box<Config>> {
        if !features.is_enabled(&SEGMENTATION_PLATFORM_FEED_SEGMENT_FEATURE) {
            return None;
        }
        let mut config = Config {
            segmentation_key: FEED_USER_SEGMENTATION_KEY.to_string(),
            segmentation_uma_name: FEED_USER_SEGMENT_UMA_NAME.to_string(),
            ..Config::default()
        };
        config.add_segment_id_with_provider(
            SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_FEED_USER,
            get_feed_user_segment_default_model(features),
        );
        config.auto_execute_and_cache = true;
        Some(Box::new(config))
    }
}

impl ModelProvider for FeedUserSegment {
    fn segment_id(&self) -> SegmentId {
        FEED_USER_SEGMENT_ID
    }

    fn init_and_fetch_model(
        &self,
        hasher: &dyn MetricNameHasher,
        model_updated_callback: &ModelUpdatedCallback,
    ) {
        default_init_and_fetch_model(self, hasher, model_updated_callback);
    }

    /// `FeedUserSegment::ExecuteModelWithInput`.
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
        let input = |feature: Feature| inputs[feature as usize];
        let feed_engaged = input(Feature::FeedEngagementEngaged) >= 2.0;
        let feed_engaged_simple = input(Feature::FeedEngagementSimple) >= 2.0;
        let feed_interacted = input(Feature::FeedEngagementInteracted) >= 2.0;
        let feed_scrolled = input(Feature::FeedEngagementScrolled) >= 2.0;
        let mut result: f32 = 0.0;
        if feed_engaged || feed_engaged_simple || feed_interacted || feed_scrolled {
            result = 1.0;
        }
        let response: Response = vec![result];
        task_runner.post(move || callback(&Some(response)));
    }

    fn model_available(&self) -> bool {
        default_model_available()
    }
}

impl DefaultModelProvider for FeedUserSegment {
    /// `FeedUserSegment::GetModelConfig`.
    fn get_model_config(&self, hasher: &dyn MetricNameHasher) -> Box<ModelConfig> {
        let mut metadata = SegmentationModelMetadata::default();
        {
            let mut writer = MetadataWriter::new(&mut metadata, hasher);
            writer.set_default_segmentation_metadata_config(
                FEED_USER_MIN_SIGNAL_COLLECTION_LENGTH,
                FEED_USER_SIGNAL_STORAGE_LENGTH,
            );
            writer.add_feature_set(&FEED_USER_FEATURES);
            writer.add_output_config_for_binary_classifier(
                0.5,
                &segment_id_to_histogram_variant(FEED_USER_SEGMENT_ID),
                LEGACY_NEGATIVE_LABEL,
            );
            writer.add_predicted_result_ttl_in_output_config(
                Vec::new(),
                FEED_USER_SEGMENT_SELECTION_TTL_DAYS,
                TimeUnit::DAY,
            );
        }
        Box::new(ModelConfig::new(metadata, MODEL_VERSION))
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::test_support::{
        execute_with_input, expect_classifier_results, expect_init_and_fetch_model,
    };
    use components_segmentation_platform_s1::public::constants::LEGACY_NEGATIVE_LABEL;

    #[test]
    fn init_and_fetch_model() {
        let model = FeedUserSegment::new();
        expect_init_and_fetch_model(&model);
    }

    #[test]
    fn execute_model_with_input() {
        let model = FeedUserSegment::new();
        let metadata = expect_init_and_fetch_model(&model);
        let mut input = vec![0.0_f32; FEATURE_COUNT];
        expect_classifier_results(&model, &metadata, &input, &[LEGACY_NEGATIVE_LABEL]);
        input[Feature::FeedEngagementSimple as usize] = 3.0;
        expect_classifier_results(
            &model,
            &metadata,
            &input,
            &[&segment_id_to_histogram_variant(
                SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_FEED_USER,
            )],
        );
        assert_eq!(execute_with_input(&model, &[]), None);
        assert_eq!(execute_with_input(&model, &[1.0, 2.0]), None);
    }
}
