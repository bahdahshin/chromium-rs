// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/clamp_float_geometry.h`.
//!
//! The C++ `ClampFloatGeometry` is a template over `float` and `double`. Here
//! the input is taken as `f64`: an `f32` converts to `f64` without changing its
//! value, so the comparisons give the same results.

/// `gfx::FloatGeometrySaturationHandler`: the values that a float geometry
/// value saturates to.
pub struct FloatGeometrySaturationHandler;

impl FloatGeometrySaturationHandler {
    /// NaN becomes zero.
    pub const fn nan() -> f32 {
        0.0
    }

    /// Values above `max` saturate to `max`.
    pub const fn overflow() -> f32 {
        Self::max()
    }

    /// Values below `lowest` saturate to `lowest`.
    pub const fn underflow() -> f32 {
        Self::lowest()
    }

    /// `f32::MAX / 1e6`. The C++ divides in double precision and then rounds
    /// to float, so the same is done here.
    pub const fn max() -> f32 {
        ((f32::MAX as f64) / 1e6) as f32
    }

    /// `f32::MIN / 1e6`, rounded to float as in [`Self::max`].
    pub const fn lowest() -> f32 {
        ((f32::MIN as f64) / 1e6) as f32
    }
}

/// `gfx::ClampFloatGeometry`: clamps `value` to the range from
/// `lowest() / 1e6` to `max() / 1e6`. NaN becomes 0. This avoids NaN and
/// infinity values, which would spread through later scaling and offsets.
pub fn clamp_float_geometry<T: Into<f64>>(value: T) -> f32 {
    let value: f64 = value.into();
    if value.is_nan() {
        return FloatGeometrySaturationHandler::nan();
    }
    if value > f64::from(FloatGeometrySaturationHandler::max()) {
        return FloatGeometrySaturationHandler::overflow();
    }
    if value < f64::from(FloatGeometrySaturationHandler::lowest()) {
        return FloatGeometrySaturationHandler::underflow();
    }
    value as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_in_range_are_unchanged() {
        assert_eq!(clamp_float_geometry(1.5f32), 1.5);
        assert_eq!(clamp_float_geometry(-2.25f64), -2.25);
    }

    #[test]
    fn nan_becomes_zero() {
        assert_eq!(clamp_float_geometry(f32::NAN), 0.0);
        assert_eq!(clamp_float_geometry(f64::NAN), 0.0);
    }

    #[test]
    fn infinities_saturate() {
        assert_eq!(
            clamp_float_geometry(f64::INFINITY),
            FloatGeometrySaturationHandler::max()
        );
        assert_eq!(
            clamp_float_geometry(f64::NEG_INFINITY),
            FloatGeometrySaturationHandler::lowest()
        );
        assert_eq!(
            clamp_float_geometry(f32::MAX),
            FloatGeometrySaturationHandler::max()
        );
    }

    #[test]
    fn limits_are_a_millionth_of_the_float_range() {
        let max = FloatGeometrySaturationHandler::max();
        assert!(max > 3.0e32 && max < 3.5e32, "{max}");
        assert_eq!(FloatGeometrySaturationHandler::lowest(), -max);
    }
}
