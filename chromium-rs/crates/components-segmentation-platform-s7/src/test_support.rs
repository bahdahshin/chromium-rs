// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers of the tests of the default models. They do what the C++
//! `DefaultModelTestBase` does: they validate the metadata, run the model,
//! and compute the winning labels with the post processor.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::metrics_hashes::hash_metric_name;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::MetricNameHasher;
use components_segmentation_platform_s1::public::model_provider::ModelProvider;
use components_segmentation_platform_s3::internal::metadata::metadata_utils::{
    create_prediction_result, validate_metadata_and_features, ValidationResult,
};
use components_segmentation_platform_s4::segmentation_platform::internal::post_processor::PostProcessor;

/// The hasher of the C++ `base::HashMetricName`, as the metadata is written
/// with it.
pub struct MetricHasher;

impl MetricNameHasher for MetricHasher {
    fn hash_metric_name(&self, name: &str) -> u64 {
        hash_metric_name(name)
    }
}

/// `ModelProvider::InitAndFetchModel`: the segment, the metadata and the
/// version that the callback gets.
pub fn fetch<M: ModelProvider>(model: &M) -> (SegmentId, Option<SegmentationModelMetadata>, i64) {
    let received = Rc::new(RefCell::new(None));
    let sink = received.clone();
    model.init_and_fetch_model(&MetricHasher, &move |segment, metadata, version| {
        *sink.borrow_mut() = Some((segment, metadata, version));
    });
    let taken = received.borrow_mut().take();
    taken.unwrap_or((SegmentId::OPTIMIZATION_TARGET_UNKNOWN, None, 0))
}

/// `ExpectInitAndFetchModel`: the metadata must pass `ValidateMetadataAndFeatures`.
pub fn expect_valid_metadata(metadata: &SegmentationModelMetadata) {
    assert_eq!(
        validate_metadata_and_features(metadata, &MetricHasher),
        ValidationResult::ValidationSuccess
    );
}

/// `ExecuteWithInput`: runs the model, and returns the result of the callback,
/// `None` for invalid inputs.
pub fn execute<M: ModelProvider>(model: &M, inputs: &[f32]) -> Option<Vec<f32>> {
    let queue = TaskQueue::default();
    let result: Rc<RefCell<Option<Option<Vec<f32>>>>> = Rc::new(RefCell::new(None));
    let sink = result.clone();
    model.execute_model_with_input(
        &inputs.to_vec(),
        Box::new(move |response| {
            *sink.borrow_mut() = Some(response.clone());
        }),
        &queue,
    );
    queue.run_until_idle();
    let outcome = result.borrow_mut().take();
    outcome.flatten()
}

/// `ExpectClassifierResults`: the winning labels of the model output
/// `response`, from the output config of `metadata`. The C++ time is
/// `base::Time::Now()`; the labels do not depend on it, so a fixed time is used.
pub fn winning_labels(metadata: &SegmentationModelMetadata, response: &[f32]) -> Vec<String> {
    let output_config = metadata.output_config.clone().unwrap_or_default();
    let timestamp = Time::UNIX_EPOCH + TimeDelta::from_days(1);
    let prediction = create_prediction_result(response, &output_config, timestamp, 1);
    PostProcessor::new().get_classifier_results(&prediction)
}
