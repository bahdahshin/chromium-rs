// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/selection/segment_selector.h`.
//! It is an interface. The implementation is not in this slice.

use components_segmentation_platform_s2::public::segment_selection_result::SegmentSelectionResult;
use components_segmentation_platform_s4::segmentation_platform::internal::scheduler::model_execution_scheduler::ModelExecutionSchedulerObserver;

/// `ExecutionService`, the service that runs the models. Only the pointer is
/// passed on by this interface, so the type has no methods here.
pub trait ExecutionService {}

/// `SegmentSelector`: the central class for segment selection. Clients use it
/// to find the best selected segment. It listens for model execution events, on
/// which it selects the best segment and writes it to prefs. The results that it
/// computes are only used in the next session. The current session uses the
/// results of the last session.
pub trait SegmentSelector: ModelExecutionSchedulerObserver {
    /// Called when the segmentation platform is initialized.
    fn on_platform_initialized(&mut self, execution_service: &dyn ExecutionService);

    /// Client API. Returns the selected segment of the last session,
    /// asynchronously. If there is none, the result is empty. The callback
    /// receives the result (`SegmentSelectionCallback`).
    fn get_selected_segment(&mut self, callback: Box<dyn FnOnce(&SegmentSelectionResult)>);

    /// Client API. Returns the cached selected segment of the last session,
    /// synchronously.
    fn get_cached_segment_result(&mut self) -> SegmentSelectionResult;
}
