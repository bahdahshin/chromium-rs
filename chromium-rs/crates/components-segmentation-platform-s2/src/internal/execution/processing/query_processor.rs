// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/execution/processing/query_processor.h`.

use components_segmentation_platform_s1::internal::database::ukm_types::IndexedTensors;
use components_segmentation_platform_s1::public::input_delegate::FeatureProcessorState;

/// `QueryProcessor::QueryProcessorCallback`: receives the tensors.
pub type QueryProcessorCallback = Box<dyn FnOnce(IndexedTensors)>;

/// `QueryProcessor`: converts arbitrary data to a list of tensors. The result
/// comes in an asynchronous callback. The tensors feed a machine learning model
/// as training or inference data.
pub trait QueryProcessor {
    /// Processes the data, and passes the tensors to `callback`.
    fn process(
        &mut self,
        feature_processor_state: &mut dyn FeatureProcessorState,
        callback: QueryProcessorCallback,
    );
}
