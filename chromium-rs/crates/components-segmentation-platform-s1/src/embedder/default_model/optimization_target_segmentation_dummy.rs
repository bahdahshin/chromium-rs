// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/default_model/optimization_target_segmentation_dummy.h`
//! and `optimization_target_segmentation_dummy.cc`.

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::task::TaskQueue;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
use chromium_proto::components::segmentation_platform::public::proto::output_config::TimeUnit;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;

use crate::internal::metadata::metadata_writer::features::UMAFeature;
use crate::internal::metadata::metadata_writer::{MetadataWriter, MetricNameHasher};
use crate::public::config::Config;
use crate::public::constants::{
    OPTIMIZATION_TARGET_SEGMENTATION_DUMMY_KEY, OPTIMIZATION_TARGET_SEGMENTATION_DUMMY_UMA_NAME,
};
use crate::public::model_provider::{
    default_init_and_fetch_model, default_model_available, DefaultModelProvider, ExecutionCallback,
    ModelConfig, ModelProvider, ModelUpdatedCallback, Request,
};

/// `kSegmentationPlatformOptimizationTargetSegmentationDummy`: the feature
/// flag, disabled by default.
pub const SEGMENTATION_PLATFORM_OPTIMIZATION_TARGET_SEGMENTATION_DUMMY: Feature = Feature {
    name: "SegmentationPlatformOptimizationTargetSegmentationDummy",
    enabled_by_default: false,
};

/// Default parameters for the OptimizationTargetSegmentationDummy model.
const SEGMENT_ID: SegmentId = SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_DUMMY;
const MODEL_VERSION: i64 = 1;
/// Store 28 buckets of input data (28 days).
const SIGNAL_STORAGE_LENGTH: i32 = 28;
/// Wait until there are 7 days of data.
const MIN_SIGNAL_COLLECTION_LENGTH: i32 = 7;
/// Refresh the result every 7 days.
const RESULT_TTL_DAYS: i64 = 7;
const NEGATIVE_LABEL: &str = "Not_OptimizationTargetSegmentationDummy";

/// InputFeatures: the total amount of times a user action was recorded in the
/// last 14 days.
const UMA_FEATURES: [UMAFeature; 1] = [UMAFeature::from_user_action("UserActionName", 14)];

/// `OptimizationTargetSegmentationDummy`: a model that always gives 1.
#[derive(Debug, Default)]
pub struct OptimizationTargetSegmentationDummy;

impl OptimizationTargetSegmentationDummy {
    /// `OptimizationTargetSegmentationDummy::OptimizationTargetSegmentationDummy`.
    pub fn new() -> Self {
        OptimizationTargetSegmentationDummy
    }

    /// `OptimizationTargetSegmentationDummy::GetConfig`: the config, or `None`
    /// when the feature flag is off.
    pub fn get_config(features: &FeatureList) -> Option<Box<Config>> {
        if !features.is_enabled(&SEGMENTATION_PLATFORM_OPTIMIZATION_TARGET_SEGMENTATION_DUMMY) {
            return None;
        }
        let mut config = Config {
            segmentation_key: OPTIMIZATION_TARGET_SEGMENTATION_DUMMY_KEY.to_string(),
            segmentation_uma_name: OPTIMIZATION_TARGET_SEGMENTATION_DUMMY_UMA_NAME.to_string(),
            ..Config::default()
        };
        config.add_segment_id_with_provider(
            SEGMENT_ID,
            Some(Box::new(OptimizationTargetSegmentationDummy::new())),
        );
        config.auto_execute_and_cache = false;
        Some(Box::new(config))
    }
}

impl ModelProvider for OptimizationTargetSegmentationDummy {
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
        if inputs.len() != UMA_FEATURES.len() {
            task_runner.post(move || callback(&None));
            return;
        }
        let result = 1.0_f32;
        task_runner.post(move || callback(&Some(vec![result])));
    }

    fn model_available(&self) -> bool {
        default_model_available()
    }
}

impl DefaultModelProvider for OptimizationTargetSegmentationDummy {
    fn get_model_config(&self, hasher: &dyn MetricNameHasher) -> Box<ModelConfig> {
        let mut metadata = SegmentationModelMetadata::default();
        {
            let mut writer = MetadataWriter::new(&mut metadata, hasher);
            writer.set_default_segmentation_metadata_config(
                MIN_SIGNAL_COLLECTION_LENGTH,
                SIGNAL_STORAGE_LENGTH,
            );

            // Set output config.
            writer.add_output_config_for_binary_classifier(
                0.5,
                OPTIMIZATION_TARGET_SEGMENTATION_DUMMY_UMA_NAME,
                NEGATIVE_LABEL,
            );
            writer.add_predicted_result_ttl_in_output_config(
                Vec::new(),
                RESULT_TTL_DAYS,
                TimeUnit::DAY,
            );

            // Set input features.
            writer.add_uma_features(&UMA_FEATURES, false);

            // Set output features.
            writer.add_uma_features(&UMA_FEATURES, true);

            // Set ondemand model with a trigger.
            writer.add_delay_trigger(0);
        }
        Box::new(ModelConfig::new(metadata, MODEL_VERSION))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::segmentation_platform::public::proto::output_config::Predictor_PredictorTypeOneof;
    use std::cell::RefCell;
    use std::rc::Rc;

    struct TestHasher;

    impl MetricNameHasher for TestHasher {
        fn hash_metric_name(&self, name: &str) -> u64 {
            name.len() as u64
        }
    }

    #[test]
    fn init_and_fetch_model() {
        let model = OptimizationTargetSegmentationDummy::new();
        let received = Rc::new(RefCell::new(None));
        let sink = received.clone();
        model.init_and_fetch_model(&TestHasher, &move |segment, metadata, version| {
            *sink.borrow_mut() = Some((segment, metadata, version));
        });
        let taken = received.borrow_mut().take();
        let Some((segment, metadata, version)) = taken else {
            panic!("the callback did not run");
        };
        assert_eq!(segment, SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_DUMMY);
        assert_eq!(version, 1);
        let metadata = metadata.unwrap_or_default();
        assert_eq!(metadata.time_unit, Some(TimeUnit::DAY));
        assert_eq!(metadata.signal_storage_length, Some(28));
        assert_eq!(metadata.min_signal_collection_length, Some(7));
        assert_eq!(metadata.input_features.len(), 1);
        assert_eq!(
            metadata.training_outputs.as_ref().map(|t| t.outputs.len()),
            Some(1)
        );
        let predictor = metadata
            .output_config
            .as_ref()
            .and_then(|output| output.predictor.as_ref())
            .and_then(|predictor| predictor.PredictorType.as_ref());
        let Some(Predictor_PredictorTypeOneof::BinaryClassifier(binary)) = predictor else {
            panic!("expected a binary classifier");
        };
        assert_eq!(binary.threshold, Some(0.5));
        assert_eq!(binary.positive_label.as_deref(), Some("SegmentationDummy"));
        assert_eq!(
            binary.negative_label.as_deref(),
            Some("Not_OptimizationTargetSegmentationDummy")
        );
        let ttl = metadata
            .output_config
            .as_ref()
            .and_then(|output| output.predicted_result_ttl.as_ref())
            .and_then(|ttl| ttl.default_ttl);
        assert_eq!(ttl, Some(7));
    }

    #[test]
    fn execute_model_with_input() {
        let model = OptimizationTargetSegmentationDummy::new();
        let queue = TaskQueue::default();
        let result = Rc::new(RefCell::new(None));
        let sink = result.clone();
        model.execute_model_with_input(
            &vec![1.0],
            Box::new(move |response| {
                *sink.borrow_mut() = Some(response.clone());
            }),
            &queue,
        );
        queue.run_until_idle();
        assert_eq!(result.borrow_mut().take(), Some(Some(vec![1.0])));
    }
}
