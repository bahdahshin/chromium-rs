// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/execution/model_manager.h`.

use chromium_proto::components::segmentation_platform::internal::proto::model_prediction::SegmentInfo;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::ModelSource;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use components_segmentation_platform_s1::public::model_provider::ModelProvider;

/// `ModelManager::SegmentationModelUpdatedCallback`: called with the segment
/// info and the old model version. Can run many times.
pub type SegmentationModelUpdatedCallback = Box<dyn Fn(SegmentInfo, Option<i64>)>;

/// `ModelManager`: owns the `ModelProvider`s that interact with
/// optimization_guide. All model updates are saved to the database.
pub trait ModelManager {
    /// Starts the manager.
    fn initialize(&mut self);

    /// The provider for `segment_id` and `model_source`. `None` in C++ is a
    /// null pointer.
    fn get_model_provider(
        &self,
        segment_id: SegmentId,
        model_source: ModelSource,
    ) -> Option<&dyn ModelProvider>;

    /// For tests: sets the callback that runs on each model change.
    fn set_segmentation_model_updated_callback_for_testing(
        &mut self,
        model_updated_callback: SegmentationModelUpdatedCallback,
    );
}
