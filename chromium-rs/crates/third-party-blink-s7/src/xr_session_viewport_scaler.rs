// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/modules/xr/xr_session_viewport_scaler.h`
//! and `.cc`.
//!
//! The scaler moves the viewport scale between `kMinScale` and `kMaxScale` in
//! steps of `kScaleStep`, from a smoothed measure of the rendering load.

/// Minimum and maximum viewport scale factors. The minimum is clamped again by
/// `kMinViewportScale` in `xr_view.cc`, which is not in this slice.
const MIN_SCALE: f32 = 0.25;
const MAX_SCALE: f32 = 1.0;

/// With this scale step, the resulting scales include powers of 1/2:
/// [1, 0.841, 0.707, 0.595, 0.5, 0.420, 0.354, 0.297, 0.25]
const SCALE_STEP: f32 = 0.840_896_4; // sqrt(sqrt(1/2))

/// Thresholds for high and low load values to trigger a scale change.
const LOAD_HIGH: f32 = 1.25;
const LOAD_LOW: f32 = 0.9;

/// Maximum change allowed for a single update. Helps avoid glitches for
/// outliers.
const MAX_CHANGE: f32 = 0.5;

/// Load average decay value, smaller values are smoother but react slower.
/// Higher values react quicker but may oscillate. Must be between 0 and 1.
const LOAD_DECAY: f32 = 0.3;

/// A power of two used to round the floating point value to a certain number
/// of significant bits. This makes scale values equal the powers of 2 exactly
/// (1, 0.5, 0.25), so that rounding errors do not turn 1.0 into 0.99999 after
/// several steps up and down.
const ROUND: f32 = 65536.0;

/// `std::clamp(v, lo, hi)`: `v < lo ? lo : hi < v ? hi : v`. Unlike
/// `f32::clamp`, this never panics, and a NaN `v` is returned as it is.
fn clamp_cpp(v: f32, lo: f32, hi: f32) -> f32 {
    if v < lo {
        lo
    } else if hi < v {
        hi
    } else {
        v
    }
}

/// `XRSessionViewportScaler`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct XrSessionViewportScaler {
    gpu_load: f32,
    scale: f32,
}

impl Default for XrSessionViewportScaler {
    /// `XRSessionViewportScaler()`: the load is reset, and the scale is 1.
    fn default() -> Self {
        let mut scaler = Self {
            gpu_load: 1.0,
            scale: 1.0,
        };
        scaler.reset_load();
        scaler
    }
}

impl XrSessionViewportScaler {
    /// `XRSessionViewportScaler()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `UpdateRenderingTimeRatio(float)`: moves the smoothed load towards
    /// `new_value`, then changes the scale if the load is out of the thresholds.
    /// A change of the scale resets the load.
    pub fn update_rendering_time_ratio(&mut self, new_value: f32) {
        self.gpu_load += clamp_cpp(
            LOAD_DECAY * (new_value - self.gpu_load),
            -MAX_CHANGE,
            MAX_CHANGE,
        );
        let old_scale = self.scale;
        if self.gpu_load > LOAD_HIGH && self.scale > MIN_SCALE {
            self.scale *= SCALE_STEP;
            self.scale = (self.scale * ROUND).round() / ROUND;
        } else if self.gpu_load < LOAD_LOW && self.scale < MAX_SCALE {
            self.scale /= SCALE_STEP;
            self.scale = (self.scale * ROUND).round() / ROUND;
        }
        self.scale = clamp_cpp(self.scale, MIN_SCALE, MAX_SCALE);
        if self.scale != old_scale {
            self.reset_load();
        }
    }

    /// `Scale()`: the current viewport scale.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// `ResetLoad()`: the load goes back to the middle of the thresholds.
    pub fn reset_load(&mut self) {
        self.gpu_load = (LOAD_HIGH + LOAD_LOW) / 2.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_at_full_scale_with_middle_load() {
        let scaler = XrSessionViewportScaler::new();
        assert_eq!(scaler.scale(), 1.0);
        assert_eq!(scaler.gpu_load, (LOAD_HIGH + LOAD_LOW) / 2.0);
    }

    #[test]
    fn high_load_lowers_scale_to_a_power_of_two_step() {
        let mut scaler = XrSessionViewportScaler::new();
        // The load moves by at most MAX_CHANGE per update, so a high value
        // pushes it above LOAD_HIGH in one step.
        scaler.update_rendering_time_ratio(10.0);
        assert!(scaler.scale() < 1.0);
        assert!(scaler.scale() >= MIN_SCALE);
    }

    #[test]
    fn scale_never_goes_below_minimum() {
        let mut scaler = XrSessionViewportScaler::new();
        for _ in 0..100 {
            scaler.update_rendering_time_ratio(100.0);
        }
        assert_eq!(scaler.scale(), MIN_SCALE);
    }

    #[test]
    fn scale_returns_to_full_and_is_exact_power_of_two() {
        let mut scaler = XrSessionViewportScaler::new();
        for _ in 0..100 {
            scaler.update_rendering_time_ratio(100.0);
        }
        for _ in 0..100 {
            scaler.update_rendering_time_ratio(0.0);
        }
        assert_eq!(scaler.scale(), MAX_SCALE);
    }

    #[test]
    fn low_load_never_raises_scale_above_maximum() {
        let mut scaler = XrSessionViewportScaler::new();
        for _ in 0..10 {
            scaler.update_rendering_time_ratio(0.0);
        }
        assert_eq!(scaler.scale(), MAX_SCALE);
    }

    #[test]
    fn reset_load_restores_middle_value() {
        let mut scaler = XrSessionViewportScaler::new();
        scaler.update_rendering_time_ratio(50.0);
        scaler.reset_load();
        assert_eq!(scaler.gpu_load, (LOAD_HIGH + LOAD_LOW) / 2.0);
    }
}
