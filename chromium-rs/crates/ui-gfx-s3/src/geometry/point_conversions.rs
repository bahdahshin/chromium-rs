// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/point_conversions.cc`, the definitions of the
//! functions that `point_conversions.h` declares.
//!
//! `ui-gfx-s1` has the same three functions, because its scaling functions
//! need them. This crate has its own copies, because this file is part of this
//! slice. Float to integer conversion saturates, and NaN becomes 0, as
//! `base::ClampFloor`, `ClampCeil` and `ClampRound` do.

use ui_gfx_s1::geometry::{Point, PointF};

/// `gfx::ToFlooredPoint`: rounds each coordinate down.
pub fn to_floored_point(point: PointF) -> Point {
    Point::new(point.x().floor() as i32, point.y().floor() as i32)
}

/// `gfx::ToCeiledPoint`: rounds each coordinate up.
pub fn to_ceiled_point(point: PointF) -> Point {
    Point::new(point.x().ceil() as i32, point.y().ceil() as i32)
}

/// `gfx::ToRoundedPoint`: rounds each coordinate to the nearest integer, and
/// halves away from zero.
pub fn to_rounded_point(point: PointF) -> Point {
    Point::new(point.x().round() as i32, point.y().round() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floors_ceils_and_rounds_each_coordinate() {
        let p = PointF::new(1.5, -1.5);
        assert_eq!(to_floored_point(p), Point::new(1, -2));
        assert_eq!(to_ceiled_point(p), Point::new(2, -1));
        assert_eq!(to_rounded_point(p), Point::new(2, -2));
    }

    #[test]
    fn nan_becomes_zero_and_huge_values_saturate() {
        let p = PointF::new(f32::NAN, f32::INFINITY);
        assert_eq!(to_floored_point(p), Point::new(0, i32::MAX));
        assert_eq!(to_ceiled_point(p), Point::new(0, i32::MAX));
        assert_eq!(to_rounded_point(p), Point::new(0, i32::MAX));
    }
}
