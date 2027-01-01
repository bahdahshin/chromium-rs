// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/metrics/scroll_jank_v4_result.h`: types only.

use chromium_base::time::{TimeDelta, TimeTicks};

/// `cc::JankReason`: why a frame of a scroll was janky.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum JankReason {
    /// Chrome's input to frame delivery slowed down to the point that it missed
    /// one or more VSyncs.
    MissedVsyncDueToDeceleratingInputFrameDelivery = 0,
    /// Chrome missed one or more VSyncs in the middle of a fast regular scroll.
    MissedVsyncDuringFastScroll = 1,
    /// Chrome missed one or more VSyncs during the transition from a fast regular
    /// scroll to a fling.
    MissedVsyncAtStartOfFling = 2,
    /// Chrome missed one or more VSyncs in the middle of a fling.
    MissedVsyncDuringFling = 3,
}

impl JankReason {
    /// `kMinValue`.
    pub const MIN_VALUE: JankReason = JankReason::MissedVsyncDueToDeceleratingInputFrameDelivery;
    /// `kMaxValue`.
    pub const MAX_VALUE: JankReason = JankReason::MissedVsyncDuringFling;
}

/// `JankReasonArray<T>`: one value for each reason. Its length is the number of
/// reasons.
pub type JankReasonArray<T> = [T; JANK_REASON_COUNT];

/// The number of reasons: `JankReason::kMaxValue + 1`.
pub const JANK_REASON_COUNT: usize = JankReason::MAX_VALUE as usize + 1;

/// `ScrollJankV4Result::VsyncIntervalType`: the source of the VSync interval used
/// to evaluate a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VsyncIntervalType {
    /// The VSync interval that the OS gave for the current frame, or the most
    /// recent one before it. Used because neither frame had a deadline-derived
    /// interval.
    #[default]
    CurrentOsProvided = 0,
    /// The deadline-derived interval of the previous frame. Only the previous
    /// frame had one.
    PreviousDeadlineDerived = 1,
    /// The deadline-derived interval of the current frame. Only the current frame
    /// had one.
    CurrentDeadlineDerived = 2,
    /// The deadline-derived interval of both frames, which were equal.
    BothDeadlineDerivedEqual = 3,
    /// The deadline-derived interval of the previous frame, which was strictly
    /// greater than the current one.
    BothDeadlineDerivedPreviousGreater = 4,
    /// The deadline-derived interval of the current frame, which was strictly
    /// greater than the previous one.
    BothDeadlineDerivedCurrentGreater = 5,
}

impl VsyncIntervalType {
    /// `kMaxValue`.
    pub const MAX_VALUE: VsyncIntervalType = VsyncIntervalType::BothDeadlineDerivedCurrentGreater;
}

/// `ScrollJankV4Result::RealFirstScrollUpdate`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RealFirstScrollUpdate {
    /// The actual input generation time of the earliest scroll update.
    pub actual_input_generation_ts: TimeTicks,
}

/// `ScrollJankV4Result::SyntheticFirstScrollUpdate`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyntheticFirstScrollUpdate {
    /// The extrapolated input generation time, if there is one.
    pub extrapolated_input_generation_ts: Option<TimeTicks>,
}

/// `ScrollJankV4Result::FirstScrollUpdate` (a `std::variant`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstScrollUpdate {
    Real(RealFirstScrollUpdate),
    Synthetic(SyntheticFirstScrollUpdate),
}

/// `ScrollJankV4Result::DamagingPresentation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamagingPresentation {
    /// The actual presentation time of the frame.
    pub actual_presentation_ts: TimeTicks,
}

/// `ScrollJankV4Result::NonDamagingPresentation`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NonDamagingPresentation {
    /// The extrapolated presentation time, if there is one.
    pub extrapolated_presentation_ts: Option<TimeTicks>,
}

/// `ScrollJankV4Result::Presentation` (a `std::variant`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presentation {
    Damaging(DamagingPresentation),
    NonDamaging(NonDamagingPresentation),
}

/// `cc::ScrollJankV4Result`: the result of the scroll jank metric for one frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScrollJankV4Result {
    /// The number of VSyncs that were missed before each reason. Each value is at
    /// most `MAX_MISSED_VSYNCS`.
    pub missed_vsyncs_per_reason: JankReasonArray<i32>,
    /// The number of VSyncs between this frame and the previous one. Empty for the
    /// first frame of a scroll.
    pub vsyncs_since_previous_frame: Option<i32>,
    /// The running delivery cut-off, from the frames before this one.
    pub running_delivery_cutoff: Option<TimeDelta>,
    /// The running delivery cut-off adjusted for this frame.
    pub adjusted_delivery_cutoff: Option<TimeDelta>,
    /// The delivery cut-off of this frame.
    pub current_delivery_cutoff: Option<TimeDelta>,
    /// The VSync interval that was used to evaluate this frame.
    pub vsync_interval: TimeDelta,
    /// The type of the VSync interval that was used to evaluate this frame.
    pub vsync_interval_type: VsyncIntervalType,
    /// The input generation time of the first scroll update in the frame.
    pub first_scroll_update: FirstScrollUpdate,
    /// The presentation time of the frame.
    pub presentation: Presentation,
}

impl ScrollJankV4Result {
    /// `kMaxVsyncsSincePreviousFrame`.
    pub const MAX_VSYNCS_SINCE_PREVIOUS_FRAME: i32 = 1_000_000;
    /// `kMaxMissedVsyncs`.
    pub const MAX_MISSED_VSYNCS: i32 = Self::MAX_VSYNCS_SINCE_PREVIOUS_FRAME - 1;
}

impl Default for ScrollJankV4Result {
    /// The default of the C++ members: no missed VSyncs, no cut-offs, a null
    /// interval of the OS type, and no timestamps.
    fn default() -> Self {
        Self {
            missed_vsyncs_per_reason: [0; JANK_REASON_COUNT],
            vsyncs_since_previous_frame: None,
            running_delivery_cutoff: None,
            adjusted_delivery_cutoff: None,
            current_delivery_cutoff: None,
            vsync_interval: TimeDelta::ZERO,
            vsync_interval_type: VsyncIntervalType::CurrentOsProvided,
            first_scroll_update: FirstScrollUpdate::Synthetic(SyntheticFirstScrollUpdate::default()),
            presentation: Presentation::NonDamaging(NonDamagingPresentation::default()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_cpp_members() {
        let result = ScrollJankV4Result::default();
        assert_eq!(result.missed_vsyncs_per_reason, [0, 0, 0, 0]);
        assert_eq!(result.vsyncs_since_previous_frame, None);
        assert_eq!(result.vsync_interval, TimeDelta::ZERO);
        assert_eq!(
            result.vsync_interval_type,
            VsyncIntervalType::CurrentOsProvided
        );
        assert_eq!(
            result.first_scroll_update,
            FirstScrollUpdate::Synthetic(SyntheticFirstScrollUpdate {
                extrapolated_input_generation_ts: None
            })
        );
    }

    #[test]
    fn limits_and_counts() {
        assert_eq!(JANK_REASON_COUNT, 4);
        assert_eq!(ScrollJankV4Result::MAX_MISSED_VSYNCS, 999_999);
        assert_eq!(JankReason::MIN_VALUE as usize, 0);
        assert_eq!(VsyncIntervalType::MAX_VALUE as usize, 5);
    }
}
