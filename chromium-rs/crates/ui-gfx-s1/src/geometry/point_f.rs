// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A floating point point with an x and a y coordinate.

use std::cmp::Ordering;
use std::ops::{Add, AddAssign, Sub, SubAssign};

use crate::geometry::point::Point;
use crate::geometry::vector2d_f::Vector2dF;

/// A point with floating point coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointF {
    x_: f32,
    y_: f32,
}

impl PointF {
    pub fn new(x: f32, y: f32) -> Self {
        Self { x_: x, y_: y }
    }

    pub fn x(&self) -> f32 {
        self.x_
    }

    pub fn y(&self) -> f32 {
        self.y_
    }

    pub fn set_x(&mut self, x: f32) {
        self.x_ = x;
    }

    pub fn set_y(&mut self, y: f32) {
        self.y_ = y;
    }

    pub fn set_point(&mut self, x: f32, y: f32) {
        self.x_ = x;
        self.y_ = y;
    }

    pub fn offset(&mut self, delta_x: f32, delta_y: f32) {
        self.x_ += delta_x;
        self.y_ += delta_y;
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
        self.x_ == 0.0 && self.y_ == 0.0
    }

    pub fn offset_from_origin(&self) -> Vector2dF {
        Vector2dF::new(self.x_, self.y_)
    }

    /// Scales both coordinates by `scale`.
    pub fn scale(&mut self, scale: f32) {
        self.scale_xy(scale, scale);
    }

    /// Scales the x and y coordinates by `x_scale` and `y_scale`.
    pub fn scale_xy(&mut self, x_scale: f32, y_scale: f32) {
        self.set_point(self.x() * x_scale, self.y() * y_scale);
    }

    /// Divides both coordinates by `inv_scale`.
    pub fn inv_scale(&mut self, inv_scale: f32) {
        self.inv_scale_xy(inv_scale, inv_scale);
    }

    /// Divides each coordinate by its own scale factor.
    pub fn inv_scale_xy(&mut self, inv_x_scale: f32, inv_y_scale: f32) {
        self.x_ /= inv_x_scale;
        self.y_ /= inv_y_scale;
    }

    pub fn transpose(&mut self) {
        std::mem::swap(&mut self.x_, &mut self.y_);
    }

    /// True if the straight line distance to `rhs` is less than
    /// `allowed_distance`.
    pub fn is_within_distance(&self, rhs: &Self, allowed_distance: f32) -> bool {
        let diff_x = self.x_ - rhs.x();
        let diff_y = self.y_ - rhs.y();
        let distance = (diff_x * diff_x + diff_y * diff_y).sqrt();
        distance < allowed_distance
    }
}

impl PartialOrd for PointF {
    /// Compares the y values first, then the x values, as the C++ `std::tie`.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        (self.y_, self.x_).partial_cmp(&(other.y_, other.x_))
    }
}

impl From<Point> for PointF {
    fn from(p: Point) -> Self {
        Self::new(p.x() as f32, p.y() as f32)
    }
}

impl AddAssign<Vector2dF> for PointF {
    fn add_assign(&mut self, vector: Vector2dF) {
        self.x_ += vector.x();
        self.y_ += vector.y();
    }
}

impl SubAssign<Vector2dF> for PointF {
    fn sub_assign(&mut self, vector: Vector2dF) {
        self.x_ -= vector.x();
        self.y_ -= vector.y();
    }
}

impl Add<Vector2dF> for PointF {
    type Output = Self;

    fn add(mut self, rhs: Vector2dF) -> Self {
        self += rhs;
        self
    }
}

impl Sub<Vector2dF> for PointF {
    type Output = Self;

    fn sub(mut self, rhs: Vector2dF) -> Self {
        self -= rhs;
        self
    }
}

impl Sub for PointF {
    type Output = Vector2dF;

    fn sub(self, rhs: Self) -> Vector2dF {
        Vector2dF::new(self.x_ - rhs.x_, self.y_ - rhs.y_)
    }
}

pub fn point_at_offset_from_origin(offset_from_origin: Vector2dF) -> PointF {
    PointF::new(offset_from_origin.x(), offset_from_origin.y())
}

/// Scales `p` by separate x and y factors.
pub fn scale_point(p: PointF, x_scale: f32, y_scale: f32) -> PointF {
    let mut scaled_p = p;
    scaled_p.scale_xy(x_scale, y_scale);
    scaled_p
}

/// Scales `p` by one factor for both coordinates.
pub fn scale_point_uniform(p: PointF, scale: f32) -> PointF {
    scale_point(p, scale, scale)
}

pub fn transpose_point(p: PointF) -> PointF {
    PointF::new(p.y(), p.x())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn point_to_point_f() {
        let a = Point::new(10, 20);
        let b = PointF::from(a);
        assert_eq!(a.x() as f32, b.x());
        assert_eq!(a.y() as f32, b.y());
    }

    #[test]
    fn is_origin() {
        assert!(!PointF::new(0.1, 0.0).is_origin());
        assert!(!PointF::new(0.0, 0.1).is_origin());
        assert!(!PointF::new(0.1, 2.0).is_origin());
        assert!(!PointF::new(-0.1, 0.0).is_origin());
        assert!(!PointF::new(0.0, -0.1).is_origin());
        assert!(!PointF::new(-0.1, -2.0).is_origin());
        assert!(PointF::new(0.0, 0.0).is_origin());
    }

    #[test]
    fn scale() {
        assert_eq!(
            PointF::new(2.0, -2.0),
            scale_point_uniform(PointF::new(1.0, -1.0), 2.0)
        );
        assert_eq!(
            PointF::new(2.0, -2.0),
            scale_point(PointF::new(1.0, -1.0), 2.0, 2.0)
        );
        let mut zero = PointF::default();
        let mut one = PointF::new(1.0, -1.0);
        zero.scale(2.0);
        zero.scale_xy(3.0, 1.5);
        one.scale(2.0);
        one.scale_xy(3.0, 1.5);
        assert_eq!(PointF::default(), zero);
        assert_eq!(PointF::new(6.0, -3.0), one);
    }

    #[test]
    fn inv_scale() {
        let mut p = PointF::new(4.0, -8.0);
        p.inv_scale(2.0);
        assert_eq!(PointF::new(2.0, -4.0), p);
        p.inv_scale_xy(2.0, -4.0);
        assert_eq!(PointF::new(1.0, 1.0), p);
    }

    #[test]
    fn set_to_min_max() {
        let mut a = PointF::new(3.5, 5.5);
        assert_eq!(PointF::new(3.5, 5.5), a);
        a.set_to_max(&PointF::new(2.5, 4.5));
        assert_eq!(PointF::new(3.5, 5.5), a);
        a.set_to_max(&PointF::new(3.5, 5.5));
        assert_eq!(PointF::new(3.5, 5.5), a);
        a.set_to_max(&PointF::new(4.5, 2.5));
        assert_eq!(PointF::new(4.5, 5.5), a);
        a.set_to_max(&PointF::new(8.5, 10.5));
        assert_eq!(PointF::new(8.5, 10.5), a);
        a.set_to_min(&PointF::new(9.5, 11.5));
        assert_eq!(PointF::new(8.5, 10.5), a);
        a.set_to_min(&PointF::new(8.5, 10.5));
        assert_eq!(PointF::new(8.5, 10.5), a);
        a.set_to_min(&PointF::new(11.5, 9.5));
        assert_eq!(PointF::new(8.5, 9.5), a);
        a.set_to_min(&PointF::new(7.5, 11.5));
        assert_eq!(PointF::new(7.5, 9.5), a);
        a.set_to_min(&PointF::new(3.5, 5.5));
        assert_eq!(PointF::new(3.5, 5.5), a);
    }

    #[test]
    fn is_within_distance() {
        let mut pt = PointF::new(10.0, 10.0);
        assert!(pt.is_within_distance(&PointF::new(10.0, 10.0), 0.0000000000001));
        assert!(!pt.is_within_distance(&PointF::new(8.0, 8.0), 1.0));
        pt = PointF::new(-10.0, -10.0);
        assert!(!pt.is_within_distance(&PointF::new(10.0, 10.0), 10.0));
        assert!(pt.is_within_distance(&PointF::new(-9.9988, -10.0013), 0.0017689));
        pt = PointF::new(f32::MAX, f32::MAX);
        assert!(!pt.is_within_distance(&PointF::new(f32::MIN_POSITIVE, f32::MIN_POSITIVE), 100.0));
    }

    #[test]
    fn transpose() {
        let mut p = PointF::new(-1.5, 2.5);
        assert_eq!(PointF::new(2.5, -1.5), transpose_point(p));
        p.transpose();
        assert_eq!(PointF::new(2.5, -1.5), p);
    }

    #[test]
    fn operators_and_ordering() {
        let p = PointF::new(1.0, 2.0);
        assert_eq!(PointF::new(2.0, 4.0), p + Vector2dF::new(1.0, 2.0));
        assert_eq!(PointF::new(0.0, 0.0), p - Vector2dF::new(1.0, 2.0));
        assert_eq!(Vector2dF::new(-1.0, -1.0), p - PointF::new(2.0, 3.0));
        assert!(PointF::new(5.0, 1.0) < PointF::new(0.0, 2.0));
        assert!(PointF::new(f32::NAN, 0.0)
            .partial_cmp(&PointF::new(0.0, 0.0))
            .is_none());
    }
}
