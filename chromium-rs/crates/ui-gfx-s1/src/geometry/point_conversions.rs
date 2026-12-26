// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Conversions from floating point points to integer points.
//!
//! The C++ definitions are in point_conversions.cc, which is not part of the
//! slice that this crate ports. They are written here because the point
//! scaling functions need them. Float to integer conversion saturates, and
//! NaN becomes 0, as `base::ClampFloor`, `ClampCeil` and `ClampRound` do.

use crate::geometry::point::Point;
use crate::geometry::point_f::PointF;

/// Rounds each coordinate down.
pub fn to_floored_point(point: PointF) -> Point {
    Point::new(point.x().floor() as i32, point.y().floor() as i32)
}

/// Rounds each coordinate up.
pub fn to_ceiled_point(point: PointF) -> Point {
    Point::new(point.x().ceil() as i32, point.y().ceil() as i32)
}

/// Rounds each coordinate to the nearest integer, halves away from zero.
pub fn to_rounded_point(point: PointF) -> Point {
    Point::new(point.x().round() as i32, point.y().round() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_to_nearest_point() {
        assert_eq!(Point::new(0, 0), to_rounded_point(PointF::new(0.0, 0.0)));
        assert_eq!(
            Point::new(0, 0),
            to_rounded_point(PointF::new(0.0001, 0.0001))
        );
        assert_eq!(
            Point::new(0, 0),
            to_rounded_point(PointF::new(0.4999, 0.4999))
        );
        assert_eq!(Point::new(1, 1), to_rounded_point(PointF::new(0.5, 0.5)));
        assert_eq!(
            Point::new(1, 1),
            to_rounded_point(PointF::new(0.9999, 0.9999))
        );
        assert_eq!(
            Point::new(10, 10),
            to_rounded_point(PointF::new(10.0, 10.0))
        );
        assert_eq!(
            Point::new(10, 10),
            to_rounded_point(PointF::new(10.0001, 10.0001))
        );
        assert_eq!(
            Point::new(10, 10),
            to_rounded_point(PointF::new(10.4999, 10.4999))
        );
        assert_eq!(
            Point::new(11, 11),
            to_rounded_point(PointF::new(10.5, 10.5))
        );
        assert_eq!(
            Point::new(11, 11),
            to_rounded_point(PointF::new(10.9999, 10.9999))
        );
        assert_eq!(
            Point::new(-10, -10),
            to_rounded_point(PointF::new(-10.0, -10.0))
        );
        assert_eq!(
            Point::new(-10, -10),
            to_rounded_point(PointF::new(-10.0001, -10.0001))
        );
        assert_eq!(
            Point::new(-10, -10),
            to_rounded_point(PointF::new(-10.4999, -10.4999))
        );
        assert_eq!(
            Point::new(-11, -11),
            to_rounded_point(PointF::new(-10.5, -10.5))
        );
        assert_eq!(
            Point::new(-11, -11),
            to_rounded_point(PointF::new(-10.9999, -10.9999))
        );
    }

    #[test]
    fn floored_and_ceiled_points() {
        assert_eq!(Point::new(0, 0), to_floored_point(PointF::new(0.9999, 0.5)));
        assert_eq!(
            Point::new(-1, 10),
            to_floored_point(PointF::new(-0.5, 10.5))
        );
        assert_eq!(Point::new(1, 1), to_ceiled_point(PointF::new(0.0001, 0.5)));
        assert_eq!(
            Point::new(11, 11),
            to_ceiled_point(PointF::new(10.0001, 10.9999))
        );
        // NaN becomes 0 and out of range values saturate.
        assert_eq!(
            Point::new(0, i32::MAX),
            to_ceiled_point(PointF::new(f32::NAN, f32::MAX))
        );
    }
}
