// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test support for the default models of segmentation platform. It stands in
//! for `DefaultModelTestBase`: it fetches the model, runs it, and gives the
//! labels of its results.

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

/// Hashes metric names as the browser does.
pub struct MetricHasher;

impl MetricNameHasher for MetricHasher {
    fn hash_metric_name(&self, name: &str) -> u64 {
        hash_metric_name(name)
    }
}

/// `ExpectInitAndFetchModel`: fetches the model, checks that the segment and its
/// metadata are valid, and returns the segment and the metadata.
pub fn fetch<M: ModelProvider>(model: &M) -> (SegmentId, SegmentationModelMetadata) {
    type Fetched = Option<(SegmentId, Option<SegmentationModelMetadata>)>;
    let received: Rc<RefCell<Fetched>> = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&received);
    model.init_and_fetch_model(&MetricHasher, &move |segment, metadata, _version| {
        *sink.borrow_mut() = Some((segment, metadata));
    });
    let taken = received.borrow_mut().take();
    let Some((segment, Some(metadata))) = taken else {
        panic!("the model did not fetch its metadata");
    };
    assert_eq!(segment, model.segment_id());
    assert_eq!(
        validate_metadata_and_features(&metadata, &MetricHasher),
        ValidationResult::ValidationSuccess
    );
    (segment, metadata)
}

/// Runs the model on `inputs`, and returns its response. `None` if the model
/// reports an error.
pub fn execute<M: ModelProvider>(model: &M, inputs: &[f32]) -> Option<Vec<f32>> {
    let queue = TaskQueue::default();
    let result: Rc<RefCell<Option<Option<Vec<f32>>>>> = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&result);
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

/// The labels of the classifier results of `response`, in rank order, from the
/// output config of `metadata`.
pub fn winning_labels(metadata: &SegmentationModelMetadata, response: &[f32]) -> Vec<String> {
    let output_config = metadata.output_config.clone().unwrap_or_default();
    let timestamp = Time::UNIX_EPOCH + TimeDelta::from_days(1);
    let prediction = create_prediction_result(response, &output_config, timestamp, 1);
    PostProcessor::new().get_classifier_results(&prediction)
}

/// `ExpectClassifierResults`: runs the model on `inputs` and checks the labels.
pub fn expect_classifier_results<M: ModelProvider>(
    model: &M,
    metadata: &SegmentationModelMetadata,
    inputs: &[f32],
    expected_ordered_labels: &[&str],
) {
    let response = execute(model, inputs);
    let Some(response) = response else {
        panic!("the model returned no response");
    };
    assert_eq!(
        winning_labels(metadata, &response),
        expected_ordered_labels
            .iter()
            .map(|label| label.to_string())
            .collect::<Vec<_>>()
    );
}
