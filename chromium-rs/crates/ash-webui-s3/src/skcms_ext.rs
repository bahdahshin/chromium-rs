// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `skia/ext/skcms_ext.{h,cc}`: the functions that skcms does not have, for
//! vectors, matrices and transfer functions.
//!
//! `skcms_Matrix3x3_invert` is in skcms, which is not in the source tree. It
//! is the [`Skcms`] trait here. The transfer function inverse is the C++ copy
//! in this file, not the one of skcms, so it is ported in full.
//!
//! The named values `SkNamedGamut::kXYZ` and `SkNamedTransferFn::kLinear` are
//! defined in the Skia headers, which are not in the source tree. The C++ caller
//! in `ui/gfx/color_space.cc` marks `kXYZ` as the identity matrix, which is the
//! value here. `kLinear` is the transfer function with `g` and `a` equal to 1
//! and the other parameters 0; that is not compared with the Skia header.
//!
//! The C++ `CHECK` of a missing `succeeded` argument is a panic here.

use third_party_api::skia::{Matrix3x3, TransferFunction};

/// `SkNamedGamut::kXYZ`: the identity matrix.
pub const NAMED_GAMUT_XYZ: Matrix3x3 =
    Matrix3x3([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);

/// `SkNamedTransferFn::kLinear`.
pub const NAMED_TRANSFER_FN_LINEAR: TransferFunction = TransferFunction {
    g: 1.0,
    a: 1.0,
    b: 0.0,
    c: 0.0,
    d: 0.0,
    e: 0.0,
    f: 0.0,
};

/// `skcms_Matrix3x3_invert` of skcms. Returns false if `m` is not invertible.
/// When it returns false, `inverse` is left as it was.
pub trait Skcms {
    fn matrix3x3_invert(&self, m: &Matrix3x3, inverse: &mut Matrix3x3) -> bool;
}

/// `skcms::Vector3`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vector3 {
    pub vals: [f32; 3],
}

/// `Vector3_dot`: the dot product of `a` and `b`.
pub fn vector3_dot(a: &Vector3, b: &Vector3) -> f32 {
    a.vals[0] * b.vals[0] + a.vals[1] * b.vals[1] + a.vals[2] * b.vals[2]
}

/// `Matrix3x3_apply`: the matrix times the vector.
pub fn matrix3x3_apply(m: &Matrix3x3, v: &Vector3) -> Vector3 {
    let m = &m.0;
    Vector3 {
        vals: [
            m[0][0] * v.vals[0] + m[0][1] * v.vals[1] + m[0][2] * v.vals[2],
            m[1][0] * v.vals[0] + m[1][1] * v.vals[1] + m[1][2] * v.vals[2],
            m[2][0] * v.vals[0] + m[2][1] * v.vals[1] + m[2][2] * v.vals[2],
        ],
    }
}

/// `Matrix3x3_invert`: the inverse of `m`. If `succeeded` is `None`, a matrix
/// that is not invertible is a panic, as the C++ `CHECK`.
///
/// # Panics
///
/// Panics when `succeeded` is `None` and `m` is not invertible.
pub fn matrix3x3_invert(
    skcms: &dyn Skcms,
    m: &Matrix3x3,
    succeeded: Option<&mut bool>,
) -> Matrix3x3 {
    let mut m_inv = Matrix3x3([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
    let result = skcms.matrix3x3_invert(m, &mut m_inv);
    match succeeded {
        Some(succeeded) => *succeeded = result,
        None => assert!(result, "matrix is not invertible"),
    }
    m_inv
}

/// `Matrix3x3_apply_inverse`: the inverse of `m` applied to `v`.
///
/// # Panics
///
/// As [`matrix3x3_invert`].
pub fn matrix3x3_apply_inverse(
    skcms: &dyn Skcms,
    m: &Matrix3x3,
    v: &Vector3,
    succeeded: Option<&mut bool>,
) -> Vector3 {
    // Early out for the identity matrix.
    if *m == NAMED_GAMUT_XYZ {
        return *v;
    }
    matrix3x3_apply(&matrix3x3_invert(skcms, m, succeeded), v)
}

/// `TransferFunction_eval`: the function at `x`, with the branches of skcms.
/// Not the same as `skcms_TransferFunction_eval`; see crbug.com/450045076.
fn transfer_function_eval(fn_: &TransferFunction, x: f32) -> f32 {
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let abs_x = x.abs();
    if abs_x <= fn_.d {
        return sign * (fn_.c * abs_x + fn_.f);
    }
    // `std::max(a, 0.f)` keeps `a` unless it is less than zero, so NaN stays.
    let linear = fn_.a * abs_x + fn_.b;
    let base = if linear < 0.0 { 0.0 } else { linear };
    if fn_.g == 1.0 {
        return sign * (base + fn_.e);
    }
    sign * (base.powf(fn_.g) + fn_.e)
}

/// `TransferFunction_invert`: writes the inverse of `src` to `inv`. Returns
/// false if `src` is not invertible; `inv` is then partly written, as in C++.
fn transfer_function_invert(src: &TransferFunction, inv: &mut TransferFunction) -> bool {
    *inv = TransferFunction::default();
    let d_l = src.c * src.d + src.f;
    let d_r = (src.a * src.d + src.b).powf(src.g) + src.e;
    if (d_l - d_r).abs() > 1.0 / 512.0 {
        return false;
    }
    inv.d = d_l;
    if inv.d > 0.0 {
        inv.c = 1.0 / src.c;
        inv.f = -src.f / src.c;
    }
    let k = src.a.powf(-src.g);
    inv.g = 1.0 / src.g;
    inv.a = k;
    inv.b = -k * src.e;
    inv.e = -src.b / src.a;
    if inv.a < 0.0 {
        return false;
    }
    if inv.a * inv.d + inv.b < 0.0 {
        inv.b = -inv.a * inv.d;
    }
    let mut s = transfer_function_eval(src, 1.0);
    if !s.is_finite() {
        return false;
    }
    let sign = if s < 0.0 { -1.0 } else { 1.0 };
    s *= sign;
    if s < inv.d {
        inv.f = 1.0 - sign * inv.c * s;
    } else {
        inv.e = 1.0 - sign * (inv.a * s + inv.b).powf(inv.g);
    }
    true
}

/// `TransferFunction_apply`: applies the function to each of the three values.
pub fn transfer_function_apply(trfn: &TransferFunction, v: &Vector3) -> Vector3 {
    Vector3 {
        vals: [
            transfer_function_eval(trfn, v.vals[0]),
            transfer_function_eval(trfn, v.vals[1]),
            transfer_function_eval(trfn, v.vals[2]),
        ],
    }
}

/// `TransferFunction_apply_inverse`: the inverse of `trfn` applied to `v`.
///
/// # Panics
///
/// Panics when `succeeded` is `None` and `trfn` is not invertible.
pub fn transfer_function_apply_inverse(
    trfn: &TransferFunction,
    v: &Vector3,
    succeeded: Option<&mut bool>,
) -> Vector3 {
    // Early out for the identity transfer function.
    if equal_transfer_function(trfn, &NAMED_TRANSFER_FN_LINEAR) {
        return *v;
    }
    let mut trfn_inv = NAMED_TRANSFER_FN_LINEAR;
    let result = transfer_function_invert(trfn, &mut trfn_inv);
    match succeeded {
        Some(succeeded) => *succeeded = result,
        None => assert!(result, "transfer function is not invertible"),
    }
    transfer_function_apply(&trfn_inv, v)
}

/// `skcms::Equal` of two transfer functions: all seven parameters are equal.
pub fn equal_transfer_function(a: &TransferFunction, b: &TransferFunction) -> bool {
    a.a == b.a && a.b == b.b && a.c == b.c && a.d == b.d && a.e == b.e && a.f == b.f && a.g == b.g
}

/// `skcms::Equal` of two matrices: all nine values are equal.
pub fn equal_matrix3x3(a: &Matrix3x3, b: &Matrix3x3) -> bool {
    a.0 == b.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for skcms: the inverse by the adjugate. Returns false when
    /// the determinant is zero.
    struct AdjugateInverse;

    impl Skcms for AdjugateInverse {
        fn matrix3x3_invert(&self, m: &Matrix3x3, inverse: &mut Matrix3x3) -> bool {
            let a = &m.0;
            let det = a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
                - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
                + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]);
            if det == 0.0 {
                return false;
            }
            let inv_det = 1.0 / det;
            inverse.0 = [
                [
                    (a[1][1] * a[2][2] - a[1][2] * a[2][1]) * inv_det,
                    (a[0][2] * a[2][1] - a[0][1] * a[2][2]) * inv_det,
                    (a[0][1] * a[1][2] - a[0][2] * a[1][1]) * inv_det,
                ],
                [
                    (a[1][2] * a[2][0] - a[1][0] * a[2][2]) * inv_det,
                    (a[0][0] * a[2][2] - a[0][2] * a[2][0]) * inv_det,
                    (a[0][2] * a[1][0] - a[0][0] * a[1][2]) * inv_det,
                ],
                [
                    (a[1][0] * a[2][1] - a[1][1] * a[2][0]) * inv_det,
                    (a[0][1] * a[2][0] - a[0][0] * a[2][1]) * inv_det,
                    (a[0][0] * a[1][1] - a[0][1] * a[1][0]) * inv_det,
                ],
            ];
            true
        }
    }

    fn srgb_like() -> TransferFunction {
        // A gamma 2.2 curve with a linear segment near zero.
        TransferFunction {
            g: 2.2,
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 0.0,
            e: 0.0,
            f: 0.0,
        }
    }

    #[test]
    fn dot_and_apply() {
        let a = Vector3 {
            vals: [1.0, 2.0, 3.0],
        };
        let b = Vector3 {
            vals: [4.0, 5.0, 6.0],
        };
        assert_eq!(32.0, vector3_dot(&a, &b));

        let m = Matrix3x3([[1.0, 2.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 2.0]]);
        assert_eq!(
            Vector3 {
                vals: [14.0, 5.0, 12.0]
            },
            matrix3x3_apply(&m, &b)
        );
    }

    #[test]
    fn identity_matrix_is_returned_as_is() {
        let v = Vector3 {
            vals: [0.25, 0.5, 0.75],
        };
        let result = matrix3x3_apply_inverse(&AdjugateInverse, &NAMED_GAMUT_XYZ, &v, None);
        assert_eq!(v, result);
    }

    #[test]
    fn matrix_inverse_reports_failure_when_asked() {
        let singular = Matrix3x3([[1.0, 2.0, 3.0], [2.0, 4.0, 6.0], [0.0, 0.0, 1.0]]);
        let mut succeeded = true;
        let inverse = matrix3x3_invert(&AdjugateInverse, &singular, Some(&mut succeeded));
        assert!(!succeeded);
        // The inverse stays the identity when the matrix is not invertible.
        assert_eq!(NAMED_GAMUT_XYZ, inverse);
    }

    #[test]
    #[should_panic(expected = "not invertible")]
    fn matrix_inverse_panics_without_a_flag() {
        let singular = Matrix3x3([[1.0, 2.0, 3.0], [2.0, 4.0, 6.0], [0.0, 0.0, 1.0]]);
        let _ = matrix3x3_invert(&AdjugateInverse, &singular, None);
    }

    #[test]
    fn matrix_inverse_then_apply_gives_the_vector_back() {
        let m = Matrix3x3([[2.0, 0.0, 0.0], [0.0, 4.0, 0.0], [0.0, 0.0, 8.0]]);
        let v = Vector3 {
            vals: [1.0, 1.0, 1.0],
        };
        let mut succeeded = false;
        let result = matrix3x3_apply_inverse(&AdjugateInverse, &m, &v, Some(&mut succeeded));
        assert!(succeeded);
        assert_eq!(
            Vector3 {
                vals: [0.5, 0.25, 0.125]
            },
            result
        );
    }

    #[test]
    fn transfer_function_eval_matches_the_branches() {
        let linear_part = TransferFunction {
            c: 2.0,
            f: 1.0,
            d: 0.5,
            ..srgb_like()
        };
        // Below d: c * x + f, with the sign of x.
        assert_eq!(2.0 * 0.25 + 1.0, transfer_function_eval(&linear_part, 0.25));
        assert_eq!(
            -(2.0 * 0.25 + 1.0),
            transfer_function_eval(&linear_part, -0.25)
        );
        // A NaN input takes the sign 1 and the power branch.
        assert!(transfer_function_eval(&srgb_like(), f32::NAN).is_nan());
    }

    #[test]
    fn transfer_function_inverse_of_gamma_round_trips() {
        let gamma = srgb_like();
        let v = Vector3 {
            vals: [0.5, 0.25, 0.125],
        };
        let mut succeeded = false;
        let inverse = transfer_function_apply_inverse(&gamma, &v, Some(&mut succeeded));
        assert!(succeeded);
        let back = transfer_function_apply(&gamma, &inverse);
        for (got, want) in back.vals.iter().zip(v.vals.iter()) {
            assert!((got - want).abs() < 1e-5, "{got} vs {want}");
        }
    }

    #[test]
    fn transfer_function_that_is_not_invertible_reports_failure() {
        // The two segments do not meet, so the function is not continuous.
        let broken = TransferFunction {
            g: 2.0,
            a: 1.0,
            b: 0.0,
            c: 1.0,
            d: 0.5,
            e: 0.0,
            f: 0.0,
        };
        let v = Vector3 {
            vals: [0.75, 0.75, 0.75],
        };
        let mut succeeded = true;
        let _ = transfer_function_apply_inverse(&broken, &v, Some(&mut succeeded));
        assert!(!succeeded);
    }

    #[test]
    fn linear_transfer_function_is_returned_as_is() {
        let v = Vector3 {
            vals: [0.1, 0.2, 0.3],
        };
        assert_eq!(
            v,
            transfer_function_apply_inverse(&NAMED_TRANSFER_FN_LINEAR, &v, None)
        );
    }

    #[test]
    fn equal_compares_every_value() {
        assert!(equal_matrix3x3(&NAMED_GAMUT_XYZ, &NAMED_GAMUT_XYZ));
        let mut other = NAMED_GAMUT_XYZ;
        other.0[2][1] = 1e-9;
        assert!(!equal_matrix3x3(&NAMED_GAMUT_XYZ, &other));
        let mut tf = NAMED_TRANSFER_FN_LINEAR;
        tf.f = 0.5;
        assert!(!equal_transfer_function(&NAMED_TRANSFER_FN_LINEAR, &tf));
        assert!(equal_transfer_function(
            &NAMED_TRANSFER_FN_LINEAR,
            &NAMED_TRANSFER_FN_LINEAR
        ));
    }
}
