// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/size_f_unittest.cc`.

use ui_gfx_s1::geometry::size_f::transpose_size;
use ui_gfx_s1::geometry::{Size, SizeF};
use ui_gfx_s2::geometry::size_f::SizeFCc;

/// Mirrors the private `SizeF::kTrivial` threshold in `ui-gfx-s1`.
const K_TRIVIAL: f32 = 8.0 * f32::EPSILON;

#[test]
fn size_to_size_f() {
    // Check that explicit conversion from integer to float compiles.
    let a = Size::new(10, 20);
    assert_eq!(10.0, SizeF::from(a).width());
    assert_eq!(20.0, SizeF::from(a).height());
    let b = SizeF::new(10.0, 20.0);
    assert_eq!(b, SizeF::from(a));
}

#[test]
fn set_to_min_max() {
    let mut a = SizeF::new(3.5, 5.5);
    assert_eq!(SizeF::new(3.5, 5.5).to_string_cc(), a.to_string_cc());
    a.set_to_max(&SizeF::new(2.5, 4.5));
    assert_eq!(SizeF::new(3.5, 5.5).to_string_cc(), a.to_string_cc());
    a.set_to_max(&SizeF::new(3.5, 5.5));
    assert_eq!(SizeF::new(3.5, 5.5).to_string_cc(), a.to_string_cc());
    a.set_to_max(&SizeF::new(4.5, 2.5));
    assert_eq!(SizeF::new(4.5, 5.5).to_string_cc(), a.to_string_cc());
    a.set_to_max(&SizeF::new(8.5, 10.5));
    assert_eq!(SizeF::new(8.5, 10.5).to_string_cc(), a.to_string_cc());
    a.set_to_min(&SizeF::new(9.5, 11.5));
    assert_eq!(SizeF::new(8.5, 10.5).to_string_cc(), a.to_string_cc());
    a.set_to_min(&SizeF::new(8.5, 10.5));
    assert_eq!(SizeF::new(8.5, 10.5).to_string_cc(), a.to_string_cc());
    a.set_to_min(&SizeF::new(11.5, 9.5));
    assert_eq!(SizeF::new(8.5, 9.5).to_string_cc(), a.to_string_cc());
    a.set_to_min(&SizeF::new(7.5, 11.5));
    assert_eq!(SizeF::new(7.5, 9.5).to_string_cc(), a.to_string_cc());
    a.set_to_min(&SizeF::new(3.5, 5.5));
    assert_eq!(SizeF::new(3.5, 5.5).to_string_cc(), a.to_string_cc());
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

// These are the ramifications of the decision to keep the recorded size
// at zero for trivial sizes.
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

// These make sure the constructor and setter have the same effect on the
// boundary case. This claims to know the boundary, but not which way it goes.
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
fn to_string() {
    assert_eq!("1x2", SizeF::new(1.0, 2.0).to_string_cc());
    assert_eq!("1.03125x2.5", SizeF::new(1.03125, 2.5).to_string_cc());
}
