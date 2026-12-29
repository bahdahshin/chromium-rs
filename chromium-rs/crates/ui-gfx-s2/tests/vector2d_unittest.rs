// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/vector2d_unittest.cc`.

use ui_gfx_s1::geometry::{Vector2d, Vector2dF};
use ui_gfx_s2::geometry::vector2d::Vector2dCc;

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
    let values: [[i32; 2]; 6] = [[0, 0], [10, 20], [20, 10], [-10, -20], [-20, 10], [10, -20]];
    for [v0, v1] in values {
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
    assert_eq!(
        Vector2d::new(-2, 1),
        ui_gfx_s1::geometry::vector2d::transpose_vector2d(v)
    );
    v.transpose();
    assert_eq!(Vector2d::new(-2, 1), v);
}

#[test]
fn to_string() {
    assert_eq!("[1 2]", Vector2d::new(1, 2).to_string_cc());
    assert_eq!("[-3 4]", Vector2d::new(-3, 4).to_string_cc());
}

#[test]
fn vector2d_to_vector2d_f() {
    let i = Vector2d::new(3, 4);
    let f = Vector2dF::from(i);
    assert_eq!(f, Vector2dF::new(3.0, 4.0));
}
