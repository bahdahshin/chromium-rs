// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A floating point size with a width and a height. Both are never negative,
//! and values at or below a small threshold become 0.

use std::ops::{Add, AddAssign, Sub, SubAssign};

use crate::geometry::size::Size;

/// A size with floating point width and height.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SizeF {
    width_: f32,
    height_: f32,
}

/// The smallest value that is not treated as 0.
const K_TRIVIAL: f32 = 8.0 * f32::EPSILON;

impl SizeF {
    pub fn new(width: f32, height: f32) -> Self {
        Self {
            width_: Self::clamp(width),
            height_: Self::clamp(height),
        }
    }

    pub fn width(&self) -> f32 {
        self.width_
    }

    pub fn height(&self) -> f32 {
        self.height_
    }

    pub fn set_width(&mut self, width: f32) {
        self.width_ = Self::clamp(width);
    }

    pub fn set_height(&mut self, height: f32) {
        self.height_ = Self::clamp(height);
    }

    pub fn get_area(&self) -> f32 {
        self.width() * self.height()
    }

    pub fn aspect_ratio(&self) -> f32 {
        self.width_ / self.height_
    }

    pub fn set_size(&mut self, width: f32, height: f32) {
        self.set_width(width);
        self.set_height(height);
    }

    pub fn enlarge(&mut self, grow_width: f32, grow_height: f32) {
        self.set_size(self.width() + grow_width, self.height() + grow_height);
    }

    pub fn set_to_min(&mut self, other: &Self) {
        self.width_ = self.width_.min(other.width_);
        self.height_ = self.height_.min(other.height_);
    }

    pub fn set_to_max(&mut self, other: &Self) {
        self.width_ = self.width_.max(other.width_);
        self.height_ = self.height_.max(other.height_);
    }

    /// Expands the width to the next representable value.
    pub fn set_to_next_width(&mut self) {
        self.width_ = Self::next(self.width_);
    }

    /// Expands the height to the next representable value.
    pub fn set_to_next_height(&mut self) {
        self.height_ = Self::next(self.height_);
    }

    pub fn is_empty(&self) -> bool {
        self.width() == 0.0 || self.height() == 0.0
    }

    pub fn is_zero(&self) -> bool {
        self.width() == 0.0 && self.height() == 0.0
    }

    /// Scales both dimensions by `scale`.
    pub fn scale(&mut self, scale: f32) {
        self.scale_xy(scale, scale);
    }

    /// Scales the width by `x_scale` and the height by `y_scale`.
    pub fn scale_xy(&mut self, x_scale: f32, y_scale: f32) {
        self.set_size(self.width() * x_scale, self.height() * y_scale);
    }

    /// Divides both dimensions by `inv_scale`.
    pub fn inv_scale(&mut self, inv_scale: f32) {
        self.inv_scale_xy(inv_scale, inv_scale);
    }

    /// Divides the width by `inv_x_scale` and the height by `inv_y_scale`.
    pub fn inv_scale_xy(&mut self, inv_x_scale: f32, inv_y_scale: f32) {
        self.width_ /= inv_x_scale;
        self.height_ /= inv_y_scale;
    }

    pub fn transpose(&mut self) {
        std::mem::swap(&mut self.width_, &mut self.height_);
    }

    /// Values at or below the threshold become 0. NaN becomes 0.
    fn clamp(f: f32) -> f32 {
        if f > K_TRIVIAL {
            f
        } else {
            0.0
        }
    }

    /// The next representable value above `max(K_TRIVIAL, f)`, capped at the
    /// largest float, as `std::nextafter` does.
    fn next(f: f32) -> f32 {
        let base = if K_TRIVIAL < f { f } else { K_TRIVIAL };
        base.next_up().min(f32::MAX)
    }
}

impl From<Size> for SizeF {
    fn from(size: Size) -> Self {
        Self::new(size.width() as f32, size.height() as f32)
    }
}

impl AddAssign for SizeF {
    fn add_assign(&mut self, size: Self) {
        self.set_size(self.width_ + size.width_, self.height_ + size.height_);
    }
}

impl SubAssign for SizeF {
    fn sub_assign(&mut self, size: Self) {
        self.set_size(self.width_ - size.width_, self.height_ - size.height_);
    }
}

impl Add for SizeF {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self::new(self.width() + rhs.width(), self.height() + rhs.height())
    }
}

impl Sub for SizeF {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self::new(self.width() - rhs.width(), self.height() - rhs.height())
    }
}

/// Scales `s` by separate x and y factors.
pub fn scale_size(s: SizeF, x_scale: f32, y_scale: f32) -> SizeF {
    let mut scaled_s = s;
    scaled_s.scale_xy(x_scale, y_scale);
    scaled_s
}

/// Scales `s` by one factor for both dimensions.
pub fn scale_size_uniform(s: SizeF, scale: f32) -> SizeF {
    scale_size(s, scale, scale)
}

pub fn transpose_size(s: SizeF) -> SizeF {
    SizeF::new(s.height(), s.width())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_to_size_f() {
        let a = Size::new(10, 20);
        assert_eq!(10.0, SizeF::from(a).width());
        assert_eq!(20.0, SizeF::from(a).height());
        let b = SizeF::new(10.0, 20.0);
        assert_eq!(b, SizeF::from(a));
    }

    #[test]
    fn set_to_min_max() {
        let mut a = SizeF::new(3.5, 5.5);
        a.set_to_max(&SizeF::new(2.5, 4.5));
        assert_eq!(SizeF::new(3.5, 5.5), a);
        a.set_to_max(&SizeF::new(3.5, 5.5));
        assert_eq!(SizeF::new(3.5, 5.5), a);
        a.set_to_max(&SizeF::new(4.5, 2.5));
        assert_eq!(SizeF::new(4.5, 5.5), a);
        a.set_to_max(&SizeF::new(8.5, 10.5));
        assert_eq!(SizeF::new(8.5, 10.5), a);
        a.set_to_min(&SizeF::new(9.5, 11.5));
        assert_eq!(SizeF::new(8.5, 10.5), a);
        a.set_to_min(&SizeF::new(8.5, 10.5));
        assert_eq!(SizeF::new(8.5, 10.5), a);
        a.set_to_min(&SizeF::new(11.5, 9.5));
        assert_eq!(SizeF::new(8.5, 9.5), a);
        a.set_to_min(&SizeF::new(7.5, 11.5));
        assert_eq!(SizeF::new(7.5, 9.5), a);
        a.set_to_min(&SizeF::new(3.5, 5.5));
        assert_eq!(SizeF::new(3.5, 5.5), a);
    }

    #[test]
    fn operator_add_sub() {
        let mut lhs = SizeF::new(100.5, 20.0);
        let mut rhs = SizeF::new(50.0, 10.25);
        lhs += rhs;
        assert_eq!(SizeF::new(150.5, 30.25), lhs);
        lhs = SizeF::new(100.0, 20.25);
        assert_eq!(SizeF::new(150.0, 30.5), lhs + rhs);
        lhs = SizeF::new(100.5, 20.0);
        lhs -= rhs;
        assert_eq!(SizeF::new(50.5, 9.75), lhs);
        lhs = SizeF::new(100.0, 20.75);
        assert_eq!(SizeF::new(50.0, 10.5), lhs - rhs);
        assert_eq!(SizeF::new(0.0, 0.0), rhs - lhs);
        rhs -= lhs;
        assert_eq!(SizeF::new(0.0, 0.0), rhs);
    }

    #[test]
    fn is_empty() {
        let clearly_trivial = K_TRIVIAL / 2.0;
        let massize_dimension = 4e13_f32;
        // First, using the constructor.
        assert!(SizeF::new(clearly_trivial, 1.0).is_empty());
        assert!(SizeF::new(0.01, clearly_trivial).is_empty());
        assert!(SizeF::new(0.0, 0.0).is_empty());
        assert!(!SizeF::new(0.01, 0.01).is_empty());
        // Then use the setter.
        let mut test = SizeF::new(2.0, 1.0);
        assert!(!test.is_empty());
        test.set_size(clearly_trivial, 1.0);
        assert!(test.is_empty());
        test.set_size(0.01, clearly_trivial);
        assert!(test.is_empty());
        test.set_size(0.0, 0.0);
        assert!(test.is_empty());
        test.set_size(0.01, 0.01);
        assert!(!test.is_empty());
        // Now just one dimension at a time.
        test.set_width(clearly_trivial);
        assert!(test.is_empty());
        test.set_width(massize_dimension);
        test.set_height(clearly_trivial);
        assert!(test.is_empty());
        test.set_width(clearly_trivial);
        test.set_height(massize_dimension);
        assert!(test.is_empty());
        test.set_width(2.0);
        assert!(!test.is_empty());
    }

    #[test]
    fn clamps_to_zero() {
        let clearly_trivial = K_TRIVIAL / 2.0;
        let nearly_trivial = K_TRIVIAL * 1.5;
        let mut test = SizeF::new(clearly_trivial, 1.0);
        assert_eq!(0.0, test.width());
        assert_eq!(1.0, test.height());
        test.set_size(0.01, clearly_trivial);
        assert_eq!(0.01, test.width());
        assert_eq!(0.0, test.height());
        test.set_size(nearly_trivial, nearly_trivial);
        assert_eq!(nearly_trivial, test.width());
        assert_eq!(nearly_trivial, test.height());
        test.scale(0.5);
        assert_eq!(0.0, test.width());
        assert_eq!(0.0, test.height());
        test.set_size(0.0, 0.0);
        test.enlarge(clearly_trivial, clearly_trivial);
        test.enlarge(clearly_trivial, clearly_trivial);
        test.enlarge(clearly_trivial, clearly_trivial);
        assert_eq!(SizeF::new(0.0, 0.0), test);
    }

    #[test]
    fn consistent_clamping() {
        let mut resized = SizeF::default();
        resized.set_size(K_TRIVIAL, 0.0);
        assert_eq!(SizeF::new(K_TRIVIAL, 0.0), resized);
        resized.set_size(0.0, K_TRIVIAL);
        assert_eq!(SizeF::new(0.0, K_TRIVIAL), resized);
    }

    #[test]
    fn transpose() {
        let mut s = SizeF::new(1.5, 2.5);
        assert_eq!(SizeF::new(2.5, 1.5), transpose_size(s));
        s.transpose();
        assert_eq!(SizeF::new(2.5, 1.5), s);
    }

    #[test]
    fn next_and_area_and_aspect() {
        let mut s = SizeF::new(2.0, 4.0);
        s.set_to_next_width();
        assert!(s.width() > 2.0);
        assert_eq!(s.width(), 2.0_f32.next_up());
        let mut zero = SizeF::default();
        zero.set_to_next_height();
        assert_eq!(zero.height(), K_TRIVIAL.next_up());
        assert_eq!(SizeF::new(2.0, 4.0).get_area(), 8.0);
        assert_eq!(SizeF::new(2.0, 4.0).aspect_ratio(), 0.5);
    }

    #[test]
    fn scale_helpers() {
        assert_eq!(
            SizeF::new(3.0, 1.0),
            scale_size_uniform(SizeF::new(1.5, 0.5), 2.0)
        );
        assert_eq!(
            SizeF::new(3.0, 1.0),
            scale_size(SizeF::new(1.5, 0.5), 2.0, 2.0)
        );
        let mut s = SizeF::new(4.0, 8.0);
        s.inv_scale(2.0);
        assert_eq!(SizeF::new(2.0, 4.0), s);
        s.inv_scale_xy(2.0, 4.0);
        assert_eq!(SizeF::new(1.0, 1.0), s);
    }
}
