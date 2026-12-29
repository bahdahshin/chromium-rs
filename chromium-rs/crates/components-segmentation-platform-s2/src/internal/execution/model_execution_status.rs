// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/execution/model_execution_status.h`.

/// `ModelExecutionStatus`: the success and failure states of a model
/// execution. Keep it in step with `SegmentationPlatformModelExecutionStatus`
/// in the histograms of Chromium.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelExecutionStatus {
    Success = 0,
    ExecutionError = 1,
    SkippedInvalidMetadata = 2,
    SkippedModelNotReady = 3,
    SkippedHasFreshResults = 4,
    SkippedNotEnoughSignals = 5,
    SkippedResultNotExpired = 6,
    FailedToSaveResultAfterSuccess = 7,
}

impl ModelExecutionStatus {
    /// `ModelExecutionStatus::kMaxValue`.
    pub const MAX_VALUE: ModelExecutionStatus =
        ModelExecutionStatus::FailedToSaveResultAfterSuccess;
}
