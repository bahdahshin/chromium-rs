// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/insets_f_unittest.cc`.
//!
//! The `ToString` test is not ported: `InsetsF::ToString` lives in
//! `insets_outsets_f_base.h`, which is outside this slice.

use ui_gfx_s1::geometry::insets_f::scale_insets;
use ui_gfx_s1::geometry::{InsetsF, OutsetsF};
use ui_gfx_s2::geometry::insets_f::InsetsFCc;

/// Approximates gtest's `EXPECT_FLOAT_EQ` (within 4 ULPs).
fn float_eq(a: f32, b: f32) -> bool {
    if a == b {
        return true;
    }
    if a.is_nan() || b.is_nan() {
        return false;
    }
    let diff = (a - b).abs();
    let largest = a.abs().max(b.abs());
    diff <= largest * 4.0 * f32::EPSILON || diff <= f32::MIN_POSITIVE * 4.0
}

fn assert_float_eq(expected: f32, actual: f32) {
    assert!(
        float_eq(expected, actual),
        "expected {expected}, got {actual}"
    );
}

/// Mirrors `InsetsF().set_left(l).set_right(r).set_top(t).set_bottom(b)`,
/// applying the setters in the same order as the C++ chain.
fn lrtb(left: f32, right: f32, top: f32, bottom: f32) -> InsetsF {
    let mut insets = InsetsF::default();
    insets.set_left(left);
    insets.set_right(right);
    insets.set_top(top);
    insets.set_bottom(bottom);
    insets
}

#[test]
fn default() {
    let insets = InsetsF::default();
    assert_eq!(0.0, insets.top());
    assert_eq!(0.0, insets.left());
    assert_eq!(0.0, insets.bottom());
    assert_eq!(0.0, insets.right());
}

#[test]
fn tlbr() {
    let insets = InsetsF::tlbr(1.25, 2.5, 3.75, 4.875);
    assert_eq!(1.25, insets.top());
    assert_eq!(2.5, insets.left());
    assert_eq!(3.75, insets.bottom());
    assert_eq!(4.875, insets.right());
}

#[test]
fn vh() {
    let insets = InsetsF::vh(1.25, 2.5);
    assert_eq!(1.25, insets.top());
    assert_eq!(2.5, insets.left());
    assert_eq!(1.25, insets.bottom());
    assert_eq!(2.5, insets.right());
}

#[test]
fn set_top() {
    let mut insets = InsetsF::new(1.5);
    insets.set_top(2.75);
    assert_eq!(2.75, insets.top());
    assert_eq!(1.5, insets.left());
    assert_eq!(1.5, insets.bottom());
    assert_eq!(1.5, insets.right());
    let mut expected = InsetsF::new(1.5);
    expected.set_top(2.75);
    assert_eq!(insets, expected);
}

#[test]
fn set_bottom() {
    let mut insets = InsetsF::new(1.5);
    insets.set_bottom(2.75);
    assert_eq!(1.5, insets.top());
    assert_eq!(1.5, insets.left());
    assert_eq!(2.75, insets.bottom());
    assert_eq!(1.5, insets.right());
    let mut expected = InsetsF::new(1.5);
    expected.set_bottom(2.75);
    assert_eq!(insets, expected);
}

#[test]
fn set_left() {
    let mut insets = InsetsF::new(1.5);
    insets.set_left(2.75);
    assert_eq!(1.5, insets.top());
    assert_eq!(2.75, insets.left());
    assert_eq!(1.5, insets.bottom());
    assert_eq!(1.5, insets.right());
    let mut expected = InsetsF::new(1.5);
    expected.set_left(2.75);
    assert_eq!(insets, expected);
}

#[test]
fn set_right() {
    let mut insets = InsetsF::new(1.5);
    insets.set_right(2.75);
    assert_eq!(1.5, insets.top());
    assert_eq!(1.5, insets.left());
    assert_eq!(1.5, insets.bottom());
    assert_eq!(2.75, insets.right());
    let mut expected = InsetsF::new(1.5);
    expected.set_right(2.75);
    assert_eq!(insets, expected);
}

#[test]
fn width_height_and_is_empty() {
    let mut insets = InsetsF::default();
    assert_eq!(0.0, insets.width());
    assert_eq!(0.0, insets.height());
    assert!(insets.is_empty());

    insets.set_left(3.5);
    insets.set_right(4.25);
    assert_eq!(7.75, insets.width());
    assert_eq!(0.0, insets.height());
    assert!(!insets.is_empty());

    insets.set_left(0.0);
    insets.set_right(0.0);
    insets.set_top(1.5);
    insets.set_bottom(2.75);
    assert_eq!(0.0, insets.width());
    assert_eq!(4.25, insets.height());
    assert!(!insets.is_empty());

    insets.set_left(4.25);
    insets.set_right(5.0);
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
    let mut insets = lrtb(2.5, 4.1, 1.0, 3.3);
    insets += lrtb(6.7, 8.5, 5.8, 7.6);
    assert_float_eq(6.8, insets.top());
    assert_float_eq(9.2, insets.left());
    assert_float_eq(10.9, insets.bottom());
    assert_float_eq(12.6, insets.right());

    insets -= lrtb(0.0, 2.2, -1.0, 1.1);
    assert_float_eq(7.8, insets.top());
    assert_float_eq(9.2, insets.left());
    assert_float_eq(9.8, insets.bottom());
    assert_float_eq(10.4, insets.right());

    insets = lrtb(10.1, 10.001, 10.0, 10.01) + lrtb(5.0, -20.2, 5.5, 0.0);
    assert_float_eq(15.5, insets.top());
    assert_float_eq(15.1, insets.left());
    assert_float_eq(10.01, insets.bottom());
    assert_float_eq(-10.199, insets.right());

    insets = lrtb(10.1, 10.001, 10.0, 10.01) - lrtb(5.0, -20.2, 5.5, 0.0);
    assert_float_eq(4.5, insets.top());
    assert_float_eq(5.1, insets.left());
    assert_float_eq(10.01, insets.bottom());
    assert_float_eq(30.201, insets.right());
}

#[test]
fn equality() {
    let insets1 = lrtb(2.2, 4.4, 1.1, 3.3);
    let insets2 = InsetsF::default();
    // Test == and !=.
    assert!(insets1 != insets2);
    let insets2 = lrtb(2.2, 4.4, 1.1, 3.3);
    assert!(insets1 == insets2);
    assert!(!(insets1 != insets2));
}

#[test]
fn scale() {
    let mut in_ = lrtb(5.0, 1.0, 7.0, 3.0);
    let mut testf = scale_insets(in_, 2.5, 3.5);
    assert_eq!(lrtb(12.5, 2.5, 24.5, 10.5), testf);
    testf = scale_insets(in_, 2.5, 2.5);
    assert_eq!(lrtb(12.5, 2.5, 17.5, 7.5), testf);

    in_ = scale_insets(in_, 2.5, 3.5);
    assert_eq!(lrtb(12.5, 2.5, 24.5, 10.5), in_);
    in_ = scale_insets(in_, -2.5, -2.5);
    assert_eq!(lrtb(-31.25, -6.25, -61.25, -26.25), in_);
}

#[test]
fn scale_negative() {
    let mut in_ = lrtb(-5.0, -1.0, -7.0, -3.0);
    let mut testf = scale_insets(in_, 2.5, 3.5);
    assert_eq!(lrtb(-12.5, -2.5, -24.5, -10.5), testf);
    testf = scale_insets(in_, 2.5, 2.5);
    assert_eq!(lrtb(-12.5, -2.5, -17.5, -7.5), testf);

    in_ = scale_insets(in_, 2.5, 3.5);
    assert_eq!(lrtb(-12.5, -2.5, -24.5, -10.5), in_);
    in_ = scale_insets(in_, -2.5, -2.5);
    assert_eq!(lrtb(31.25, 6.25, 61.25, 26.25), in_);
}

#[test]
fn set_to_max() {
    let mut insets = InsetsF::default();
    insets.set_to_max(&lrtb(2.5, 4.5, -1.25, -2.5));
    assert_eq!(lrtb(2.5, 4.5, 0.0, 0.0), insets);

    insets.set_to_max(&InsetsF::default());
    assert_eq!(lrtb(2.5, 4.5, 0.0, 0.0), insets);

    let mut top_bottom = InsetsF::default();
    top_bottom.set_top(1.25);
    top_bottom.set_bottom(3.75);
    insets.set_to_max(&top_bottom);
    assert_eq!(lrtb(2.5, 4.5, 1.25, 3.75), insets);

    insets.set_to_max(&lrtb(30.0, 50.0, 20.0, 40.0));
    assert_eq!(lrtb(30.0, 50.0, 20.0, 40.0), insets);

    let mut insets1 = lrtb(-2.0, -4.0, -1.0, -3.0);
    insets1.set_to_max(&InsetsF::default());
    assert_eq!(InsetsF::default(), insets1);
}

#[test]
fn conversion_from_to_outsets_f() {
    let insets = lrtb(2.5, 4.5, -1.25, -2.5);
    assert_eq!(lrtb_outsets(-2.5, -4.5, 1.25, 2.5), insets.to_outsets());
    assert_eq!(insets, insets.to_outsets().to_insets());
}

/// Mirrors `OutsetsF().set_left(l).set_right(r).set_top(t).set_bottom(b)`.
fn lrtb_outsets(left: f32, right: f32, top: f32, bottom: f32) -> OutsetsF {
    let mut outsets = OutsetsF::default();
    outsets.set_left(left);
    outsets.set_right(right);
    outsets.set_top(top);
    outsets.set_bottom(bottom);
    outsets
}
