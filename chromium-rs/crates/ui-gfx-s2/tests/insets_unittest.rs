// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/insets_unittest.cc`.

use ui_gfx_s1::geometry::{Insets, Outsets, Size, Vector2d};
use ui_gfx_s2::geometry::insets::{
    scale_to_ceiled_insets, scale_to_floored_insets, scale_to_rounded_insets,
    scale_to_rounded_insets_uniform,
};
use ui_gfx_s2::geometry::insets_outsets_base::InsetsOutsetsBaseCc;
use ui_gfx_s2::geometry::Rect;

/// Mirrors `Insets().set_left_right(left, right).set_top_bottom(top, bottom)`,
/// applying the setters in the same order as the C++ chain.
fn lr_tb(left: i32, right: i32, top: i32, bottom: i32) -> Insets {
    let mut insets = Insets::default();
    insets.set_left_right(left, right);
    insets.set_top_bottom(top, bottom);
    insets
}

#[test]
fn default() {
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
    let mut expected = Insets::new(1);
    expected.set_top_bottom(3, 4);
    assert_eq!(insets, expected);
}

#[test]
fn set_top() {
    let mut insets = Insets::new(1);
    insets.set_top(2);
    assert_eq!(2, insets.top());
    assert_eq!(1, insets.left());
    assert_eq!(1, insets.bottom());
    assert_eq!(1, insets.right());
    let mut expected = Insets::new(1);
    expected.set_top(2);
    assert_eq!(insets, expected);
}

#[test]
fn set_bottom() {
    let mut insets = Insets::new(1);
    insets.set_bottom(2);
    assert_eq!(1, insets.top());
    assert_eq!(1, insets.left());
    assert_eq!(2, insets.bottom());
    assert_eq!(1, insets.right());
    let mut expected = Insets::new(1);
    expected.set_bottom(2);
    assert_eq!(insets, expected);
}

#[test]
fn set_left() {
    let mut insets = Insets::new(1);
    insets.set_left(2);
    assert_eq!(1, insets.top());
    assert_eq!(2, insets.left());
    assert_eq!(1, insets.bottom());
    assert_eq!(1, insets.right());
    let mut expected = Insets::new(1);
    expected.set_left(2);
    assert_eq!(insets, expected);
}

#[test]
fn set_right() {
    let mut insets = Insets::new(1);
    insets.set_right(2);
    assert_eq!(1, insets.top());
    assert_eq!(1, insets.left());
    assert_eq!(1, insets.bottom());
    assert_eq!(2, insets.right());
    let mut expected = Insets::new(1);
    expected.set_right(2);
    assert_eq!(insets, expected);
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
    let mut insets = lr_tb(2, 4, 1, 3);
    insets += lr_tb(6, 8, 5, 7);
    assert_eq!(6, insets.top());
    assert_eq!(8, insets.left());
    assert_eq!(10, insets.bottom());
    assert_eq!(12, insets.right());

    insets -= lr_tb(0, 2, -1, 1);
    assert_eq!(7, insets.top());
    assert_eq!(8, insets.left());
    assert_eq!(9, insets.bottom());
    assert_eq!(10, insets.right());

    insets = Insets::new(10) + lr_tb(5, -20, 10, 0);
    assert_eq!(20, insets.top());
    assert_eq!(15, insets.left());
    assert_eq!(10, insets.bottom());
    assert_eq!(-10, insets.right());

    insets = Insets::new(10) - lr_tb(5, -20, 10, 0);
    assert_eq!(0, insets.top());
    assert_eq!(5, insets.left());
    assert_eq!(10, insets.bottom());
    assert_eq!(30, insets.right());
}

#[test]
fn equality() {
    let insets1 = lr_tb(2, 4, 1, 3);
    let insets2 = Insets::default();
    // Test == and !=.
    assert!(insets1 != insets2);
    assert!(insets1 != insets2);
    let insets2 = lr_tb(2, 4, 1, 3);
    assert!(insets1 == insets2);
    assert!(!(insets1 != insets2));
}

#[test]
fn to_string() {
    let insets = lr_tb(2, 4, 1, 3);
    assert_eq!("x:2,4 y:1,3", insets.to_string_cc());
}

#[test]
fn offset() {
    let insets = lr_tb(2, 4, 1, 3);
    let rect = Rect::from_xywh(5, 6, 7, 8);
    let vector = Vector2d::new(9, 10);
    // Whether you inset then offset the rect, offset then inset the rect, or
    // offset the insets then apply to the rect, the outcome should be the same.
    let mut inset_first = rect;
    inset_first.inset(insets);
    inset_first.offset_by_vector(vector);

    let mut offset_first = rect;
    offset_first.offset_by_vector(vector);
    offset_first.inset(insets);

    let mut insets_with_offset = insets;
    insets_with_offset.offset(vector);

    assert_eq!(lr_tb(11, -5, 11, -7), insets_with_offset);
    assert_eq!(insets_with_offset, insets + vector);

    let mut inset_by_offset = rect;
    inset_by_offset.inset(insets_with_offset);
    assert_eq!(inset_first, offset_first);
    assert_eq!(inset_by_offset, inset_first);
}

#[test]
fn scale() {
    let in_ = lr_tb(5, 1, 7, 3);
    let mut test = scale_to_floored_insets(&in_, 2.5, 3.5);
    assert_eq!(lr_tb(12, 2, 24, 10), test);
    test = scale_to_floored_insets(&in_, 2.5, 2.5);
    assert_eq!(lr_tb(12, 2, 17, 7), test);

    test = scale_to_ceiled_insets(&in_, 2.5, 3.5);
    assert_eq!(lr_tb(13, 3, 25, 11), test);
    test = scale_to_ceiled_insets(&in_, 2.5, 2.5);
    assert_eq!(lr_tb(13, 3, 18, 8), test);

    test = scale_to_rounded_insets(&in_, 2.49, 3.49);
    assert_eq!(lr_tb(12, 2, 24, 10), test);
    test = scale_to_rounded_insets(&in_, 2.49, 2.49);
    assert_eq!(lr_tb(12, 2, 17, 7), test);

    test = scale_to_rounded_insets(&in_, 2.5, 3.5);
    assert_eq!(lr_tb(13, 3, 25, 11), test);
    test = scale_to_rounded_insets(&in_, 2.5, 2.5);
    assert_eq!(lr_tb(13, 3, 18, 8), test);
}

#[test]
fn scale_negative() {
    let in_ = lr_tb(-5, -1, -7, -3);
    let mut test = scale_to_floored_insets(&in_, 2.5, 3.5);
    assert_eq!(lr_tb(-13, -3, -25, -11), test);
    test = scale_to_floored_insets(&in_, 2.5, 2.5);
    assert_eq!(lr_tb(-13, -3, -18, -8), test);

    test = scale_to_ceiled_insets(&in_, 2.5, 3.5);
    assert_eq!(lr_tb(-12, -2, -24, -10), test);
    test = scale_to_ceiled_insets(&in_, 2.5, 2.5);
    assert_eq!(lr_tb(-12, -2, -17, -7), test);

    test = scale_to_rounded_insets(&in_, 2.49, 3.49);
    assert_eq!(lr_tb(-12, -2, -24, -10), test);
    test = scale_to_rounded_insets(&in_, 2.49, 2.49);
    assert_eq!(lr_tb(-12, -2, -17, -7), test);

    test = scale_to_rounded_insets(&in_, 2.5, 3.5);
    assert_eq!(lr_tb(-13, -3, -25, -11), test);
    test = scale_to_rounded_insets(&in_, 2.5, 2.5);
    assert_eq!(lr_tb(-13, -3, -18, -8), test);
}

#[test]
fn integer_overflow() {
    let int_max = i32::MAX;
    let width_height_test = Insets::new(int_max);
    assert_eq!(int_max, width_height_test.width());
    assert_eq!(int_max, width_height_test.height());

    let mut plus_test = Insets::new(int_max);
    plus_test += Insets::new(int_max);
    assert_eq!(Insets::new(int_max), plus_test);

    let negation_test = -Insets::new(i32::MIN);
    assert_eq!(Insets::new(int_max), negation_test);

    let mut scale_test = Insets::new(int_max);
    scale_test = scale_to_rounded_insets_uniform(&scale_test, 2.0);
    assert_eq!(Insets::new(int_max), scale_test);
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

    let mut scale_test = Insets::new(int_min);
    scale_test = scale_to_rounded_insets_uniform(&scale_test, 2.0);
    assert_eq!(Insets::new(int_min), scale_test);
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
    let set_all_test = lr_tb(int_max, 20, 10, int_max);
    assert_eq!(lr_tb(int_max, 0, 10, int_max - 10), set_all_test);
}

#[test]
fn integer_overflow_offset() {
    let int_max = i32::MAX;
    let max_vector = Vector2d::new(int_max, int_max);
    let mut insets = lr_tb(2, 4, 1, 3);
    insets.offset(max_vector);
    assert_eq!(lr_tb(int_max, 4 - int_max, int_max, 3 - int_max), insets);
}

#[test]
fn integer_underflow_offset() {
    let int_min = i32::MIN;
    let min_vector = Vector2d::new(int_min, int_min);
    let mut insets = Insets::new(-10);
    insets.offset(min_vector);
    assert_eq!(
        lr_tb(int_min, -10 - int_min, int_min, -10 - int_min),
        insets
    );
}

#[test]
fn size() {
    let insets = lr_tb(2, 4, 1, 3);
    assert_eq!(Size::new(6, 4), insets.size());
}

#[test]
fn set_to_max() {
    let mut insets = Insets::default();
    insets.set_to_max(&lr_tb(2, 4, -1, -3));
    assert_eq!(lr_tb(2, 4, 0, 0), insets);

    insets.set_to_max(&Insets::default());
    assert_eq!(lr_tb(2, 4, 0, 0), insets);

    insets.set_to_max(&lr_tb(0, 0, 1, 3));
    assert_eq!(lr_tb(2, 4, 1, 3), insets);

    insets.set_to_max(&lr_tb(30, 50, 20, 40));
    assert_eq!(lr_tb(30, 50, 20, 40), insets);

    let mut insets1 = lr_tb(-2, -4, -2, -4);
    insets1.set_to_max(&Insets::default());
    assert_eq!(Insets::default(), insets1);
}

#[test]
fn conversion_from_to_outsets() {
    let insets = lr_tb(2, 4, -1, -3);
    let mut expected = Outsets::default();
    expected.set_left_right(-2, -4);
    expected.set_top_bottom(1, 3);
    assert_eq!(expected, insets.to_outsets());
    assert_eq!(insets, insets.to_outsets().to_insets());
}
