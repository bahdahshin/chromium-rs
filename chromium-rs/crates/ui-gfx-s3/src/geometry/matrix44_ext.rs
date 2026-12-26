// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The out-of-line members of `ui/gfx/geometry/matrix44.h`, from
//! `matrix44.cc`, as the trait [`Matrix44Ext`].
//!
//! The inline members of `Matrix44` are in `matrix44.rs`. The members of
//! `matrix44.cc` are written here as a trait, because `ui-gfx-s4` uses them
//! through `Transform`, and the trait keeps that working. The arithmetic
//! follows the C++ code in the same order, lane by lane, so the results are
//! the same bit for bit.
//!
//! Inside the functions a matrix is an array of four columns, `cols[col][row]`,
//! as `matrix_[col][row]` in C++.

use crate::geometry::double4::{sum, Double4};
use crate::geometry::matrix44::Matrix44;

use crate::geometry::decomposed_transform::DecomposedTransform;
use crate::geometry::quaternion::Quaternion;

/// The four columns of a matrix, `cols[col][row]`.
pub(crate) type Cols = [Double4; 4];

/// Reads the columns of `m`.
pub(crate) fn cols_of(m: &Matrix44) -> Cols {
    let mut cols = [[0.0; 4]; 4];
    for (col, lanes) in cols.iter_mut().enumerate() {
        for (row, value) in lanes.iter_mut().enumerate() {
            *value = m.rc(row, col).unwrap_or(0.0);
        }
    }
    cols
}

/// Builds a matrix from its columns.
pub(crate) fn matrix_of(c: &Cols) -> Matrix44 {
    Matrix44::new(
        c[0][0], c[0][1], c[0][2], c[0][3], c[1][0], c[1][1], c[1][2], c[1][3], c[2][0], c[2][1],
        c[2][2], c[2][3], c[3][0], c[3][1], c[3][2], c[3][3],
    )
}

fn mul(a: Double4, b: Double4) -> Double4 {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2], a[3] * b[3]]
}

fn scale(a: Double4, s: f64) -> Double4 {
    [a[0] * s, a[1] * s, a[2] * s, a[3] * s]
}

fn add(a: Double4, b: Double4) -> Double4 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]
}

fn sub(a: Double4, b: Double4) -> Double4 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
}

/// `SwapHighLow`.
fn swap_high_low(v: Double4) -> Double4 {
    [v[2], v[3], v[0], v[1]]
}

/// `SwapInPairs`.
fn swap_in_pairs(v: Double4) -> Double4 {
    [v[1], v[0], v[3], v[2]]
}

/// `InverseWithDouble4Cols`: replaces the columns with the columns of the
/// inverse. Returns false, and may change the columns, when the matrix is
/// singular.
fn inverse_with_double4_cols(c: &mut Cols) -> bool {
    let (mut c0, mut c1, mut c2, mut c3) = (c[0], c[1], c[2], c[3]);
    let r0 = [c0[0], c1[0], c2[0], c3[0]];
    let r1 = [c2[1], c3[1], c0[1], c1[1]];
    let mut r2 = [c0[2], c1[2], c2[2], c3[2]];
    let r3 = [c2[3], c3[3], c0[3], c1[3]];
    let mut t = swap_in_pairs(mul(r2, r3));
    c0 = mul(r1, t);
    c1 = mul(r0, t);
    t = swap_high_low(t);
    c0 = sub(mul(r1, t), c0);
    c1 = swap_high_low(sub(mul(r0, t), c1));
    t = swap_in_pairs(mul(r1, r2));
    c0 = add(c0, mul(r3, t));
    c3 = mul(r0, t);
    t = swap_high_low(t);
    c0 = sub(c0, mul(r3, t));
    c3 = swap_high_low(sub(mul(r0, t), c3));
    t = swap_in_pairs(mul(swap_high_low(r1), r3));
    r2 = swap_high_low(r2);
    c0 = add(c0, mul(r2, t));
    c2 = mul(r0, t);
    t = swap_high_low(t);
    c0 = sub(c0, mul(r2, t));
    let mut det = sum(mul(r0, c0));
    if !(det as f32).is_normal() {
        return false;
    }
    c2 = swap_high_low(sub(mul(r0, t), c2));
    t = swap_in_pairs(mul(r0, r1));
    c2 = add(mul(r3, t), c2);
    c3 = sub(mul(r2, t), c3);
    t = swap_high_low(t);
    c2 = sub(mul(r3, t), c2);
    c3 = sub(c3, mul(r2, t));
    t = swap_in_pairs(mul(r0, r3));
    c1 = sub(c1, mul(r2, t));
    c2 = add(mul(r1, t), c2);
    t = swap_high_low(t);
    c1 = add(mul(r2, t), c1);
    c2 = sub(c2, mul(r1, t));
    t = swap_in_pairs(mul(r0, r2));
    c1 = add(mul(r3, t), c1);
    c3 = sub(c3, mul(r1, t));
    t = swap_high_low(t);
    c1 = sub(c1, mul(r3, t));
    c3 = add(mul(r1, t), c3);
    det = 1.0 / det;
    c[0] = scale(c0, det);
    c[1] = scale(c1, det);
    c[2] = scale(c2, det);
    c[3] = scale(c3, det);
    true
}

/// `Sum(c)` of three lanes, as the C++ lambda `sum3`.
fn sum3(c: Double4) -> f64 {
    c[0] + c[1] + c[2]
}

/// `cross3` of the decomposition code.
fn cross3(a: Double4, b: Double4) -> Double4 {
    sub(
        mul([a[1], a[2], a[0], a[3]], [b[2], b[0], b[1], b[3]]),
        mul([a[2], a[0], a[1], a[3]], [b[1], b[2], b[0], b[3]]),
    )
}

/// `extract_scale` of the decomposition code. Returns false when the scale is
/// not a normal number.
fn extract_scale(c: &mut Double4, scale_out: &mut f64) -> bool {
    *scale_out = sum3(mul(*c, *c)).sqrt();
    if !scale_out.is_normal() {
        return false;
    }
    *c = scale(*c, 1.0 / *scale_out);
    true
}

/// `epsilon_to_zero` of the decomposition code.
fn epsilon_to_zero(d: f64) -> f64 {
    if d.abs() < f64::from(f32::EPSILON) {
        0.0
    } else {
        d
    }
}

/// `Matrix44::Decompose2d`.
fn decompose_2d(m: &Matrix44) -> Option<DecomposedTransform> {
    let mut m11 = m.rc(0, 0)?;
    // C++ `matrix_[col][row]`: m21 is `matrix_[1][0]`, which is row 0, column 1.
    let mut m21 = m.rc(0, 1)?;
    let mut m12 = m.rc(1, 0)?;
    let mut m22 = m.rc(1, 1)?;
    let determinant = m11 * m22 - m12 * m21;
    if determinant == 0.0 {
        return None;
    }
    let mut decomp = DecomposedTransform::default();
    decomp.translate[0] = m.rc(0, 3)?;
    decomp.translate[1] = m.rc(1, 3)?;
    if determinant < 0.0 {
        if m11 < m22 {
            decomp.scale[0] *= -1.0;
        } else {
            decomp.scale[1] *= -1.0;
        }
    }
    decomp.scale[0] *= (m11 * m11 + m12 * m12).sqrt();
    m11 /= decomp.scale[0];
    m12 /= decomp.scale[0];
    let scaled_shear = m11 * m21 + m12 * m22;
    m21 -= m11 * scaled_shear;
    m22 -= m12 * scaled_shear;
    decomp.scale[1] *= (m21 * m21 + m22 * m22).sqrt();
    decomp.skew[0] = scaled_shear / decomp.scale[1];
    let angle = m12.atan2(m11);
    decomp.quaternion = Quaternion::new(0.0, 0.0, (0.5 * angle).sin(), (0.5 * angle).cos());
    Some(decomp)
}

/// The out-of-line members of `Matrix44`, as a trait, because `Matrix44` is
/// defined in `ui-gfx-s3`.
pub trait Matrix44Ext: Sized {
    /// `GetColMajor`: the values by columns, into `dst`.
    fn get_col_major(&self, dst: &mut [f64; 16]);
    /// `GetColMajorF`: the values by columns, as floats, into `dst`.
    fn get_col_major_f(&self, dst: &mut [f32; 16]);
    fn pre_translate(&mut self, dx: f64, dy: f64);
    fn pre_translate3d(&mut self, dx: f64, dy: f64, dz: f64);
    fn post_translate(&mut self, dx: f64, dy: f64);
    fn post_translate3d(&mut self, dx: f64, dy: f64, dz: f64);
    fn pre_scale(&mut self, sx: f64, sy: f64);
    fn pre_scale3d(&mut self, sx: f64, sy: f64, sz: f64);
    fn post_scale(&mut self, sx: f64, sy: f64);
    fn post_scale3d(&mut self, sx: f64, sy: f64, sz: f64);
    fn rotate_unit_sin_cos(&mut self, x: f64, y: f64, z: f64, sin_angle: f64, cos_angle: f64);
    fn rotate_about_x_axis_sin_cos(&mut self, sin_angle: f64, cos_angle: f64);
    fn rotate_about_y_axis_sin_cos(&mut self, sin_angle: f64, cos_angle: f64);
    fn rotate_about_z_axis_sin_cos(&mut self, sin_angle: f64, cos_angle: f64);
    fn skew(&mut self, tan_skew_x: f64, tan_skew_y: f64);
    fn apply_decomposed_skews(&mut self, skews: &[f64; 3]);
    fn apply_perspective_depth(&mut self, perspective: f64);
    fn pre_concat(&mut self, m: &Matrix44);
    fn post_concat(&mut self, m: &Matrix44);
    /// `SetConcat`: this matrix becomes `x * y`.
    fn set_concat(&mut self, x: &Matrix44, y: &Matrix44);
    /// `GetInverse`: the inverse, or `None` when the matrix is singular.
    fn get_inverse(&self) -> Option<Matrix44>;
    fn is_invertible(&self) -> bool;
    fn determinant(&self) -> f64;
    fn transpose(&mut self);
    fn zoom(&mut self, zoom_factor: f64);
    /// `MapVector2`: maps `vec` in place, and returns the w component.
    fn map_vector2(&self, vec: &mut [f64; 2]) -> f64;
    fn map_vector4(&self, vec: &mut [f64; 4]);
    fn flatten(&mut self);
    /// `Decompose`: the translation, scale, skew, perspective and rotation.
    fn decompose(&self) -> Option<DecomposedTransform>;
}

impl Matrix44Ext for Matrix44 {
    fn get_col_major(&self, dst: &mut [f64; 16]) {
        let c = cols_of(self);
        for (col, lanes) in c.iter().enumerate() {
            dst[col * 4..col * 4 + 4].copy_from_slice(lanes);
        }
    }

    fn get_col_major_f(&self, dst: &mut [f32; 16]) {
        let c = cols_of(self);
        for (col, lanes) in c.iter().enumerate() {
            for (row, value) in lanes.iter().enumerate() {
                dst[col * 4 + row] = *value as f32;
            }
        }
    }

    fn pre_translate(&mut self, dx: f64, dy: f64) {
        let mut c = cols_of(self);
        c[3] = add(add(scale(c[0], dx), scale(c[1], dy)), c[3]);
        *self = matrix_of(&c);
    }

    fn pre_translate3d(&mut self, dx: f64, dy: f64, dz: f64) {
        if [dx, dy, dz, 0.0] == [0.0; 4] {
            return;
        }
        let mut c = cols_of(self);
        c[3] = add(
            add(add(scale(c[0], dx), scale(c[1], dy)), scale(c[2], dz)),
            c[3],
        );
        *self = matrix_of(&c);
    }

    fn post_translate(&mut self, dx: f64, dy: f64) {
        let mut c = cols_of(self);
        if !self.has_perspective() {
            c[3][0] += dx;
            c[3][1] += dy;
        } else {
            if dx != 0.0 {
                c[0][0] += c[0][3] * dx;
                c[1][0] += c[1][3] * dx;
                c[2][0] += c[2][3] * dx;
                c[3][0] += c[3][3] * dx;
            }
            if dy != 0.0 {
                c[0][1] += c[0][3] * dy;
                c[1][1] += c[1][3] * dy;
                c[2][1] += c[2][3] * dy;
                c[3][1] += c[3][3] * dy;
            }
        }
        *self = matrix_of(&c);
    }

    fn post_translate3d(&mut self, dx: f64, dy: f64, dz: f64) {
        let t = [dx, dy, dz, 0.0];
        if t == [0.0; 4] {
            return;
        }
        let mut c = cols_of(self);
        if !self.has_perspective() {
            c[3] = add(c[3], t);
        } else {
            for col in c.iter_mut() {
                *col = add(*col, scale(t, col[3]));
            }
        }
        *self = matrix_of(&c);
    }

    fn pre_scale(&mut self, sx: f64, sy: f64) {
        let mut c = cols_of(self);
        c[0] = scale(c[0], sx);
        c[1] = scale(c[1], sy);
        *self = matrix_of(&c);
    }

    fn pre_scale3d(&mut self, sx: f64, sy: f64, sz: f64) {
        if [sx, sy, sz, 1.0] == [1.0; 4] {
            return;
        }
        let mut c = cols_of(self);
        c[0] = scale(c[0], sx);
        c[1] = scale(c[1], sy);
        c[2] = scale(c[2], sz);
        *self = matrix_of(&c);
    }

    fn post_scale(&mut self, sx: f64, sy: f64) {
        let mut c = cols_of(self);
        if sx != 1.0 {
            c[0][0] *= sx;
            c[1][0] *= sx;
            c[2][0] *= sx;
            c[3][0] *= sx;
        }
        if sy != 1.0 {
            c[0][1] *= sy;
            c[1][1] *= sy;
            c[2][1] *= sy;
            c[3][1] *= sy;
        }
        *self = matrix_of(&c);
    }

    fn post_scale3d(&mut self, sx: f64, sy: f64, sz: f64) {
        if [sx, sy, sz, 1.0] == [1.0; 4] {
            return;
        }
        let s = [sx, sy, sz, 1.0];
        let mut c = cols_of(self);
        for col in c.iter_mut() {
            *col = mul(*col, s);
        }
        *self = matrix_of(&c);
    }

    fn rotate_unit_sin_cos(&mut self, x: f64, y: f64, z: f64, sin_angle: f64, cos_angle: f64) {
        if z == 1.0 {
            self.rotate_about_z_axis_sin_cos(sin_angle, cos_angle);
            return;
        }
        if y == 1.0 {
            self.rotate_about_y_axis_sin_cos(sin_angle, cos_angle);
            return;
        }
        if x == 1.0 {
            self.rotate_about_x_axis_sin_cos(sin_angle, cos_angle);
            return;
        }
        let c = cos_angle;
        let s = sin_angle;
        let big_c = 1.0 - c;
        let xs = x * s;
        let ys = y * s;
        let zs = z * s;
        let x_c = x * big_c;
        let y_c = y * big_c;
        let z_c = z * big_c;
        let xy_c = x * y_c;
        let yz_c = y * z_c;
        let zx_c = z * x_c;
        let rotation = Matrix44::new(
            x * x_c + c,
            xy_c + zs,
            zx_c - ys,
            0.0,
            xy_c - zs,
            y * y_c + c,
            yz_c + xs,
            0.0,
            zx_c + ys,
            yz_c - xs,
            z * z_c + c,
            0.0,
            0.0,
            0.0,
            0.0,
            1.0,
        );
        self.pre_concat(&rotation);
    }

    fn rotate_about_x_axis_sin_cos(&mut self, sin_angle: f64, cos_angle: f64) {
        let mut c = cols_of(self);
        let (c1, c2) = (c[1], c[2]);
        c[1] = add(scale(c1, cos_angle), scale(c2, sin_angle));
        c[2] = sub(scale(c2, cos_angle), scale(c1, sin_angle));
        *self = matrix_of(&c);
    }

    fn rotate_about_y_axis_sin_cos(&mut self, sin_angle: f64, cos_angle: f64) {
        let mut c = cols_of(self);
        let (c0, c2) = (c[0], c[2]);
        c[0] = sub(scale(c0, cos_angle), scale(c2, sin_angle));
        c[2] = add(scale(c2, cos_angle), scale(c0, sin_angle));
        *self = matrix_of(&c);
    }

    fn rotate_about_z_axis_sin_cos(&mut self, sin_angle: f64, cos_angle: f64) {
        let mut c = cols_of(self);
        let (c0, c1) = (c[0], c[1]);
        c[0] = add(scale(c0, cos_angle), scale(c1, sin_angle));
        c[1] = sub(scale(c1, cos_angle), scale(c0, sin_angle));
        *self = matrix_of(&c);
    }

    fn skew(&mut self, tan_skew_x: f64, tan_skew_y: f64) {
        let mut c = cols_of(self);
        let (c0, c1) = (c[0], c[1]);
        c[0] = add(c0, scale(c1, tan_skew_y));
        c[1] = add(c1, scale(c0, tan_skew_x));
        *self = matrix_of(&c);
    }

    fn apply_decomposed_skews(&mut self, skews: &[f64; 3]) {
        let mut c = cols_of(self);
        let (c0, c1, c2) = (c[0], c[1], c[2]);
        c[1] = add(c1, scale(c0, skews[0]));
        c[2] = add(add(scale(c0, skews[1]), scale(c1, skews[2])), c2);
        *self = matrix_of(&c);
    }

    fn apply_perspective_depth(&mut self, perspective: f64) {
        let mut c = cols_of(self);
        c[2] = add(c[2], scale(c[3], -1.0 / perspective));
        *self = matrix_of(&c);
    }

    fn pre_concat(&mut self, m: &Matrix44) {
        let this = *self;
        self.set_concat(&this, m);
    }

    fn post_concat(&mut self, m: &Matrix44) {
        let this = *self;
        self.set_concat(m, &this);
    }

    fn set_concat(&mut self, x: &Matrix44, y: &Matrix44) {
        if x.is_2d_transform() && y.is_2d_transform() {
            let xc = cols_of(x);
            let yc = cols_of(y);
            let a = xc[0][0];
            let b = xc[0][1];
            let c = xc[1][0];
            let d = xc[1][1];
            let e = xc[3][0];
            let f = xc[3][1];
            let ya = yc[0][0];
            let yb = yc[0][1];
            let yc0 = yc[1][0];
            let yd = yc[1][1];
            let ye = yc[3][0];
            let yf = yc[3][1];
            *self = Matrix44::new(
                a * ya + c * yb,
                b * ya + d * yb,
                0.0,
                0.0,
                a * yc0 + c * yd,
                b * yc0 + d * yd,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
                a * ye + c * yf + e,
                b * ye + d * yf + f,
                0.0,
                1.0,
            );
            return;
        }
        let xc = cols_of(x);
        let yc = cols_of(y);
        let (c0, c1, c2, c3) = (xc[0], xc[1], xc[2], xc[3]);
        let combine = |m: Double4| {
            add(
                add(add(scale(c0, m[0]), scale(c1, m[1])), scale(c2, m[2])),
                scale(c3, m[3]),
            )
        };
        let mut c = [[0.0; 4]; 4];
        for (col, out) in c.iter_mut().enumerate() {
            *out = combine(yc[col]);
        }
        *self = matrix_of(&c);
    }

    fn get_inverse(&self) -> Option<Matrix44> {
        if self.is_2d_transform() {
            let determinant = self.determinant();
            if !(determinant as f32).is_normal() {
                return None;
            }
            let inv_det = 1.0 / determinant;
            let c = cols_of(self);
            let a = c[0][0];
            let b = c[0][1];
            let cc = c[1][0];
            let d = c[1][1];
            let e = c[3][0];
            let f = c[3][1];
            return Some(Matrix44::new(
                d * inv_det,
                -b * inv_det,
                0.0,
                0.0,
                -cc * inv_det,
                a * inv_det,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
                (cc * f - d * e) * inv_det,
                (b * e - a * f) * inv_det,
                0.0,
                1.0,
            ));
        }
        let mut c = cols_of(self);
        if !inverse_with_double4_cols(&mut c) {
            return None;
        }
        Some(matrix_of(&c))
    }

    fn is_invertible(&self) -> bool {
        (self.determinant() as f32).is_normal()
    }

    fn determinant(&self) -> f64 {
        if self.is_2d_transform() {
            let c = cols_of(self);
            return c[0][0] * c[1][1] - c[0][1] * c[1][0];
        }
        let x = cols_of(self);
        let (c0, c1, c2, c3) = (x[0], x[1], x[2], x[3]);
        let r0 = [c0[0], c1[0], c2[0], c3[0]];
        let r1 = [c2[1], c3[1], c0[1], c1[1]];
        let mut r2 = [c0[2], c1[2], c2[2], c3[2]];
        let r3 = [c2[3], c3[3], c0[3], c1[3]];
        let mut t = swap_in_pairs(mul(r2, r3));
        let mut col0 = mul(r1, t);
        t = swap_high_low(t);
        col0 = sub(mul(r1, t), col0);
        t = swap_in_pairs(mul(r1, r2));
        col0 = add(col0, mul(r3, t));
        t = swap_high_low(t);
        col0 = sub(col0, mul(r3, t));
        t = swap_in_pairs(mul(swap_high_low(r1), r3));
        r2 = swap_high_low(r2);
        col0 = add(col0, mul(r2, t));
        t = swap_high_low(t);
        col0 = sub(col0, mul(r2, t));
        sum(mul(r0, col0))
    }

    fn transpose(&mut self) {
        let mut c = cols_of(self);
        let (c01, c10) = (c[0][1], c[1][0]);
        c[0][1] = c10;
        c[1][0] = c01;
        let (c02, c20) = (c[0][2], c[2][0]);
        c[0][2] = c20;
        c[2][0] = c02;
        let (c03, c30) = (c[0][3], c[3][0]);
        c[0][3] = c30;
        c[3][0] = c03;
        let (c12, c21) = (c[1][2], c[2][1]);
        c[1][2] = c21;
        c[2][1] = c12;
        let (c13, c31) = (c[1][3], c[3][1]);
        c[1][3] = c31;
        c[3][1] = c13;
        let (c23, c32) = (c[2][3], c[3][2]);
        c[2][3] = c32;
        c[3][2] = c23;
        *self = matrix_of(&c);
    }

    fn zoom(&mut self, zoom_factor: f64) {
        let mut c = cols_of(self);
        c[0][3] /= zoom_factor;
        c[1][3] /= zoom_factor;
        c[2][3] /= zoom_factor;
        c[3][0] *= zoom_factor;
        c[3][1] *= zoom_factor;
        c[3][2] *= zoom_factor;
        *self = matrix_of(&c);
    }

    fn map_vector2(&self, vec: &mut [f64; 2]) -> f64 {
        let c = cols_of(self);
        let v0 = vec[0];
        let v1 = vec[1];
        let x = v0 * c[0][0] + v1 * c[1][0] + c[3][0];
        let y = v0 * c[0][1] + v1 * c[1][1] + c[3][1];
        let w = v0 * c[0][3] + v1 * c[1][3] + c[3][3];
        vec[0] = x;
        vec[1] = y;
        w
    }

    fn map_vector4(&self, vec: &mut [f64; 4]) {
        let c = cols_of(self);
        let v = *vec;
        let rows: [Double4; 4] = [
            [c[0][0], c[1][0], c[2][0], c[3][0]],
            [c[0][1], c[1][1], c[2][1], c[3][1]],
            [c[0][2], c[1][2], c[2][2], c[3][2]],
            [c[0][3], c[1][3], c[2][3], c[3][3]],
        ];
        *vec = [
            sum(mul(rows[0], v)),
            sum(mul(rows[1], v)),
            sum(mul(rows[2], v)),
            sum(mul(rows[3], v)),
        ];
    }

    fn flatten(&mut self) {
        let mut c = cols_of(self);
        c[0][2] = 0.0;
        c[1][2] = 0.0;
        c[3][2] = 0.0;
        c[2] = [0.0, 0.0, 1.0, 0.0];
        *self = matrix_of(&c);
    }

    fn decompose(&self) -> Option<DecomposedTransform> {
        if self.is_2d_transform() {
            return decompose_2d(self);
        }
        let x = cols_of(self);
        let (mut c0, mut c1, mut c2, mut c3) = (x[0], x[1], x[2], x[3]);
        if !c3[3].is_normal() {
            return None;
        }
        let inv_w = 1.0 / c3[3];
        c0 = scale(c0, inv_w);
        c1 = scale(c1, inv_w);
        c2 = scale(c2, inv_w);
        c3 = scale(c3, inv_w);
        let perspective = [c0[3], c1[3], c2[3], 1.0];
        c0[3] = 0.0;
        c1[3] = 0.0;
        c2[3] = 0.0;
        c3[3] = 1.0;
        let mut inverse = [c0, c1, c2, c3];
        if !inverse_with_double4_cols(&mut inverse) {
            return None;
        }
        let mut decomp = DecomposedTransform::default();
        if perspective != [0.0, 0.0, 0.0, 1.0] {
            for (i, out) in decomp.perspective.iter_mut().enumerate() {
                *out = sum(mul(perspective, inverse[i]));
            }
        }
        decomp.translate[0] = c3[0];
        c3[0] = 0.0;
        decomp.translate[1] = c3[1];
        c3[1] = 0.0;
        decomp.translate[2] = c3[2];

        if !extract_scale(&mut c0, &mut decomp.scale[0]) {
            return None;
        }
        decomp.skew[0] = epsilon_to_zero(sum3(mul(c0, c1)));
        c1 = sub(c1, scale(c0, decomp.skew[0]));
        if !extract_scale(&mut c1, &mut decomp.scale[1]) {
            return None;
        }
        decomp.skew[0] /= decomp.scale[1];
        decomp.skew[1] = epsilon_to_zero(sum3(mul(c0, c2)));
        c2 = sub(c2, scale(c0, decomp.skew[1]));
        decomp.skew[2] = epsilon_to_zero(sum3(mul(c1, c2)));
        c2 = sub(c2, scale(c1, decomp.skew[2]));
        if !extract_scale(&mut c2, &mut decomp.scale[2]) {
            return None;
        }
        decomp.skew[1] /= decomp.scale[2];
        decomp.skew[2] /= decomp.scale[2];

        let pdum3 = cross3(c1, c2);
        if sum3(mul(c0, pdum3)) < 0.0 {
            decomp.scale[0] *= -1.0;
            decomp.scale[1] *= -1.0;
            decomp.scale[2] *= -1.0;
            c0 = scale(c0, -1.0);
            c1 = scale(c1, -1.0);
            c2 = scale(c2, -1.0);
        }

        let trace = c0[0] + c1[1] + c2[2];
        let (qx, qy, qz, qw) = if 1.0 + trace > 0.001 {
            let r = (1.0 + trace).sqrt();
            let s = 0.5 / r;
            (
                (c1[2] - c2[1]) * s,
                (c2[0] - c0[2]) * s,
                (c0[1] - c1[0]) * s,
                0.5 * r,
            )
        } else if c0[0] > c1[1] && c0[0] > c2[2] {
            let r = (1.0 + c0[0] - c1[1] - c2[2]).sqrt();
            let s = 0.5 / r;
            (
                0.5 * r,
                (c1[0] + c0[1]) * s,
                (c2[0] + c0[2]) * s,
                (c1[2] - c2[1]) * s,
            )
        } else if c1[1] > c2[2] {
            let r = (1.0 - c0[0] + c1[1] - c2[2]).sqrt();
            let s = 0.5 / r;
            (
                (c1[0] + c0[1]) * s,
                0.5 * r,
                (c2[1] + c1[2]) * s,
                (c2[0] - c0[2]) * s,
            )
        } else {
            let r = (1.0 - c0[0] - c1[1] + c2[2]).sqrt();
            let s = 0.5 / r;
            (
                (c2[0] + c0[2]) * s,
                (c2[1] + c1[2]) * s,
                0.5 * r,
                (c0[1] - c1[0]) * s,
            )
        };
        decomp.quaternion = Quaternion::new(qx, qy, qz, qw);
        Some(decomp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inverse_of_a_translation_undoes_it() {
        let mut m = Matrix44::default();
        m.pre_translate3d(1.0, 2.0, 3.0);
        let inverse = m.get_inverse().unwrap_or_default();
        let mut v = [0.0, 0.0, 0.0, 1.0];
        m.map_vector4(&mut v);
        assert_eq!(v, [1.0, 2.0, 3.0, 1.0]);
        let mut w = v;
        inverse.map_vector4(&mut w);
        assert_eq!(w, [0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn decompose_2d_recovers_translation_rotation_skew_and_scale() {
        // M = T * R * K * S with R = rotate(theta), K = skew(k), S = scale(sx, sy).
        // The linear part has columns (sx cos, sx sin) and
        // (k*sy*cos - sy*sin, k*sy*sin + sy*cos).
        let (theta, sx, sy, k, tx, ty) = (0.3_f64, 2.0, 3.0, 0.5, 7.0, -4.0);
        let (s, c) = theta.sin_cos();
        let m11 = sx * c;
        let m12 = sx * s;
        let m21 = k * sy * c - sy * s;
        let m22 = k * sy * s + sy * c;
        let m = Matrix44::new(
            m11, m12, 0.0, 0.0, //
            m21, m22, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            tx, ty, 0.0, 1.0,
        );
        let d = m.decompose().unwrap_or_default();
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert!(near(d.translate[0], tx) && near(d.translate[1], ty));
        assert!(near(d.scale[0], sx) && near(d.scale[1], sy));
        assert!(near(d.skew[0], k));
        assert!(near(d.quaternion.x(), 0.0) && near(d.quaternion.w(), (0.5 * theta).cos()));
        assert!(near(d.quaternion.z(), (0.5 * theta).sin()));
    }

    #[test]
    fn singular_matrix_has_no_inverse() {
        let m = Matrix44::new(
            1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        );
        assert!(m.get_inverse().is_none());
        assert!(!m.is_invertible());
    }
}
