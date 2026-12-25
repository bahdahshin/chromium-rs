// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/transform.h` and `transform.cc`.
//!
//! A [`Transform`] is either a 2D axis transform, which is cheap, or a full
//! 4x4 matrix. As in C++, a flag says which one it holds, and operations keep
//! the cheap form when they can.

use ui_gfx_s1::geometry::point::Point;
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s2::geometry::rect_conversions::to_enclosing_rect;
use ui_gfx_s2::geometry::rect_f::RectF;
use ui_gfx_s2::printf::format_g;
use ui_gfx_s3::geometry::axis_transform2d::AxisTransform2d;
use ui_gfx_s3::geometry::clamp_float_geometry::clamp_float_geometry;
use ui_gfx_s3::geometry::matrix44::Matrix44;
use ui_gfx_s3::geometry::point_conversions::to_rounded_point;

use crate::geometry::box_f::BoxF;
use crate::geometry::decomposed_transform::DecomposedTransform;
use crate::geometry::matrix44_ext::Matrix44Ext;
use crate::geometry::point3_f::Point3F;
use crate::geometry::quad_f::QuadF;
use crate::geometry::quaternion::Quaternion;
use crate::geometry::sin_cos_degrees::sin_cos_degrees;
use crate::geometry::transform_util::{
    accumulate_decomposed_transforms, blend_decomposed_transforms,
};
use crate::geometry::vector3d_f::Vector3dF;

/// `gfx::Transform`: a 4x4 transform. The 2D forms are kept as an
/// [`AxisTransform2d`] until a 3D operation needs the full matrix.
#[derive(Clone, Copy, Debug)]
pub struct Transform {
    /// `full_matrix_`: whether `matrix` holds the transform. When it is false,
    /// `axis_2d` does, and `matrix` is not read.
    full_matrix: bool,
    axis_2d: AxisTransform2d,
    matrix: Matrix44,
}

impl Default for Transform {
    /// The identity, in the 2D form.
    fn default() -> Self {
        Self {
            full_matrix: false,
            axis_2d: AxisTransform2d::default(),
            matrix: Matrix44::default(),
        }
    }
}

/// `AxisTransform2dToMatrix44`.
fn axis_transform2d_to_matrix44(axis_2d: &AxisTransform2d) -> Matrix44 {
    let sx = f64::from(axis_2d.scale().x());
    let sy = f64::from(axis_2d.scale().y());
    let tx = f64::from(axis_2d.translation().x());
    let ty = f64::from(axis_2d.translation().y());
    Matrix44::new(
        sx, 0.0, 0.0, 0.0, // col 0
        0.0, sy, 0.0, 0.0, // col 1
        0.0, 0.0, 1.0, 0.0, // col 2
        tx, ty, 0.0, 1.0,
    )
}

/// `AxisTransform2dToColMajor`: the 16 values by columns.
fn axis_transform2d_to_col_major<T: Copy + From<f32> + From<u8>>(
    axis_2d: &AxisTransform2d,
    a: &mut [T; 16],
) {
    let zero = T::from(0);
    let one = T::from(1);
    a[0] = T::from(axis_2d.scale().x());
    a[5] = T::from(axis_2d.scale().y());
    a[12] = T::from(axis_2d.translation().x());
    a[13] = T::from(axis_2d.translation().y());
    for i in [1, 2, 3, 4, 6, 7, 8, 9, 11, 14] {
        a[i] = zero;
    }
    a[10] = one;
    a[15] = one;
}

/// `base::IsValueInRangeForNumericType<int>` for a double: the value, truncated
/// towards zero, fits in an `int`.
fn is_value_in_range_for_int(value: f64) -> bool {
    value.is_finite() && value > -2_147_483_649.0 && value < 2_147_483_648.0
}

/// `kEpsilon` of `transform.cc`.
const K_EPSILON: f64 = f32::EPSILON as f64;

impl Transform {
    /// `Transform(const AxisTransform2d&)`: the 2D form.
    pub fn from_axis_transform2d(axis_2d: AxisTransform2d) -> Self {
        Self {
            full_matrix: false,
            axis_2d,
            matrix: Matrix44::default(),
        }
    }

    /// `explicit Transform(const Quaternion& q)`.
    pub fn from_quaternion(q: &Quaternion) -> Self {
        Self::from_full_matrix(
            1.0 - 2.0 * (q.y() * q.y() + q.z() * q.z()),
            2.0 * (q.x() * q.y() + q.z() * q.w()),
            2.0 * (q.x() * q.z() - q.y() * q.w()),
            0.0,
            2.0 * (q.x() * q.y() - q.z() * q.w()),
            1.0 - 2.0 * (q.x() * q.x() + q.z() * q.z()),
            2.0 * (q.y() * q.z() + q.x() * q.w()),
            0.0,
            2.0 * (q.x() * q.z() + q.y() * q.w()),
            2.0 * (q.y() * q.z() - q.x() * q.w()),
            1.0 - 2.0 * (q.x() * q.x() + q.y() * q.y()),
            0.0,
            0.0,
            0.0,
            0.0,
            1.0,
        )
    }

    /// The private constructor from 16 values, in the order of the matrix
    /// constructor. The result is in the full form.
    #[allow(clippy::too_many_arguments)]
    fn from_full_matrix(
        r0c0: f64,
        r1c0: f64,
        r2c0: f64,
        r3c0: f64,
        r0c1: f64,
        r1c1: f64,
        r2c1: f64,
        r3c1: f64,
        r0c2: f64,
        r1c2: f64,
        r2c2: f64,
        r3c2: f64,
        r0c3: f64,
        r1c3: f64,
        r2c3: f64,
        r3c3: f64,
    ) -> Self {
        Self {
            full_matrix: true,
            axis_2d: AxisTransform2d::default(),
            matrix: Matrix44::new(
                r0c0, r1c0, r2c0, r3c0, r0c1, r1c1, r2c1, r3c1, r0c2, r1c2, r2c2, r3c2, r0c3, r1c3,
                r2c3, r3c3,
            ),
        }
    }

    /// `Transform(float scale_x, float scale_y, float trans_x, float trans_y)`:
    /// the 2D form.
    fn from_scale_and_translation(scale_x: f32, scale_y: f32, trans_x: f32, trans_y: f32) -> Self {
        Self {
            full_matrix: false,
            axis_2d: AxisTransform2d::from_scale_and_translation(
                Vector2dF::new(scale_x, scale_y),
                Vector2dF::new(trans_x, trans_y),
            ),
            matrix: Matrix44::default(),
        }
    }

    /// `Transform(Matrix44::kUninitialized)`: a full matrix, with values that
    /// the caller sets.
    fn uninitialized() -> Self {
        Self {
            full_matrix: true,
            axis_2d: AxisTransform2d::default(),
            matrix: Matrix44::new_uninitialized(),
        }
    }

    /// `RowMajor`: the 16 values by rows.
    #[allow(clippy::too_many_arguments)]
    pub fn row_major(
        r0c0: f64,
        r0c1: f64,
        r0c2: f64,
        r0c3: f64,
        r1c0: f64,
        r1c1: f64,
        r1c2: f64,
        r1c3: f64,
        r2c0: f64,
        r2c1: f64,
        r2c2: f64,
        r2c3: f64,
        r3c0: f64,
        r3c1: f64,
        r3c2: f64,
        r3c3: f64,
    ) -> Self {
        Self::from_full_matrix(
            r0c0, r1c0, r2c0, r3c0, r0c1, r1c1, r2c1, r3c1, r0c2, r1c2, r2c2, r3c2, r0c3, r1c3,
            r2c3, r3c3,
        )
    }

    /// `ColMajor`: the 16 values by columns.
    #[allow(clippy::too_many_arguments)]
    pub fn col_major_values(
        r0c0: f64,
        r1c0: f64,
        r2c0: f64,
        r3c0: f64,
        r0c1: f64,
        r1c1: f64,
        r2c1: f64,
        r3c1: f64,
        r0c2: f64,
        r1c2: f64,
        r2c2: f64,
        r3c2: f64,
        r0c3: f64,
        r1c3: f64,
        r2c3: f64,
        r3c3: f64,
    ) -> Self {
        Self::from_full_matrix(
            r0c0, r1c0, r2c0, r3c0, r0c1, r1c1, r2c1, r3c1, r0c2, r1c2, r2c2, r3c2, r0c3, r1c3,
            r2c3, r3c3,
        )
    }

    /// `Affine(a, b, c, d, e, f)`.
    pub fn affine(a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) -> Self {
        Self::col_major_values(
            a, b, 0.0, 0.0, c, d, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, e, f, 0.0, 1.0,
        )
    }

    /// `MakeTranslation(tx, ty)`: the 2D form.
    pub fn make_translation(tx: f32, ty: f32) -> Self {
        Self::from_scale_and_translation(1.0, 1.0, tx, ty)
    }

    /// `MakeTranslation(const Vector2dF&)`.
    pub fn make_translation_vector(v: Vector2dF) -> Self {
        Self::make_translation(v.x(), v.y())
    }

    /// `MakeScale(sx, sy)`: the 2D form.
    pub fn make_scale(sx: f32, sy: f32) -> Self {
        Self::from_scale_and_translation(sx, sy, 0.0, 0.0)
    }

    /// `MakeScale(scale)`.
    pub fn make_scale_uniform(scale: f32) -> Self {
        Self::make_scale(scale, scale)
    }

    /// `Make90degRotation()`.
    pub fn make_90deg_rotation() -> Self {
        Self::affine(0.0, 1.0, -1.0, 0.0, 0.0, 0.0)
    }

    /// `Make180degRotation()`.
    pub fn make_180deg_rotation() -> Self {
        Self::make_scale_uniform(-1.0)
    }

    /// `Make270degRotation()`.
    pub fn make_270deg_rotation() -> Self {
        Self::affine(0.0, -1.0, 1.0, 0.0, 0.0, 0.0)
    }

    /// `ColMajor(const double a[16])`.
    pub fn col_major(a: &[f64; 16]) -> Self {
        Self::col_major_values(
            a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11], a[12], a[13],
            a[14], a[15],
        )
    }

    /// `ColMajorF(const float a[16])`. A matrix with only scale and translation
    /// becomes the 2D form.
    pub fn col_major_f(a: &[f32; 16]) -> Self {
        let is_2d = [a[1], a[2], a[3], a[4]] == [0.0; 4]
            && [a[6], a[7], a[8], a[9]] == [0.0; 4]
            && a[10] == 1.0
            && a[11] == 0.0
            && a[14] == 0.0
            && a[15] == 1.0;
        if is_2d {
            return Self::from_scale_and_translation(a[0], a[5], a[12], a[13]);
        }
        Self::col_major_values(
            f64::from(a[0]),
            f64::from(a[1]),
            f64::from(a[2]),
            f64::from(a[3]),
            f64::from(a[4]),
            f64::from(a[5]),
            f64::from(a[6]),
            f64::from(a[7]),
            f64::from(a[8]),
            f64::from(a[9]),
            f64::from(a[10]),
            f64::from(a[11]),
            f64::from(a[12]),
            f64::from(a[13]),
            f64::from(a[14]),
            f64::from(a[15]),
        )
    }

    /// `GetFullMatrix`: the matrix, whichever form this transform has.
    fn get_full_matrix(&self) -> Matrix44 {
        if self.full_matrix {
            let matrix = &self.matrix;
            *matrix
        } else {
            let axis_2d = &self.axis_2d;
            axis_transform2d_to_matrix44(axis_2d)
        }
    }

    /// `EnsureFullMatrix`: changes to the full form, and returns the matrix.
    fn ensure_full_matrix(&mut self) -> &mut Matrix44 {
        if !self.full_matrix {
            self.full_matrix = true;
            self.matrix = axis_transform2d_to_matrix44(&self.axis_2d);
        }
        &mut self.matrix
    }

    /// `GetColMajor`: the 16 values by columns.
    pub fn get_col_major(&self, a: &mut [f64; 16]) {
        if self.full_matrix {
            let matrix = &self.matrix;
            matrix.get_col_major(a)
        } else {
            let axis_2d = &self.axis_2d;
            axis_transform2d_to_col_major(axis_2d, a)
        }
    }

    /// `GetColMajorF`: the 16 values by columns, as floats.
    pub fn get_col_major_f(&self, a: &mut [f32; 16]) {
        if self.full_matrix {
            let matrix = &self.matrix;
            matrix.get_col_major_f(a)
        } else {
            let axis_2d = &self.axis_2d;
            axis_transform2d_to_col_major(axis_2d, a)
        }
    }

    /// `rc(row, col)`: the value in `row` and `col`. Indices that are out of
    /// range give zero.
    pub fn rc(&self, row: usize, col: usize) -> f64 {
        if self.full_matrix {
            self.matrix.rc(row, col).unwrap_or(0.0)
        } else {
            let (s, t) = (self.axis_2d.scale(), self.axis_2d.translation());
            let m: [[f32; 4]; 4] = [
                [s.x(), 0.0, 0.0, t.x()],
                [0.0, s.y(), 0.0, t.y()],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ];
            m.get(row)
                .and_then(|r| r.get(col))
                .map_or(0.0, |v| f64::from(*v))
        }
    }

    /// `set_rc(row, col, v)`: changes to the full form, then sets the value.
    pub fn set_rc(&mut self, row: usize, col: usize, v: f64) {
        self.ensure_full_matrix().set_rc(row, col, v);
    }

    /// `ColMajorData(index)`: the value at `index` in column-major order.
    pub fn col_major_data(&self, index: usize) -> f64 {
        self.rc(index % 4, index / 4)
    }

    /// `RotateAboutXAxis(degrees)`.
    pub fn rotate_about_x_axis(&mut self, degrees: f64) {
        let sin_cos = sin_cos_degrees(degrees);
        if sin_cos.is_zero_angle() {
            return;
        }
        self.ensure_full_matrix()
            .rotate_about_x_axis_sin_cos(sin_cos.sin, sin_cos.cos);
    }

    /// `RotateAboutYAxis(degrees)`.
    pub fn rotate_about_y_axis(&mut self, degrees: f64) {
        let sin_cos = sin_cos_degrees(degrees);
        if sin_cos.is_zero_angle() {
            return;
        }
        self.ensure_full_matrix()
            .rotate_about_y_axis_sin_cos(sin_cos.sin, sin_cos.cos);
    }

    /// `RotateAboutZAxis(degrees)`.
    pub fn rotate_about_z_axis(&mut self, degrees: f64) {
        let sin_cos = sin_cos_degrees(degrees);
        if sin_cos.is_zero_angle() {
            return;
        }
        self.ensure_full_matrix()
            .rotate_about_z_axis_sin_cos(sin_cos.sin, sin_cos.cos);
    }

    /// `Rotate(degrees)`: a rotation about the z axis.
    pub fn rotate(&mut self, degrees: f64) {
        self.rotate_about_z_axis(degrees);
    }

    /// `RotateAbout(x, y, z, degrees)`.
    pub fn rotate_about(&mut self, x: f64, y: f64, z: f64, degrees: f64) {
        let sin_cos = sin_cos_degrees(degrees);
        if sin_cos.is_zero_angle() {
            return;
        }
        let square_length = x * x + y * y + z * z;
        if square_length == 0.0 {
            return;
        }
        let (mut x, mut y, mut z) = (x, y, z);
        if square_length != 1.0 {
            let scale = 1.0 / square_length.sqrt();
            x *= scale;
            y *= scale;
            z *= scale;
        }
        self.ensure_full_matrix()
            .rotate_unit_sin_cos(x, y, z, sin_cos.sin, sin_cos.cos);
    }

    /// `RotateAbout(const Vector3dF& axis, degrees)`.
    pub fn rotate_about_vector(&mut self, axis: &Vector3dF, degrees: f64) {
        self.rotate_about(
            f64::from(axis.x()),
            f64::from(axis.y()),
            f64::from(axis.z()),
            degrees,
        );
    }

    /// `Determinant()`.
    pub fn determinant(&self) -> f64 {
        if self.full_matrix {
            self.matrix.determinant()
        } else {
            self.axis_2d.determinant()
        }
    }

    /// `Scale(x, y)`: pre-multiplies by a scale.
    pub fn scale(&mut self, x: f32, y: f32) {
        if self.full_matrix {
            let matrix = &mut self.matrix;
            matrix.pre_scale(f64::from(x), f64::from(y))
        } else {
            let axis_2d = &mut self.axis_2d;
            axis_2d.pre_scale(Vector2dF::new(x, y))
        }
    }

    /// `Scale(scale)`.
    pub fn scale_uniform(&mut self, scale: f32) {
        self.scale(scale, scale);
    }

    /// `PostScale(x, y)`: post-multiplies by a scale.
    pub fn post_scale(&mut self, x: f32, y: f32) {
        if self.full_matrix {
            let matrix = &mut self.matrix;
            matrix.post_scale(f64::from(x), f64::from(y))
        } else {
            let axis_2d = &mut self.axis_2d;
            axis_2d.post_scale(Vector2dF::new(x, y))
        }
    }

    /// `PostScale(scale)`.
    pub fn post_scale_uniform(&mut self, scale: f32) {
        self.post_scale(scale, scale);
    }

    /// `Scale3d(x, y, z)`.
    pub fn scale3d(&mut self, x: f32, y: f32, z: f32) {
        if z == 1.0 {
            self.scale(x, y);
        } else {
            self.ensure_full_matrix()
                .pre_scale3d(f64::from(x), f64::from(y), f64::from(z));
        }
    }

    /// `PostScale3d(x, y, z)`.
    pub fn post_scale3d(&mut self, x: f32, y: f32, z: f32) {
        if z == 1.0 {
            self.post_scale(x, y);
        } else {
            self.ensure_full_matrix()
                .post_scale3d(f64::from(x), f64::from(y), f64::from(z));
        }
    }

    /// `Translate(const Vector2dF&)`.
    pub fn translate_vector(&mut self, offset: Vector2dF) {
        self.translate(offset.x(), offset.y());
    }

    /// `Translate(x, y)`: pre-multiplies by a translation.
    pub fn translate(&mut self, x: f32, y: f32) {
        if self.full_matrix {
            let matrix = &mut self.matrix;
            matrix.pre_translate(f64::from(x), f64::from(y))
        } else {
            let axis_2d = &mut self.axis_2d;
            axis_2d.pre_translate(Vector2dF::new(x, y))
        }
    }

    /// `PostTranslate(const Vector2dF&)`.
    pub fn post_translate_vector(&mut self, offset: Vector2dF) {
        self.post_translate(offset.x(), offset.y());
    }

    /// `PostTranslate(x, y)`: post-multiplies by a translation.
    pub fn post_translate(&mut self, x: f32, y: f32) {
        if self.full_matrix {
            let matrix = &mut self.matrix;
            matrix.post_translate(f64::from(x), f64::from(y))
        } else {
            let axis_2d = &mut self.axis_2d;
            axis_2d.post_translate(Vector2dF::new(x, y))
        }
    }

    /// `PostTranslate3d(const Vector3dF&)`.
    pub fn post_translate3d_vector(&mut self, offset: Vector3dF) {
        self.post_translate3d(offset.x(), offset.y(), offset.z());
    }

    /// `PostTranslate3d(x, y, z)`.
    pub fn post_translate3d(&mut self, x: f32, y: f32, z: f32) {
        if z == 0.0 {
            self.post_translate(x, y);
        } else {
            self.ensure_full_matrix()
                .post_translate3d(f64::from(x), f64::from(y), f64::from(z));
        }
    }

    /// `Translate3d(const Vector3dF&)`.
    pub fn translate3d_vector(&mut self, offset: Vector3dF) {
        self.translate3d(offset.x(), offset.y(), offset.z());
    }

    /// `Translate3d(x, y, z)`.
    pub fn translate3d(&mut self, x: f32, y: f32, z: f32) {
        if z == 0.0 {
            self.translate(x, y);
        } else {
            self.ensure_full_matrix()
                .pre_translate3d(f64::from(x), f64::from(y), f64::from(z));
        }
    }

    /// `Skew(degrees_x, degrees_y)`.
    pub fn skew(&mut self, degrees_x: f64, degrees_y: f64) {
        if degrees_x == 0.0 && degrees_y == 0.0 {
            return;
        }
        self.ensure_full_matrix()
            .skew(tan_degrees(degrees_x), tan_degrees(degrees_y));
    }

    /// `SkewX(degrees)`.
    pub fn skew_x(&mut self, degrees: f64) {
        self.skew(degrees, 0.0);
    }

    /// `SkewY(degrees)`.
    pub fn skew_y(&mut self, degrees: f64) {
        self.skew(0.0, degrees);
    }

    /// `ApplyPerspectiveDepth(depth)`.
    pub fn apply_perspective_depth(&mut self, depth: f64) {
        if depth == 0.0 {
            return;
        }
        self.ensure_full_matrix().apply_perspective_depth(depth);
    }

    /// `Is2dProportionalUpscaleAndOr2dTranslation`.
    pub fn is_2d_proportional_upscale_and_or_2d_translation(&self) -> bool {
        if !self.full_matrix {
            return self.axis_2d.scale().x() >= 1.0
                && self.axis_2d.scale().x() == self.axis_2d.scale().y();
        }
        let m = &self.matrix;
        m.is_scale_or_translation()
            && self.mrc(0, 0) >= 1.0
            && self.mrc(1, 1) == self.mrc(0, 0)
            && self.mrc(2, 2) == 1.0
            && self.mrc(2, 3) == 0.0
    }

    /// `IsIdentityOrIntegerTranslation`.
    pub fn is_identity_or_integer_translation(&self) -> bool {
        if !self.is_identity_or_translation() {
            return false;
        }
        if !self.full_matrix {
            for t in [
                self.axis_2d.translation().x(),
                self.axis_2d.translation().y(),
            ] {
                if !is_value_in_range_for_int(f64::from(t)) || (t as i32) as f32 != t {
                    return false;
                }
            }
            return true;
        }
        for t in [self.mrc(0, 3), self.mrc(1, 3), self.mrc(2, 3)] {
            if !is_value_in_range_for_int(t) || f64::from(t as i32) != t {
                return false;
            }
        }
        true
    }

    /// `IsIdentityOrInteger2dTranslation`.
    pub fn is_identity_or_integer_2d_translation(&self) -> bool {
        self.is_identity_or_integer_translation() && self.rc(2, 3) == 0.0
    }

    /// `Creates3d`.
    pub fn creates3d(&self) -> bool {
        if !self.full_matrix {
            return false;
        }
        self.mrc(2, 0) != 0.0 || self.mrc(2, 1) != 0.0 || self.mrc(2, 3) != 0.0
    }

    /// `IsBackFaceVisible`.
    pub fn is_back_face_visible(&self) -> bool {
        if !self.full_matrix {
            return false;
        }
        let determinant = self.matrix.determinant();
        if determinant == 0.0 {
            return false;
        }
        let m = |r, c| self.mrc(r, c);
        let cofactor_part_1 = m(0, 0) * m(1, 1) * m(3, 3);
        let cofactor_part_2 = m(0, 1) * m(1, 3) * m(3, 0);
        let cofactor_part_3 = m(0, 3) * m(1, 0) * m(3, 1);
        let cofactor_part_4 = m(0, 0) * m(1, 3) * m(3, 1);
        let cofactor_part_5 = m(0, 1) * m(1, 0) * m(3, 3);
        let cofactor_part_6 = m(0, 3) * m(1, 1) * m(3, 0);
        let cofactor33 = cofactor_part_1 + cofactor_part_2 + cofactor_part_3
            - cofactor_part_4
            - cofactor_part_5
            - cofactor_part_6;
        cofactor33 * determinant < -K_EPSILON
    }

    /// `GetInverse(Transform* transform)`: writes the inverse to `transform`,
    /// and returns whether this transform is invertible. When it is not,
    /// `transform` is set to the identity.
    pub fn get_inverse(&self, transform: &mut Transform) -> bool {
        if !self.full_matrix {
            transform.full_matrix = false;
            if self.axis_2d.is_invertible() {
                transform.axis_2d = self.axis_2d;
                transform.axis_2d.invert();
                return true;
            }
            transform.axis_2d = AxisTransform2d::default();
            return false;
        }
        if let Some(inverse) = self.matrix.get_inverse() {
            transform.full_matrix = true;
            transform.matrix = inverse;
            return true;
        }
        transform.make_identity();
        false
    }

    /// `GetCheckedInverse`: the inverse. The C++ code checks in debug builds
    /// that it exists, and this port does not.
    pub fn get_checked_inverse(&self) -> Transform {
        let mut inverse = Transform::default();
        self.get_inverse(&mut inverse);
        inverse
    }

    /// `InverseOrIdentity`.
    pub fn inverse_or_identity(&self) -> Transform {
        let mut inverse = Transform::default();
        self.get_inverse(&mut inverse);
        inverse
    }

    /// `MakeIdentity`.
    pub fn make_identity(&mut self) {
        self.full_matrix = false;
        self.axis_2d = AxisTransform2d::default();
    }

    /// `rc` of the full matrix, for the code that only uses it after the flag
    /// has been checked. Out-of-range indices give zero.
    fn mrc(&self, row: usize, col: usize) -> f64 {
        self.matrix.rc(row, col).unwrap_or(0.0)
    }

    /// `Preserves2dAffine`.
    pub fn preserves_2d_affine(&self) -> bool {
        if !self.full_matrix {
            return true;
        }
        let is_flat_ignore_z = [self.mrc(2, 0), self.mrc(2, 1), 0.0, self.mrc(2, 3)] == [0.0; 4];
        let has_no_perspective_ignore_z =
            [self.mrc(3, 0), self.mrc(3, 1), 0.0, self.mrc(3, 3)] == [0.0, 0.0, 0.0, 1.0];
        is_flat_ignore_z && has_no_perspective_ignore_z
    }

    /// `Preserves2dAxisAlignment`.
    pub fn preserves_2d_axis_alignment(&self) -> bool {
        if !self.full_matrix {
            return self.axis_2d.scale().x().is_finite() && self.axis_2d.scale().y().is_finite();
        }
        let w = self.mrc(3, 3);
        if self.mrc(3, 0) != 0.0 || self.mrc(3, 1) != 0.0 {
            return false;
        }
        if w != 1.0 && w != 0.0 && !is_normal_float(w) {
            return false;
        }
        let Some(m) = get_normalized_abs2x2(&self.matrix, w) else {
            return false;
        };
        let mut num_non_zero_in_row_0 = 0;
        let mut num_non_zero_in_row_1 = 0;
        let mut num_non_zero_in_col_0 = 0;
        let mut num_non_zero_in_col_1 = 0;
        if m.m00 > K_EPSILON {
            num_non_zero_in_row_0 += 1;
            num_non_zero_in_col_0 += 1;
        }
        if m.m01 > K_EPSILON {
            num_non_zero_in_row_0 += 1;
            num_non_zero_in_col_1 += 1;
        }
        if m.m10 > K_EPSILON {
            num_non_zero_in_row_1 += 1;
            num_non_zero_in_col_0 += 1;
        }
        if m.m11 > K_EPSILON {
            num_non_zero_in_row_1 += 1;
            num_non_zero_in_col_1 += 1;
        }
        num_non_zero_in_row_0 <= 1
            && num_non_zero_in_row_1 <= 1
            && num_non_zero_in_col_0 <= 1
            && num_non_zero_in_col_1 <= 1
    }

    /// `NonDegeneratePreserves2dAxisAlignment`.
    pub fn non_degenerate_preserves_2d_axis_alignment(&self) -> bool {
        if !self.full_matrix {
            return self.axis_2d.scale().x().is_finite()
                && f64::from(self.axis_2d.scale().x()) > K_EPSILON
                && self.axis_2d.scale().y().is_finite()
                && f64::from(self.axis_2d.scale().y()) > K_EPSILON;
        }
        let w = self.mrc(3, 3);
        if self.mrc(3, 0) != 0.0 || self.mrc(3, 1) != 0.0 {
            return false;
        }
        if w != 1.0
            && (w.partial_cmp(&K_EPSILON) != Some(std::cmp::Ordering::Greater)
                || !is_normal_float(w))
        {
            return false;
        }
        let Some(m) = get_normalized_abs2x2(&self.matrix, w) else {
            return false;
        };
        let have_0_0 = m.m00 > K_EPSILON;
        let have_0_1 = m.m01 > K_EPSILON;
        let have_1_0 = m.m10 > K_EPSILON;
        let have_1_1 = m.m11 > K_EPSILON;
        have_0_0 == have_1_1 && have_0_1 == have_1_0 && have_0_0 != have_0_1
    }

    /// `Transpose()`: a scale is unchanged, and anything else is transposed in
    /// the full form.
    pub fn transpose(&mut self) {
        if !self.is_scale2d() {
            self.ensure_full_matrix().transpose();
        }
    }

    /// `ApplyTransformOrigin(x, y, z)`.
    pub fn apply_transform_origin(&mut self, x: f32, y: f32, z: f32) {
        self.post_translate3d(x, y, z);
        self.translate3d(-x, -y, -z);
    }

    /// `Zoom(zoom_factor)`.
    pub fn zoom(&mut self, zoom_factor: f32) {
        if self.full_matrix {
            self.matrix.zoom(f64::from(zoom_factor));
        } else {
            self.axis_2d.zoom(zoom_factor);
        }
    }

    /// `Flatten()`.
    pub fn flatten(&mut self) {
        if self.full_matrix {
            self.matrix.flatten();
        }
    }

    /// `IsFlat()`.
    pub fn is_flat(&self) -> bool {
        if !self.full_matrix {
            return true;
        }
        self.matrix.is_flat()
    }

    /// `Is2dTransform()`.
    pub fn is_2d_transform(&self) -> bool {
        if !self.full_matrix {
            return true;
        }
        self.matrix.is_2d_transform()
    }

    /// `To2dTranslation()`.
    pub fn to_2d_translation(&self) -> Vector2dF {
        if !self.full_matrix {
            return Vector2dF::new(
                clamp_float_geometry(self.axis_2d.translation().x()),
                clamp_float_geometry(self.axis_2d.translation().y()),
            );
        }
        Vector2dF::new(
            clamp_float_geometry(self.mrc(0, 3)),
            clamp_float_geometry(self.mrc(1, 3)),
        )
    }

    /// `To3dTranslation()`.
    pub fn to_3d_translation(&self) -> Vector3dF {
        if !self.full_matrix {
            return Vector3dF::new(
                clamp_float_geometry(self.axis_2d.translation().x()),
                clamp_float_geometry(self.axis_2d.translation().y()),
                0.0,
            );
        }
        Vector3dF::new(
            clamp_float_geometry(self.mrc(0, 3)),
            clamp_float_geometry(self.mrc(1, 3)),
            clamp_float_geometry(self.mrc(2, 3)),
        )
    }

    /// `To2dScale()`.
    pub fn to_2d_scale(&self) -> Vector2dF {
        if !self.full_matrix {
            return Vector2dF::new(
                clamp_float_geometry(self.axis_2d.scale().x()),
                clamp_float_geometry(self.axis_2d.scale().y()),
            );
        }
        Vector2dF::new(
            clamp_float_geometry(self.mrc(0, 0)),
            clamp_float_geometry(self.mrc(1, 1)),
        )
    }

    /// `IsScale2d()`.
    pub fn is_scale2d(&self) -> bool {
        if !self.full_matrix {
            return self.axis_2d.translation().is_zero();
        }
        self.matrix.is_scale() && self.mrc(2, 2) == 1.0
    }

    /// `IsScaleOrTranslation()`.
    pub fn is_scale_or_translation(&self) -> bool {
        if !self.full_matrix {
            return true;
        }
        self.matrix.is_scale_or_translation()
    }

    /// `HasPerspective()`.
    pub fn has_perspective(&self) -> bool {
        if !self.full_matrix {
            return false;
        }
        self.matrix.has_perspective()
    }

    /// `IsInvertible()`.
    pub fn is_invertible(&self) -> bool {
        if !self.full_matrix {
            return self.axis_2d.is_invertible();
        }
        self.matrix.is_invertible()
    }

    /// `IsIdentity()`.
    pub fn is_identity(&self) -> bool {
        if !self.full_matrix {
            return self.axis_2d == AxisTransform2d::default();
        }
        self.matrix.is_identity()
    }

    /// `IsIdentityOrTranslation()`.
    pub fn is_identity_or_translation(&self) -> bool {
        if !self.full_matrix {
            return self.axis_2d.scale() == &Vector2dF::new(1.0, 1.0);
        }
        self.matrix.is_identity_or_translation()
    }

    /// `IsIdentityOr2dTranslation()`.
    pub fn is_identity_or_2d_translation(&self) -> bool {
        if !self.full_matrix {
            return self.axis_2d.scale() == &Vector2dF::new(1.0, 1.0);
        }
        self.matrix.is_identity_or_translation() && self.mrc(2, 3) == 0.0
    }

    /// `IsPositiveScaleOrTranslation()`.
    pub fn is_positive_scale_or_translation(&self) -> bool {
        if !self.full_matrix {
            return self.axis_2d.scale().x() > 0.0 && self.axis_2d.scale().y() > 0.0;
        }
        if !self.matrix.is_scale_or_translation() {
            return false;
        }
        self.mrc(0, 0) > 0.0 && self.mrc(1, 1) > 0.0 && self.mrc(2, 2) > 0.0
    }

    /// `MapPoint(const PointF&)`.
    pub fn map_point(&self, point: PointF) -> PointF {
        if !self.full_matrix {
            return self.axis_2d.map_point(point);
        }
        self.map_point_internal(&self.matrix, point)
    }

    /// `MapPoint(const Point&)`: the point is mapped as floats and rounded.
    pub fn map_point_int(&self, point: Point) -> Point {
        to_rounded_point(self.map_point(PointF::new(point.x() as f32, point.y() as f32)))
    }

    /// `MapPoint(const Point3F&)`.
    pub fn map_point3d(&self, point: Point3F) -> Point3F {
        if !self.full_matrix {
            let result = self.axis_2d.map_point(point.as_point_f());
            return Point3F::new(result.x(), result.y(), clamp_float_geometry(point.z()));
        }
        self.map_point3d_internal(&self.matrix, point)
    }

    /// `MapVector(const Vector3dF&)`.
    pub fn map_vector(&self, vector: Vector3dF) -> Vector3dF {
        if !self.full_matrix {
            return Vector3dF::new(
                clamp_float_geometry(vector.x() * self.axis_2d.scale().x()),
                clamp_float_geometry(vector.y() * self.axis_2d.scale().y()),
                clamp_float_geometry(vector.z()),
            );
        }
        let mut p = [
            f64::from(vector.x()),
            f64::from(vector.y()),
            f64::from(vector.z()),
            0.0,
        ];
        self.matrix.map_vector4(&mut p);
        Vector3dF::new(
            clamp_float_geometry(p[0]),
            clamp_float_geometry(p[1]),
            clamp_float_geometry(p[2]),
        )
    }

    /// `TransformVector4(span<float, 4>)`: maps `vector` in place.
    pub fn transform_vector4(&self, vector: &mut [f32; 4]) {
        if !self.full_matrix {
            vector[0] =
                vector[0] * self.axis_2d.scale().x() + vector[3] * self.axis_2d.translation().x();
            vector[1] =
                vector[1] * self.axis_2d.scale().y() + vector[3] * self.axis_2d.translation().y();
            for v in vector.iter_mut() {
                *v = clamp_float_geometry(*v);
            }
        } else {
            let mut v = [
                f64::from(vector[0]),
                f64::from(vector[1]),
                f64::from(vector[2]),
                f64::from(vector[3]),
            ];
            self.matrix.map_vector4(&mut v);
            for (out, value) in vector.iter_mut().zip(v) {
                *out = clamp_float_geometry(value);
            }
        }
    }

    /// `InverseMapPoint(const PointF&)`.
    pub fn inverse_map_point(&self, point: PointF) -> Option<PointF> {
        if !self.full_matrix {
            if !self.axis_2d.is_invertible() {
                return None;
            }
            return Some(self.axis_2d.inverse_map_point(point));
        }
        let inverse = self.matrix.get_inverse()?;
        Some(self.map_point_internal(&inverse, point))
    }

    /// `InverseMapPoint(const Point&)`.
    pub fn inverse_map_point_int(&self, point: Point) -> Option<Point> {
        self.inverse_map_point(PointF::new(point.x() as f32, point.y() as f32))
            .map(to_rounded_point)
    }

    /// `InverseMapPoint(const Point3F&)`.
    pub fn inverse_map_point3d(&self, point: Point3F) -> Option<Point3F> {
        if !self.full_matrix {
            if !self.axis_2d.is_invertible() {
                return None;
            }
            let result = self.axis_2d.inverse_map_point(point.as_point_f());
            return Some(Point3F::new(
                result.x(),
                result.y(),
                clamp_float_geometry(point.z()),
            ));
        }
        let inverse = self.matrix.get_inverse()?;
        Some(self.map_point3d_internal(&inverse, point))
    }

    /// `MapRect(const RectF&)`.
    pub fn map_rect(&self, rect: RectF) -> RectF {
        if self.is_identity() {
            return rect;
        }
        if !self.full_matrix {
            if self.axis_2d.scale().x() >= 0.0 && self.axis_2d.scale().y() >= 0.0 {
                return self.axis_2d.map_rect(rect);
            }
        } else if self.matrix.is_scale_or_translation()
            && self.mrc(0, 0) >= 0.0
            && self.mrc(1, 1) >= 0.0
        {
            let sx = self.mrc(0, 0);
            let sy = self.mrc(1, 1);
            let tx = self.mrc(0, 3);
            let ty = self.mrc(1, 3);
            let x = clamp_float_geometry(f64::from(rect.x()) * sx + tx);
            let y = clamp_float_geometry(f64::from(rect.y()) * sy + ty);
            return RectF::from_xywh(
                x,
                y,
                clamp_float_geometry(f64::from(rect.right()) * sx + tx) - x,
                clamp_float_geometry(f64::from(rect.bottom()) * sy + ty) - y,
            );
        }
        self.map_quad(QuadF::from_rect(&rect)).bounding_box()
    }

    /// `MapRect(const Rect&)`.
    pub fn map_rect_int(&self, rect: Rect) -> Rect {
        if self.is_identity() {
            return rect;
        }
        to_enclosing_rect(&self.map_rect(RectF::from(rect)))
    }

    /// `InverseMapRect(const RectF&)`.
    pub fn inverse_map_rect(&self, rect: RectF) -> Option<RectF> {
        if self.is_identity() {
            return Some(rect);
        }
        if !self.full_matrix {
            if !self.axis_2d.is_invertible() {
                return None;
            }
            if self.axis_2d.scale().x() > 0.0 && self.axis_2d.scale().y() > 0.0 {
                return Some(self.axis_2d.inverse_map_rect(rect));
            }
        }
        let mut inverse = Transform::default();
        if !self.get_inverse(&mut inverse) {
            return None;
        }
        Some(inverse.map_rect(rect))
    }

    /// `InverseMapRect(const Rect&)`.
    pub fn inverse_map_rect_int(&self, rect: Rect) -> Option<Rect> {
        if self.is_identity() {
            return Some(rect);
        }
        self.inverse_map_rect(RectF::from(rect))
            .map(|mapped| to_enclosing_rect(&mapped))
    }

    /// `MapBox(const BoxF&)`: the box that bounds the eight mapped corners.
    pub fn map_box(&self, box_f: &BoxF) -> BoxF {
        let mut bounds = BoxF::default();
        let mut first_point = true;
        for corner in 0..8 {
            let mut point = *box_f.origin();
            point += Vector3dF::new(
                if corner & 1 != 0 { box_f.width() } else { 0.0 },
                if corner & 2 != 0 { box_f.height() } else { 0.0 },
                if corner & 4 != 0 { box_f.depth() } else { 0.0 },
            );
            point = self.map_point3d(point);
            if first_point {
                bounds.set_origin(point);
                first_point = false;
            } else {
                bounds.expand_to(&point);
            }
        }
        bounds
    }

    /// `MapQuad(const QuadF&)`.
    pub fn map_quad(&self, quad: QuadF) -> QuadF {
        QuadF::new(
            self.map_point(quad.p1()),
            self.map_point(quad.p2()),
            self.map_point(quad.p3()),
            self.map_point(quad.p4()),
        )
    }

    /// `ProjectPoint(point, clamped)`: the point after the perspective
    /// divide. `clamped` is set when the point is at infinity.
    pub fn project_point(&self, point: PointF, clamped: &mut bool) -> PointF {
        *clamped = false;
        if !self.full_matrix {
            return self.axis_2d.map_point(point);
        }
        if !self.mrc(2, 2).is_normal() {
            *clamped = true;
            return PointF::default();
        }
        let x = f64::from(point.x());
        let y = f64::from(point.y());
        let z = -(self.mrc(2, 0) * x + self.mrc(2, 1) * y + self.mrc(2, 3)) / self.mrc(2, 2);
        if !z.is_finite() {
            *clamped = true;
            return PointF::default();
        }
        let mut v = [x, y, z, 1.0];
        self.matrix.map_vector4(&mut v);
        if v[3] <= 0.0 {
            // 2^(digits - 1) of a float, with the sign of the coordinate.
            let big_number = f64::from(1u32 << (f32::MANTISSA_DIGITS - 1));
            *clamped = true;
            return PointF::new(
                copysign(big_number, v[0]) as f32,
                copysign(big_number, v[1]) as f32,
            );
        }
        if v[3] != 1.0 {
            v[0] /= v[3];
            v[1] /= v[3];
        }
        PointF::new(clamp_float_geometry(v[0]), clamp_float_geometry(v[1]))
    }

    /// `ProjectQuad(quad)`: the projected corners. When all four corners are
    /// clamped, the result is the empty quad.
    pub fn project_quad(&self, quad: QuadF) -> QuadF {
        let mut clamped1 = false;
        let mut clamped2 = false;
        let mut clamped3 = false;
        let mut clamped4 = false;
        let projected_quad = QuadF::new(
            self.project_point(quad.p1(), &mut clamped1),
            self.project_point(quad.p2(), &mut clamped2),
            self.project_point(quad.p3(), &mut clamped3),
            self.project_point(quad.p4(), &mut clamped4),
        );
        if clamped1 && clamped2 && clamped3 && clamped4 {
            return QuadF::default();
        }
        projected_quad
    }

    /// `Decompose()`.
    pub fn decompose(&self) -> Option<DecomposedTransform> {
        if !self.full_matrix {
            if !self.axis_2d.is_invertible() {
                return None;
            }
            return Some(axis_transform2d_decompose(&self.axis_2d));
        }
        self.matrix.decompose()
    }

    /// `Compose(const DecomposedTransform&)`.
    pub fn compose(decomp: &DecomposedTransform) -> Transform {
        let mut result = Transform::default();
        for i in 0..3 {
            if decomp.perspective[i] != 0.0 {
                result.set_rc(3, i, decomp.perspective[i]);
            }
        }
        if decomp.perspective[3] != 1.0 {
            result.set_rc(3, 3, decomp.perspective[3]);
        }
        result.translate3d(
            decomp.translate[0] as f32,
            decomp.translate[1] as f32,
            decomp.translate[2] as f32,
        );
        result.pre_concat(&Transform::from_quaternion(&decomp.quaternion));
        if decomp.skew[0] != 0.0 || decomp.skew[1] != 0.0 || decomp.skew[2] != 0.0 {
            result
                .ensure_full_matrix()
                .apply_decomposed_skews(&decomp.skew);
        }
        result.scale3d(
            decomp.scale[0] as f32,
            decomp.scale[1] as f32,
            decomp.scale[2] as f32,
        );
        result
    }

    /// `Blend(const Transform& from, progress)`. Returns false, and changes
    /// nothing, when either transform cannot be decomposed.
    pub fn blend(&mut self, from: &Transform, progress: f64) -> bool {
        let Some(to_decomp) = self.decompose() else {
            return false;
        };
        let Some(from_decomp) = from.decompose() else {
            return false;
        };
        let blended = blend_decomposed_transforms(&to_decomp, &from_decomp, progress);
        *self = Transform::compose(&blended);
        true
    }

    /// `Accumulate(const Transform& other)`. Returns false, and changes
    /// nothing, when either transform cannot be decomposed.
    pub fn accumulate(&mut self, other: &Transform) -> bool {
        let Some(this_decomp) = self.decompose() else {
            return false;
        };
        let Some(other_decomp) = other.decompose() else {
            return false;
        };
        let accumulated = accumulate_decomposed_transforms(&this_decomp, &other_decomp);
        *self = Transform::compose(&accumulated);
        true
    }

    /// `Round2dTranslationComponents()`.
    pub fn round_2d_translation_components(&mut self) {
        if !self.full_matrix {
            self.axis_2d = AxisTransform2d::from_scale_and_translation(
                *self.axis_2d.scale(),
                Vector2dF::new(
                    self.axis_2d.translation().x().round(),
                    self.axis_2d.translation().y().round(),
                ),
            );
        } else {
            let (x, y) = (self.mrc(0, 3).round(), self.mrc(1, 3).round());
            self.matrix.set_rc(0, 3, x);
            self.matrix.set_rc(1, 3, y);
        }
    }

    /// `Floor2dTranslationComponents()`.
    pub fn floor_2d_translation_components(&mut self) {
        if !self.full_matrix {
            self.axis_2d = AxisTransform2d::from_scale_and_translation(
                *self.axis_2d.scale(),
                Vector2dF::new(
                    self.axis_2d.translation().x().floor(),
                    self.axis_2d.translation().y().floor(),
                ),
            );
        } else {
            let (x, y) = (self.mrc(0, 3).floor(), self.mrc(1, 3).floor());
            self.matrix.set_rc(0, 3, x);
            self.matrix.set_rc(1, 3, y);
        }
    }

    /// `RoundToIdentityOrIntegerTranslation()`.
    pub fn round_to_identity_or_integer_translation(&mut self) {
        if !self.full_matrix {
            self.axis_2d = AxisTransform2d::from_scale_and_translation(
                Vector2dF::new(1.0, 1.0),
                Vector2dF::new(
                    self.axis_2d.translation().x().round(),
                    self.axis_2d.translation().y().round(),
                ),
            );
        } else {
            self.matrix = Matrix44::new(
                1.0,
                0.0,
                0.0,
                0.0, // col 0
                0.0,
                1.0,
                0.0,
                0.0, // col 1
                0.0,
                0.0,
                1.0,
                0.0, // col 2
                self.mrc(0, 3).round(),
                self.mrc(1, 3).round(),
                self.mrc(2, 3).round(),
                1.0,
            );
        }
    }

    /// `MapPointInternal(matrix, PointF)`.
    fn map_point_internal(&self, matrix: &Matrix44, point: PointF) -> PointF {
        let mut p = [f64::from(point.x()), f64::from(point.y())];
        let w = matrix.map_vector2(&mut p);
        if w != 1.0 && w.is_normal() {
            let w_inverse = 1.0 / w;
            return PointF::new(
                clamp_float_geometry(p[0] * w_inverse),
                clamp_float_geometry(p[1] * w_inverse),
            );
        }
        PointF::new(clamp_float_geometry(p[0]), clamp_float_geometry(p[1]))
    }

    /// `MapPointInternal(matrix, Point3F)`.
    fn map_point3d_internal(&self, matrix: &Matrix44, point: Point3F) -> Point3F {
        let mut p = [
            f64::from(point.x()),
            f64::from(point.y()),
            f64::from(point.z()),
            1.0,
        ];
        matrix.map_vector4(&mut p);
        if p[3] != 1.0 && p[3].is_normal() {
            let w_inverse = 1.0 / p[3];
            return Point3F::new(
                clamp_float_geometry(p[0] * w_inverse),
                clamp_float_geometry(p[1] * w_inverse),
                clamp_float_geometry(p[2] * w_inverse),
            );
        }
        Point3F::new(
            clamp_float_geometry(p[0]),
            clamp_float_geometry(p[1]),
            clamp_float_geometry(p[2]),
        )
    }

    /// `ApproximatelyEqual(transform, abs_translation_tolerance,
    /// abs_other_tolerance, rel_scale_tolerance)`.
    pub fn approximately_equal_with(
        &self,
        transform: &Transform,
        abs_translation_tolerance: f32,
        abs_other_tolerance: f32,
        rel_scale_tolerance: f32,
    ) -> bool {
        if self == transform {
            return true;
        }
        if abs_translation_tolerance == 0.0 && abs_other_tolerance == 0.0 {
            return false;
        }
        let approximately_equal = |a: f32, b: f32| (a - b).abs() <= abs_other_tolerance;
        let translation_approximately_equal =
            |a: f32, b: f32| (a - b).abs() <= abs_translation_tolerance;
        let scale_approximately_equal = |a: f32, b: f32| {
            let diff = (a - b).abs();
            diff <= abs_other_tolerance
                && (rel_scale_tolerance == 0.0 || diff <= (a.abs() + b.abs()) * rel_scale_tolerance)
        };
        if !self.full_matrix && !transform.full_matrix {
            return scale_approximately_equal(
                self.axis_2d.scale().x(),
                transform.axis_2d.scale().x(),
            ) && scale_approximately_equal(
                self.axis_2d.scale().y(),
                transform.axis_2d.scale().y(),
            ) && translation_approximately_equal(
                self.axis_2d.translation().x(),
                transform.axis_2d.translation().x(),
            ) && translation_approximately_equal(
                self.axis_2d.translation().y(),
                transform.axis_2d.translation().y(),
            );
        }
        for row in 0..4 {
            for col in 0..4 {
                let x = self.rc(row, col) as f32;
                let y = transform.rc(row, col) as f32;
                if row < 3 && col == 3 {
                    if !translation_approximately_equal(x, y) {
                        return false;
                    }
                } else if row < 3 && col == row {
                    if !scale_approximately_equal(x, y) {
                        return false;
                    }
                } else if !approximately_equal(x, y) {
                    return false;
                }
            }
        }
        true
    }

    /// `ApproximatelyEqual(transform, abs_tolerance)`.
    pub fn approximately_equal_abs(&self, transform: &Transform, abs_tolerance: f32) -> bool {
        self.approximately_equal_with(transform, abs_tolerance, abs_tolerance, 0.0)
    }

    /// `ApproximatelyEqual(transform)`.
    pub fn approximately_equal(&self, transform: &Transform) -> bool {
        self.approximately_equal_with(transform, 1.0, 0.1, 0.0)
    }

    /// `EnsureFullMatrixForTesting()`.
    pub fn ensure_full_matrix_for_testing(&mut self) {
        self.ensure_full_matrix();
    }

    /// `IsFullMatrixForTesting()`.
    pub fn is_full_matrix_for_testing(&self) -> bool {
        self.full_matrix
    }

    /// `ToString()`: the four rows, with `%lg`.
    pub fn to_string_cc(&self) -> String {
        let r = |row, col| format_g(self.rc(row, col));
        format!(
            "[ {} {} {} {}\n  {} {} {} {}\n  {} {} {} {}\n  {} {} {} {} ]\n",
            r(0, 0),
            r(0, 1),
            r(0, 2),
            r(0, 3),
            r(1, 0),
            r(1, 1),
            r(1, 2),
            r(1, 3),
            r(2, 0),
            r(2, 1),
            r(2, 2),
            r(2, 3),
            r(3, 0),
            r(3, 1),
            r(3, 2),
            r(3, 3),
        )
    }

    /// `ToDecomposedString()`.
    pub fn to_decomposed_string(&self) -> String {
        let Some(decomp) = self.decompose() else {
            return format!("{}(degenerate)", self.to_string_cc());
        };
        if self.is_identity() {
            return "identity".to_string();
        }
        if self.is_identity_or_translation() {
            return format!(
                "translate: {},{},{}",
                format_g(decomp.translate[0]),
                format_g(decomp.translate[1]),
                format_g(decomp.translate[2])
            );
        }
        decomp.to_string_cc()
    }

    /// `operator*`: the product of this transform and `transform`.
    pub fn multiply(&self, transform: &Transform) -> Transform {
        if !transform.full_matrix {
            let mut result = *self;
            result.pre_concat_axis(&transform.axis_2d);
            return result;
        }
        if !self.full_matrix {
            let mut result = *transform;
            result.post_concat_axis(&self.axis_2d);
            return result;
        }
        let mut result = Transform::uninitialized();
        result.matrix.set_concat(&self.matrix, &transform.matrix);
        result
    }

    /// `PreConcat(const Transform&)`.
    pub fn pre_concat(&mut self, transform: &Transform) {
        if !transform.full_matrix {
            self.pre_concat_axis(&transform.axis_2d);
        } else if !self.full_matrix {
            let self_axis = self.axis_2d;
            *self = *transform;
            self.post_concat_axis(&self_axis);
        } else {
            self.matrix.pre_concat(&transform.matrix);
        }
    }

    /// `PostConcat(const Transform&)`.
    pub fn post_concat(&mut self, transform: &Transform) {
        if !transform.full_matrix {
            self.post_concat_axis(&transform.axis_2d);
        } else if !self.full_matrix {
            let self_axis = self.axis_2d;
            *self = *transform;
            self.pre_concat_axis(&self_axis);
        } else {
            self.matrix.post_concat(&transform.matrix);
        }
    }

    /// `PreConcat(const AxisTransform2d&)`.
    pub fn pre_concat_axis(&mut self, transform: &AxisTransform2d) {
        self.translate_vector(*transform.translation());
        self.scale(transform.scale().x(), transform.scale().y());
    }

    /// `PostConcat(const AxisTransform2d&)`.
    pub fn post_concat_axis(&mut self, transform: &AxisTransform2d) {
        self.post_scale(transform.scale().x(), transform.scale().y());
        self.post_translate_vector(*transform.translation());
    }
}

impl PartialEq for Transform {
    /// `operator==`: the 2D forms are compared as 2D forms, the full forms as
    /// matrices, and a mix as full matrices.
    fn eq(&self, rhs: &Self) -> bool {
        if !self.full_matrix && !rhs.full_matrix {
            return self.axis_2d == rhs.axis_2d;
        }
        if self.full_matrix && rhs.full_matrix {
            return self.matrix == rhs.matrix;
        }
        self.get_full_matrix() == rhs.get_full_matrix()
    }
}

/// `gfx::Transform` multiplication, as `operator*`.
impl std::ops::Mul for Transform {
    type Output = Transform;

    fn mul(self, rhs: Transform) -> Transform {
        self.multiply(&rhs)
    }
}

/// `operator*=`: pre-multiplies by `rhs`, as `PreConcat`.
impl std::ops::MulAssign for Transform {
    fn mul_assign(&mut self, rhs: Transform) {
        self.pre_concat(&rhs);
    }
}

/// `IsNormalFloat`: the value is in the normal range of a float.
fn is_normal_float(x: f64) -> bool {
    let abs_x = x.abs();
    abs_x >= f64::from(f32::MIN_POSITIVE) && abs_x <= f64::from(f32::MAX)
}

/// The absolute values of the 2x2 part of a matrix, divided by `w`.
#[derive(Clone, Copy)]
struct Abs2x2 {
    m00: f64,
    m01: f64,
    m10: f64,
    m11: f64,
}

/// `GetNormalizedAbs2x2`: `None` when a value does not fit in a float.
fn get_normalized_abs2x2(matrix: &Matrix44, w: f64) -> Option<Abs2x2> {
    let max_float = f64::from(f32::MAX);
    let within_float_max = |v: &Abs2x2| {
        v.m00 <= max_float && v.m01 <= max_float && v.m10 <= max_float && v.m11 <= max_float
    };
    let mut m = Abs2x2 {
        m00: matrix.rc(0, 0).unwrap_or(0.0).abs(),
        m01: matrix.rc(0, 1).unwrap_or(0.0).abs(),
        m10: matrix.rc(1, 0).unwrap_or(0.0).abs(),
        m11: matrix.rc(1, 1).unwrap_or(0.0).abs(),
    };
    if !within_float_max(&m) {
        return None;
    }
    if w != 1.0 && w != 0.0 {
        let abs_w_inverse = 1.0 / w.abs();
        m.m00 *= abs_w_inverse;
        m.m01 *= abs_w_inverse;
        m.m10 *= abs_w_inverse;
        m.m11 *= abs_w_inverse;
        if !within_float_max(&m) {
            return None;
        }
    }
    Some(m)
}

/// `TanDegrees`.
fn tan_degrees(degrees: f64) -> f64 {
    (degrees * (std::f64::consts::PI / 180.0)).tan()
}

/// `std::copysign`.
fn copysign(magnitude: f64, sign: f64) -> f64 {
    magnitude.copysign(sign)
}

/// `AxisTransform2d::Decompose()`.
pub fn axis_transform2d_decompose(axis_2d: &AxisTransform2d) -> DecomposedTransform {
    let mut decomp = DecomposedTransform::default();
    decomp.translate[0] = f64::from(axis_2d.translation().x());
    decomp.translate[1] = f64::from(axis_2d.translation().y());
    let (sx, sy) = (axis_2d.scale().x(), axis_2d.scale().y());
    if sx >= 0.0 || sy >= 0.0 {
        decomp.scale[0] = f64::from(sx);
        decomp.scale[1] = f64::from(sy);
    } else {
        // If both scales are negative, decompose to positive scales with a 180
        // degree rotation.
        decomp.scale[0] = f64::from(-sx);
        decomp.scale[1] = f64::from(-sy);
        decomp.quaternion.set_z(1.0);
        decomp.quaternion.set_w(0.0);
    }
    decomp
}

/// `ApproximatelyZero(x, tolerance)`.
pub(crate) fn approximately_zero(x: f64, tolerance: f64) -> bool {
    x.abs() <= tolerance
}

/// `ApproximatelyOne(x, tolerance)`.
pub(crate) fn approximately_one(x: f64, tolerance: f64) -> bool {
    (x - 1.0).abs() <= tolerance
}

impl Transform {
    /// `IsApproximatelyIdentityOrTranslation(tolerance)`.
    pub fn is_approximately_identity_or_translation(&self, tolerance: f64) -> bool {
        if !self.full_matrix {
            return approximately_one(f64::from(self.axis_2d.scale().x()), tolerance)
                && approximately_one(f64::from(self.axis_2d.scale().y()), tolerance);
        }
        if !approximately_one(self.mrc(0, 0), tolerance)
            || !approximately_zero(self.mrc(1, 0), tolerance)
            || !approximately_zero(self.mrc(2, 0), tolerance)
            || !approximately_zero(self.mrc(0, 1), tolerance)
            || !approximately_one(self.mrc(1, 1), tolerance)
            || !approximately_zero(self.mrc(2, 1), tolerance)
            || !approximately_zero(self.mrc(0, 2), tolerance)
            || !approximately_zero(self.mrc(1, 2), tolerance)
            || !approximately_one(self.mrc(2, 2), tolerance)
        {
            return false;
        }
        // The perspective components are checked more strictly, with the
        // smaller of float epsilon and the tolerance.
        let perspective_tolerance = K_EPSILON.min(tolerance);
        approximately_zero(self.mrc(3, 0), perspective_tolerance)
            && approximately_zero(self.mrc(3, 1), perspective_tolerance)
            && approximately_zero(self.mrc(3, 2), perspective_tolerance)
            && approximately_one(self.mrc(3, 3), perspective_tolerance)
    }

    /// `IsApproximatelyIdentityOrIntegerTranslation(tolerance)`.
    pub fn is_approximately_identity_or_integer_translation(&self, tolerance: f64) -> bool {
        if !self.is_approximately_identity_or_translation(tolerance) {
            return false;
        }
        if !self.full_matrix {
            for t in [
                self.axis_2d.translation().x(),
                self.axis_2d.translation().y(),
            ] {
                let t = f64::from(t);
                if !is_value_in_range_for_int(t) || (t.round() - t).abs() > tolerance {
                    return false;
                }
            }
            return true;
        }
        for t in [self.mrc(0, 3), self.mrc(1, 3), self.mrc(2, 3)] {
            if !is_value_in_range_for_int(t) || (t.round() - t).abs() > tolerance {
                return false;
            }
        }
        true
    }
}
