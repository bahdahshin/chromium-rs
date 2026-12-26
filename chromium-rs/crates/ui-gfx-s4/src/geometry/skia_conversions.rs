// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/skia_conversions.h` and `skia_conversions.cc`.
//!
//! The point, rect, size and matrix types of Skia are not a dependency of this
//! crate, so small plain types with the same layout and field names stand in
//! for them: [`SkPoint`], [`SkIPoint`], [`SkSize`], [`SkISize`], [`SkRect`],
//! [`SkIRect`], [`SkMatrix`] (row-major 3x3) and [`SkM44`] (row-major 4x4). The
//! `SkRRect` conversions use `third_party_api::skia::RRect`. See the crate
//! documentation.

use ui_gfx_s1::geometry::point::Point;
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s1::geometry::size_f::SizeF;
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s2::geometry::rect_f::{bounding_rect, RectF};
use ui_gfx_s3::geometry::axis_transform2d::AxisTransform2d;
use ui_gfx_s3::geometry::rounded_corners_f::RoundedCornersF;

use crate::geometry::quad_f::QuadF;
use crate::geometry::rrect_f::RRectF;
use crate::geometry::transform::Transform;

/// `SkPoint`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SkPoint {
    pub x: f32,
    pub y: f32,
}

/// `SkIPoint`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SkIPoint {
    pub x: i32,
    pub y: i32,
}

/// `SkSize`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SkSize {
    pub width: f32,
    pub height: f32,
}

/// `SkISize`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SkISize {
    pub width: i32,
    pub height: i32,
}

/// `SkRect`: left, top, right and bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SkRect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// `SkIRect`: left, top, right and bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SkIRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// `SkMatrix`: a 3x3 matrix, stored row-major.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SkMatrix {
    values: [[f32; 3]; 3],
}

impl SkMatrix {
    /// `SkMatrix::MakeAll`, with the arguments in row-major order.
    #[allow(clippy::too_many_arguments)]
    pub fn make_all(
        scale_x: f32,
        skew_x: f32,
        trans_x: f32,
        skew_y: f32,
        scale_y: f32,
        trans_y: f32,
        persp0: f32,
        persp1: f32,
        persp2: f32,
    ) -> Self {
        Self {
            values: [
                [scale_x, skew_x, trans_x],
                [skew_y, scale_y, trans_y],
                [persp0, persp1, persp2],
            ],
        }
    }

    /// `SkMatrix::rc`.
    pub fn rc(&self, row: usize, col: usize) -> f32 {
        self.values[row][col]
    }
}

/// `SkM44`: a 4x4 matrix, stored row-major.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SkM44 {
    values: [[f32; 4]; 4],
}

impl SkM44 {
    /// `SkM44(...)`, with the arguments in row-major order.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        r00: f32,
        r01: f32,
        r02: f32,
        r03: f32,
        r10: f32,
        r11: f32,
        r12: f32,
        r13: f32,
        r20: f32,
        r21: f32,
        r22: f32,
        r23: f32,
        r30: f32,
        r31: f32,
        r32: f32,
        r33: f32,
    ) -> Self {
        Self {
            values: [
                [r00, r01, r02, r03],
                [r10, r11, r12, r13],
                [r20, r21, r22, r23],
                [r30, r31, r32, r33],
            ],
        }
    }

    /// `SkM44::rc`.
    pub fn rc(&self, row: usize, col: usize) -> f32 {
        self.values[row][col]
    }
}

/// `SkIntToScalar`, `SkFloatToScalar` and `SkScalarToFloat` are the identity
/// for float scalars; the int conversions are the usual `as` casts.
fn int_to_scalar(v: i32) -> f32 {
    v as f32
}

/// `PointToSkPoint`.
pub fn point_to_sk_point(point: &Point) -> SkPoint {
    SkPoint {
        x: int_to_scalar(point.x()),
        y: int_to_scalar(point.y()),
    }
}

/// `PointToSkIPoint`.
pub fn point_to_sk_ipoint(point: &Point) -> SkIPoint {
    SkIPoint {
        x: point.x(),
        y: point.y(),
    }
}

/// `SkIPointToPoint`.
pub fn sk_ipoint_to_point(point: &SkIPoint) -> Point {
    Point::new(point.x, point.y)
}

/// `PointFToSkPoint`.
pub fn point_f_to_sk_point(point: &PointF) -> SkPoint {
    SkPoint {
        x: point.x(),
        y: point.y(),
    }
}

/// `SkPointToPointF`.
pub fn sk_point_to_point_f(point: &SkPoint) -> PointF {
    PointF::new(point.x, point.y)
}

/// `RectToSkRect`.
pub fn rect_to_sk_rect(rect: &Rect) -> SkRect {
    SkRect {
        left: int_to_scalar(rect.x()),
        top: int_to_scalar(rect.y()),
        right: int_to_scalar(rect.right()),
        bottom: int_to_scalar(rect.bottom()),
    }
}

/// `RectToSkIRect`.
pub fn rect_to_sk_irect(rect: &Rect) -> SkIRect {
    SkIRect {
        left: rect.x(),
        top: rect.y(),
        right: rect.right(),
        bottom: rect.bottom(),
    }
}

/// `SkIRectToRect`.
pub fn sk_irect_to_rect(rect: &SkIRect) -> Rect {
    let mut result = Rect::default();
    result.set_by_bounds(rect.left, rect.top, rect.right, rect.bottom);
    result
}

/// `RectFToSkRect`.
pub fn rect_f_to_sk_rect(rect: &RectF) -> SkRect {
    SkRect {
        left: rect.x(),
        top: rect.y(),
        right: rect.right(),
        bottom: rect.bottom(),
    }
}

/// `SkRectToRectF`: the bounding rectangle of the two corners.
pub fn sk_rect_to_rect_f(rect: &SkRect) -> RectF {
    bounding_rect(
        &PointF::new(rect.left, rect.top),
        &PointF::new(rect.right, rect.bottom),
    )
}

/// `SkRRect`, from the `third_party_api` crate.
pub type SkRRect = third_party_api::skia::RRect;

/// `RoundedRectToSkRRect`.
pub fn rounded_rect_to_sk_rrect(rect: &Rect, corners: &RoundedCornersF) -> SkRRect {
    rounded_rect_f_to_sk_rrect(&RectF::from(*rect), corners)
}

/// `RoundedRectFToSkRRect`.
pub fn rounded_rect_f_to_sk_rrect(rect: &RectF, corners: &RoundedCornersF) -> SkRRect {
    RRectF::from_rect_f_rounded_corners(rect, corners).to_sk_rrect()
}

/// `RRectFToSkRRect`.
pub fn rrect_f_to_sk_rrect(rrect: &RRectF) -> SkRRect {
    rrect.to_sk_rrect()
}

/// `SkRRectToRRectF`.
pub fn sk_rrect_to_rrect_f(rrect: &SkRRect) -> RRectF {
    RRectF::from_sk_rrect(*rrect)
}

/// `SizeFToSkSize`.
pub fn size_f_to_sk_size(size: &SizeF) -> SkSize {
    SkSize {
        width: size.width(),
        height: size.height(),
    }
}

/// `SizeToSkISize`.
pub fn size_to_sk_isize(size: &Size) -> SkISize {
    SkISize {
        width: size.width(),
        height: size.height(),
    }
}

/// `SkSizeToSizeF`.
pub fn sk_size_to_size_f(size: &SkSize) -> SizeF {
    SizeF::new(size.width, size.height)
}

/// `SkISizeToSize`.
pub fn sk_isize_to_size(size: &SkISize) -> Size {
    Size::new(size.width, size.height)
}

/// `QuadFToSkPoints`: the four corners, in order.
pub fn quad_f_to_sk_points(quad: &QuadF) -> [SkPoint; 4] {
    [
        point_f_to_sk_point(&quad.p1()),
        point_f_to_sk_point(&quad.p2()),
        point_f_to_sk_point(&quad.p3()),
        point_f_to_sk_point(&quad.p4()),
    ]
}

/// `AxisTransform2dToSkMatrix`.
pub fn axis_transform2d_to_sk_matrix(transform: &AxisTransform2d) -> SkMatrix {
    let scale: Vector2dF = *transform.scale();
    let translation: Vector2dF = *transform.translation();
    SkMatrix::make_all(
        scale.x(),
        0.0,
        translation.x(),
        0.0,
        scale.y(),
        translation.y(),
        0.0,
        0.0,
        1.0,
    )
}

/// `TransformToSkM44`.
pub fn transform_to_sk_m44(matrix: &Transform) -> SkM44 {
    let r = |row, col| matrix.rc(row, col) as f32;
    SkM44::new(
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

/// `SkM44ToTransform`.
pub fn sk_m44_to_transform(matrix: &SkM44) -> Transform {
    let r = |row, col| f64::from(matrix.rc(row, col));
    Transform::row_major(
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

/// `TransformToFlattenedSkMatrix`: the 2D part of the transform, with the
/// perspective row and the z column dropped.
pub fn transform_to_flattened_sk_matrix(matrix: &Transform) -> SkMatrix {
    let r = |row, col| matrix.rc(row, col) as f32;
    SkMatrix::make_all(
        r(0, 0),
        r(0, 1),
        r(0, 3),
        r(1, 0),
        r(1, 1),
        r(1, 3),
        r(3, 0),
        r(3, 1),
        r(3, 3),
    )
}

/// `SkMatrixToTransform`.
pub fn sk_matrix_to_transform(matrix: &SkMatrix) -> Transform {
    let r = |row, col| f64::from(matrix.rc(row, col));
    Transform::row_major(
        r(0, 0),
        r(0, 1),
        0.0,
        r(0, 2),
        r(1, 0),
        r(1, 1),
        0.0,
        r(1, 2),
        0.0,
        0.0,
        1.0,
        0.0,
        r(2, 0),
        r(2, 1),
        0.0,
        r(2, 2),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_round_trip_through_sk_rect() {
        let rect = RectF::from_xywh(1.5, 2.5, 3.0, 4.0);
        assert_eq!(sk_rect_to_rect_f(&rect_f_to_sk_rect(&rect)), rect);
    }

    #[test]
    fn point_round_trip() {
        let p = Point::new(3, -4);
        assert_eq!(sk_ipoint_to_point(&point_to_sk_ipoint(&p)), p);
    }

    /// The column-major values of `m`, as `SkM44::getColMajor` writes them.
    fn sk_m44_col_major(m: &SkM44) -> [f32; 16] {
        let mut values = [0.0f32; 16];
        for col in 0..4 {
            for row in 0..4 {
                values[col * 4 + row] = m.rc(row, col);
            }
        }
        values
    }

    /// `SkM44(const SkMatrix&)`: the 3x3 matrix goes to rows and columns 0, 1
    /// and 3, with z passing through. Skia's constructor is not in this tree.
    fn sk_m44_from_sk_matrix(m: &SkMatrix) -> SkM44 {
        SkM44::new(
            m.rc(0, 0),
            m.rc(0, 1),
            0.0,
            m.rc(0, 2),
            m.rc(1, 0),
            m.rc(1, 1),
            0.0,
            m.rc(1, 2),
            0.0,
            0.0,
            1.0,
            0.0,
            m.rc(2, 0),
            m.rc(2, 1),
            0.0,
            m.rc(2, 2),
        )
    }

    #[test]
    fn skia_rect_conversions() {
        let isrc = Rect::from_xywh(10, 20, 30, 40);
        let fsrc = RectF::from_xywh(10.5, 20.5, 30.5, 40.5);

        let skirect = rect_to_sk_irect(&isrc);
        assert_eq!(sk_irect_to_rect(&skirect).to_string(), isrc.to_string());

        let skrect = rect_to_sk_rect(&isrc);
        assert_eq!(
            sk_rect_to_rect_f(&skrect).to_string(),
            RectF::from(isrc).to_string()
        );

        let skrect = rect_f_to_sk_rect(&fsrc);
        assert_eq!(sk_rect_to_rect_f(&skrect).to_string(), fsrc.to_string());
    }

    #[test]
    fn rect_to_sk_rect_keeps_the_right_and_bottom_edges_accurate() {
        // A rect with a large negative origin and a large size, but a small right
        // and bottom edge: the right and bottom edges must still be exact.
        let mut r = Rect::default();
        for i in 0..50 {
            r.set_by_bounds(-30_000_000, -28_000_000, i, i + 1);
            assert_eq!(r.right(), i);
            assert_eq!(r.bottom(), i + 1);
            let skrect = rect_to_sk_rect(&r);
            assert_eq!(skrect.right, i as f32);
            assert_eq!(skrect.bottom, (i + 1) as f32);
        }
    }

    #[test]
    fn sk_irect_to_rect_clamps_overflowing_sizes() {
        // right - left and bottom - top overflow: the size is the largest that a
        // rect can hold.
        let result = sk_irect_to_rect(&SkIRect {
            left: i32::MIN,
            top: i32::MIN,
            right: i32::MAX,
            bottom: i32::MAX,
        });
        assert_eq!(*result.size(), Size::new(i32::MAX, i32::MAX));

        // right - left and bottom - top underflow: the size is zero.
        let result = sk_irect_to_rect(&SkIRect {
            left: i32::MAX,
            top: i32::MAX,
            right: i32::MIN,
            bottom: i32::MIN,
        });
        assert_eq!(result, Rect::from_xywh(i32::MAX, i32::MAX, 0, 0));
    }

    #[test]
    fn transform_sk_m44_conversions() {
        let v: [f32; 16] = [
            1., 2., 3., 4., 5., 6., 7., 8., 9., 10., 11., 12., 13., 14., 15., 16.,
        ];
        let t = Transform::col_major_f(&v);
        let m = transform_to_sk_m44(&t);
        assert_eq!(sk_m44_col_major(&m), v);
        assert_eq!(t, sk_m44_to_transform(&m));
    }

    #[test]
    fn transform_sk_matrix_conversions() {
        let v: [f32; 16] = [
            1., 2., 0., 4., 5., 6., 0., 8., 0., 0., 1., 0., 13., 14., 0., 16.,
        ];
        let t = Transform::col_major_f(&v);
        let m = transform_to_flattened_sk_matrix(&t);
        let m44 = sk_m44_from_sk_matrix(&m);
        assert_eq!(sk_m44_col_major(&m44), v);
        assert_eq!(t, sk_matrix_to_transform(&m));
    }

    /// The `SkRect` with the same edges, as the `third_party_api` type.
    fn sk_rect_of(rect: &SkRect) -> third_party_api::skia::Rect {
        third_party_api::skia::Rect {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    }

    /// The radii of the four corners, clockwise from the upper left.
    fn radii_of(rrect: &SkRRect) -> [[f32; 2]; 4] {
        rrect.radii
    }

    #[test]
    fn rounded_rect_to_sk_rrect_test() {
        let rect = Rect::from_xywh(10, 20, 100, 200);
        let corners = RoundedCornersF::from_corners(1.33, 2.66, 3.99, 5.32);

        let rrect = rounded_rect_to_sk_rrect(&rect, &corners);
        assert_eq!(rrect.rect, sk_rect_of(&rect_to_sk_rect(&rect)));
        assert_eq!(
            radii_of(&rrect),
            [[1.33, 1.33], [2.66, 2.66], [3.99, 3.99], [5.32, 5.32]]
        );
    }

    #[test]
    fn rounded_rect_f_to_sk_rrect_test() {
        let rect = RectF::from_xywh(10.5, 20.5, 100.5, 200.5);
        let corners = RoundedCornersF::from_corners(1.33, 2.66, 3.99, 5.32);

        let rrect = rounded_rect_f_to_sk_rrect(&rect, &corners);
        assert_eq!(rrect.rect, sk_rect_of(&rect_f_to_sk_rect(&rect)));
        assert_eq!(
            radii_of(&rrect),
            [[1.33, 1.33], [2.66, 2.66], [3.99, 3.99], [5.32, 5.32]]
        );
    }

    #[test]
    fn rrect_f_and_sk_rrect_conversions() {
        let rect = RectF::from_xywh(10.5, 20.5, 100.5, 200.5);
        let corners = RoundedCornersF::from_corners(1.33, 2.66, 3.99, 5.32);
        let rrect_f = RRectF::from_rect_f_rounded_corners(&rect, &corners);

        let skrrect = rrect_f_to_sk_rrect(&rrect_f);
        assert_eq!(skrrect.rect, sk_rect_of(&rect_f_to_sk_rect(&rect)));
        assert_eq!(
            radii_of(&skrrect),
            [[1.33, 1.33], [2.66, 2.66], [3.99, 3.99], [5.32, 5.32]]
        );

        let round_trip = sk_rrect_to_rrect_f(&skrrect);
        assert_eq!(rrect_f, round_trip);
    }
}
