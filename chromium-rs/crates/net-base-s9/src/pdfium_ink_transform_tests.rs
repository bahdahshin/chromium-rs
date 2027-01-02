// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `pdfium_ink_transform`, the port of
//! `pdf/pdfium/pdfium_ink_transform_unittest.cc`.

use ui_gfx_s2::geometry::rect_f::RectF;
use ui_gfx_s4::geometry::transform::Transform;

use crate::pdfium_ink_transform::{calculate_text_box_transform, FsMatrix};

/// `EXPECT_FLOAT_EQ`: equal within four units in the last place.
fn assert_float_eq(expected: f32, actual: f32) {
    let ulps = expected.to_bits().wrapping_sub(actual.to_bits()) as i32;
    let same_sign = expected.is_sign_negative() == actual.is_sign_negative();
    assert!(
        same_sign && ulps.unsigned_abs() <= 4 || expected == actual,
        "expected {expected}, got {actual}"
    );
}

fn assert_matrix_eq(expected: [f32; 6], actual: FsMatrix) {
    let values = [actual.a, actual.b, actual.c, actual.d, actual.e, actual.f];
    for (expected, actual) in expected.into_iter().zip(values) {
        assert_float_eq(expected, actual);
    }
}

#[test]
fn calculate_text_box_transform_test() {
    let identity = Transform::default();
    let rect = RectF::from_xywh(10.0, 20.0, 100.0, 50.0);

    assert_matrix_eq(
        [1.3333333, 0.0, 0.0, -1.3333333, 10.0, 20.0],
        calculate_text_box_transform(&rect, 0, &identity),
    );
    assert_matrix_eq(
        [0.0, 1.3333333, 1.3333333, 0.0, 110.0, 20.0],
        calculate_text_box_transform(&rect, 1, &identity),
    );
    assert_matrix_eq(
        [-1.3333333, 0.0, 0.0, 1.3333333, 110.0, 70.0],
        calculate_text_box_transform(&rect, 2, &identity),
    );
    assert_matrix_eq(
        [0.0, -1.3333333, -1.3333333, 0.0, 10.0, 70.0],
        calculate_text_box_transform(&rect, 3, &identity),
    );
}
