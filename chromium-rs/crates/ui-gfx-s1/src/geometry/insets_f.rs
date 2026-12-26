// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Floating point insets: the space inside a rectangle's edges.

use std::ops::{Add, Sub};

insets_outsets_f_base!(
    /// The space inside each edge of a rectangle, with floating point values.
    InsetsF
);

/// Scales the insets by separate x and y factors.
pub fn scale_insets(mut i: InsetsF, x_scale: f32, y_scale: f32) -> InsetsF {
    i.scale_xy(x_scale, y_scale);
    i
}

/// Scales the insets by one factor for all edges.
pub fn scale_insets_uniform(i: &InsetsF, scale: f32) -> InsetsF {
    scale_insets(*i, scale, scale)
}

impl Add for InsetsF {
    type Output = Self;

    fn add(mut self, rhs: Self) -> Self {
        self += rhs;
        self
    }
}

impl Sub for InsetsF {
    type Output = Self;

    fn sub(mut self, rhs: Self) -> Self {
        self -= rhs;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Within 4 units in the last place, as EXPECT_FLOAT_EQ.
    fn float_eq(a: f32, b: f32) -> bool {
        a == b || ((a.to_bits() as i64 - b.to_bits() as i64).abs() <= 4 && (a < 0.0) == (b < 0.0))
    }

    #[test]
    fn default_is_zero() {
        let insets = InsetsF::default();
        assert_eq!(0.0, insets.top());
        assert_eq!(0.0, insets.left());
        assert_eq!(0.0, insets.bottom());
        assert_eq!(0.0, insets.right());
    }

    #[test]
    fn tlbr_and_vh() {
        let insets = InsetsF::tlbr(1.25, 2.5, 3.75, 4.875);
        assert_eq!(1.25, insets.top());
        assert_eq!(2.5, insets.left());
        assert_eq!(3.75, insets.bottom());
        assert_eq!(4.875, insets.right());
        let insets = InsetsF::vh(1.25, 2.5);
        assert_eq!(1.25, insets.top());
        assert_eq!(2.5, insets.left());
        assert_eq!(1.25, insets.bottom());
        assert_eq!(2.5, insets.right());
    }

    #[test]
    fn single_edge_setters() {
        let mut insets = InsetsF::new(1.5);
        insets.set_top(2.75);
        assert_eq!(
            (2.75, 1.5, 1.5, 1.5),
            (insets.top(), insets.left(), insets.bottom(), insets.right())
        );
        let mut insets = InsetsF::new(1.5);
        insets.set_bottom(2.75);
        assert_eq!(
            (1.5, 1.5, 2.75, 1.5),
            (insets.top(), insets.left(), insets.bottom(), insets.right())
        );
        let mut insets = InsetsF::new(1.5);
        insets.set_left(2.75);
        assert_eq!(
            (1.5, 2.75, 1.5, 1.5),
            (insets.top(), insets.left(), insets.bottom(), insets.right())
        );
        let mut insets = InsetsF::new(1.5);
        insets.set_right(2.75);
        assert_eq!(
            (1.5, 1.5, 1.5, 2.75),
            (insets.top(), insets.left(), insets.bottom(), insets.right())
        );
    }

    #[test]
    fn width_height_and_is_empty() {
        let mut insets = InsetsF::default();
        assert_eq!(0.0, insets.width());
        assert_eq!(0.0, insets.height());
        assert!(insets.is_empty());
        insets.set_left(3.5).set_right(4.25);
        assert_eq!(7.75, insets.width());
        assert_eq!(0.0, insets.height());
        assert!(!insets.is_empty());
        insets
            .set_left(0.0)
            .set_right(0.0)
            .set_top(1.5)
            .set_bottom(2.75);
        assert_eq!(0.0, insets.width());
        assert_eq!(4.25, insets.height());
        assert!(!insets.is_empty());
        insets.set_left(4.25).set_right(5.0);
        assert_eq!(9.25, insets.width());
        assert_eq!(4.25, insets.height());
        assert!(!insets.is_empty());
    }

    #[test]
    fn transpose() {
        let mut insets = InsetsF::tlbr(1.25, 2.5, 3.75, 4.875);
        insets.transpose();
        assert_eq!(insets, InsetsF::tlbr(2.5, 1.25, 4.875, 3.75));
        insets = InsetsF::default();
        insets.transpose();
        assert_eq!(insets, InsetsF::default());
    }

    #[test]
    fn operators() {
        let mut insets = InsetsF::default();
        insets
            .set_left(2.5)
            .set_right(4.1)
            .set_top(1.0)
            .set_bottom(3.3);
        let mut plus = InsetsF::default();
        plus.set_left(6.7)
            .set_right(8.5)
            .set_top(5.8)
            .set_bottom(7.6);
        insets += plus;
        assert!(float_eq(6.8, insets.top()));
        assert!(float_eq(9.2, insets.left()));
        assert!(float_eq(10.9, insets.bottom()));
        assert!(float_eq(12.6, insets.right()));
        let mut minus = InsetsF::default();
        minus
            .set_left(0.0)
            .set_right(2.2)
            .set_top(-1.0)
            .set_bottom(1.1);
        insets -= minus;
        assert!(float_eq(7.8, insets.top()));
        assert!(float_eq(9.2, insets.left()));
        assert!(float_eq(9.8, insets.bottom()));
        assert!(float_eq(10.4, insets.right()));
        let mut other = InsetsF::default();
        other
            .set_left(5.0)
            .set_right(-20.2)
            .set_top(5.5)
            .set_bottom(0.0);
        let mut base = InsetsF::default();
        base.set_left(10.1)
            .set_right(10.001)
            .set_top(10.0)
            .set_bottom(10.01);
        insets = base + other;
        assert!(float_eq(15.5, insets.top()));
        assert!(float_eq(15.1, insets.left()));
        assert!(float_eq(10.01, insets.bottom()));
        assert!(float_eq(-10.199, insets.right()));
        insets = base - other;
        assert!(float_eq(4.5, insets.top()));
        assert!(float_eq(5.1, insets.left()));
        assert!(float_eq(10.01, insets.bottom()));
        assert!(float_eq(30.201, insets.right()));
    }

    #[test]
    fn equality() {
        let mut insets1 = InsetsF::default();
        insets1
            .set_left(2.2)
            .set_right(4.4)
            .set_top(1.1)
            .set_bottom(3.3);
        let mut insets2 = InsetsF::default();
        assert!(insets1 != insets2);
        insets2
            .set_left(2.2)
            .set_right(4.4)
            .set_top(1.1)
            .set_bottom(3.3);
        assert!(insets1 == insets2);
    }

    #[test]
    fn scale() {
        let mut in_ = InsetsF::default();
        in_.set_left(5.0)
            .set_right(1.0)
            .set_top(7.0)
            .set_bottom(3.0);
        let testf = scale_insets(in_, 2.5, 3.5);
        let mut expected = InsetsF::default();
        expected
            .set_left(12.5)
            .set_right(2.5)
            .set_top(24.5)
            .set_bottom(10.5);
        assert_eq!(expected, testf);
        let testf = scale_insets_uniform(&in_, 2.5);
        let mut expected = InsetsF::default();
        expected
            .set_left(12.5)
            .set_right(2.5)
            .set_top(17.5)
            .set_bottom(7.5);
        assert_eq!(expected, testf);
        in_.scale_xy(2.5, 3.5);
        assert_eq!(expected_after_xy(), in_);
        in_.scale(-2.5);
        let mut expected = InsetsF::default();
        expected
            .set_left(-31.25)
            .set_right(-6.25)
            .set_top(-61.25)
            .set_bottom(-26.25);
        assert_eq!(expected, in_);
    }

    fn expected_after_xy() -> InsetsF {
        let mut expected = InsetsF::default();
        expected
            .set_left(12.5)
            .set_right(2.5)
            .set_top(24.5)
            .set_bottom(10.5);
        expected
    }

    #[test]
    fn scale_negative() {
        let mut in_ = InsetsF::default();
        in_.set_left(-5.0)
            .set_right(-1.0)
            .set_top(-7.0)
            .set_bottom(-3.0);
        let testf = scale_insets(in_, 2.5, 3.5);
        let mut expected = InsetsF::default();
        expected
            .set_left(-12.5)
            .set_right(-2.5)
            .set_top(-24.5)
            .set_bottom(-10.5);
        assert_eq!(expected, testf);
        let testf = scale_insets_uniform(&in_, 2.5);
        let mut expected = InsetsF::default();
        expected
            .set_left(-12.5)
            .set_right(-2.5)
            .set_top(-17.5)
            .set_bottom(-7.5);
        assert_eq!(expected, testf);
        in_.scale_xy(2.5, 3.5);
        assert_eq!(expected_after_xy_negative(), in_);
        in_.scale(-2.5);
        let mut expected = InsetsF::default();
        expected
            .set_left(31.25)
            .set_right(6.25)
            .set_top(61.25)
            .set_bottom(26.25);
        assert_eq!(expected, in_);
    }

    fn expected_after_xy_negative() -> InsetsF {
        let mut expected = InsetsF::default();
        expected
            .set_left(-12.5)
            .set_right(-2.5)
            .set_top(-24.5)
            .set_bottom(-10.5);
        expected
    }

    #[test]
    fn set_to_max() {
        let mut insets = InsetsF::default();
        let mut other = InsetsF::default();
        other
            .set_left(2.5)
            .set_right(4.5)
            .set_top(-1.25)
            .set_bottom(-2.5);
        insets.set_to_max(&other);
        let mut expected = InsetsF::default();
        expected.set_left(2.5).set_right(4.5);
        assert_eq!(expected, insets);
        insets.set_to_max(&InsetsF::default());
        assert_eq!(expected, insets);
        let mut other = InsetsF::default();
        other.set_top(1.25).set_bottom(3.75);
        insets.set_to_max(&other);
        expected.set_top(1.25).set_bottom(3.75);
        assert_eq!(expected, insets);
        let mut other = InsetsF::default();
        other
            .set_left(30.0)
            .set_right(50.0)
            .set_top(20.0)
            .set_bottom(40.0);
        insets.set_to_max(&other);
        let mut expected = InsetsF::default();
        expected
            .set_left(30.0)
            .set_right(50.0)
            .set_top(20.0)
            .set_bottom(40.0);
        assert_eq!(expected, insets);
        let mut insets1 = InsetsF::default();
        insets1
            .set_left(-2.0)
            .set_right(-4.0)
            .set_top(-1.0)
            .set_bottom(-3.0);
        insets1.set_to_max(&InsetsF::default());
        assert_eq!(InsetsF::default(), insets1);
    }

    #[test]
    fn outsets_f_negation_round_trip() {
        let mut insets = InsetsF::default();
        insets
            .set_left(2.5)
            .set_right(4.5)
            .set_top(-1.25)
            .set_bottom(-2.5);
        let outsets = -insets;
        assert_eq!(-2.5, outsets.left());
        assert_eq!(-4.5, outsets.right());
        assert_eq!(1.25, outsets.top());
        assert_eq!(2.5, outsets.bottom());
    }
}
