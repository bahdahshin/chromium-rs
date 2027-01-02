// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/accessibility/switch_access/point_scan_layer_animation_info.{h,cc}`.

use chromium_base::time::{TimeDelta, TimeTicks};

const LINGER_DELAY: TimeDelta = TimeDelta::from_millis(250);

/// The state of the point scan layer animation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointScanLayerAnimationInfo {
    pub start_time: TimeTicks,
    pub change_time: TimeTicks,
    pub linger_until: TimeTicks,
    pub offset: f32,
    pub offset_bound: f32,
    pub offset_start: f32,
    pub animation_rate: f32,
}

impl PointScanLayerAnimationInfo {
    /// Resets the times and offsets. The animation rate is kept, as in C++.
    pub fn clear(&mut self) {
        self.start_time = TimeTicks::default();
        self.change_time = TimeTicks::default();
        self.linger_until = TimeTicks::default();
        self.offset = 0.0;
        self.offset_bound = 0.0;
        self.offset_start = 0.0;
    }
}

/// Moves the offset of `animation_info` to `timestamp`, and reverses the
/// direction at each bound, after a linger.
pub fn compute_offset(animation_info: &mut PointScanLayerAnimationInfo, mut timestamp: TimeTicks) {
    if timestamp < animation_info.start_time {
        timestamp = animation_info.start_time;
    }

    if timestamp < animation_info.linger_until {
        return;
    }

    let change_from_time = animation_info.linger_until.max(animation_info.start_time);
    let mut change_delta = (timestamp - change_from_time).in_secs_f64() as f32;
    if change_from_time.is_null() {
        change_delta = 0.0;
    }

    let offset_delta = animation_info.offset_bound * (change_delta / animation_info.animation_rate);
    animation_info.offset += offset_delta;

    if animation_info.offset > animation_info.offset_bound {
        animation_info.offset = animation_info.offset_bound;
        animation_info.animation_rate *= -1.0;
        animation_info.linger_until = timestamp + LINGER_DELAY;
    } else if animation_info.offset < animation_info.offset_start {
        animation_info.offset = animation_info.offset_start;
        animation_info.animation_rate *= -1.0;
        animation_info.linger_until = timestamp + LINGER_DELAY;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ticks(ms: i64) -> TimeTicks {
        TimeTicks::from_origin(TimeDelta::from_millis(ms))
    }

    #[test]
    fn clear_resets_times_and_offsets_but_not_rate() {
        let mut info = PointScanLayerAnimationInfo {
            start_time: ticks(5),
            change_time: ticks(6),
            linger_until: ticks(7),
            offset: 1.0,
            offset_bound: 2.0,
            offset_start: 3.0,
            animation_rate: 4.0,
        };
        info.clear();
        assert_eq!(info.start_time, TimeTicks::default());
        assert_eq!(info.offset, 0.0);
        assert_eq!(info.offset_bound, 0.0);
        assert_eq!(info.offset_start, 0.0);
        assert_eq!(info.animation_rate, 4.0);
    }

    #[test]
    fn offset_moves_and_reverses_at_the_bound() {
        let mut info = PointScanLayerAnimationInfo {
            start_time: ticks(1000),
            change_time: ticks(0),
            linger_until: TimeTicks::default(),
            offset: 0.0,
            offset_bound: 10.0,
            offset_start: 0.0,
            animation_rate: 10.0,
        };
        // Before the start time, the offset does not move.
        compute_offset(&mut info, ticks(500));
        assert_eq!(info.offset, 0.0);
        // The change starts at the start time. One second moves the offset by
        // 1 (bound / rate * seconds), so 11 seconds pass the bound.
        compute_offset(&mut info, ticks(2000));
        assert_eq!(info.offset, 1.0);
        compute_offset(&mut info, ticks(12000));
        assert_eq!(info.offset, 10.0);
        assert_eq!(info.animation_rate, -10.0);
        assert_eq!(info.linger_until, ticks(12250));
        // During the linger, nothing moves.
        compute_offset(&mut info, ticks(12100));
        assert_eq!(info.offset, 10.0);
    }
}
