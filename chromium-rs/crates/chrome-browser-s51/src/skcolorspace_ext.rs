// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `skia/ext/skcolorspace_ext.h` and `.cc`.
//!
//! `SkColorSpace` is an object with methods in C++. Here it is the trait
//! [`SkColorSpaceApi`], and the third-party-api `ColorSpace` struct implements
//! it. Pointers become `Option<&C>`; two null pointers compare equal, and a
//! null pointer is never equal to a non-null one.

use std::ptr;

use third_party_api::skia::{ColorSpace, Matrix3x3, TransferFunction};

/// The methods of `SkColorSpace` that `ApproximatelyEqual` calls.
pub trait SkColorSpaceApi {
    /// `SkColorSpace::Equals(a, b)` for two non-null color spaces.
    fn equals(&self, other: &Self) -> bool;
    /// `SkColorSpace::isNumericalTransferFn`: the transfer function, or `None`
    /// if the color space has a transfer function that is not numerical.
    fn is_numerical_transfer_fn(&self) -> Option<TransferFunction>;
    /// `SkColorSpace::toXYZD50`: the matrix to XYZ D50, or `None` if the color
    /// space has no such matrix.
    fn to_xyz_d50(&self) -> Option<Matrix3x3>;
}

impl SkColorSpaceApi for ColorSpace {
    fn equals(&self, other: &Self) -> bool {
        self == other
    }

    fn is_numerical_transfer_fn(&self) -> Option<TransferFunction> {
        Some(self.transfer)
    }

    fn to_xyz_d50(&self) -> Option<Matrix3x3> {
        Some(self.to_xyz_d50)
    }
}

/// `skia::ApproximatelyEqual`. Returns true if the two color spaces are the
/// same, or differ only by rounding in their transfer functions and matrices.
pub fn approximately_equal<C: SkColorSpaceApi + ?Sized>(a: Option<&C>, b: Option<&C>) -> bool {
    // Pointer equality first, as in C++. Two references to the same object
    // are equal, and so are two null pointers.
    match (a, b) {
        (None, None) => return true,
        (Some(a), Some(b)) if ptr::eq(a, b) => return true,
        _ => {}
    }
    let (Some(a), Some(b)) = (a, b) else {
        return false;
    };
    if a.equals(b) {
        return true;
    }

    // Require an exact match for everything except the sRGB-like transfer
    // functions.
    let (Some(a_fn), Some(b_fn)) = (a.is_numerical_transfer_fn(), b.is_numerical_transfer_fn())
    else {
        return false;
    };

    // Matches Skia's internal `transfer_fn_almost_equal` threshold of 0.001f
    // (see third_party/skia/src/core/SkColorSpacePriv.h).
    const TRANSFER_FN_MAX_ERROR: f32 = 0.001;
    let fn_pairs = [
        (a_fn.g, b_fn.g),
        (a_fn.a, b_fn.a),
        (a_fn.b, b_fn.b),
        (a_fn.c, b_fn.c),
        (a_fn.d, b_fn.d),
        (a_fn.e, b_fn.e),
        (a_fn.f, b_fn.f),
    ];
    if fn_pairs
        .iter()
        .any(|(x, y)| (x - y).abs() > TRANSFER_FN_MAX_ERROR)
    {
        return false;
    }

    let (Some(a_mat), Some(b_mat)) = (a.to_xyz_d50(), b.to_xyz_d50()) else {
        return false;
    };

    // Matches Skia's internal `xyz_almost_equal` / `color_space_almost_equal`
    // threshold of 0.01f (see third_party/skia/src/core/SkColorSpacePriv.h and
    // third_party/skia/src/core/SkColorSpace.cpp).
    const MATRIX_MAX_ERROR: f32 = 0.01;
    for (a_row, b_row) in a_mat.0.iter().zip(b_mat.0.iter()) {
        for (x, y) in a_row.iter().zip(b_row.iter()) {
            if (x - y).abs() > MATRIX_MAX_ERROR {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRGB_LIKE: TransferFunction = TransferFunction {
        g: 2.4,
        a: 1.0 / 1.055,
        b: 0.055 / 1.055,
        c: 1.0 / 12.92,
        d: 0.04045,
        e: 0.0,
        f: 0.0,
    };

    const IDENTITY: Matrix3x3 = Matrix3x3([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);

    fn space(transfer: TransferFunction, matrix: Matrix3x3) -> ColorSpace {
        ColorSpace {
            transfer,
            to_xyz_d50: matrix,
        }
    }

    #[test]
    fn null_pointers() {
        assert!(approximately_equal::<ColorSpace>(None, None));
        let a = space(SRGB_LIKE, IDENTITY);
        assert!(!approximately_equal(Some(&a), None));
        assert!(!approximately_equal(None, Some(&a)));
    }

    #[test]
    fn same_object_is_equal() {
        let a = space(SRGB_LIKE, IDENTITY);
        assert!(approximately_equal(Some(&a), Some(&a)));
    }

    #[test]
    fn exactly_equal_values() {
        let a = space(SRGB_LIKE, IDENTITY);
        let b = space(SRGB_LIKE, IDENTITY);
        assert!(approximately_equal(Some(&a), Some(&b)));
    }

    #[test]
    fn transfer_function_within_tolerance() {
        let a = space(SRGB_LIKE, IDENTITY);
        let mut near = SRGB_LIKE;
        near.g += 0.0009;
        let b = space(near, IDENTITY);
        assert!(approximately_equal(Some(&a), Some(&b)));
        let mut far = SRGB_LIKE;
        far.g += 0.0011;
        let c = space(far, IDENTITY);
        assert!(!approximately_equal(Some(&a), Some(&c)));
    }

    #[test]
    fn matrix_within_tolerance() {
        let a = space(SRGB_LIKE, IDENTITY);
        let mut near = IDENTITY;
        near.0[2][2] += 0.009;
        let b = space(SRGB_LIKE, near);
        assert!(approximately_equal(Some(&a), Some(&b)));
        let mut far = IDENTITY;
        far.0[2][2] += 0.011;
        let c = space(SRGB_LIKE, far);
        assert!(!approximately_equal(Some(&a), Some(&c)));
    }
}
