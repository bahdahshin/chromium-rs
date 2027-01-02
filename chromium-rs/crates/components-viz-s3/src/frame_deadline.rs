// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/viz/common/quads/frame_deadline.{h,cc}`.

use chromium_base::time::{TimeDelta, TimeTicks};
use components_viz_s2::begin_frame_args::BeginFrameArgs;
use std::fmt;

/// `viz::FrameDeadline`: when a CompositorFrame may activate. The deadline is
/// stored as its three parts, so that a system default can be applied later
/// by [`FrameDeadline::to_wall_time`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameDeadline {
    frame_start_time: TimeTicks,
    deadline_in_frames: u32,
    frame_interval: TimeDelta,
    use_default_lower_bound_deadline: bool,
}

impl Default for FrameDeadline {
    fn default() -> Self {
        Self {
            frame_start_time: TimeTicks::default(),
            deadline_in_frames: 0,
            frame_interval: BeginFrameArgs::default_interval(),
            use_default_lower_bound_deadline: true,
        }
    }
}

impl FrameDeadline {
    /// `FrameDeadline::MakeZero`.
    pub fn make_zero() -> Self {
        Self::new(TimeTicks::default(), 0, TimeDelta::default(), false)
    }

    pub const fn new(
        frame_start_time: TimeTicks,
        deadline_in_frames: u32,
        frame_interval: TimeDelta,
        use_default_lower_bound_deadline: bool,
    ) -> Self {
        Self {
            frame_start_time,
            deadline_in_frames,
            frame_interval,
            use_default_lower_bound_deadline,
        }
    }

    /// `ToWallTime`: converts the deadline with an optional system default
    /// deadline in frames. Without a default, the lower bound is `u32::MAX`.
    pub fn to_wall_time(&self, default_deadline_in_frames: Option<u32>) -> TimeTicks {
        let mut deadline_in_frames = self.deadline_in_frames;
        if self.use_default_lower_bound_deadline {
            deadline_in_frames =
                deadline_in_frames.max(default_deadline_in_frames.unwrap_or(u32::MAX));
        }
        self.frame_start_time + self.frame_interval.mul(i64::from(deadline_in_frames))
    }

    pub const fn frame_start_time(&self) -> TimeTicks {
        self.frame_start_time
    }

    pub const fn deadline_in_frames(&self) -> u32 {
        self.deadline_in_frames
    }

    pub const fn frame_interval(&self) -> TimeDelta {
        self.frame_interval
    }

    pub const fn use_default_lower_bound_deadline(&self) -> bool {
        self.use_default_lower_bound_deadline
    }

    /// `IsZero`.
    pub fn is_zero(&self) -> bool {
        self.deadline_in_frames == 0 && !self.use_default_lower_bound_deadline
    }

    /// `FrameDeadline::ToString`. The start time and the interval are in
    /// whole milliseconds.
    pub fn to_string_plain(&self) -> String {
        let start_time_delta = self.frame_start_time - TimeTicks::default();
        let deadline = if self.use_default_lower_bound_deadline {
            "unresolved".to_string()
        } else {
            self.deadline_in_frames.to_string()
        };
        format!(
            "FrameDeadline(start time: {} ms, deadline in frames: {}, frame interval: {} ms)",
            start_time_delta.in_millis(),
            deadline,
            self.frame_interval.in_millis()
        )
    }
}

impl fmt::Display for FrameDeadline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_string_plain())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_uses_lower_bound_and_is_not_zero() {
        let deadline = FrameDeadline::default();
        assert!(deadline.use_default_lower_bound_deadline());
        assert_eq!(
            deadline.frame_interval(),
            BeginFrameArgs::default_interval()
        );
        assert!(!deadline.is_zero());
    }

    #[test]
    fn make_zero_is_zero() {
        assert!(FrameDeadline::make_zero().is_zero());
    }

    #[test]
    fn to_wall_time_uses_larger_of_deadline_and_default() {
        let start = TimeTicks::default() + TimeDelta::from_millis(100);
        let interval = TimeDelta::from_millis(10);
        let deadline = FrameDeadline::new(start, 2, interval, true);
        assert_eq!(
            deadline.to_wall_time(Some(5)),
            start + TimeDelta::from_millis(50)
        );
        assert_eq!(
            deadline.to_wall_time(Some(1)),
            start + TimeDelta::from_millis(20)
        );
        let fixed = FrameDeadline::new(start, 2, interval, false);
        assert_eq!(
            fixed.to_wall_time(Some(5)),
            start + TimeDelta::from_millis(20)
        );
    }

    #[test]
    fn to_string_shows_unresolved_for_lower_bound() {
        let start = TimeTicks::default() + TimeDelta::from_millis(7);
        let deadline = FrameDeadline::new(start, 3, TimeDelta::from_millis(16), true);
        assert_eq!(
            deadline.to_string_plain(),
            "FrameDeadline(start time: 7 ms, deadline in frames: unresolved, frame interval: 16 ms)"
        );
        let resolved = FrameDeadline::new(start, 3, TimeDelta::from_millis(16), false);
        assert_eq!(
            resolved.to_string_plain(),
            "FrameDeadline(start time: 7 ms, deadline in frames: 3, frame interval: 16 ms)"
        );
    }
}
