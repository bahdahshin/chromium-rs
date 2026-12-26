// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Integer insets: the space inside a rectangle's edges.

use std::ops::{Add, Sub};

use crate::geometry::insets_f::InsetsF;
use crate::geometry::outsets::Outsets;
use crate::geometry::vector2d::Vector2d;

insets_outsets_base!(
    /// The space inside each edge of a rectangle, with integer values.
    Insets
);

impl Insets {
    /// Conversion from `Insets` to `Outsets` negates all components.
    pub fn to_outsets(&self) -> Outsets {
        let mut result = Outsets::default();
        result
            .set_left_right(self.left().wrapping_neg(), self.right().wrapping_neg())
            .set_top_bottom(self.top().wrapping_neg(), self.bottom().wrapping_neg());
        result
    }

    /// Adjusts the vertical and horizontal dimensions by the values in
    /// `vector`. Offsetting insets before applying them to a rectangle is the
    /// same as offsetting the rectangle, then applying the insets.
    pub fn offset(&mut self, vector: Vector2d) {
        self.set_left_right(
            self.left().saturating_add(vector.x()),
            self.right().saturating_sub(vector.x()),
        );
        self.set_top_bottom(
            self.top().saturating_add(vector.y()),
            self.bottom().saturating_sub(vector.y()),
        );
    }
}

impl From<Insets> for InsetsF {
    fn from(insets: Insets) -> Self {
        let mut result = InsetsF::default();
        result
            .set_top(insets.top() as f32)
            .set_left(insets.left() as f32)
            .set_bottom(insets.bottom() as f32)
            .set_right(insets.right() as f32);
        result
    }
}

impl Add for Insets {
    type Output = Self;

    fn add(mut self, rhs: Self) -> Self {
        self += rhs;
        self
    }
}

impl Sub for Insets {
    type Output = Self;

    fn sub(mut self, rhs: Self) -> Self {
        self -= rhs;
        self
    }
}

impl Add<Vector2d> for Insets {
    type Output = Self;

    fn add(mut self, offset: Vector2d) -> Self {
        self.offset(offset);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::size::Size;

    #[test]
    fn default_is_zero() {
        let insets = Insets::default();
        assert_eq!(0, insets.top());
        assert_eq!(0, insets.left());
        assert_eq!(0, insets.bottom());
        assert_eq!(0, insets.right());
    }

    #[test]
    fn tlbr() {
        let insets = Insets::tlbr(1, 2, 3, 4);
        assert_eq!(1, insets.top());
        assert_eq!(2, insets.left());
        assert_eq!(3, insets.bottom());
        assert_eq!(4, insets.right());
    }

    #[test]
    fn vh() {
        let insets = Insets::vh(1, 2);
        assert_eq!(1, insets.top());
        assert_eq!(2, insets.left());
        assert_eq!(1, insets.bottom());
        assert_eq!(2, insets.right());
    }

    #[test]
    fn set_left_right() {
        let mut insets = Insets::new(1);
        insets.set_left_right(3, 4);
        assert_eq!(1, insets.top());
        assert_eq!(3, insets.left());
        assert_eq!(1, insets.bottom());
        assert_eq!(4, insets.right());
        let mut expected = Insets::new(1);
        expected.set_left_right(3, 4);
        assert_eq!(insets, expected);
    }

    #[test]
    fn set_top_bottom() {
        let mut insets = Insets::new(1);
        insets.set_top_bottom(3, 4);
        assert_eq!(3, insets.top());
        assert_eq!(1, insets.left());
        assert_eq!(4, insets.bottom());
        assert_eq!(1, insets.right());
    }

    #[test]
    fn single_edge_setters() {
        let mut insets = Insets::new(1);
        insets.set_top(2);
        assert_eq!(
            (2, 1, 1, 1),
            (insets.top(), insets.left(), insets.bottom(), insets.right())
        );
        let mut insets = Insets::new(1);
        insets.set_bottom(2);
        assert_eq!(
            (1, 1, 2, 1),
            (insets.top(), insets.left(), insets.bottom(), insets.right())
        );
        let mut insets = Insets::new(1);
        insets.set_left(2);
        assert_eq!(
            (1, 2, 1, 1),
            (insets.top(), insets.left(), insets.bottom(), insets.right())
        );
        let mut insets = Insets::new(1);
        insets.set_right(2);
        assert_eq!(
            (1, 1, 1, 2),
            (insets.top(), insets.left(), insets.bottom(), insets.right())
        );
    }

    #[test]
    fn width_height_and_is_empty() {
        let mut insets = Insets::default();
        assert_eq!(0, insets.width());
        assert_eq!(0, insets.height());
        assert!(insets.is_empty());
        insets.set_left_right(3, 4);
        assert_eq!(7, insets.width());
        assert_eq!(0, insets.height());
        assert!(!insets.is_empty());
        insets.set_left_right(0, 0);
        insets.set_top_bottom(1, 2);
        assert_eq!(0, insets.width());
        assert_eq!(3, insets.height());
        assert!(!insets.is_empty());
        insets.set_left_right(4, 5);
        assert_eq!(9, insets.width());
        assert_eq!(3, insets.height());
        assert!(!insets.is_empty());
    }

    #[test]
    fn transpose() {
        let mut insets = Insets::tlbr(1, 2, 3, 4);
        insets.transpose();
        assert_eq!(insets, Insets::tlbr(2, 1, 4, 3));
        insets = Insets::default();
        insets.transpose();
        assert_eq!(insets, Insets::default());
    }

    #[test]
    fn operators() {
        let mut insets = Insets::default();
        insets.set_left_right(2, 4).set_top_bottom(1, 3);
        let mut plus = Insets::default();
        plus.set_left_right(6, 8).set_top_bottom(5, 7);
        insets += plus;
        assert_eq!(6, insets.top());
        assert_eq!(8, insets.left());
        assert_eq!(10, insets.bottom());
        assert_eq!(12, insets.right());
        let mut minus = Insets::default();
        minus.set_left_right(0, 2).set_top_bottom(-1, 1);
        insets -= minus;
        assert_eq!(7, insets.top());
        assert_eq!(8, insets.left());
        assert_eq!(9, insets.bottom());
        assert_eq!(10, insets.right());
        let mut other = Insets::default();
        other.set_left_right(5, -20).set_top_bottom(10, 0);
        insets = Insets::new(10) + other;
        assert_eq!(20, insets.top());
        assert_eq!(15, insets.left());
        assert_eq!(10, insets.bottom());
        assert_eq!(-10, insets.right());
        insets = Insets::new(10) - other;
        assert_eq!(0, insets.top());
        assert_eq!(5, insets.left());
        assert_eq!(10, insets.bottom());
        assert_eq!(30, insets.right());
    }

    #[test]
    fn equality() {
        let mut insets1 = Insets::default();
        insets1.set_left_right(2, 4).set_top_bottom(1, 3);
        let mut insets2 = Insets::default();
        assert!(insets1 != insets2);
        insets2.set_left_right(2, 4).set_top_bottom(1, 3);
        assert!(insets1 == insets2);
    }

    #[test]
    fn offset_insets() {
        let mut insets = Insets::default();
        insets.set_left_right(2, 4).set_top_bottom(1, 3);
        let vector = Vector2d::new(9, 10);
        let mut insets_with_offset = insets;
        insets_with_offset.offset(vector);
        let mut expected = Insets::default();
        expected.set_left_right(11, -5).set_top_bottom(11, -7);
        assert_eq!(expected, insets_with_offset);
        assert_eq!(insets_with_offset, insets + vector);
    }

    #[test]
    fn integer_overflow() {
        let int_min = i32::MIN;
        let int_max = i32::MAX;
        let width_height_test = Insets::new(int_max);
        assert_eq!(int_max, width_height_test.width());
        assert_eq!(int_max, width_height_test.height());
        let mut plus_test = Insets::new(int_max);
        plus_test += Insets::new(int_max);
        assert_eq!(Insets::new(int_max), plus_test);
        let negation_test = -Insets::new(int_min);
        assert_eq!(Insets::new(int_max), negation_test);
    }

    #[test]
    fn integer_underflow() {
        let int_min = i32::MIN;
        let int_max = i32::MAX;
        let width_height_test = Insets::new(int_min);
        assert_eq!(int_min, width_height_test.width());
        assert_eq!(int_min, width_height_test.height());
        let mut minus_test = Insets::new(int_min);
        minus_test -= Insets::new(int_max);
        assert_eq!(Insets::new(int_min), minus_test);
    }

    #[test]
    fn integer_overflow_set_variants() {
        let int_max = i32::MAX;
        let mut set_test = Insets::new(20);
        set_test.set_top(int_max);
        assert_eq!(int_max, set_test.top());
        assert_eq!(0, set_test.bottom());
        set_test.set_left(int_max);
        assert_eq!(int_max, set_test.left());
        assert_eq!(0, set_test.right());
        set_test = Insets::new(30);
        set_test.set_bottom(int_max);
        assert_eq!(int_max - 30, set_test.bottom());
        assert_eq!(30, set_test.top());
        set_test.set_right(int_max);
        assert_eq!(int_max - 30, set_test.right());
        assert_eq!(30, set_test.left());
    }

    #[test]
    fn integer_underflow_set_variants() {
        let int_min = i32::MIN;
        let mut set_test = Insets::new(-20);
        set_test.set_top(int_min);
        assert_eq!(int_min, set_test.top());
        assert_eq!(0, set_test.bottom());
        set_test.set_left(int_min);
        assert_eq!(int_min, set_test.left());
        assert_eq!(0, set_test.right());
        set_test = Insets::new(-30);
        set_test.set_bottom(int_min);
        assert_eq!(int_min + 30, set_test.bottom());
        assert_eq!(-30, set_test.top());
        set_test.set_right(int_min);
        assert_eq!(int_min + 30, set_test.right());
        assert_eq!(-30, set_test.left());
    }

    #[test]
    fn integer_overflow_set() {
        let int_max = i32::MAX;
        let mut set_all_test = Insets::default();
        set_all_test
            .set_left_right(int_max, 20)
            .set_top_bottom(10, int_max);
        let mut expected = Insets::default();
        expected
            .set_left_right(int_max, 0)
            .set_top_bottom(10, int_max - 10);
        assert_eq!(expected, set_all_test);
    }

    #[test]
    fn integer_overflow_offset() {
        let int_max = i32::MAX;
        let max_vector = Vector2d::new(int_max, int_max);
        let mut insets = Insets::default();
        insets.set_left_right(2, 4).set_top_bottom(1, 3);
        insets.offset(max_vector);
        let mut expected = Insets::default();
        expected
            .set_left_right(int_max, 4 - int_max)
            .set_top_bottom(int_max, 3 - int_max);
        assert_eq!(expected, insets);
    }

    #[test]
    fn integer_underflow_offset() {
        let int_min = i32::MIN;
        let min_vector = Vector2d::new(int_min, int_min);
        let mut insets = Insets::new(-10);
        insets.offset(min_vector);
        let mut expected = Insets::default();
        expected
            .set_left_right(int_min, -10 - int_min)
            .set_top_bottom(int_min, -10 - int_min);
        assert_eq!(expected, insets);
    }

    #[test]
    fn size() {
        let mut insets = Insets::default();
        insets.set_left_right(2, 4).set_top_bottom(1, 3);
        assert_eq!(Size::new(6, 4), insets.size());
    }

    #[test]
    fn set_to_max() {
        let mut insets = Insets::default();
        let mut other = Insets::default();
        other.set_left_right(2, 4).set_top_bottom(-1, -3);
        insets.set_to_max(&other);
        let mut expected = Insets::default();
        expected.set_left_right(2, 4);
        assert_eq!(expected, insets);
        insets.set_to_max(&Insets::default());
        assert_eq!(expected, insets);
        let mut other = Insets::default();
        other.set_top_bottom(1, 3);
        insets.set_to_max(&other);
        expected.set_top_bottom(1, 3);
        assert_eq!(expected, insets);
        let mut other = Insets::default();
        other.set_left_right(30, 50).set_top_bottom(20, 40);
        insets.set_to_max(&other);
        let mut expected = Insets::default();
        expected.set_left_right(30, 50).set_top_bottom(20, 40);
        assert_eq!(expected, insets);
        let mut insets1 = Insets::default();
        insets1.set_left_right(-2, -4).set_top_bottom(-2, -4);
        insets1.set_to_max(&Insets::default());
        assert_eq!(Insets::default(), insets1);
    }

    #[test]
    fn conversion_from_and_to_outsets() {
        let mut insets = Insets::default();
        insets.set_left_right(2, 4).set_top_bottom(-1, -3);
        let mut expected = Outsets::default();
        expected.set_left_right(-2, -4).set_top_bottom(1, 3);
        assert_eq!(expected, insets.to_outsets());
        assert_eq!(insets, insets.to_outsets().to_insets());
    }

    #[test]
    fn to_insets_f() {
        let mut insets = Insets::default();
        insets.set_left_right(2, 4).set_top_bottom(1, 3);
        let f = InsetsF::from(insets);
        assert_eq!(f, InsetsF::tlbr(1.0, 2.0, 3.0, 4.0));
    }
}
