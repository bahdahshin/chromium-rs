// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers for the geometry tests, which stand in for `geometry_util.cc`.

use ui_gfx_s3::geometry::quaternion::Quaternion;
use ui_gfx_s4::geometry::decomposed_transform::DecomposedTransform;

/// `FloatAlmostEqual` of `geometry_util.cc`: equal, or within four units in
/// the last place, as the gtest `FloatingPoint` comparison does.
pub fn float_almost_equal(a: f32, b: f32) -> bool {
    if a.is_nan() || b.is_nan() {
        return false;
    }
    if a == b {
        return true;
    }
    fn biased(bits: u32) -> u32 {
        if bits & 0x8000_0000 != 0 {
            (!bits).wrapping_add(1)
        } else {
            bits | 0x8000_0000
        }
    }
    let distance = biased(a.to_bits()).abs_diff(biased(b.to_bits()));
    distance <= 4
}

/// `AssertQuaternionFloatEqual`.
pub fn assert_quaternion_float_equal(lhs: &Quaternion, rhs: &Quaternion) {
    assert!(
        float_almost_equal(lhs.x() as f32, rhs.x() as f32)
            && float_almost_equal(lhs.y() as f32, rhs.y() as f32)
            && float_almost_equal(lhs.z() as f32, rhs.z() as f32)
            && float_almost_equal(lhs.w() as f32, rhs.w() as f32),
        "quaternions differ: {lhs:?} vs {rhs:?}"
    );
}

/// `AssertDecomposedTransformFloatEqual`.
pub fn assert_decomposed_transform_float_equal(
    lhs: &DecomposedTransform,
    rhs: &DecomposedTransform,
) {
    let arrays = |d: &DecomposedTransform| -> Vec<f32> {
        d.translate
            .iter()
            .chain(d.scale.iter())
            .chain(d.skew.iter())
            .chain(d.perspective.iter())
            .map(|v| *v as f32)
            .collect()
    };
    for (a, b) in arrays(lhs).into_iter().zip(arrays(rhs)) {
        assert!(
            float_almost_equal(a, b),
            "decomposed transforms differ: {lhs:?} vs {rhs:?}"
        );
    }
    assert_quaternion_float_equal(&lhs.quaternion, &rhs.quaternion);
}
