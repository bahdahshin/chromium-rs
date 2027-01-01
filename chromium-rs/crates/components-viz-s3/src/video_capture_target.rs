// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/viz/common/surfaces/video_capture_target.{h,cc}`.

use crate::region_capture_bounds::RegionCaptureCropId;
use crate::subtree_capture_id::SubtreeCaptureId;
use components_viz_s2::frame_sink_id::FrameSinkId;

/// `viz::VideoCaptureSubTarget`. `EntireTab` is the C++ `std::monostate`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VideoCaptureSubTarget {
    /// Entire tab capture, for example tab capture.
    #[default]
    EntireTab,
    /// aura::Window or element level capture by a subtree id.
    Subtree(SubtreeCaptureId),
    /// Region level capture by a crop id.
    Region(RegionCaptureCropId),
}

/// `viz::IsEntireTabCapture`.
pub fn is_entire_tab_capture(sub_target: &VideoCaptureSubTarget) -> bool {
    matches!(sub_target, VideoCaptureSubTarget::EntireTab)
}

/// `viz::IsSubtreeCapture`.
pub fn is_subtree_capture(sub_target: &VideoCaptureSubTarget) -> bool {
    matches!(sub_target, VideoCaptureSubTarget::Subtree(_))
}

/// `viz::IsRegionCapture`.
pub fn is_region_capture(sub_target: &VideoCaptureSubTarget) -> bool {
    matches!(sub_target, VideoCaptureSubTarget::Region(_))
}

/// `SubTargetIsValid`: an entire tab is always valid, a region needs a non-zero
/// crop id, and a subtree needs a valid id.
fn sub_target_is_valid(sub_target: &VideoCaptureSubTarget) -> bool {
    match sub_target {
        VideoCaptureSubTarget::EntireTab => true,
        VideoCaptureSubTarget::Region(crop_id) => !crop_id.is_zero(),
        VideoCaptureSubTarget::Subtree(capture_id) => capture_id.is_valid(),
    }
}

/// `viz::VideoCaptureTarget`: the frame sink to capture, and optionally a part
/// of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VideoCaptureTarget {
    /// The target frame sink id. Must be valid.
    pub frame_sink_id: FrameSinkId,
    /// The sub target.
    pub sub_target: VideoCaptureSubTarget,
}

impl VideoCaptureTarget {
    /// The one-argument constructor: the root render pass of the frame sink.
    pub fn new(frame_sink_id: FrameSinkId) -> Self {
        Self::with_sub_target(frame_sink_id, VideoCaptureSubTarget::EntireTab)
    }

    /// An invalid sub target is replaced by `EntireTab`, as in C++.
    pub fn with_sub_target(frame_sink_id: FrameSinkId, sub_target: VideoCaptureSubTarget) -> Self {
        debug_assert!(frame_sink_id.is_valid());
        let sub_target = if sub_target_is_valid(&sub_target) {
            sub_target
        } else {
            VideoCaptureSubTarget::EntireTab
        };
        Self {
            frame_sink_id,
            sub_target,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::Token;

    fn sink() -> FrameSinkId {
        FrameSinkId::new(1, 1)
    }

    #[test]
    fn single_argument_constructor_targets_the_root() {
        let target = VideoCaptureTarget::new(sink());
        assert!(is_entire_tab_capture(&target.sub_target));
        assert_eq!(target.frame_sink_id, sink());
    }

    #[test]
    fn invalid_sub_targets_become_entire_tab() {
        let zero_region = VideoCaptureTarget::with_sub_target(
            sink(),
            VideoCaptureSubTarget::Region(Token::default()),
        );
        assert!(is_entire_tab_capture(&zero_region.sub_target));
        let invalid_subtree = VideoCaptureTarget::with_sub_target(
            sink(),
            VideoCaptureSubTarget::Subtree(SubtreeCaptureId::default()),
        );
        assert!(is_entire_tab_capture(&invalid_subtree.sub_target));
    }

    #[test]
    fn valid_sub_targets_are_kept() {
        let token = Token { high: 0, low: 9 };
        let region =
            VideoCaptureTarget::with_sub_target(sink(), VideoCaptureSubTarget::Region(token));
        assert!(is_region_capture(&region.sub_target));
        let subtree = VideoCaptureTarget::with_sub_target(
            sink(),
            VideoCaptureSubTarget::Subtree(SubtreeCaptureId::new(token)),
        );
        assert!(is_subtree_capture(&subtree.sub_target));
    }

    #[test]
    fn default_has_no_sub_target() {
        assert!(is_entire_tab_capture(
            &VideoCaptureTarget::default().sub_target
        ));
    }
}
