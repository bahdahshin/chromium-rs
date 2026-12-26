// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/vector2d_f_unittest.cc`.

use ui_gfx_s1::geometry::{Vector2d, Vector2dF};
use ui_gfx_s2::geometry::vector2d_f::{scale_vector2d, Vector2dFCc};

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

fn assert_near(expected: f32, actual: f32, tolerance: f32) {
    assert!(
        (expected - actual).abs() <= tolerance,
        "expected {expected} +/- {tolerance}, got {actual}"
    );
}

#[test]
fn vector2d_to_vector2d_f() {
    let i = Vector2d::new(3, 4);
    let f = Vector2dF::from(i);
    assert_eq!(Vector2dF::new(3.0, 4.0), f);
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
    let double_values: [[f32; 4]; 9] = [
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
        assert_eq!(values[0] * values[2], v.x());
        assert_eq!(values[1] * values[3], v.y());
        let v2 = scale_vector2d(&Vector2dF::new(values[0], values[1]), values[2], values[3]);
        assert_eq!(values[0] * values[2], v2.x());
        assert_eq!(values[1] * values[3], v2.y());
    }

    let single_values: [[f32; 3]; 9] = [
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
        assert_eq!(values[0] * values[2], v.x());
        assert_eq!(values[1] * values[2], v.y());
        let v2 = scale_vector2d(&Vector2dF::new(values[0], values[1]), values[2], values[2]);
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
    assert_float_eq(0.0, Vector2dF::new(0.0, 0.0).length());
    assert_float_eq(1.0, Vector2dF::new(1.0, 0.0).length());
    // The C++ expectation is the 6-digit value of sqrt(2).
    assert_near(
        std::f32::consts::SQRT_2,
        Vector2dF::new(1.0, 1.0).length(),
        1e-6,
    );
    assert_float_eq(2.236068, Vector2dF::new(-1.0, -2.0).length());
    // The Pythagorean triples 3-4-5 and 5-12-13.
    assert_float_eq(5.0, Vector2dF::new(3.0, 4.0).length());
    assert_float_eq(13.0, Vector2dF::new(5.0, 12.0).length());
    // Very small numbers.
    assert_float_eq(0.7071068e-20, Vector2dF::new(0.5e-20, 0.5e-20).length());
    // Very large numbers.
    assert_float_eq(0.7071068e20, Vector2dF::new(0.5e20, 0.5e20).length());
    assert_float_eq(k_float_max, Vector2dF::new(k_float_max, 0.0).length());
    assert_float_eq(
        k_float_max,
        Vector2dF::new(k_float_max, k_float_max).length(),
    );
}

#[test]
fn slope_angle_radians() {
    // The function is required to be very accurate, so we use a smaller
    // tolerance than EXPECT_FLOAT_EQ().
    let tolerance = 1e-7_f32;
    let pi = std::f32::consts::PI;
    assert_near(
        0.0,
        Vector2dF::new(0.0, 0.0).slope_angle_radians(),
        tolerance,
    );
    assert_near(
        0.0,
        Vector2dF::new(1.0, 0.0).slope_angle_radians(),
        tolerance,
    );
    assert_near(
        pi / 4.0,
        Vector2dF::new(1.0, 1.0).slope_angle_radians(),
        tolerance,
    );
    assert_near(
        pi / 2.0,
        Vector2dF::new(0.0, 1.0).slope_angle_radians(),
        tolerance,
    );
    assert_near(
        pi,
        Vector2dF::new(-50.0, 0.0).slope_angle_radians(),
        tolerance,
    );
    assert_near(
        -pi * 3.0 / 4.0,
        Vector2dF::new(-50.0, -50.0).slope_angle_radians(),
        tolerance,
    );
    assert_near(
        -pi / 4.0,
        Vector2dF::new(1.0, -1.0).slope_angle_radians(),
        tolerance,
    );
}

#[test]
fn transpose() {
    let mut v = Vector2dF::new(-1.5, 2.5);
    assert_eq!(
        Vector2dF::new(2.5, -1.5),
        ui_gfx_s1::geometry::vector2d_f::transpose_vector2d(&v)
    );
    v.transpose();
    assert_eq!(Vector2dF::new(2.5, -1.5), v);
}

#[test]
fn to_string() {
    assert_eq!("[1 2]", Vector2dF::new(1.0, 2.0).to_string_cc());
    assert_eq!("[1.03125 2.5]", Vector2dF::new(1.03125, 2.5).to_string_cc());
}
