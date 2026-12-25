// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/transform_util.h` and `transform_util.cc`.
//!
//! No slice ports these, so they are ported here, next to [`Transform`].

use ui_gfx_s1::geometry::point::Point;
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;
use ui_gfx_s2::geometry::rect_f::RectF;
use ui_gfx_s3::geometry::axis_transform2d::AxisTransform2d;
use ui_gfx_s3::geometry::clamp_float_geometry::clamp_float_geometry;

use crate::geometry::decomposed_transform::DecomposedTransform;
use crate::geometry::transform::Transform;

/// `Combine<n>`: `out[i] = a[i] * scale_a + b[i] * scale_b`.
fn combine<const N: usize>(a: &[f64; N], b: &[f64; N], scale_a: f64, scale_b: f64) -> [f64; N] {
    let mut out = [0.0; N];
    for i in 0..N {
        out[i] = a[i] * scale_a + b[i] * scale_b;
    }
    out
}

/// `GetScaleTransform(anchor, scale)`: scales about `anchor`.
pub fn get_scale_transform(anchor: Point, scale: f32) -> Transform {
    let mut transform = Transform::default();
    let one_minus = 1.0 - scale;
    transform.translate(anchor.x() as f32 * one_minus, anchor.y() as f32 * one_minus);
    transform.scale(scale, scale);
    transform
}

/// `BlendDecomposedTransforms(to, from, progress)`.
pub fn blend_decomposed_transforms(
    to: &DecomposedTransform,
    from: &DecomposedTransform,
    progress: f64,
) -> DecomposedTransform {
    let scalea = progress;
    let scaleb = 1.0 - progress;
    DecomposedTransform {
        translate: combine(&to.translate, &from.translate, scalea, scaleb),
        scale: combine(&to.scale, &from.scale, scalea, scaleb),
        skew: combine(&to.skew, &from.skew, scalea, scaleb),
        perspective: combine(&to.perspective, &from.perspective, scalea, scaleb),
        quaternion: from.quaternion.slerp(&to.quaternion, progress),
    }
}

/// `AccumulateDecomposedTransforms(a, b)`.
pub fn accumulate_decomposed_transforms(
    a: &DecomposedTransform,
    b: &DecomposedTransform,
) -> DecomposedTransform {
    let mut out = DecomposedTransform::default();
    // Translate is a simple addition.
    for i in 0..3 {
        out.translate[i] = a.translate[i] + b.translate[i];
    }
    // Scale is accumulated using 1-based addition.
    for i in 0..3 {
        out.scale[i] = a.scale[i] + b.scale[i] - 1.0;
    }
    // Skew can be added.
    for i in 0..3 {
        out.skew[i] = a.skew[i] + b.skew[i];
    }
    // The perspective components are summed, and w is 1-based.
    for i in 0..4 {
        out.perspective[i] = a.perspective[i] + b.perspective[i];
    }
    out.perspective[3] -= 1.0;
    // Rotations are accumulated by multiplying the quaternions.
    out.quaternion = a.quaternion * b.quaternion;
    out
}

/// `TransformAboutPivot(pivot, transform)`.
pub fn transform_about_pivot(pivot: PointF, transform: &Transform) -> Transform {
    let mut result = Transform::default();
    result.translate(pivot.x(), pivot.y());
    result.pre_concat(transform);
    result.translate(-pivot.x(), -pivot.y());
    result
}

/// `TransformBetweenRects(src, dst)`. The C++ code checks that `src` is not
/// empty, and this port does not.
pub fn transform_between_rects(src: &RectF, dst: &RectF) -> Transform {
    let mut result = Transform::default();
    result.translate_vector(*dst.origin() - *src.origin());
    result.scale(dst.width() / src.width(), dst.height() / src.height());
    result
}

/// `OrthoProjectionTransform(left, right, bottom, top)`: maps the clipping
/// box to the square from (-1, -1) to (1, 1).
pub fn ortho_projection_transform(left: f32, right: f32, bottom: f32, top: f32) -> AxisTransform2d {
    let delta_x = right - left;
    let delta_y = top - bottom;
    if delta_x == 0.0 || delta_y == 0.0 {
        return AxisTransform2d::default();
    }
    AxisTransform2d::from_scale_and_translation(
        Vector2dF::new(2.0 / delta_x, 2.0 / delta_y),
        Vector2dF::new(-(right + left) / delta_x, -(top + bottom) / delta_y),
    )
}

/// `WindowTransform(x, y, width, height)`: maps the square from (-1, -1) to
/// (1, 1) to the window.
pub fn window_transform(x: i32, y: i32, width: i32, height: i32) -> AxisTransform2d {
    let w = width as f32;
    let h = height as f32;
    AxisTransform2d::from_scale_and_translation(
        Vector2dF::new(w * 0.5, h * 0.5),
        Vector2dF::new(x as f32 + w * 0.5, y as f32 + h * 0.5),
    )
}

/// `NearlyZero`.
fn nearly_zero(value: f64) -> bool {
    value.abs() < f64::EPSILON
}

/// `ScaleOnAxis`: the length of the axis vector (a, b, c), with the zero
/// components left out.
fn scale_on_axis(a: f64, b: f64, c: f64) -> f32 {
    if nearly_zero(b) && nearly_zero(c) {
        return clamp_float_geometry(a.abs());
    }
    if nearly_zero(a) && nearly_zero(c) {
        return clamp_float_geometry(b.abs());
    }
    if nearly_zero(a) && nearly_zero(b) {
        return clamp_float_geometry(c.abs());
    }
    clamp_float_geometry((a * a + b * b + c * c).sqrt())
}

/// `TryComputeTransform2dScaleComponents`: `None` when the transform is not a
/// 2D scale with a normal w.
pub fn try_compute_transform2d_scale_components(transform: &Transform) -> Option<Vector2dF> {
    if transform.rc(3, 0) != 0.0 || transform.rc(3, 1) != 0.0 {
        return None;
    }
    let w = transform.rc(3, 3) as f32;
    if !w.is_normal() {
        return None;
    }
    let w_scale = 1.0 / w;
    let x_scale = scale_on_axis(transform.rc(0, 0), transform.rc(1, 0), transform.rc(2, 0));
    let y_scale = scale_on_axis(transform.rc(0, 1), transform.rc(1, 1), transform.rc(2, 1));
    Some(Vector2dF::new(
        clamp_float_geometry(f64::from(x_scale * w_scale)),
        clamp_float_geometry(f64::from(y_scale * w_scale)),
    ))
}

/// `ComputeTransform2dScaleComponents`: the scale, or `fallback_value` for
/// both components when there is none.
pub fn compute_transform2d_scale_components(
    transform: &Transform,
    fallback_value: f32,
) -> Vector2dF {
    match try_compute_transform2d_scale_components(transform) {
        Some(scale) => scale,
        None => Vector2dF::new(fallback_value, fallback_value),
    }
}

/// `ComputeApproximateMaxScale`: the larger side of the unit square after the
/// transform.
pub fn compute_approximate_max_scale(transform: &Transform) -> f32 {
    let unit = transform.map_rect(RectF::from_xywh(0.0, 0.0, 1.0, 1.0));
    let (a, b) = (unit.width(), unit.height());
    if a < b {
        b
    } else {
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_transform_maps_the_corners() {
        let t = window_transform(10, 20, 100, 50);
        assert_eq!(t.translation().x(), 60.0);
        assert_eq!(t.translation().y(), 45.0);
    }
}
