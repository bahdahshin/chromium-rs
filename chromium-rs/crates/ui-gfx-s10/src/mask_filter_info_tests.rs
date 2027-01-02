// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `ui/gfx/geometry/mask_filter_info_unittest.cc`.
//!
//! The Skia calls are the fake [`FakeSkia`]. Its source is not in the
//! Chromium tree, so the fake is written from what is known of Skia's rules,
//! and it is not compared with Skia's output: `SkRRect::transform` maps the
//! rectangle and the corners of axis-aligned matrices (scale, translation and
//! 90-degree rotations, with flips), and gives false for any other matrix, and
//! `SkRRect::isValid` checks that the rectangle and the radii are finite and
//! that the radii of each side fit in it. The expected values are the C++ ones.

use third_party_api::skia::{Matrix3x3, RRect as SkRRect, Rect as SkRect};
use ui_gfx_s2::geometry::RectF;
use ui_gfx_s3::geometry::axis_transform2d::AxisTransform2d;
use ui_gfx_s4::geometry::rrect_f::RRectF;
use ui_gfx_s4::geometry::transform::Transform;
use ui_gfx_s8::linear_gradient::LinearGradient;

use crate::mask_filter_info::{MaskFilterInfo, SkRRectFunctions};

/// The Skia functions, for the matrices and rounded rectangles of the tests.
struct FakeSkia;

impl SkRRectFunctions for FakeSkia {
    fn normalize_perspective(&self, matrix: &mut Matrix3x3) {
        // SkMatrix::normalizePerspective divides every entry by the bottom
        // right one, unless that entry is zero or not finite.
        let w = matrix.0[2][2];
        if w == 0.0 || !w.is_finite() {
            return;
        }
        for row in matrix.0.iter_mut() {
            for value in row.iter_mut() {
                *value /= w;
            }
        }
    }

    fn transform(&self, matrix: &Matrix3x3, rrect: &SkRRect) -> Option<SkRRect> {
        // SkMatrix::rectStaysRect: the bottom row must be (0, 0, 1), and the
        // matrix must be a scale and translation or a 90-degree rotation.
        let [[a, c, tx], [b, d, ty], [p0, p1, p2]] = matrix.0;
        if p0 != 0.0 || p1 != 0.0 || p2 != 1.0 {
            return None;
        }
        let scale_and_translate = b == 0.0 && c == 0.0;
        let rotated_90 = a == 0.0 && d == 0.0;
        if !scale_and_translate && !rotated_90 {
            return None;
        }

        let map = |x: f32, y: f32| (a * x + c * y + tx, b * x + d * y + ty);
        let rect = rrect.rect;
        // The corners, clockwise from the upper left, and the direction in
        // which each corner's radii run into the rectangle.
        let corners = [
            (rect.left, rect.top),
            (rect.right, rect.top),
            (rect.right, rect.bottom),
            (rect.left, rect.bottom),
        ];
        let inward = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];

        let mapped = corners.map(|(x, y)| map(x, y));
        let new_rect = SkRect {
            left: mapped.iter().map(|p| p.0).fold(f32::INFINITY, f32::min),
            top: mapped.iter().map(|p| p.1).fold(f32::INFINITY, f32::min),
            right: mapped.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max),
            bottom: mapped.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max),
        };
        let center_x = (new_rect.left + new_rect.right) / 2.0;
        let center_y = (new_rect.top + new_rect.bottom) / 2.0;

        let mut radii = [[0.0_f32; 2]; 4];
        for (i, &(corner_x, corner_y)) in corners.iter().enumerate() {
            let [rx, ry] = rrect.radii[i];
            let (sx, sy) = inward[i];
            // The radii are vectors along the two edges of the corner, mapped
            // by the linear part of the matrix. Each one is on one axis.
            let (ux, uy) = (a * sx * rx, b * sx * rx);
            let (vx, vy) = (c * sy * ry, d * sy * ry);
            let new_radius = [ux.abs().max(vx.abs()), uy.abs().max(vy.abs())];
            // The corner moves to the corner of the new rectangle where its
            // image lies.
            let (px, py) = map(corner_x, corner_y);
            let index = match (px > center_x, py > center_y) {
                (false, false) => 0,
                (true, false) => 1,
                (true, true) => 2,
                (false, true) => 3,
            };
            radii[index] = new_radius;
        }
        Some(SkRRect::with_radii(new_rect, radii))
    }

    fn is_valid(&self, rrect: &SkRRect) -> bool {
        let rect = rrect.rect;
        let edges = [rect.left, rect.top, rect.right, rect.bottom];
        if !edges.iter().all(|edge| edge.is_finite()) {
            return false;
        }
        if rect.left > rect.right || rect.top > rect.bottom {
            return false;
        }
        if !rrect
            .radii
            .iter()
            .flatten()
            .all(|radius| radius.is_finite() && *radius >= 0.0)
        {
            return false;
        }
        // The radii of the two corners on each side must fit in that side.
        let [upper_left, upper_right, lower_right, lower_left] = rrect.radii;
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        upper_left[0] + upper_right[0] <= width
            && lower_left[0] + lower_right[0] <= width
            && upper_right[1] + lower_right[1] <= height
            && upper_left[1] + lower_left[1] <= height
    }
}

fn create_gradient(angle: i16) -> LinearGradient {
    let mut gradient = LinearGradient::with_angle(angle);
    gradient.add_step(0.5, 50);
    gradient
}

/// `RRectF(RectF(x, y, width, height), ul, ur, lr, ll)`, with each corner as
/// an x and a y radius.
fn rrect_corners(x: f32, y: f32, width: f32, height: f32, radii: [f32; 8]) -> RRectF {
    RRectF::from_rect_f_corners(
        &RectF::from_xywh(x, y, width, height),
        radii[0],
        radii[1],
        radii[2],
        radii[3],
        radii[4],
        radii[5],
        radii[6],
        radii[7],
    )
}

fn transform_with(values: [f64; 16]) -> Transform {
    Transform::row_major(
        values[0], values[1], values[2], values[3], values[4], values[5], values[6], values[7],
        values[8], values[9], values[10], values[11], values[12], values[13], values[14],
        values[15],
    )
}

#[test]
fn apply_transform() {
    let fake = FakeSkia;
    let base_rrect = rrect_corners(
        0.0,
        0.0,
        20.0,
        25.0,
        [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0],
    );

    let mut info = MaskFilterInfo::new(RRectF::from_xywh_radius(1.0, 2.0, 20.0, 25.0, 5.0));
    let mut expected = info.clone();
    info.apply_transform(&Transform::default(), &fake);
    assert_eq!(expected, info);

    let translation = Transform::make_translation(-3.5, 7.75);
    expected = MaskFilterInfo::new(RRectF::from_xywh_radius(-2.5, 9.75, 20.0, 25.0, 5.0));
    info.apply_transform(&translation, &fake);
    assert_eq!(expected, info);

    info = MaskFilterInfo::with_gradient(
        RRectF::from_xywh_radius(1.0, 2.0, 20.0, 25.0, 5.0),
        create_gradient(50),
    );
    expected = MaskFilterInfo::with_gradient(
        RRectF::from_xywh_radius(-2.5, 9.75, 20.0, 25.0, 5.0),
        create_gradient(50),
    );
    info.apply_transform(&translation, &fake);
    assert_eq!(expected, info);

    let rotation_90_clock = Transform::make_90deg_rotation();
    info = MaskFilterInfo::with_gradient(base_rrect, create_gradient(50));
    expected = MaskFilterInfo::with_gradient(
        rrect_corners(
            -25.0,
            0.0,
            25.0,
            20.0,
            [8.0, 7.0, 2.0, 1.0, 4.0, 3.0, 6.0, 5.0],
        ),
        create_gradient(-40),
    );
    info.apply_transform(&rotation_90_clock, &fake);
    assert_eq!(expected, info);

    let mut rotation_90_unrounded = Transform::default();
    rotation_90_unrounded.rotate(90.0 + 1e-10);
    info = MaskFilterInfo::with_gradient(base_rrect, create_gradient(50));
    assert!(rotation_90_unrounded.preserves_2d_axis_alignment());
    info.apply_transform(&rotation_90_unrounded, &fake);
    assert_eq!(expected, info);

    let scale = Transform::make_scale(2.0, 3.0);
    info = MaskFilterInfo::with_gradient(base_rrect, create_gradient(50));
    expected = MaskFilterInfo::with_gradient(
        rrect_corners(
            0.0,
            0.0,
            40.0,
            75.0,
            [2.0, 6.0, 6.0, 12.0, 10.0, 18.0, 14.0, 24.0],
        ),
        create_gradient(61),
    );
    info.apply_transform(&scale, &fake);
    assert_eq!(expected, info);

    let mut rotation = Transform::default();
    rotation.rotate(45.0);
    info.apply_transform(&rotation, &fake);
    assert!(info.is_empty());

    // Axis-aligned transforms with homogeneous W != 1.
    let w_half_identity = transform_with([
        0.5, 0.0, 0.0, 0.0, //
        0.0, 0.5, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, //
        0.0, 0.0, 0.0, 0.5,
    ]);
    info = MaskFilterInfo::with_gradient(base_rrect, create_gradient(50));
    expected = info.clone();
    assert!(w_half_identity.preserves_2d_axis_alignment());
    info.apply_transform(&w_half_identity, &fake);
    assert_eq!(expected, info);

    let mut perspective_translate_z = Transform::default();
    perspective_translate_z.apply_perspective_depth(500.0);
    perspective_translate_z.translate3d(0.0, 0.0, 250.0);
    assert_eq!(perspective_translate_z.rc(3, 3), 0.5);
    assert!(perspective_translate_z.preserves_2d_axis_alignment());
    info = MaskFilterInfo::with_gradient(base_rrect, create_gradient(50));
    expected = MaskFilterInfo::with_gradient(
        rrect_corners(
            0.0,
            0.0,
            40.0,
            50.0,
            [2.0, 4.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0],
        ),
        create_gradient(50),
    );
    info.apply_transform(&perspective_translate_z, &fake);
    assert_eq!(expected, info);

    let w_scale_and_translate = transform_with([
        2.0, 0.0, 0.0, 20.0, //
        0.0, 2.0, 0.0, 40.0, //
        0.0, 0.0, 1.0, 0.0, //
        0.0, 0.0, 0.0, 2.0,
    ]);
    info = MaskFilterInfo::with_gradient(
        RRectF::from_xywh_radius(1.0, 2.0, 20.0, 25.0, 5.0),
        create_gradient(50),
    );
    expected = MaskFilterInfo::with_gradient(
        RRectF::from_xywh_radius(11.0, 22.0, 20.0, 25.0, 5.0),
        create_gradient(50),
    );
    info.apply_transform(&w_scale_and_translate, &fake);
    assert_eq!(expected, info);

    let mut perspective_near_90_rotation = Transform::default();
    perspective_near_90_rotation.apply_perspective_depth(500.0);
    perspective_near_90_rotation.translate3d(0.0, 0.0, 250.0);
    perspective_near_90_rotation.rotate(90.0 + 1e-10);
    assert!(perspective_near_90_rotation.preserves_2d_axis_alignment());
    info = MaskFilterInfo::with_gradient(base_rrect, create_gradient(50));
    expected = MaskFilterInfo::with_gradient(
        rrect_corners(
            -50.0,
            0.0,
            50.0,
            40.0,
            [16.0, 14.0, 4.0, 2.0, 8.0, 6.0, 12.0, 10.0],
        ),
        create_gradient(-40),
    );
    info.apply_transform(&perspective_near_90_rotation, &fake);
    assert_eq!(expected, info);

    let small_w_identity = transform_with([
        1e-20, 0.0, 0.0, 0.0, //
        0.0, 1e-20, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, //
        0.0, 0.0, 0.0, 1e-20,
    ]);
    assert!(small_w_identity.preserves_2d_axis_alignment());
    info = MaskFilterInfo::with_gradient(base_rrect, create_gradient(50));
    expected = info.clone();
    info.apply_transform(&small_w_identity, &fake);
    assert_eq!(expected, info);

    let negative_w_identity = transform_with([
        -1.0, 0.0, 0.0, 0.0, //
        0.0, -1.0, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, //
        0.0, 0.0, 0.0, -1.0,
    ]);
    info = MaskFilterInfo::with_gradient(base_rrect, create_gradient(50));
    expected = info.clone();
    info.apply_transform(&negative_w_identity, &fake);
    assert_eq!(expected, info);

    let negative_w_flip = transform_with([
        1.0, 0.0, 0.0, 0.0, //
        0.0, 1.0, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, //
        0.0, 0.0, 0.0, -1.0,
    ]);
    info = MaskFilterInfo::with_gradient(base_rrect, create_gradient(50));
    expected = MaskFilterInfo::with_gradient(
        rrect_corners(
            -20.0,
            -25.0,
            20.0,
            25.0,
            [5.0, 6.0, 7.0, 8.0, 1.0, 2.0, 3.0, 4.0],
        ),
        create_gradient(-130),
    );
    info.apply_transform(&negative_w_flip, &fake);
    assert_eq!(expected, info);

    // Zero and non-finite W fail to empty.
    for bad_w in [0.0, f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
        let bad_transform = transform_with([
            1.0, 0.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            0.0, 0.0, 0.0, bad_w,
        ]);
        info = MaskFilterInfo::with_gradient(base_rrect, create_gradient(50));
        info.apply_transform(&bad_transform, &fake);
        assert!(info.is_empty(), "Expected empty for W={bad_w}");
    }

    let true_xy_perspective = transform_with([
        0.5, 0.0, 0.0, 0.0, //
        0.0, 0.5, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, //
        0.001, 0.0, 0.0, 0.5,
    ]);
    info = MaskFilterInfo::with_gradient(base_rrect, create_gradient(50));
    info.apply_transform(&true_xy_perspective, &fake);
    assert!(info.is_empty());

    let small_w_non_axis_aligned = transform_with([
        1.7e-7, -1e-7, 0.0, 0.0, //
        1e-7, 1.7e-7, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, //
        0.0, 0.0, 0.0, 2e-7,
    ]);
    info = MaskFilterInfo::with_gradient(base_rrect, create_gradient(50));
    info.apply_transform(&small_w_non_axis_aligned, &fake);
    assert!(info.is_empty());
}

#[test]
fn apply_axis_transform_2d() {
    let fake = FakeSkia;
    let is_valid = |rrect: &RRectF| fake.is_valid(&rrect.to_sk_rrect());
    let mut info = MaskFilterInfo::with_gradient(
        rrect_corners(
            0.0,
            0.0,
            20.0,
            25.0,
            [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0],
        ),
        create_gradient(50),
    );
    let mut expected = info.clone();
    info.apply_axis_transform(&AxisTransform2d::default(), is_valid);
    assert_eq!(expected, info);

    let mut scaled = info.clone();
    expected = MaskFilterInfo::with_gradient(
        rrect_corners(
            0.0,
            0.0,
            40.0,
            75.0,
            [2.0, 6.0, 6.0, 12.0, 10.0, 18.0, 14.0, 24.0],
        ),
        create_gradient(61),
    );
    scaled.apply_axis_transform(
        &AxisTransform2d::from_scale_and_translation(
            ui_gfx_s1::geometry::vector2d_f::Vector2dF::new(2.0, 3.0),
            ui_gfx_s1::geometry::vector2d_f::Vector2dF::default(),
        ),
        is_valid,
    );
    assert_eq!(expected, scaled);

    let mut scaled_translated = scaled.clone();
    expected = MaskFilterInfo::with_gradient(
        rrect_corners(
            -3.5,
            7.75,
            40.0,
            75.0,
            [2.0, 6.0, 6.0, 12.0, 10.0, 18.0, 14.0, 24.0],
        ),
        create_gradient(61),
    );
    scaled_translated.apply_axis_transform(
        &AxisTransform2d::from_scale_and_translation(
            ui_gfx_s1::geometry::vector2d_f::Vector2dF::new(1.0, 1.0),
            ui_gfx_s1::geometry::vector2d_f::Vector2dF::new(-3.5, 7.75),
        ),
        is_valid,
    );
    assert_eq!(expected, scaled_translated);

    let mut scaled_translated_2 = info.clone();
    scaled_translated_2.apply_axis_transform(
        &AxisTransform2d::from_scale_and_translation(
            ui_gfx_s1::geometry::vector2d_f::Vector2dF::new(2.0, 3.0),
            ui_gfx_s1::geometry::vector2d_f::Vector2dF::new(-3.5, 7.75),
        ),
        is_valid,
    );
    assert_eq!(expected, scaled_translated_2);

    let inf = f32::INFINITY;
    let nan = f32::NAN;
    let failure_is_empty = |transform: &AxisTransform2d| {
        let mut transformed = info.clone();
        transformed.apply_axis_transform(transform, is_valid);
        transformed.is_empty()
    };
    let vector = |x: f32, y: f32| ui_gfx_s1::geometry::vector2d_f::Vector2dF::new(x, y);
    assert!(failure_is_empty(
        &AxisTransform2d::from_scale_and_translation(vector(inf, 1.0), vector(1.0, 1.0),)
    ));
    assert!(failure_is_empty(
        &AxisTransform2d::from_scale_and_translation(vector(nan, 1.0), vector(1.0, 1.0),)
    ));
    assert!(failure_is_empty(
        &AxisTransform2d::from_scale_and_translation(vector(1.0, 1.0), vector(1.0, inf),)
    ));
    assert!(failure_is_empty(
        &AxisTransform2d::from_scale_and_translation(vector(1.0, 1.0), vector(1.0, nan),)
    ));
}
