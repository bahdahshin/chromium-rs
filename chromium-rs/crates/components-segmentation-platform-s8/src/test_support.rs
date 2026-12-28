// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test helpers for the default models. This is the port of the parts of
//! `default_model_test_base.{h,cc}` that the models of this crate use.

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

/// The hasher of the tests: the real metric name hash.
pub struct MetricHasher;

impl MetricNameHasher for MetricHasher {
    fn hash_metric_name(&self, name: &str) -> u64 {
        hash_metric_name(name)
    }
}

/// `DefaultModelTestBase::ExpectInitAndFetchModel`: fetches the model, checks
/// that the segment and the metadata are valid, and returns the metadata.
pub fn expect_init_and_fetch_model<M: ModelProvider>(model: &M) -> SegmentationModelMetadata {
    type Fetched = Option<(SegmentId, Option<SegmentationModelMetadata>)>;
    let received: Rc<RefCell<Fetched>> = Rc::new(RefCell::new(None));
    let sink = received.clone();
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
    metadata
}

/// `DefaultModelTestBase::ExecuteWithInput`: runs the model and returns its
/// response, or `None` when the model reports an error.
pub fn execute_with_input<M: ModelProvider>(model: &M, inputs: &[f32]) -> Option<Vec<f32>> {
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

/// `DefaultModelTestBase::ExpectExecutionWithInput`: checks the response of
/// the model, with a small tolerance for the float arithmetic.
pub fn expect_execution_with_input<M: ModelProvider>(
    model: &M,
    inputs: &[f32],
    expected: Option<&[f32]>,
) {
    let actual = execute_with_input(model, inputs);
    match (actual, expected) {
        (None, None) => {}
        (Some(actual), Some(expected)) => {
            assert_eq!(actual.len(), expected.len());
            for (actual, expected) in actual.iter().zip(expected) {
                assert!(
                    (actual - expected).abs() < 1e-4,
                    "{actual} is not {expected}"
                );
            }
        }
        (actual, expected) => panic!("got {actual:?}, expected {expected:?}"),
    }
}

/// The labels of the classifier results of `response`, in rank order.
pub fn winning_labels(metadata: &SegmentationModelMetadata, response: &[f32]) -> Vec<String> {
    let output_config = metadata.output_config.clone().unwrap_or_default();
    let timestamp = Time::UNIX_EPOCH + TimeDelta::from_days(1);
    let prediction = create_prediction_result(response, &output_config, timestamp, 1);
    PostProcessor::new().get_classifier_results(&prediction)
}

/// `DefaultModelTestBase::ExpectClassifierResults`: runs the model on `inputs`
/// and checks the labels it produces.
pub fn expect_classifier_results<M: ModelProvider>(
    model: &M,
    metadata: &SegmentationModelMetadata,
    inputs: &[f32],
    expected_ordered_labels: &[&str],
) {
    let response = execute_with_input(model, inputs).expect("the model returns a response");
    assert_eq!(
        winning_labels(metadata, &response),
        expected_ordered_labels
            .iter()
            .map(|label| label.to_string())
            .collect::<Vec<_>>()
    );
}
