// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/scheduler/model_execution_scheduler.h`.

use chromium_proto::components::segmentation_platform::internal::proto::model_prediction::SegmentInfo;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;

use crate::segmentation_platform::internal::execution::execution_request::ModelExecutionResult;

/// `ModelExecutionScheduler::Observer`: notified about model executions.
pub trait ModelExecutionSchedulerObserver {
    /// Called whenever a model execution completes.
    fn on_model_execution_completed(&self, segment_id: SegmentId);
}

/// `ModelExecutionScheduler`: decides which models to execute, and when.
///
/// The C++ `unique_ptr<ModelExecutionResult>` argument can be null, so it is
/// an `Option`.
pub trait ModelExecutionScheduler {
    /// Called whenever a new or updated model is available. The segment info
    /// must have valid metadata and features.
    fn on_new_model_info_ready(&mut self, segment_info: &SegmentInfo);

    /// Decides which models to execute and executes them. Called in response
    /// to segmentation requests from clients, or periodic tasks. Can be called
    /// repeatedly. A segment is eligible to run if it has no results, if its
    /// results have expired, or if its results were not computed too recently
    /// and `expired_only` is false, and if all its required signals were
    /// collected for long enough.
    fn request_model_execution_for_eligible_segments(&mut self, expired_only: bool);

    /// Runs model execution for one segment.
    fn request_model_execution(&mut self, segment_info: &SegmentInfo);

    /// Called after model execution completes. A successful execution saves
    /// its results to the database and notifies the observers. An unsuccessful
    /// one deletes the result from the database.
    fn on_model_execution_completed(
        &mut self,
        segment_info: &SegmentInfo,
        result: Option<Box<ModelExecutionResult>>,
    );
}
