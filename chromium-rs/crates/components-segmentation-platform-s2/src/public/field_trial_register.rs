// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/public/field_trial_register.h`.

use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;

/// `FieldTrialRegister`: records the selected segmentation groups in metrics.
pub trait FieldTrialRegister {
    /// Records that the current session uses `trial_name` and `group_name` as
    /// segmentation groups. A second call with the same `trial_name` replaces
    /// the group. Logs that are already closed or staged keep the old group.
    fn register_field_trial(&mut self, trial_name: &str, group_name: &str);

    /// Registers the subsegments of `segment_id`, based on the
    /// `subsegment_rank` that the discrete mapping of the model gives.
    fn register_subsegment_field_trial_if_needed(
        &mut self,
        trial_name: &str,
        segment_id: SegmentId,
        subsegment_rank: i32,
    );
}
