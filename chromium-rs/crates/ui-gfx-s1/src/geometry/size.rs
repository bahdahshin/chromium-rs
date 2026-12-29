// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! An integer size with a width and a height. Both are never negative.

use std::fmt;
use std::ops::{Add, AddAssign, Sub, SubAssign};

use crate::geometry::size_f::{scale_size, scale_size_uniform, SizeF};

/// A size with integer width and height, clamped to be at least 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Size {
    width_: i32,
    height_: i32,
}

impl Size {
    pub fn new(width: i32, height: i32) -> Self {
        Self {
            width_: if width < 0 { 0 } else { width },
            height_: if height < 0 { 0 } else { height },
        }
    }

    pub fn width(&self) -> i32 {
        self.width_
    }

    pub fn height(&self) -> i32 {
        self.height_
    }

    pub fn set_width(&mut self, width: i32) {
        self.width_ = width.max(0);
    }

    pub fn set_height(&mut self, height: i32) {
        self.height_ = height.max(0);
    }

    /// The area, or `None` where the C++ CHECK fails because it overflows `int`.
    pub fn get_area(&self) -> Option<i32> {
        self.get_checked_area()
    }

    /// The area, or `None` if it overflows `int`.
    pub fn get_checked_area(&self) -> Option<i32> {
        self.width_.checked_mul(self.height_)
    }

    /// The area in 64 bits. Never overflows.
    pub fn area64(&self) -> u64 {
        (self.width_ as u64) * (self.height_ as u64)
    }

    pub fn set_size(&mut self, width: i32, height: i32) {
        self.set_width(width);
        self.set_height(height);
    }

    /// Grows the size by the given amounts. Saturates like `base::ClampAdd`.
    pub fn enlarge(&mut self, grow_width: i32, grow_height: i32) {
        self.set_size(
            self.width_.saturating_add(grow_width),
            self.height_.saturating_add(grow_height),
        );
    }

    pub fn set_to_min(&mut self, other: &Self) {
        self.width_ = self.width_.min(other.width_);
        self.height_ = self.height_.min(other.height_);
    }

    pub fn set_to_max(&mut self, other: &Self) {
        self.width_ = self.width_.max(other.width_);
        self.height_ = self.height_.max(other.height_);
    }

    /// True if the width or the height is 0.
    pub fn is_empty(&self) -> bool {
        self.width_ == 0 || self.height_ == 0
    }

    /// True if both the width and the height are 0.
    pub fn is_zero(&self) -> bool {
        self.width_ == 0 && self.height_ == 0
    }

    pub fn transpose(&mut self) {
        std::mem::swap(&mut self.width_, &mut self.height_);
    }
}

impl fmt::Display for Size {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}x{}", self.width_, self.height_)
    }
}

impl AddAssign for Size {
    fn add_assign(&mut self, size: Self) {
        self.enlarge(size.width_, size.height_);
    }
}

impl SubAssign for Size {
    fn sub_assign(&mut self, size: Self) {
        self.enlarge(-size.width_, -size.height_);
    }
}

impl Add for Size {
    type Output = Self;

    fn add(mut self, rhs: Self) -> Self {
        self += rhs;
        self
    }
}

impl Sub for Size {
    type Output = Self;

    fn sub(mut self, rhs: Self) -> Self {
        self -= rhs;
        self
    }
}

pub fn transpose_size(s: Size) -> Size {
    Size::new(s.height(), s.width())
}

/// Rounds each dimension up to an integer.
fn to_ceiled_size(size: SizeF) -> Size {
    Size::new(size.width().ceil() as i32, size.height().ceil() as i32)
}

/// Rounds each dimension down to an integer.
fn to_floored_size(size: SizeF) -> Size {
    Size::new(size.width().floor() as i32, size.height().floor() as i32)
}

/// Rounds each dimension to the nearest integer, halves away from zero.
fn to_rounded_size(size: SizeF) -> Size {
    Size::new(size.width().round() as i32, size.height().round() as i32)
}

/// Scales `size` by separate x and y factors, then rounds up.
pub fn scale_to_ceiled_size(size: Size, x_scale: f32, y_scale: f32) -> Size {
    if x_scale == 1.0 && y_scale == 1.0 {
        return size;
    }
    to_ceiled_size(scale_size(SizeF::from(size), x_scale, y_scale))
}

/// Scales `size` by one factor, then rounds up.
pub fn scale_to_ceiled_size_uniform(size: Size, scale: f32) -> Size {
    if scale == 1.0 {
        return size;
    }
    to_ceiled_size(scale_size_uniform(SizeF::from(size), scale))
}

/// Scales `size` by separate x and y factors, then rounds down.
pub fn scale_to_floored_size(size: Size, x_scale: f32, y_scale: f32) -> Size {
    if x_scale == 1.0 && y_scale == 1.0 {
        return size;
    }
    to_floored_size(scale_size(SizeF::from(size), x_scale, y_scale))
}

/// Scales `size` by one factor, then rounds down.
pub fn scale_to_floored_size_uniform(size: Size, scale: f32) -> Size {
    if scale == 1.0 {
        return size;
    }
    to_floored_size(scale_size_uniform(SizeF::from(size), scale))
}

/// Scales `size` by separate x and y factors, then rounds to the nearest
/// integers.
pub fn scale_to_rounded_size(size: Size, x_scale: f32, y_scale: f32) -> Size {
    if x_scale == 1.0 && y_scale == 1.0 {
        return size;
    }
    to_rounded_size(scale_size(SizeF::from(size), x_scale, y_scale))
}

/// Scales `size` by one factor, then rounds to the nearest integers.
pub fn scale_to_rounded_size_uniform(size: Size, scale: f32) -> Size {
    if scale == 1.0 {
        return size;
    }
    to_rounded_size(scale_size_uniform(SizeF::from(size), scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_to_min_max() {
        let mut a = Size::new(3, 5);
        assert_eq!(Size::new(3, 5).to_string(), a.to_string());
        a.set_to_max(&Size::new(2, 4));
        assert_eq!(Size::new(3, 5).to_string(), a.to_string());
        a.set_to_max(&Size::new(3, 5));
        assert_eq!(Size::new(3, 5).to_string(), a.to_string());
        a.set_to_max(&Size::new(4, 2));
        assert_eq!(Size::new(4, 5).to_string(), a.to_string());
        a.set_to_max(&Size::new(8, 10));
        assert_eq!(Size::new(8, 10).to_string(), a.to_string());
        a.set_to_min(&Size::new(9, 11));
        assert_eq!(Size::new(8, 10).to_string(), a.to_string());
        a.set_to_min(&Size::new(8, 10));
        assert_eq!(Size::new(8, 10).to_string(), a.to_string());
        a.set_to_min(&Size::new(11, 9));
        assert_eq!(Size::new(8, 9).to_string(), a.to_string());
        a.set_to_min(&Size::new(7, 11));
        assert_eq!(Size::new(7, 9).to_string(), a.to_string());
        a.set_to_min(&Size::new(3, 5));
        assert_eq!(Size::new(3, 5).to_string(), a.to_string());
    }

    #[test]
    fn enlarge() {
        let mut test = Size::new(3, 4);
        test.enlarge(5, -8);
        // The height clamps to 0.
        assert_eq!(test, Size::new(8, 0));
    }

    #[test]
    fn integer_overflow() {
        let int_max = i32::MAX;
        let int_min = i32::MIN;
        let max_size = Size::new(int_max, int_max);
        let min_size = Size::new(int_min, int_min);
        let mut test = Size::default();
        test.enlarge(int_max, int_max);
        assert_eq!(test, max_size);
        test = Size::default();
        test.enlarge(int_min, int_min);
        assert_eq!(test, min_size);
        test = Size::new(10, 20);
        test.enlarge(int_max, int_max);
        assert_eq!(test, max_size);
        test = Size::new(-10, -20);
        test.enlarge(int_min, int_min);
        assert_eq!(test, min_size);
    }

    #[test]
    fn operator_add_sub() {
        let mut lhs = Size::new(100, 20);
        let rhs = Size::new(50, 10);
        lhs += rhs;
        assert_eq!(Size::new(150, 30), lhs);
        lhs = Size::new(100, 20);
        assert_eq!(Size::new(150, 30), lhs + rhs);
        lhs = Size::new(100, 20);
        lhs -= rhs;
        assert_eq!(Size::new(50, 10), lhs);
        lhs = Size::new(100, 20);
        assert_eq!(Size::new(50, 10), lhs - rhs);
    }

    #[test]
    fn operator_add_overflow() {
        let int_max = i32::MAX;
        let lhs = Size::new(int_max, int_max);
        let rhs = Size::new(int_max, int_max);
        assert_eq!(Size::new(int_max, int_max), lhs + rhs);
    }

    #[test]
    fn operator_sub_clamp_at_zero() {
        let mut lhs = Size::new(10, 10);
        let rhs = Size::new(100, 100);
        assert_eq!(Size::new(0, 0), lhs - rhs);
        lhs = Size::new(10, 10);
        lhs -= rhs;
        assert_eq!(Size::new(0, 0), lhs);
    }

    #[test]
    fn operator_compare() {
        let mut lhs = Size::new(100, 20);
        let mut rhs = Size::new(50, 10);
        assert!(lhs != rhs);
        assert!(!(lhs == rhs));
        rhs = Size::new(100, 20);
        assert!(lhs == rhs);
        assert!(!(lhs != rhs));
        lhs = Size::default();
        assert_eq!(lhs, Size::new(0, 0));
    }

    #[test]
    fn transpose() {
        let mut s = Size::new(1, 2);
        assert_eq!(Size::new(2, 1), transpose_size(s));
        s.transpose();
        assert_eq!(Size::new(2, 1), s);
    }

    #[test]
    fn area() {
        assert_eq!(Some(6), Size::new(2, 3).get_area());
        assert_eq!(None, Size::new(i32::MAX, 2).get_checked_area());
        assert_eq!(Size::new(i32::MAX, 2).area64(), 2 * i32::MAX as u64);
    }

    #[test]
    fn scale_helpers() {
        assert_eq!(
            Size::new(3, 4),
            scale_to_ceiled_size(Size::new(3, 4), 1.0, 1.0)
        );
        assert_eq!(
            Size::new(3, 4),
            scale_to_ceiled_size_uniform(Size::new(3, 4), 1.0)
        );
        assert_eq!(
            Size::new(3, 5),
            scale_to_ceiled_size(Size::new(2, 3), 1.5, 1.5)
        );
        assert_eq!(
            Size::new(3, 4),
            scale_to_floored_size_uniform(Size::new(3, 4), 1.2)
        );
        assert_eq!(
            Size::new(1, 3),
            scale_to_floored_size_uniform(Size::new(3, 5), 0.6)
        );
        assert_eq!(
            Size::new(2, 2),
            scale_to_rounded_size(Size::new(3, 3), 0.5, 0.5)
        );
        assert_eq!(
            Size::new(4, 4),
            scale_to_rounded_size_uniform(Size::new(3, 3), 1.3)
        );
    }

    #[test]
    fn floors_to_size() {
        assert_eq!(Size::new(0, 0), to_floored_size(SizeF::new(0.0, 0.0)));
        assert_eq!(Size::new(0, 0), to_floored_size(SizeF::new(0.0001, 0.0001)));
        assert_eq!(Size::new(0, 0), to_floored_size(SizeF::new(0.4999, 0.4999)));
        assert_eq!(Size::new(0, 0), to_floored_size(SizeF::new(0.5, 0.5)));
        assert_eq!(Size::new(0, 0), to_floored_size(SizeF::new(0.9999, 0.9999)));
        assert_eq!(Size::new(10, 10), to_floored_size(SizeF::new(10.0, 10.0)));
        assert_eq!(
            Size::new(10, 10),
            to_floored_size(SizeF::new(10.0001, 10.0001))
        );
        assert_eq!(
            Size::new(10, 10),
            to_floored_size(SizeF::new(10.4999, 10.4999))
        );
        assert_eq!(Size::new(10, 10), to_floored_size(SizeF::new(10.5, 10.5)));
        assert_eq!(
            Size::new(10, 10),
            to_floored_size(SizeF::new(10.9999, 10.9999))
        );
    }

    #[test]
    fn ceils_to_size() {
        assert_eq!(Size::new(0, 0), to_ceiled_size(SizeF::new(0.0, 0.0)));
        assert_eq!(Size::new(1, 1), to_ceiled_size(SizeF::new(0.0001, 0.0001)));
        assert_eq!(Size::new(1, 1), to_ceiled_size(SizeF::new(0.4999, 0.4999)));
        assert_eq!(Size::new(1, 1), to_ceiled_size(SizeF::new(0.5, 0.5)));
        assert_eq!(Size::new(1, 1), to_ceiled_size(SizeF::new(0.9999, 0.9999)));
        assert_eq!(Size::new(10, 10), to_ceiled_size(SizeF::new(10.0, 10.0)));
        assert_eq!(
            Size::new(11, 11),
            to_ceiled_size(SizeF::new(10.0001, 10.0001))
        );
        assert_eq!(
            Size::new(11, 11),
            to_ceiled_size(SizeF::new(10.4999, 10.4999))
        );
        assert_eq!(Size::new(11, 11), to_ceiled_size(SizeF::new(10.5, 10.5)));
        assert_eq!(
            Size::new(11, 11),
            to_ceiled_size(SizeF::new(10.9999, 10.9999))
        );
    }

    #[test]
    fn rounds_to_size() {
        assert_eq!(Size::new(0, 0), to_rounded_size(SizeF::new(0.0, 0.0)));
        assert_eq!(Size::new(0, 0), to_rounded_size(SizeF::new(0.0001, 0.0001)));
        assert_eq!(Size::new(0, 0), to_rounded_size(SizeF::new(0.4999, 0.4999)));
        assert_eq!(Size::new(1, 1), to_rounded_size(SizeF::new(0.5, 0.5)));
        assert_eq!(Size::new(1, 1), to_rounded_size(SizeF::new(0.9999, 0.9999)));
        assert_eq!(Size::new(10, 10), to_rounded_size(SizeF::new(10.0, 10.0)));
        assert_eq!(
            Size::new(10, 10),
            to_rounded_size(SizeF::new(10.0001, 10.0001))
        );
        assert_eq!(
            Size::new(10, 10),
            to_rounded_size(SizeF::new(10.4999, 10.4999))
        );
        assert_eq!(Size::new(11, 11), to_rounded_size(SizeF::new(10.5, 10.5)));
        assert_eq!(
            Size::new(11, 11),
            to_rounded_size(SizeF::new(10.9999, 10.9999))
        );
    }
}
