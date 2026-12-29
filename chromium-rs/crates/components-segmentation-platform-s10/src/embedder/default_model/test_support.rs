// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers for the tests of the default models. They stand in for the
//! `DefaultModelTestBase` of the C++ tests.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::SegmentationModelMetadata;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;

use components_segmentation_platform_s1::internal::metadata::metadata_writer::MetricNameHasher;
use components_segmentation_platform_s1::public::model_provider::{
    DefaultModelProvider, ModelProvider,
};
use components_segmentation_platform_s3::internal::metadata::metadata_utils::{
    validate_metadata_and_features, ValidationResult,
};

/// Hashes names for the tests. The value does not matter there.
pub struct TestHasher;

impl MetricNameHasher for TestHasher {
    fn hash_metric_name(&self, name: &str) -> u64 {
        name.len() as u64
    }
}

/// Runs the model on `inputs` and returns what its callback received.
/// `None` is an error, as the C++ callback gets `std::nullopt`.
pub fn execute(model: &dyn ModelProvider, inputs: &[f32]) -> Option<Vec<f32>> {
    let queue = TaskQueue::default();
    let received: Rc<RefCell<Option<Option<Vec<f32>>>>> = Rc::new(RefCell::new(None));
    let sink = received.clone();
    model.execute_model_with_input(
        &inputs.to_vec(),
        Box::new(move |response| {
            *sink.borrow_mut() = Some(response.clone());
        }),
        &queue,
    );
    queue.run_until_idle();
    // The callback must run: a missing call is a test failure, not an error.
    let taken = received.borrow_mut().take();
    taken.expect("the model calls its callback")
}

/// Runs the init and fetch of the model, and returns what the callback got.
pub fn fetch(model: &dyn DefaultModelProvider) -> (SegmentId, SegmentationModelMetadata, i64) {
    let received = Rc::new(RefCell::new(None));
    let sink = received.clone();
    model.init_and_fetch_model(&TestHasher, &move |segment, metadata, version| {
        *sink.borrow_mut() = Some((segment, metadata, version));
    });
    let taken = received.borrow_mut().take();
    let (segment, metadata, version) = taken.expect("the model fetch calls its callback");
    let metadata: Option<SegmentationModelMetadata> = metadata;
    let metadata = metadata.expect("the default model has metadata");
    // The check of the C++ `ExpectInitAndFetchModel`.
    assert_eq!(
        validate_metadata_and_features(&metadata, &TestHasher),
        ValidationResult::ValidationSuccess
    );
    (segment, metadata, version)
}

/// The label of a binary classifier for `score`: the positive label when the
/// score reaches the threshold, the negative label otherwise.
pub fn binary_label<'a>(
    score: f32,
    threshold: f32,
    positive: &'a str,
    negative: &'a str,
) -> &'a str {
    if score >= threshold {
        positive
    } else {
        negative
    }
}
