// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A floating point vector with an x and a y component.

use std::ops::{Add, AddAssign, Neg, Sub, SubAssign};

/// A vector with floating point components.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vector2dF {
    x_: f32,
    y_: f32,
}

impl Vector2dF {
    pub fn new(x: f32, y: f32) -> Self {
        Self { x_: x, y_: y }
    }

    pub fn x(&self) -> f32 {
        self.x_
    }

    pub fn set_x(&mut self, x: f32) {
        self.x_ = x;
    }

    pub fn y(&self) -> f32 {
        self.y_
    }

    pub fn set_y(&mut self, y: f32) {
        self.y_ = y;
    }

    /// True if both components of the vector are 0.
    pub fn is_zero(&self) -> bool {
        self.x_ == 0.0 && self.y_ == 0.0
    }

    /// Adds the components of `other` to this vector.
    pub fn add_vector(&mut self, other: &Self) {
        self.x_ += other.x_;
        self.y_ += other.y_;
    }

    /// Subtracts the components of `other` from this vector.
    pub fn subtract_vector(&mut self, other: &Self) {
        self.x_ -= other.x_;
        self.y_ -= other.y_;
    }

    pub fn set_to_min(&mut self, other: &Self) {
        self.x_ = self.x_.min(other.x_);
        self.y_ = self.y_.min(other.y_);
    }

    pub fn set_to_max(&mut self, other: &Self) {
        self.x_ = self.x_.max(other.x_);
        self.y_ = self.y_.max(other.y_);
    }

    /// The square of the magnitude, computed in double precision.
    pub fn length_squared(&self) -> f64 {
        f64::from(self.x_) * f64::from(self.x_) + f64::from(self.y_) * f64::from(self.y_)
    }

    /// The magnitude of the vector, like C `hypotf`.
    pub fn length(&self) -> f32 {
        self.x_.hypot(self.y_)
    }

    pub fn aspect_ratio(&self) -> f32 {
        self.x_ / self.y_
    }

    /// The slope angle in radians, in (-pi, pi]. Computed in double precision
    /// and rounded to float, as the C++ does.
    pub fn slope_angle_radians(&self) -> f32 {
        f64::from(self.y_).atan2(f64::from(self.x_)) as f32
    }

    /// Scales both components by `scale`.
    pub fn scale(&mut self, scale: f32) {
        self.scale_xy(scale, scale);
    }

    /// Scales the x and y components by `x_scale` and `y_scale`.
    pub fn scale_xy(&mut self, x_scale: f32, y_scale: f32) {
        self.x_ *= x_scale;
        self.y_ *= y_scale;
    }

    /// Divides both components by `inv_scale`.
    pub fn inv_scale(&mut self, inv_scale: f32) {
        self.inv_scale_xy(inv_scale, inv_scale);
    }

    /// Divides each component by its own scale factor.
    pub fn inv_scale_xy(&mut self, inv_x_scale: f32, inv_y_scale: f32) {
        self.x_ /= inv_x_scale;
        self.y_ /= inv_y_scale;
    }

    pub fn normalize(&mut self) {
        self.inv_scale(self.length());
    }

    pub fn transpose(&mut self) {
        std::mem::swap(&mut self.x_, &mut self.y_);
    }
}

impl AddAssign for Vector2dF {
    fn add_assign(&mut self, other: Self) {
        self.add_vector(&other);
    }
}

impl SubAssign for Vector2dF {
    fn sub_assign(&mut self, other: Self) {
        self.subtract_vector(&other);
    }
}

impl Neg for Vector2dF {
    type Output = Self;

    fn neg(self) -> Self {
        Self::new(-self.x_, -self.y_)
    }
}

impl Add for Vector2dF {
    type Output = Self;

    fn add(mut self, rhs: Self) -> Self {
        self.add_vector(&rhs);
        self
    }
}

impl Sub for Vector2dF {
    type Output = Self;

    /// Computed as `lhs + (-rhs)`, as in the C++.
    fn sub(mut self, rhs: Self) -> Self {
        self.add_vector(&-rhs);
        self
    }
}

/// The 2D cross product of `lhs` and `rhs`, in double precision.
pub fn cross_product(lhs: &Vector2dF, rhs: &Vector2dF) -> f64 {
    f64::from(lhs.x()) * f64::from(rhs.y()) - f64::from(lhs.y()) * f64::from(rhs.x())
}

/// The dot product of `lhs` and `rhs`, in double precision.
pub fn dot_product(lhs: &Vector2dF, rhs: &Vector2dF) -> f64 {
    f64::from(lhs.x()) * f64::from(rhs.x()) + f64::from(lhs.y()) * f64::from(rhs.y())
}

/// Scales `v` by separate x and y factors.
pub fn scale_vector2d(v: &Vector2dF, x_scale: f32, y_scale: f32) -> Vector2dF {
    let mut scaled_v = *v;
    scaled_v.scale_xy(x_scale, y_scale);
    scaled_v
}

/// Scales `v` by one factor for both components.
pub fn scale_vector2d_uniform(v: &Vector2dF, scale: f32) -> Vector2dF {
    scale_vector2d(v, scale, scale)
}

pub fn transpose_vector2d(v: &Vector2dF) -> Vector2dF {
    Vector2dF::new(v.y(), v.x())
}

pub fn normalize_vector2d(v: &Vector2dF) -> Vector2dF {
    let mut normal = *v;
    normal.normalize();
    normal
}
#[cfg(test)]
mod tests {
    use super::*;

    /// Tolerance in the spirit of EXPECT_FLOAT_EQ (4 units in the last place).
    fn near_ulps(a: f32, b: f32) -> bool {
        if a == b {
            return true;
        }
        let diff = (a.to_bits() as i64 - b.to_bits() as i64).abs();
        diff <= 4 && a.is_sign_negative() == b.is_sign_negative()
    }

    #[test]
    fn is_zero() {
        assert!(Vector2dF::default().is_zero());
        assert!(Vector2dF::new(0.0, 0.0).is_zero());
        assert!(!Vector2dF::new(0.1, 0.0).is_zero());
        assert!(!Vector2dF::new(0.0, -0.1).is_zero());
        assert!(!Vector2dF::new(0.1, -0.1).is_zero());
    }

    #[test]
    fn add() {
        let f1 = Vector2dF::new(3.1, 5.1);
        let f2 = Vector2dF::new(4.3, -1.3);
        assert_eq!(Vector2dF::new(3.1, 5.1), f1 + Vector2dF::default());
        assert_eq!(Vector2dF::new(3.1 + 4.3, 5.1 - 1.3), f1 + f2);
        assert_eq!(Vector2dF::new(3.1 - 4.3, 5.1 + 1.3), f1 - f2);
    }

    #[test]
    fn negative() {
        assert_eq!(Vector2dF::default(), -Vector2dF::default());
        assert_eq!(Vector2dF::new(-0.3, -0.3), -Vector2dF::new(0.3, 0.3));
        assert_eq!(Vector2dF::new(0.3, 0.3), -Vector2dF::new(-0.3, -0.3));
        assert_eq!(Vector2dF::new(-0.3, 0.3), -Vector2dF::new(0.3, -0.3));
        assert_eq!(Vector2dF::new(0.3, -0.3), -Vector2dF::new(-0.3, 0.3));
    }

    #[test]
    fn scale() {
        let double_values = [
            [4.5, 1.2, 3.3, 5.6],
            [4.5, -1.2, 3.3, 5.6],
            [4.5, 1.2, 3.3, -5.6],
            [4.5, 1.2, -3.3, -5.6],
            [-4.5, 1.2, 3.3, 5.6],
            [-4.5, 1.2, 0.0, 5.6],
            [-4.5, 1.2, 3.3, 0.0],
            [4.5, 0.0, 3.3, 5.6],
            [0.0, 1.2, 3.3, 5.6],
        ];
        for values in double_values {
            let mut v = Vector2dF::new(values[0], values[1]);
            v.scale_xy(values[2], values[3]);
            assert_eq!(v.x(), values[0] * values[2]);
            assert_eq!(v.y(), values[1] * values[3]);
            let v2 = scale_vector2d(&Vector2dF::new(values[0], values[1]), values[2], values[3]);
            assert_eq!(values[0] * values[2], v2.x());
            assert_eq!(values[1] * values[3], v2.y());
        }
        let single_values = [
            [4.5, 1.2, 3.3],
            [4.5, -1.2, 3.3],
            [4.5, 1.2, 3.3],
            [4.5, 1.2, -3.3],
            [-4.5, 1.2, 3.3],
            [-4.5, 1.2, 0.0],
            [-4.5, 1.2, 3.3],
            [4.5, 0.0, 3.3],
            [0.0, 1.2, 3.3],
        ];
        for values in single_values {
            let mut v = Vector2dF::new(values[0], values[1]);
            v.scale(values[2]);
            assert_eq!(v.x(), values[0] * values[2]);
            assert_eq!(v.y(), values[1] * values[2]);
            let v2 = scale_vector2d_uniform(&Vector2dF::new(values[0], values[1]), values[2]);
            assert_eq!(values[0] * values[2], v2.x());
            assert_eq!(values[1] * values[2], v2.y());
        }
    }

    #[test]
    fn set_to_min_max() {
        let mut a = Vector2dF::new(3.5, 5.5);
        assert_eq!(Vector2dF::new(3.5, 5.5), a);
        a.set_to_max(&Vector2dF::new(2.5, 4.5));
        assert_eq!(Vector2dF::new(3.5, 5.5), a);
        a.set_to_max(&Vector2dF::new(3.5, 5.5));
        assert_eq!(Vector2dF::new(3.5, 5.5), a);
        a.set_to_max(&Vector2dF::new(4.5, 2.5));
        assert_eq!(Vector2dF::new(4.5, 5.5), a);
        a.set_to_max(&Vector2dF::new(8.5, 10.5));
        assert_eq!(Vector2dF::new(8.5, 10.5), a);
        a.set_to_min(&Vector2dF::new(9.5, 11.5));
        assert_eq!(Vector2dF::new(8.5, 10.5), a);
        a.set_to_min(&Vector2dF::new(8.5, 10.5));
        assert_eq!(Vector2dF::new(8.5, 10.5), a);
        a.set_to_min(&Vector2dF::new(11.5, 9.5));
        assert_eq!(Vector2dF::new(8.5, 9.5), a);
        a.set_to_min(&Vector2dF::new(7.5, 11.5));
        assert_eq!(Vector2dF::new(7.5, 9.5), a);
        a.set_to_min(&Vector2dF::new(3.5, 5.5));
        assert_eq!(Vector2dF::new(3.5, 5.5), a);
    }

    #[test]
    fn length() {
        let k_float_max = f32::MAX;
        assert!(near_ulps(0.0, Vector2dF::new(0.0, 0.0).length()));
        assert!(near_ulps(1.0, Vector2dF::new(1.0, 0.0).length()));
        assert!(near_ulps(
            std::f32::consts::SQRT_2,
            Vector2dF::new(1.0, 1.0).length()
        ));
        assert!(near_ulps(2.236068, Vector2dF::new(-1.0, -2.0).length()));
        // The Pythagorean triples 3-4-5 and 5-12-13.
        assert!(near_ulps(5.0, Vector2dF::new(3.0, 4.0).length()));
        assert!(near_ulps(13.0, Vector2dF::new(5.0, 12.0).length()));
        // Very small and very large numbers.
        assert!(near_ulps(
            0.7071068e-20,
            Vector2dF::new(0.5e-20, 0.5e-20).length()
        ));
        assert!(near_ulps(
            0.7071068e20,
            Vector2dF::new(0.5e20, 0.5e20).length()
        ));
        assert!(near_ulps(
            k_float_max,
            Vector2dF::new(k_float_max, 0.0).length()
        ));
        assert!(near_ulps(
            k_float_max,
            Vector2dF::new(k_float_max, k_float_max).length()
        ));
    }

    #[test]
    fn slope_angle_radians() {
        // The function is required to be very accurate, so use a tighter tolerance.
        let tolerance = 1e-7_f32;
        let pi = std::f32::consts::PI;
        assert!((0.0 - Vector2dF::new(0.0, 0.0).slope_angle_radians()).abs() <= tolerance);
        assert!((0.0 - Vector2dF::new(1.0, 0.0).slope_angle_radians()).abs() <= tolerance);
        assert!((pi / 4.0 - Vector2dF::new(1.0, 1.0).slope_angle_radians()).abs() <= tolerance);
        assert!((pi / 2.0 - Vector2dF::new(0.0, 1.0).slope_angle_radians()).abs() <= tolerance);
        assert!((pi - Vector2dF::new(-50.0, 0.0).slope_angle_radians()).abs() <= tolerance);
        assert!(
            (-pi * 3.0 / 4.0 - Vector2dF::new(-50.0, -50.0).slope_angle_radians()).abs()
                <= tolerance
        );
        assert!((-pi / 4.0 - Vector2dF::new(1.0, -1.0).slope_angle_radians()).abs() <= tolerance);
    }

    #[test]
    fn transpose() {
        let mut v = Vector2dF::new(-1.5, 2.5);
        assert_eq!(Vector2dF::new(2.5, -1.5), transpose_vector2d(&v));
        v.transpose();
        assert_eq!(Vector2dF::new(2.5, -1.5), v);
    }
}
