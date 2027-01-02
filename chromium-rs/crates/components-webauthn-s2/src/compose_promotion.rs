// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/default_model/compose_promotion.{h,cc}`.
//!
//! `ComposePromotion` is a default model that predicts whether the user is in
//! the ComposePromotion segment. It has one input, a random number, which it
//! compares with the probability of the Compose nudge.

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::{
    CustomInput_FillPolicy, SegmentationModelMetadata,
};
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use components_discardable_memory_s1::config::get_compose_config;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::{
    features, FeaturePair, MetadataWriter, MetricNameHasher,
};
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s1::public::constants::{
    COMPOSE_PRMOTION_LABEL_DONT_SHOW, COMPOSE_PRMOTION_LABEL_SHOW, COMPOSE_PROMOTION_KEY,
    COMPOSE_PROMOTION_UMA_NAME,
};
use components_segmentation_platform_s1::public::model_provider::{
    default_init_and_fetch_model, default_model_available, DefaultModelProvider, ExecutionCallback,
    ModelConfig, ModelProvider, ModelUpdatedCallback, Request,
};
use components_segmentation_platform_s2::public::features::SEGMENTATION_PLATFORM_COMPOSE_PROMOTION;

/// The segment of the model.
const SEGMENT_ID: SegmentId = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_COMPOSE_PROMOTION;
/// The version of the model.
const MODEL_VERSION: i64 = 1;
/// The buckets of input data that are stored: 28 days.
const SIGNAL_STORAGE_LENGTH: i32 = 28;
/// No signals are collected, so no collection length is required.
const MIN_SIGNAL_COLLECTION_LENGTH: i32 = 0;
/// The threshold of the binary classifier.
const OUTPUT_THRESHOLD: f32 = 0.5;

/// The inputs of the model (`ComposePromotion::Feature`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Feature {
    /// A random number in [0, 1), which decides whether to show the promotion.
    LabelRandom = 0,
    /// The number of inputs.
    FeatureCount = 1,
}

/// The number of inputs of the model (`kFeatureCount`).
const FEATURE_COUNT: usize = Feature::FeatureCount as usize;

const COMPOSE_PROMOTION_FEATURES: &[FeaturePair<Feature>] = &[(
    Feature::LabelRandom,
    features::Feature::from_custom_input(features::CustomInput {
        tensor_length: 1,
        fill_policy: CustomInput_FillPolicy::FILL_RANDOM,
        default_value: features::DefaultValue::NotSet,
        name: Some("random"),
        args: &[],
    }),
)];

/// The model that predicts whether the user is in the ComposePromotion segment.
#[derive(Debug, Default)]
pub struct ComposePromotion;

impl ComposePromotion {
    /// Creates the model.
    pub fn new() -> Self {
        Self
    }

    /// The config of the segment, or `None` if the feature is disabled
    /// (`GetConfig`).
    pub fn get_config(features: &FeatureList) -> Option<Config> {
        if !features.is_enabled(&SEGMENTATION_PLATFORM_COMPOSE_PROMOTION) {
            return None;
        }
        let mut config = Config {
            segmentation_key: COMPOSE_PROMOTION_KEY.to_string(),
            segmentation_uma_name: COMPOSE_PROMOTION_UMA_NAME.to_string(),
            ..Config::default()
        };
        config.add_segment_id_with_provider(SEGMENT_ID, Some(Box::new(ComposePromotion::new())));
        config.auto_execute_and_cache = false;
        Some(config)
    }
}

impl ModelProvider for ComposePromotion {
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
        if inputs.len() != FEATURE_COUNT {
            task_runner.post(move || callback(&None));
            return;
        }
        let random = inputs
            .get(Feature::LabelRandom as usize)
            .copied()
            .unwrap_or(0.0);
        let show_probability = get_compose_config().proactive_nudge_show_probability;
        let result: f32 = if f64::from(random) < show_probability {
            1.0
        } else {
            0.0
        };
        task_runner.post(move || callback(&Some(vec![result])));
    }

    fn model_available(&self) -> bool {
        default_model_available()
    }
}

impl DefaultModelProvider for ComposePromotion {
    fn get_model_config(&self, hasher: &dyn MetricNameHasher) -> Box<ModelConfig> {
        let mut metadata = SegmentationModelMetadata::default();
        {
            let mut writer = MetadataWriter::new(&mut metadata, hasher);
            writer.set_default_segmentation_metadata_config(
                MIN_SIGNAL_COLLECTION_LENGTH,
                SIGNAL_STORAGE_LENGTH,
            );
            writer.add_feature_set::<Feature>(COMPOSE_PROMOTION_FEATURES);
            writer.add_output_config_for_binary_classifier(
                OUTPUT_THRESHOLD,
                COMPOSE_PRMOTION_LABEL_SHOW,
                COMPOSE_PRMOTION_LABEL_DONT_SHOW,
            );
        }
        Box::new(ModelConfig::new(metadata, MODEL_VERSION))
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::feature::FeatureList;
    use components_discardable_memory_s1::config::{
        get_mutable_config_for_testing, reset_config_for_testing,
    };

    use super::*;
    use crate::segmentation_test_support::{expect_classifier_results, fetch};

    /// The test fixture: forces the probability to 0.5, and resets the config
    /// afterwards.
    struct Fixture {
        features: FeatureList,
    }

    impl Fixture {
        fn new() -> Self {
            let features = FeatureList::default();
            get_mutable_config_for_testing(|config| {
                config.proactive_nudge_show_probability = 0.5;
            });
            Self { features }
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            reset_config_for_testing(&self.features);
        }
    }

    #[test]
    fn init_and_fetch_model() {
        // The config is not read here, so this test does not set it. The tests run
        // on several threads, and only `execute_model_with_input` uses the config.
        let model = ComposePromotion::new();
        let (segment, metadata) = fetch(&model);
        assert_eq!(segment, SEGMENT_ID);
        assert!(metadata.output_config.is_some());
    }

    #[test]
    fn execute_model_with_input() {
        let _fixture = Fixture::new();
        let model = ComposePromotion::new();
        let (_segment, metadata) = fetch(&model);

        expect_classifier_results(&model, &metadata, &[0.49], &[COMPOSE_PRMOTION_LABEL_SHOW]);
        expect_classifier_results(
            &model,
            &metadata,
            &[0.51],
            &[COMPOSE_PRMOTION_LABEL_DONT_SHOW],
        );
    }
}
