// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/accessibility/ui/layer_animation_info.{h,cc}`.

use chromium_base::time::{TimeDelta, TimeTicks};

/// The state of the fade in and fade out of a layer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LayerAnimationInfo {
    pub start_time: TimeTicks,
    pub change_time: TimeTicks,
    pub fade_in_time: TimeDelta,
    pub fade_out_time: TimeDelta,
    pub opacity: f32,
    pub smooth: bool,
}

/// Sets the opacity of `animation_info` for `timestamp`.
pub fn compute_opacity(animation_info: &mut LayerAnimationInfo, mut timestamp: TimeTicks) {
    // The first 1 or 2 animation frames can be for a timestamp before the
    // mouse movement was received, so those are treated as a delta of zero.
    if timestamp < animation_info.start_time {
        timestamp = animation_info.start_time;
    }

    let start_delta = timestamp - animation_info.start_time;
    let change_delta = timestamp - animation_info.change_time;
    let fade_in_time = animation_info.fade_in_time;
    let fade_out_time = animation_info.fade_out_time;

    if change_delta > fade_in_time + fade_out_time {
        animation_info.opacity = 0.0;
        return;
    }

    let opacity: f64 = if start_delta < fade_in_time {
        micros_ratio(start_delta, fade_in_time)
    } else {
        1.0 - micros_ratio(change_delta, fade_in_time + fade_out_time)
    };

    // The layer rejects an opacity outside 0 to 1, so the value is clamped.
    animation_info.opacity = (opacity as f32).clamp(0.0, 1.0);
}

/// `base::TimeDelta / base::TimeDelta`, which is a double.
fn micros_ratio(numerator: TimeDelta, denominator: TimeDelta) -> f64 {
    numerator.in_micros() as f64 / denominator.in_micros() as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ticks(ms: i64) -> TimeTicks {
        TimeTicks::from_origin(TimeDelta::from_millis(ms))
    }

    #[test]
    fn fades_in_then_out() {
        let mut info = LayerAnimationInfo {
            start_time: ticks(1000),
            change_time: ticks(1000),
            fade_in_time: TimeDelta::from_millis(100),
            fade_out_time: TimeDelta::from_millis(100),
            opacity: 0.0,
            smooth: false,
        };
        // Before the start, the delta is zero.
        compute_opacity(&mut info, ticks(900));
        assert_eq!(info.opacity, 0.0);
        // Halfway through the fade in.
        compute_opacity(&mut info, ticks(1050));
        assert!((info.opacity - 0.5).abs() < 1e-6);
        // Past the fade in, the opacity falls with the change delta.
        compute_opacity(&mut info, ticks(1150));
        assert!((info.opacity - 0.25).abs() < 1e-6);
        // After fade in plus fade out, the layer is transparent.
        compute_opacity(&mut info, ticks(1300));
        assert_eq!(info.opacity, 0.0);
    }
}
