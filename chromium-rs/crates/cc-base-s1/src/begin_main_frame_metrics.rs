// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/metrics/begin_main_frame_metrics.h`: why a BeginMainFrame ran, and how
//! long each of its phases took.

use std::ops::{BitOr, BitOrAssign};

use chromium_base::time::TimeDelta;

/// `cc::BeginMainFrameReason`. The C++ aliases of the enumerators are the
/// associated constants of this type, because Rust enums cannot repeat a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BeginMainFrameReason {
    /// Catch-all bucket for anything unclassified.
    Other = 0,
    /// ServiceScriptedAnimations almost always occurs as a result of RAF, so
    /// these two can be grouped together.
    RafOrServiceScriptedAnimations = 1,
    VideoFrameCallback = 2,
    /// Also `CSS_ANIMATION`.
    Animation = 3,
    /// These three are relatively infrequent, so group them all together for now.
    StylePaintOrLayoutInvalidation = 4,
    Scroll = 5,
    Input = 6,
    MainThreadScroll = 7,
    DelayedTimerFired = 8,
}

impl BeginMainFrameReason {
    /// `kRAF`.
    pub const RAF: Self = Self::RafOrServiceScriptedAnimations;
    /// `kServiceScriptedAnimations`.
    pub const SERVICE_SCRIPTED_ANIMATIONS: Self = Self::RafOrServiceScriptedAnimations;
    /// `kCSSAnimation`.
    pub const CSS_ANIMATION: Self = Self::Animation;
    /// `kStyleInvalidation`.
    pub const STYLE_INVALIDATION: Self = Self::StylePaintOrLayoutInvalidation;
    /// `kPaintInvalidation`.
    pub const PAINT_INVALIDATION: Self = Self::StylePaintOrLayoutInvalidation;
    /// `kLayoutInvalidation`.
    pub const LAYOUT_INVALIDATION: Self = Self::StylePaintOrLayoutInvalidation;
    /// `kMaxValue`, the last enumerator.
    pub const MAX_VALUE: Self = Self::DelayedTimerFired;

    fn bit(self) -> u64 {
        1u64 << (self as u32)
    }
}

// UMA can only record 1000 buckets for a histogram, and the set is used as a
// bitfield, so the number of bits must stay small.
const _: () = assert!(1 << BeginMainFrameReasons::SIZE < 1000);

/// `cc::BeginMainFrameReasons`: a set of reasons, one bit per reason.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BeginMainFrameReasons {
    reasons: u64,
}

impl BeginMainFrameReasons {
    /// The number of reasons, `kSize`.
    pub const SIZE: usize = BeginMainFrameReason::MAX_VALUE as usize + 1;

    /// The number of reasons, `size()`.
    pub const fn size() -> usize {
        Self::SIZE
    }

    /// The bits as an integer, `to_ulong()`.
    pub fn to_ulong(&self) -> u64 {
        self.reasons
    }

    /// Clears all reasons, and returns self.
    pub fn reset(&mut self) -> &mut Self {
        self.reasons = 0;
        self
    }
}

/// Implicit conversion from one reason, as the C++ constructor is.
impl From<BeginMainFrameReason> for BeginMainFrameReasons {
    fn from(reason: BeginMainFrameReason) -> Self {
        Self {
            reasons: reason.bit(),
        }
    }
}

impl BitOrAssign for BeginMainFrameReasons {
    fn bitor_assign(&mut self, other: Self) {
        self.reasons |= other.reasons;
    }
}

impl BitOr for BeginMainFrameReasons {
    type Output = Self;

    fn bitor(mut self, rhs: Self) -> Self {
        self |= rhs;
        self
    }
}

/// `cc::BeginMainFrameMetrics`: the time of each phase of a BeginMainFrame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BeginMainFrameMetrics {
    pub handle_input_events: TimeDelta,
    pub animate: TimeDelta,
    pub style_update: TimeDelta,
    pub layout_update: TimeDelta,
    pub accessibility: TimeDelta,
    pub prepaint: TimeDelta,
    pub paint: TimeDelta,
    pub composite_commit: TimeDelta,
    pub update_layers: TimeDelta,
    /// True if smoothness should be measured in TotalFrameCounter. Currently
    /// true when first contentful paint is done.
    pub should_measure_smoothness: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enumerator_values_match_the_cc_header() {
        assert_eq!(0, BeginMainFrameReason::Other as u32);
        assert_eq!(1, BeginMainFrameReason::RAF as u32);
        assert_eq!(1, BeginMainFrameReason::SERVICE_SCRIPTED_ANIMATIONS as u32);
        assert_eq!(2, BeginMainFrameReason::VideoFrameCallback as u32);
        assert_eq!(3, BeginMainFrameReason::CSS_ANIMATION as u32);
        assert_eq!(4, BeginMainFrameReason::STYLE_INVALIDATION as u32);
        assert_eq!(4, BeginMainFrameReason::PAINT_INVALIDATION as u32);
        assert_eq!(4, BeginMainFrameReason::LAYOUT_INVALIDATION as u32);
        assert_eq!(5, BeginMainFrameReason::Scroll as u32);
        assert_eq!(6, BeginMainFrameReason::Input as u32);
        assert_eq!(7, BeginMainFrameReason::MainThreadScroll as u32);
        assert_eq!(8, BeginMainFrameReason::DelayedTimerFired as u32);
        assert_eq!(8, BeginMainFrameReason::MAX_VALUE as u32);
    }

    #[test]
    fn size_is_one_more_than_the_maximum_value() {
        assert_eq!(9, BeginMainFrameReasons::size());
        assert_eq!(9, BeginMainFrameReasons::SIZE);
    }

    #[test]
    fn a_reason_sets_its_own_bit() {
        let reasons = BeginMainFrameReasons::from(BeginMainFrameReason::Input);
        assert_eq!(1 << 6, reasons.to_ulong());
        let raf = BeginMainFrameReasons::from(BeginMainFrameReason::RAF);
        assert_eq!(1 << 1, raf.to_ulong());
        let other = BeginMainFrameReasons::from(BeginMainFrameReason::Other);
        assert_eq!(1, other.to_ulong());
    }

    #[test]
    fn union_and_reset() {
        let mut reasons = BeginMainFrameReasons::default();
        assert_eq!(0, reasons.to_ulong());
        reasons |= BeginMainFrameReason::Scroll.into();
        reasons |= BeginMainFrameReason::Scroll.into();
        assert_eq!(1 << 5, reasons.to_ulong());
        let both = reasons | BeginMainFrameReason::DelayedTimerFired.into();
        assert_eq!((1 << 5) | (1 << 8), both.to_ulong());
        assert_ne!(reasons, both);
        reasons.reset();
        assert_eq!(BeginMainFrameReasons::default(), reasons);
    }

    #[test]
    fn metrics_default_to_zero_without_smoothness() {
        let metrics = BeginMainFrameMetrics::default();
        assert_eq!(TimeDelta::default(), metrics.handle_input_events);
        assert_eq!(TimeDelta::default(), metrics.update_layers);
        assert!(!metrics.should_measure_smoothness);
    }
}
