// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! An integer vector with an x and a y component.

use std::fmt;
use std::ops::{Add, AddAssign, Neg, Sub, SubAssign};

use crate::geometry::vector2d_f::Vector2dF;

/// A vector with integer components.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Vector2d {
    x_: i32,
    y_: i32,
}

impl Vector2d {
    pub fn new(x: i32, y: i32) -> Self {
        Self { x_: x, y_: y }
    }

    pub fn x(&self) -> i32 {
        self.x_
    }

    pub fn set_x(&mut self, x: i32) {
        self.x_ = x;
    }

    pub fn y(&self) -> i32 {
        self.y_
    }

    pub fn set_y(&mut self, y: i32) {
        self.y_ = y;
    }

    /// True if both components of the vector are 0.
    pub fn is_zero(&self) -> bool {
        self.x_ == 0 && self.y_ == 0
    }

    /// Adds the components of `other` to this vector. Saturates like
    /// `base::ClampAdd`.
    pub fn add_vector(&mut self, other: &Self) {
        self.x_ = other.x_.saturating_add(self.x_);
        self.y_ = other.y_.saturating_add(self.y_);
    }

    /// Subtracts the components of `other` from this vector. Saturates like
    /// `base::ClampSub`.
    pub fn subtract_vector(&mut self, other: &Self) {
        self.x_ = self.x_.saturating_sub(other.x_);
        self.y_ = self.y_.saturating_sub(other.y_);
    }

    pub fn set_to_min(&mut self, other: &Self) {
        self.x_ = self.x_.min(other.x_);
        self.y_ = self.y_.min(other.y_);
    }

    pub fn set_to_max(&mut self, other: &Self) {
        self.x_ = self.x_.max(other.x_);
        self.y_ = self.y_.max(other.y_);
    }

    /// The square of the diagonal length. Cheaper than `length`.
    pub fn length_squared(&self) -> i64 {
        i64::from(self.x_) * i64::from(self.x_) + i64::from(self.y_) * i64::from(self.y_)
    }

    /// The diagonal length of the vector.
    pub fn length(&self) -> f32 {
        (self.length_squared() as f64).sqrt() as f32
    }

    pub fn transpose(&mut self) {
        std::mem::swap(&mut self.x_, &mut self.y_);
    }
}

impl fmt::Display for Vector2d {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{} {}]", self.x_, self.y_)
    }
}

impl AddAssign for Vector2d {
    fn add_assign(&mut self, other: Self) {
        self.add_vector(&other);
    }
}

impl SubAssign for Vector2d {
    fn sub_assign(&mut self, other: Self) {
        self.subtract_vector(&other);
    }
}

impl Neg for Vector2d {
    type Output = Self;

    /// Negates both components, saturating at the integer limits like
    /// `base::ClampedNumeric`.
    fn neg(self) -> Self {
        Self::new(self.x_.saturating_neg(), self.y_.saturating_neg())
    }
}

impl Add for Vector2d {
    type Output = Self;

    fn add(mut self, rhs: Self) -> Self {
        self.add_vector(&rhs);
        self
    }
}

impl Sub for Vector2d {
    type Output = Self;

    fn sub(mut self, rhs: Self) -> Self {
        self.subtract_vector(&rhs);
        self
    }
}

pub fn transpose_vector2d(v: Vector2d) -> Vector2d {
    Vector2d::new(v.y(), v.x())
}

impl From<Vector2d> for Vector2dF {
    fn from(v: Vector2d) -> Self {
        Vector2dF::new(v.x() as f32, v.y() as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector2d_to_vector2d_f() {
        let i = Vector2d::new(3, 4);
        let f = Vector2dF::from(i);
        assert_eq!(f, Vector2dF::new(3.0, 4.0));
    }

    #[test]
    fn is_zero() {
        assert!(Vector2d::default().is_zero());
        assert!(Vector2d::new(0, 0).is_zero());
        assert!(!Vector2d::new(1, 0).is_zero());
        assert!(!Vector2d::new(0, -2).is_zero());
        assert!(!Vector2d::new(1, -2).is_zero());
    }

    #[test]
    fn add() {
        let i1 = Vector2d::new(3, 5);
        let i2 = Vector2d::new(4, -1);
        assert_eq!(Vector2d::new(3, 5), i1 + Vector2d::default());
        assert_eq!(Vector2d::new(3 + 4, 5 - 1), i1 + i2);
        assert_eq!(Vector2d::new(3 - 4, 5 + 1), i1 - i2);
    }

    #[test]
    fn negative() {
        assert_eq!(Vector2d::new(0, 0), -Vector2d::new(0, 0));
        assert_eq!(Vector2d::new(-3, -3), -Vector2d::new(3, 3));
        assert_eq!(Vector2d::new(3, 3), -Vector2d::new(-3, -3));
        assert_eq!(Vector2d::new(-3, 3), -Vector2d::new(3, -3));
        assert_eq!(Vector2d::new(3, -3), -Vector2d::new(-3, 3));
    }

    #[test]
    fn length() {
        let values = [[0, 0], [10, 20], [20, 10], [-10, -20], [-20, 10], [10, -20]];
        for value in values {
            let v0 = value[0];
            let v1 = value[1];
            let length_squared = f64::from(v0) * f64::from(v0) + f64::from(v1) * f64::from(v1);
            let length = length_squared.sqrt();
            let vector = Vector2d::new(v0, v1);
            assert_eq!(length_squared as i64, vector.length_squared());
            assert_eq!(length as f32, vector.length());
        }
    }

    #[test]
    fn set_to_min_max() {
        let mut a = Vector2d::new(3, 5);
        assert_eq!(Vector2d::new(3, 5), a);
        a.set_to_max(&Vector2d::new(2, 4));
        assert_eq!(Vector2d::new(3, 5), a);
        a.set_to_max(&Vector2d::new(3, 5));
        assert_eq!(Vector2d::new(3, 5), a);
        a.set_to_max(&Vector2d::new(4, 2));
        assert_eq!(Vector2d::new(4, 5), a);
        a.set_to_max(&Vector2d::new(8, 10));
        assert_eq!(Vector2d::new(8, 10), a);
        a.set_to_min(&Vector2d::new(9, 11));
        assert_eq!(Vector2d::new(8, 10), a);
        a.set_to_min(&Vector2d::new(8, 10));
        assert_eq!(Vector2d::new(8, 10), a);
        a.set_to_min(&Vector2d::new(11, 9));
        assert_eq!(Vector2d::new(8, 9), a);
        a.set_to_min(&Vector2d::new(7, 11));
        assert_eq!(Vector2d::new(7, 9), a);
        a.set_to_min(&Vector2d::new(3, 5));
        assert_eq!(Vector2d::new(3, 5), a);
    }

    #[test]
    fn integer_overflow() {
        let int_max = i32::MAX;
        let int_min = i32::MIN;
        let max_vector = Vector2d::new(int_max, int_max);
        let min_vector = Vector2d::new(int_min, int_min);
        let mut test = Vector2d::default();
        test += Vector2d::new(int_max, int_max);
        assert_eq!(test, max_vector);
        test = Vector2d::default();
        test += Vector2d::new(int_min, int_min);
        assert_eq!(test, min_vector);
        test = Vector2d::new(10, 20);
        test += Vector2d::new(int_max, int_max);
        assert_eq!(test, max_vector);
        test = Vector2d::new(-10, -20);
        test += Vector2d::new(int_min, int_min);
        assert_eq!(test, min_vector);
        test = Vector2d::default();
        test -= Vector2d::new(int_max, int_max);
        assert_eq!(test, Vector2d::new(-int_max, -int_max));
        test = Vector2d::default();
        test -= Vector2d::new(int_min, int_min);
        assert_eq!(test, max_vector);
        test = Vector2d::new(10, 20);
        test -= Vector2d::new(int_min, int_min);
        assert_eq!(test, max_vector);
        test = Vector2d::new(-10, -20);
        test -= Vector2d::new(int_max, int_max);
        assert_eq!(test, min_vector);
        test = Vector2d::default();
        test -= Vector2d::new(int_min, int_min);
        assert_eq!(test, max_vector);
        test = -Vector2d::new(int_min, int_min);
        assert_eq!(test, max_vector);
    }

    #[test]
    fn transpose() {
        let mut v = Vector2d::new(1, -2);
        assert_eq!(Vector2d::new(-2, 1), transpose_vector2d(v));
        v.transpose();
        assert_eq!(Vector2d::new(-2, 1), v);
    }
}
