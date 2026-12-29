// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/transform_util_unittest.cc`.

mod common;

use common::*;
use ui_gfx_s1::geometry::point::Point;
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;
use ui_gfx_s2::geometry::rect_f::RectF;
use ui_gfx_s3::geometry::axis_transform2d::AxisTransform2d;
use ui_gfx_s3::geometry::clamp_float_geometry::FloatGeometrySaturationHandler;
use ui_gfx_s3::geometry::quaternion::Quaternion;
use ui_gfx_s4::geometry::decomposed_transform::DecomposedTransform;
use ui_gfx_s4::geometry::transform::Transform;
use ui_gfx_s4::geometry::transform_util::{
    accumulate_decomposed_transforms, blend_decomposed_transforms,
    compute_transform2d_scale_components, get_scale_transform, ortho_projection_transform,
    transform_about_pivot, transform_between_rects, try_compute_transform2d_scale_components,
    window_transform,
};

#[test]
fn get_scale_transform_test() {
    let anchor = Point::new(20, 40);
    let scale_factor = 0.5_f32;
    let scale = get_scale_transform(anchor, scale_factor);
    let offset = 10;
    for sign_x in -1..=1 {
        for sign_y in -1..=1 {
            let test = scale.map_point_int(Point::new(
                anchor.x() + sign_x * offset,
                anchor.y() + sign_y * offset,
            ));
            // The C++ expectation converts each float coordinate to int.
            let expected = Point::new(
                (anchor.x() as f32 + (sign_x * offset) as f32 * scale_factor) as i32,
                (anchor.y() as f32 + (sign_y * offset) as f32 * scale_factor) as i32,
            );
            assert_eq!(expected, test);
        }
    }
}

#[test]
fn transform_about_pivot_test() {
    let mut transform = Transform::default();
    transform.scale(3.0, 4.0);
    let transform = transform_about_pivot(PointF::new(7.0, 8.0), &transform);
    let point = transform.map_point_int(Point::new(0, 0));
    assert_eq!(Point::new(-14, -24).to_string(), point.to_string());
    let point = transform.map_point_int(Point::new(1, 1));
    assert_eq!(Point::new(-11, -20).to_string(), point.to_string());
}

#[test]
fn blend_opposite_quaternions() {
    let first = DecomposedTransform::default();
    let mut second = DecomposedTransform::default();
    second.quaternion.set_w(-second.quaternion.w());
    let result = blend_decomposed_transforms(&first, &second, 0.25);
    assert!(result.quaternion.x().is_finite());
    assert!(result.quaternion.y().is_finite());
    assert!(result.quaternion.z().is_finite());
    assert!(result.quaternion.w().is_finite());
    assert!(!result.quaternion.x().is_nan());
    assert!(!result.quaternion.y().is_nan());
    assert!(!result.quaternion.z().is_nan());
    assert!(!result.quaternion.w().is_nan());
}

#[test]
fn accumulate_decomposed_transforms_test() {
    let a = DecomposedTransform {
        translate: [2.5, -3.25, 4.75],
        scale: [4.5, -5.25, 6.75],
        skew: [1.25, -2.5, 3.75],
        perspective: [5.0, -4.0, 3.0, -2.0],
        quaternion: Quaternion::new(-5.0, 6.0, -7.0, 8.0),
    };
    let b = DecomposedTransform {
        translate: [-2.0, 3.0, 4.0],
        scale: [-4.0, 5.0, 6.0],
        skew: [-1.0, 2.0, 3.0],
        perspective: [6.0, 7.0, -8.0, -9.0],
        quaternion: Quaternion::new(5.0, 4.0, -3.0, -2.0),
    };
    let expected = DecomposedTransform {
        translate: [0.5, -0.25, 8.75],
        scale: [-0.5, -1.25, 11.75],
        skew: [0.25, -0.5, 6.75],
        perspective: [11.0, 3.0, -5.0, -12.0],
        quaternion: Quaternion::new(60.0, -30.0, -60.0, -36.0),
    };
    assert_decomposed_transform_float_equal(&expected, &accumulate_decomposed_transforms(&a, &b));
}

#[test]
fn transform_between_rects_test() {
    let verify = |src_rect: RectF, dst_rect: RectF| {
        let transform = transform_between_rects(&src_rect, &dst_rect);
        // Applies |transform| to calculate the target rectangle from |src_rect|.
        // Notes that |transform| is in |src_rect|'s local coordinates.
        let mut dst_in_parent_coordinates = transform.map_rect(RectF::from_size(*src_rect.size()));
        dst_in_parent_coordinates.offset_by_vector(src_rect.offset_from_origin());
        // Verifies that the target rectangle is expected.
        assert_eq!(dst_rect, dst_in_parent_coordinates);
    };
    let test_cases = [
        (
            RectF::from_xywh(0.0, 0.0, 2.0, 3.0),
            RectF::from_xywh(3.0, 5.0, 4.0, 9.0),
        ),
        (
            RectF::from_xywh(10.0, 7.0, 2.0, 6.0),
            RectF::from_xywh(4.0, 2.0, 1.0, 12.0),
        ),
        (
            RectF::from_xywh(0.0, 0.0, 3.0, 5.0),
            RectF::from_xywh(0.0, 0.0, 6.0, 2.5),
        ),
    ];
    for (src, dst) in test_cases {
        verify(src, dst);
        verify(dst, src);
    }
    // Tests the case where the destination is an empty rectangle.
    verify(RectF::from_xywh(0.0, 0.0, 3.0, 5.0), RectF::default());
}

#[test]
fn ortho_projection_transform_test() {
    let verify = |left: f32, right: f32, bottom: f32, top: f32| {
        let t = ortho_projection_transform(left, right, bottom, top);
        if right == left || top == bottom {
            assert_eq!(AxisTransform2d::default(), t);
        } else {
            assert_eq!(
                PointF::new(-1.0, -1.0),
                t.map_point(PointF::new(left, bottom))
            );
            assert_eq!(PointF::new(1.0, 1.0), t.map_point(PointF::new(right, top)));
        }
    };
    verify(0.0, 0.0, 0.0, 0.0);
    verify(10.0, 20.0, 10.0, 30.0);
    verify(10.0, 30.0, 20.0, 30.0);
    verify(0.0, 0.0, 10.0, 20.0);
    verify(-100.0, 400.0, 200.0, -200.0);
    verify(-1.5, 4.25, 2.75, -3.75);
}

#[test]
fn window_transform_test() {
    let verify = |x: i32, y: i32, width: i32, height: i32| {
        let t = window_transform(x, y, width, height);
        assert_eq!(
            PointF::new(x as f32, y as f32),
            t.map_point(PointF::new(-1.0, -1.0))
        );
        assert_eq!(
            PointF::new((x + width) as f32, (y + height) as f32),
            t.map_point(PointF::new(1.0, 1.0))
        );
    };
    verify(0, 0, 0, 0);
    verify(10, 20, 0, 30);
    verify(10, 30, 20, 0);
    verify(0, 0, 10, 20);
    verify(-100, -400, 200, 300);
}

/// `RowMajor` with the values given as `f32`, as the C++ literals are.
#[allow(clippy::too_many_arguments)]
fn row_major_f(v: [f32; 16]) -> Transform {
    Transform::row_major(
        f64::from(v[0]),
        f64::from(v[1]),
        f64::from(v[2]),
        f64::from(v[3]),
        f64::from(v[4]),
        f64::from(v[5]),
        f64::from(v[6]),
        f64::from(v[7]),
        f64::from(v[8]),
        f64::from(v[9]),
        f64::from(v[10]),
        f64::from(v[11]),
        f64::from(v[12]),
        f64::from(v[13]),
        f64::from(v[14]),
        f64::from(v[15]),
    )
}

#[test]
fn transform2d_scale_components() {
    // Values to test quiet NaN, infinity, and a denormal float if they're
    // present; zero otherwise (since for the case this is used for, it
    // should produce the same result).
    let quiet_nan_or_zero = f32::NAN;
    let infinity_or_zero = f32::INFINITY;
    let denorm_min = f32::from_bits(1);
    let max64 = f64::MAX;
    let lowest64 = f64::MIN;

    let tests: Vec<(Transform, Option<Vector2dF>)> = vec![
        // A matrix with only scale and translation.
        (
            Transform::row_major(
                3.0, 0.0, 0.0, -23.0, 0.0, 7.0, 0.0, 31.0, 0.0, 0.0, 11.0, 47.0, 0.0, 0.0, 0.0, 1.0,
            ),
            Some(Vector2dF::new(3.0, 7.0)),
        ),
        // Matrices like the first, but also with various
        // perspective-altering components.
        (
            Transform::row_major(
                3.0, 0.0, 0.0, -23.0, 0.0, 7.0, 0.0, 31.0, 0.0, 0.0, 11.0, 47.0, 0.0, 0.0, -0.5,
                1.0,
            ),
            Some(Vector2dF::new(3.0, 7.0)),
        ),
        // The result is always non-negative.
        (
            Transform::row_major(
                3.0, 0.0, 0.0, -23.0, 0.0, -7.0, 0.0, 31.0, 0.0, 0.0, 11.0, 47.0, 0.0, 0.0, -0.5,
                1.0,
            ),
            Some(Vector2dF::new(3.0, 7.0)),
        ),
        // Values are clamped.
        (
            Transform::row_major(
                max64,
                0.0,
                0.0,
                -23.0,
                0.0,
                lowest64,
                0.0,
                31.0,
                0.0,
                0.0,
                11.0,
                47.0,
                0.0,
                0.0,
                f64::from(-0.5_f32),
                1.0,
            ),
            Some(Vector2dF::new(
                FloatGeometrySaturationHandler::max(),
                FloatGeometrySaturationHandler::max(),
            )),
        ),
        (
            Transform::row_major(
                3.0,
                0.0,
                0.0,
                -23.0,
                0.0,
                7.0,
                0.0,
                31.0,
                0.0,
                0.0,
                11.0,
                47.0,
                f64::from(0.2_f32),
                0.0,
                -0.5,
                1.0,
            ),
            None,
        ),
        (
            Transform::row_major(
                3.0,
                0.0,
                0.0,
                -23.0,
                0.0,
                7.0,
                0.0,
                31.0,
                0.0,
                0.0,
                11.0,
                47.0,
                f64::from(0.2_f32),
                f64::from(-0.2_f32),
                -0.5,
                1.0,
            ),
            None,
        ),
        (
            Transform::row_major(
                3.0,
                0.0,
                0.0,
                -23.0,
                0.0,
                7.0,
                0.0,
                31.0,
                0.0,
                0.0,
                11.0,
                47.0,
                f64::from(0.2_f32),
                f64::from(-0.2_f32),
                -0.5,
                1.0,
            ),
            None,
        ),
        (
            Transform::row_major(
                3.0,
                0.0,
                0.0,
                -23.0,
                0.0,
                7.0,
                0.0,
                31.0,
                0.0,
                0.0,
                11.0,
                47.0,
                0.0,
                f64::from(-0.2_f32),
                -0.5,
                1.0,
            ),
            None,
        ),
        (
            Transform::row_major(
                3.0, 0.0, 0.0, -23.0, 0.0, 7.0, 0.0, 31.0, 0.0, 0.0, 11.0, 47.0, 0.0, 0.0, -0.5,
                0.25,
            ),
            Some(Vector2dF::new(12.0, 28.0)),
        ),
        // Matrices like the first, but with some types of rotation.
        (
            Transform::row_major(
                0.0, 3.0, 0.0, -23.0, 7.0, 0.0, 0.0, 31.0, 0.0, 0.0, 11.0, 47.0, 0.0, 0.0, 0.0, 1.0,
            ),
            Some(Vector2dF::new(7.0, 3.0)),
        ),
        (
            Transform::row_major(
                3.0, 8.0, 0.0, -23.0, 4.0, 6.0, 0.0, 31.0, 0.0, 0.0, 11.0, 47.0, 0.0, 0.0, 0.0, 1.0,
            ),
            Some(Vector2dF::new(5.0, 10.0)),
        ),
        // Combination of rotation and perspective
        (
            Transform::row_major(
                3.0, 8.0, 0.0, -23.0, 4.0, 6.0, 0.0, 31.0, 0.0, 0.0, 11.0, 47.0, 0.0, 0.0, 0.0,
                0.25,
            ),
            Some(Vector2dF::new(20.0, 40.0)),
        ),
        // Error handling cases for final perspective component.
        (
            Transform::row_major(
                3.0, 0.0, 0.0, -23.0, 0.0, 7.0, 0.0, 31.0, 0.0, 0.0, 11.0, 47.0, 0.0, 0.0, 0.0, 0.0,
            ),
            None,
        ),
        (
            row_major_f([
                3.0,
                0.0,
                0.0,
                -23.0,
                0.0,
                7.0,
                0.0,
                31.0,
                0.0,
                0.0,
                11.0,
                47.0,
                0.0,
                0.0,
                0.0,
                quiet_nan_or_zero,
            ]),
            None,
        ),
        (
            row_major_f([
                3.0,
                0.0,
                0.0,
                -23.0,
                0.0,
                7.0,
                0.0,
                31.0,
                0.0,
                0.0,
                11.0,
                47.0,
                0.0,
                0.0,
                0.0,
                infinity_or_zero,
            ]),
            None,
        ),
        (
            row_major_f([
                3.0, 0.0, 0.0, -23.0, 0.0, 7.0, 0.0, 31.0, 0.0, 0.0, 11.0, 47.0, 0.0, 0.0, 0.0,
                denorm_min,
            ]),
            None,
        ),
    ];
    let fallback = 1.409718_f32; // randomly generated in [1,2)
    for (transform, expected_scale) in &tests {
        let try_result = try_compute_transform2d_scale_components(transform);
        assert_eq!(try_result, *expected_scale, "{transform:?}");
        let result = compute_transform2d_scale_components(transform, fallback);
        match expected_scale {
            Some(expected) => assert_eq!(result, *expected, "{transform:?}"),
            None => assert_eq!(result, Vector2dF::new(fallback, fallback), "{transform:?}"),
        }
    }
}
