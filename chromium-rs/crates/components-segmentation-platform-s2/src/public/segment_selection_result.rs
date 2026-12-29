// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/public/segment_selection_result.{h,cc}`.

use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;

/// `SegmentSelectionResult`: the result of segmentation and its metadata.
#[derive(Clone, Debug, Default)]
pub struct SegmentSelectionResult {
    /// Whether the segmentation backend is ready, with enough data to compute a
    /// segment.
    pub is_ready: bool,
    /// The result of segmentation. Empty when the backend could not select a
    /// segment with confidence.
    pub segment: Option<SegmentId>,
    /// The discrete score of the `segment` model execution. Without a discrete
    /// mapping it is the model score.
    pub rank: Option<f32>,
}

impl PartialEq for SegmentSelectionResult {
    /// Only `is_ready` and `segment` are compared, as in C++. `rank` is not.
    fn eq(&self, other: &Self) -> bool {
        self.is_ready == other.is_ready && self.segment == other.segment
    }
}
