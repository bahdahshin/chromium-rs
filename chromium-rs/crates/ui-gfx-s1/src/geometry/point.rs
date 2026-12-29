// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! An integer point with an x and a y coordinate.

use std::cmp::Ordering;
use std::fmt;
use std::ops::{Add, AddAssign, Sub, SubAssign};

use crate::geometry::point_conversions::{to_ceiled_point, to_floored_point, to_rounded_point};
use crate::geometry::point_f::scale_point;
use crate::geometry::point_f::PointF;
use crate::geometry::vector2d::Vector2d;

/// A point with integer coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Point {
    x_: i32,
    y_: i32,
}

impl Point {
    pub fn new(x: i32, y: i32) -> Self {
        Self { x_: x, y_: y }
    }

    pub fn x(&self) -> i32 {
        self.x_
    }

    pub fn y(&self) -> i32 {
        self.y_
    }

    pub fn set_x(&mut self, x: i32) {
        self.x_ = x;
    }

    pub fn set_y(&mut self, y: i32) {
        self.y_ = y;
    }

    pub fn set_point(&mut self, x: i32, y: i32) {
        self.x_ = x;
        self.y_ = y;
    }

    /// Moves the point by the given deltas. Saturates like `base::ClampAdd`.
    pub fn offset(&mut self, delta_x: i32, delta_y: i32) {
        self.x_ = self.x_.saturating_add(delta_x);
        self.y_ = self.y_.saturating_add(delta_y);
    }

    pub fn set_to_min(&mut self, other: &Self) {
        self.x_ = self.x_.min(other.x_);
        self.y_ = self.y_.min(other.y_);
    }

    pub fn set_to_max(&mut self, other: &Self) {
        self.x_ = self.x_.max(other.x_);
        self.y_ = self.y_.max(other.y_);
    }

    pub fn is_origin(&self) -> bool {
        self.x_ == 0 && self.y_ == 0
    }

    pub fn offset_from_origin(&self) -> Vector2d {
        Vector2d::new(self.x_, self.y_)
    }

    pub fn transpose(&mut self) {
        std::mem::swap(&mut self.x_, &mut self.y_);
    }
}

impl PartialOrd for Point {
    /// A point is less than another if its y is smaller, or if the y values
    /// are equal and its x is smaller.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Point {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.y_, self.x_).cmp(&(other.y_, other.x_))
    }
}

impl fmt::Display for Point {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{},{}", self.x_, self.y_)
    }
}

impl AddAssign<Vector2d> for Point {
    fn add_assign(&mut self, vector: Vector2d) {
        self.x_ = self.x_.saturating_add(vector.x());
        self.y_ = self.y_.saturating_add(vector.y());
    }
}

impl SubAssign<Vector2d> for Point {
    fn sub_assign(&mut self, vector: Vector2d) {
        self.x_ = self.x_.saturating_sub(vector.x());
        self.y_ = self.y_.saturating_sub(vector.y());
    }
}

impl Add<Vector2d> for Point {
    type Output = Self;

    fn add(mut self, rhs: Vector2d) -> Self {
        self += rhs;
        self
    }
}

impl Sub<Vector2d> for Point {
    type Output = Self;

    fn sub(mut self, rhs: Vector2d) -> Self {
        self -= rhs;
        self
    }
}

impl Sub for Point {
    type Output = Vector2d;

    fn sub(self, rhs: Self) -> Vector2d {
        Vector2d::new(
            self.x_.saturating_sub(rhs.x_),
            self.y_.saturating_sub(rhs.y_),
        )
    }
}

pub fn point_at_offset_from_origin(offset_from_origin: Vector2d) -> Point {
    Point::new(offset_from_origin.x(), offset_from_origin.y())
}

pub fn transpose_point(p: Point) -> Point {
    Point::new(p.y(), p.x())
}

/// Scales `point` by separate x and y factors, then rounds up to integers.
pub fn scale_to_ceiled_point(point: Point, x_scale: f32, y_scale: f32) -> Point {
    if x_scale == 1.0 && y_scale == 1.0 {
        return point;
    }
    to_ceiled_point(scale_point(PointF::from(point), x_scale, y_scale))
}

/// Scales `point` by one factor, then rounds up to integers.
pub fn scale_to_ceiled_point_uniform(point: Point, scale: f32) -> Point {
    if scale == 1.0 {
        return point;
    }
    to_ceiled_point(scale_point(PointF::from(point), scale, scale))
}

/// Scales `point` by separate x and y factors, then rounds down to integers.
pub fn scale_to_floored_point(point: Point, x_scale: f32, y_scale: f32) -> Point {
    if x_scale == 1.0 && y_scale == 1.0 {
        return point;
    }
    to_floored_point(scale_point(PointF::from(point), x_scale, y_scale))
}

/// Scales `point` by one factor, then rounds down to integers.
pub fn scale_to_floored_point_uniform(point: Point, scale: f32) -> Point {
    if scale == 1.0 {
        return point;
    }
    to_floored_point(scale_point(PointF::from(point), scale, scale))
}

/// Scales `point` by separate x and y factors, then rounds to the nearest
/// integers.
pub fn scale_to_rounded_point(point: Point, x_scale: f32, y_scale: f32) -> Point {
    if x_scale == 1.0 && y_scale == 1.0 {
        return point;
    }
    to_rounded_point(scale_point(PointF::from(point), x_scale, y_scale))
}

/// Scales `point` by one factor, then rounds to the nearest integers.
pub fn scale_to_rounded_point_uniform(point: Point, scale: f32) -> Point {
    if scale == 1.0 {
        return point;
    }
    to_rounded_point(scale_point(PointF::from(point), scale, scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_origin() {
        assert!(!Point::new(1, 0).is_origin());
        assert!(!Point::new(0, 1).is_origin());
        assert!(!Point::new(1, 2).is_origin());
        assert!(!Point::new(-1, 0).is_origin());
        assert!(!Point::new(0, -1).is_origin());
        assert!(!Point::new(-1, -2).is_origin());
        assert!(Point::new(0, 0).is_origin());
    }

    #[test]
    fn vector_arithmetic() {
        let a = Point::new(1, 5);
        let v1 = Vector2d::new(3, -3);
        let v2 = Vector2d::new(-8, 1);
        let tests = [
            (Point::new(4, 2), a + v1),
            (Point::new(-2, 8), a - v1),
            (a, a - v1 + v1),
            (a, a + v1 - v1),
            (a, a + Vector2d::default()),
            (Point::new(12, 1), a + v1 - v2),
            (Point::new(-10, 9), a - v1 + v2),
        ];
        for (expected, actual) in tests {
            assert_eq!(expected, actual);
        }
    }

    #[test]
    fn offset_from_point() {
        let a = Point::new(1, 5);
        let b = Point::new(-20, 8);
        assert_eq!(Vector2d::new(-20 - 1, 8 - 5), b - a);
    }

    #[test]
    fn set_to_min_max() {
        let mut a = Point::new(3, 5);
        assert_eq!(Point::new(3, 5), a);
        a.set_to_max(&Point::new(2, 4));
        assert_eq!(Point::new(3, 5), a);
        a.set_to_max(&Point::new(3, 5));
        assert_eq!(Point::new(3, 5), a);
        a.set_to_max(&Point::new(4, 2));
        assert_eq!(Point::new(4, 5), a);
        a.set_to_max(&Point::new(8, 10));
        assert_eq!(Point::new(8, 10), a);
        a.set_to_min(&Point::new(9, 11));
        assert_eq!(Point::new(8, 10), a);
        a.set_to_min(&Point::new(8, 10));
        assert_eq!(Point::new(8, 10), a);
        a.set_to_min(&Point::new(11, 9));
        assert_eq!(Point::new(8, 9), a);
        a.set_to_min(&Point::new(7, 11));
        assert_eq!(Point::new(7, 9), a);
        a.set_to_min(&Point::new(3, 5));
        assert_eq!(Point::new(3, 5), a);
    }

    #[test]
    fn offset() {
        let mut test = Point::new(3, 4);
        test.offset(5, -8);
        assert_eq!(test, Point::new(8, -4));
    }

    #[test]
    fn vector_math() {
        let mut test = Point::new(3, 4);
        test += Vector2d::new(5, -8);
        assert_eq!(test, Point::new(8, -4));
        let mut test2 = Point::new(3, 4);
        test2 -= Vector2d::new(5, -8);
        assert_eq!(test2, Point::new(-2, 12));
    }

    #[test]
    fn integer_overflow() {
        let int_max = i32::MAX;
        let int_min = i32::MIN;
        let max_point = Point::new(int_max, int_max);
        let min_point = Point::new(int_min, int_min);
        let mut test = Point::default();
        test.offset(int_max, int_max);
        assert_eq!(test, max_point);
        test = Point::default();
        test.offset(int_min, int_min);
        assert_eq!(test, min_point);
        test = Point::new(10, 20);
        test.offset(int_max, int_max);
        assert_eq!(test, max_point);
        test = Point::new(-10, -20);
        test.offset(int_min, int_min);
        assert_eq!(test, min_point);
        test = Point::default();
        test += Vector2d::new(int_max, int_max);
        assert_eq!(test, max_point);
        test = Point::default();
        test += Vector2d::new(int_min, int_min);
        assert_eq!(test, min_point);
        test = Point::new(10, 20);
        test += Vector2d::new(int_max, int_max);
        assert_eq!(test, max_point);
        test = Point::new(-10, -20);
        test += Vector2d::new(int_min, int_min);
        assert_eq!(test, min_point);
        test = Point::default();
        test -= Vector2d::new(int_max, int_max);
        assert_eq!(test, Point::new(-int_max, -int_max));
        test = Point::default();
        test -= Vector2d::new(int_min, int_min);
        assert_eq!(test, max_point);
        test = Point::new(10, 20);
        test -= Vector2d::new(int_min, int_min);
        assert_eq!(test, max_point);
        test = Point::new(-10, -20);
        test -= Vector2d::new(int_max, int_max);
        assert_eq!(test, min_point);
    }

    #[test]
    fn transpose() {
        let mut p = Point::new(1, -2);
        assert_eq!(Point::new(-2, 1), transpose_point(p));
        p.transpose();
        assert_eq!(Point::new(-2, 1), p);
    }

    #[test]
    fn scale_to_point_helpers() {
        assert_eq!(
            Point::new(3, 4),
            scale_to_ceiled_point_uniform(Point::new(3, 4), 1.0)
        );
        assert_eq!(
            Point::new(3, 6),
            scale_to_ceiled_point(Point::new(2, 4), 1.5, 1.5)
        );
        assert_eq!(
            Point::new(1, 2),
            scale_to_floored_point(Point::new(2, 4), 0.6, 0.5)
        );
        assert_eq!(
            Point::new(-3, 3),
            scale_to_rounded_point(Point::new(-3, 3), 1.0, 1.0)
        );
        assert_eq!(
            Point::new(2, 2),
            scale_to_rounded_point_uniform(Point::new(3, 3), 0.5)
        );
    }

    #[test]
    fn ordering_is_by_y_then_x() {
        assert!(Point::new(5, 1) < Point::new(0, 2));
        assert!(Point::new(1, 2) < Point::new(2, 2));
        assert!(!(Point::new(2, 2) < Point::new(1, 2)));
    }
}
