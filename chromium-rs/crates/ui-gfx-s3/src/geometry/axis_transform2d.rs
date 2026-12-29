// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/axis_transform2d.h` and `.cc`.
//!
//! `AxisTransform2d` is the subset of 2D transforms that have only a
//! translation and a scale on each axis. It is stored as a scale that is
//! applied first, and then a translation.
//!
//! `Decompose()` is [`AxisTransform2d::decompose`], which returns the
//! [`DecomposedTransform`] of this crate. `ToString()` is
//! [`AxisTransform2d::to_string_cc`], which uses `Vector2dF::ToString` from
//! `ui-gfx-s2`.

use ui_gfx_s1::geometry::vector2d_f::scale_vector2d;
use ui_gfx_s1::geometry::{PointF, Vector2dF};
use ui_gfx_s2::geometry::rect_f::RectF;
use ui_gfx_s2::geometry::vector2d_f::Vector2dFCc;

use crate::geometry::clamp_float_geometry::clamp_float_geometry;
use crate::geometry::decomposed_transform::DecomposedTransform;

/// `gfx::AxisTransform2d`.
///
/// Results of the `map_*` methods are clamped by `clamp_float_geometry`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisTransform2d {
    /// The scale, which is applied before the translation.
    scale: Vector2dF,
    translation: Vector2dF,
}

impl Default for AxisTransform2d {
    /// The identity transform: a scale of 1 and no translation.
    fn default() -> Self {
        Self {
            scale: Vector2dF::new(1.0, 1.0),
            translation: Vector2dF::default(),
        }
    }
}

impl AxisTransform2d {
    /// A transform with the same scale on both axes.
    pub fn new(scale: f32, translation: Vector2dF) -> Self {
        Self::from_vectors(Vector2dF::new(scale, scale), translation)
    }

    /// The transform that has `scale` on each axis, and then `translation`.
    pub fn from_scale_and_translation(scale: Vector2dF, translation: Vector2dF) -> Self {
        Self::from_vectors(scale, translation)
    }

    /// The private constructor of the C++ class, which takes both vectors.
    fn from_vectors(scale: Vector2dF, translation: Vector2dF) -> Self {
        Self { scale, translation }
    }

    /// Scales the input before the current transform.
    pub fn pre_scale(&mut self, scale: Vector2dF) {
        self.scale.scale_xy(scale.x(), scale.y());
    }

    /// Scales the output after the current transform.
    pub fn post_scale(&mut self, scale: Vector2dF) {
        self.scale.scale_xy(scale.x(), scale.y());
        self.translation.scale_xy(scale.x(), scale.y());
    }

    /// Translates the input before the current transform.
    pub fn pre_translate(&mut self, translation: Vector2dF) {
        self.translation += scale_vector2d(&translation, self.scale.x(), self.scale.y());
    }

    /// Translates the output after the current transform.
    pub fn post_translate(&mut self, translation: Vector2dF) {
        self.translation += translation;
    }

    /// Applies `pre` before this transform.
    pub fn pre_concat(&mut self, pre: &Self) {
        self.pre_translate(pre.translation);
        self.pre_scale(pre.scale);
    }

    /// Applies `post` after this transform.
    pub fn post_concat(&mut self, post: &Self) {
        self.post_scale(post.scale);
        self.post_translate(post.translation);
    }

    /// The determinant, in double precision.
    pub fn determinant(&self) -> f64 {
        f64::from(self.scale.x()) * f64::from(self.scale.y())
    }

    /// True if the float determinant is normal. This is stricter than checking
    /// each component, to keep consistent with `Matrix44`.
    pub fn is_invertible(&self) -> bool {
        (self.scale.x() * self.scale.y()).is_normal()
    }

    /// Inverts the transform. The C++ code requires that it is invertible.
    pub fn invert(&mut self) {
        self.scale = Vector2dF::new(1.0 / self.scale.x(), 1.0 / self.scale.y());
        self.translation.scale_xy(-self.scale.x(), -self.scale.y());
    }

    /// Changes the transform to `scale(z) * mat * scale(1/z)`. It maps zoomed
    /// points to their zoomed results.
    pub fn zoom(&mut self, zoom_factor: f32) {
        self.translation.scale(zoom_factor);
    }

    pub fn map_point(&self, p: PointF) -> PointF {
        PointF::new(self.map_x(p.x()), self.map_y(p.y()))
    }

    pub fn inverse_map_point(&self, p: PointF) -> PointF {
        PointF::new(self.inverse_map_x(p.x()), self.inverse_map_y(p.y()))
    }

    pub fn map_rect(&self, r: RectF) -> RectF {
        RectF::from_xywh(
            self.map_x(r.x()),
            self.map_y(r.y()),
            clamp_float_geometry(r.width() * self.scale.x()),
            clamp_float_geometry(r.height() * self.scale.y()),
        )
    }

    pub fn inverse_map_rect(&self, r: RectF) -> RectF {
        // `* (1 / scale)` instead of `/ scale`, to keep the C++ precision.
        RectF::from_xywh(
            self.inverse_map_x(r.x()),
            self.inverse_map_y(r.y()),
            clamp_float_geometry(r.width() * (1.0 / self.scale.x())),
            clamp_float_geometry(r.height() * (1.0 / self.scale.y())),
        )
    }

    pub fn scale(&self) -> &Vector2dF {
        &self.scale
    }

    /// `AxisTransform2d::ToString`: `"[<scale>, <translation>]"`, where each
    /// vector is formatted as `"[x y]"` with `%g`.
    pub fn to_string_cc(&self) -> String {
        format!(
            "[{}, {}]",
            self.scale.to_string_cc(),
            self.translation.to_string_cc()
        )
    }

    pub fn translation(&self) -> &Vector2dF {
        &self.translation
    }

    /// `AxisTransform2d::Decompose`: the translation and scale. When both scales
    /// are negative, the scales are made positive, and the rotation is 180
    /// degrees, which the quaternion holds as z 1 and w 0.
    pub fn decompose(&self) -> DecomposedTransform {
        let mut decomp = DecomposedTransform::default();
        decomp.translate[0] = f64::from(self.translation.x());
        decomp.translate[1] = f64::from(self.translation.y());
        if self.scale.x() >= 0.0 || self.scale.y() >= 0.0 {
            decomp.scale[0] = f64::from(self.scale.x());
            decomp.scale[1] = f64::from(self.scale.y());
        } else {
            decomp.scale[0] = f64::from(-self.scale.x());
            decomp.scale[1] = f64::from(-self.scale.y());
            decomp.quaternion.set_z(1.0);
            decomp.quaternion.set_w(0.0);
        }
        decomp
    }

    fn map_x(&self, x: f32) -> f32 {
        clamp_float_geometry(x * self.scale.x() + self.translation.x())
    }

    fn map_y(&self, y: f32) -> f32 {
        clamp_float_geometry(y * self.scale.y() + self.translation.y())
    }

    fn inverse_map_x(&self, x: f32) -> f32 {
        clamp_float_geometry((x - self.translation.x()) * (1.0 / self.scale.x()))
    }

    fn inverse_map_y(&self, y: f32) -> f32 {
        clamp_float_geometry((y - self.translation.y()) * (1.0 / self.scale.y()))
    }
}

/// `gfx::PreScaleAxisTransform2d`: `t` with `scale` applied before it.
pub fn pre_scale_axis_transform2d(t: &AxisTransform2d, scale: f32) -> AxisTransform2d {
    let mut result = *t;
    result.pre_scale(Vector2dF::new(scale, scale));
    result
}

/// `gfx::PostScaleAxisTransform2d`: `t` with `scale` applied after it.
pub fn post_scale_axis_transform2d(t: &AxisTransform2d, scale: f32) -> AxisTransform2d {
    let mut result = *t;
    result.post_scale(Vector2dF::new(scale, scale));
    result
}

/// `gfx::PreTranslateAxisTransform2d`: `t` with `translation` applied before
/// it.
pub fn pre_translate_axis_transform2d(
    t: &AxisTransform2d,
    translation: Vector2dF,
) -> AxisTransform2d {
    let mut result = *t;
    result.pre_translate(translation);
    result
}

/// `gfx::PostTranslateAxisTransform2d`: `t` with `translation` applied after
/// it.
pub fn post_translate_axis_transform2d(
    t: &AxisTransform2d,
    translation: Vector2dF,
) -> AxisTransform2d {
    let mut result = *t;
    result.post_translate(translation);
    result
}

/// `gfx::ConcatAxisTransform2d`: `post` times `pre`.
pub fn concat_axis_transform2d(post: &AxisTransform2d, pre: &AxisTransform2d) -> AxisTransform2d {
    let mut result = *post;
    result.pre_concat(pre);
    result
}

/// `gfx::InvertAxisTransform2d`: the inverse of `t`.
pub fn invert_axis_transform2d(t: &AxisTransform2d) -> AxisTransform2d {
    let mut result = *t;
    result.invert();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::quaternion::Quaternion;

    /// The approximate comparisons of the C++ test macros, which are defined in
    /// test support that is not ported. A relative tolerance of 1e-5 is used.
    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() <= 1e-5 * a.abs().max(b.abs()).max(1.0)
    }

    fn point_near(a: PointF, b: PointF) -> bool {
        near(a.x(), b.x()) && near(a.y(), b.y())
    }

    fn rect_near(a: RectF, b: RectF) -> bool {
        point_near(*a.origin(), *b.origin())
            && near(a.width(), b.width())
            && near(a.height(), b.height())
    }

    fn transform_near(a: &AxisTransform2d, b: &AxisTransform2d) -> bool {
        point_near(
            PointF::new(a.scale().x(), a.scale().y()),
            PointF::new(b.scale().x(), b.scale().y()),
        ) && point_near(
            PointF::new(a.translation().x(), a.translation().y()),
            PointF::new(b.translation().x(), b.translation().y()),
        )
    }

    #[test]
    fn mapping() {
        let t = AxisTransform2d::new(1.25, Vector2dF::new(3.75, 55.0));
        let p = PointF::new(150.0, 100.0);
        assert_eq!(t.map_point(p), PointF::new(191.25, 180.0));
        assert!(point_near(t.inverse_map_point(p), PointF::new(117.0, 36.0)));
        let r = RectF::from_xywh(150.0, 100.0, 22.5, 37.5);
        assert_eq!(
            t.map_rect(r),
            RectF::from_xywh(191.25, 180.0, 28.125, 46.875)
        );
        assert!(rect_near(
            t.inverse_map_rect(r),
            RectF::from_xywh(117.0, 36.0, 18.0, 30.0)
        ));
    }

    #[test]
    fn scaling() {
        {
            let mut t = AxisTransform2d::new(1.25, Vector2dF::new(3.75, 55.0));
            assert_eq!(
                pre_scale_axis_transform2d(&t, 1.25),
                AxisTransform2d::new(1.5625, Vector2dF::new(3.75, 55.0))
            );
            t.pre_scale(Vector2dF::new(1.25, 1.25));
            assert_eq!(t, AxisTransform2d::new(1.5625, Vector2dF::new(3.75, 55.0)));
        }
        {
            let mut t = AxisTransform2d::new(1.25, Vector2dF::new(3.75, 55.0));
            assert_eq!(
                post_scale_axis_transform2d(&t, 1.25),
                AxisTransform2d::new(1.5625, Vector2dF::new(4.6875, 68.75))
            );
            t.post_scale(Vector2dF::new(1.25, 1.25));
            assert_eq!(
                t,
                AxisTransform2d::new(1.5625, Vector2dF::new(4.6875, 68.75))
            );
        }
    }

    #[test]
    fn translating() {
        let tr = Vector2dF::new(3.0, -5.0);
        {
            let mut t = AxisTransform2d::new(1.25, Vector2dF::new(3.75, 55.0));
            assert_eq!(
                pre_translate_axis_transform2d(&t, tr),
                AxisTransform2d::new(1.25, Vector2dF::new(7.5, 48.75))
            );
            t.pre_translate(tr);
            assert_eq!(t, AxisTransform2d::new(1.25, Vector2dF::new(7.5, 48.75)));
        }
        {
            let mut t = AxisTransform2d::new(1.25, Vector2dF::new(3.75, 55.0));
            assert_eq!(
                post_translate_axis_transform2d(&t, tr),
                AxisTransform2d::new(1.25, Vector2dF::new(6.75, 50.0))
            );
            t.post_translate(tr);
            assert_eq!(t, AxisTransform2d::new(1.25, Vector2dF::new(6.75, 50.0)));
        }
    }

    #[test]
    fn concat() {
        let pre = AxisTransform2d::new(1.25, Vector2dF::new(3.75, 55.0));
        let post = AxisTransform2d::new(0.5, Vector2dF::new(10.0, 5.0));
        let expectation = AxisTransform2d::new(0.625, Vector2dF::new(11.875, 32.5));
        assert_eq!(concat_axis_transform2d(&post, &pre), expectation);

        let mut post_concat = pre;
        post_concat.post_concat(&post);
        assert_eq!(post_concat, expectation);

        let mut pre_concat = post;
        pre_concat.pre_concat(&pre);
        assert_eq!(pre_concat, expectation);
    }

    #[test]
    fn inverse() {
        let t = AxisTransform2d::new(1.25, Vector2dF::new(3.75, 55.0));
        let mut inv_inplace = t;
        inv_inplace.invert();
        let inv_out_of_place = invert_axis_transform2d(&t);
        assert!(transform_near(&inv_inplace, &inv_out_of_place));
        assert!(transform_near(
            &AxisTransform2d::default(),
            &concat_axis_transform2d(&t, &inv_inplace)
        ));
        assert!(transform_near(
            &AxisTransform2d::default(),
            &concat_axis_transform2d(&inv_inplace, &t)
        ));
    }

    #[test]
    fn clamp_output() {
        let max = f32::MAX;
        let inf = f32::INFINITY;
        let entries = [
            (max, inf),
            (1.0, inf),
            (-1.0, inf),
            (1.0, -inf),
            (max, max),
            (f32::MIN, -inf),
        ];
        let is_valid_point = |p: PointF| p.x().is_finite() && p.y().is_finite();
        let is_valid_rect = |r: RectF| {
            is_valid_point(*r.origin()) && r.width().is_finite() && r.height().is_finite()
        };
        for (mv, factor) in entries {
            let test = |m: AxisTransform2d| {
                let p = m.map_point(PointF::new(factor, factor));
                assert!(is_valid_point(p), "{p:?}");
                // `map_rect` requires non-negative scales.
                if m.scale().x() >= 0.0 && m.scale().y() >= 0.0 {
                    let r = m.map_rect(RectF::from_xywh(factor, factor, factor, factor));
                    assert!(is_valid_rect(r), "{r:?}");
                }
            };
            test(AxisTransform2d::from_scale_and_translation(
                Vector2dF::new(mv, mv),
                Vector2dF::new(mv, mv),
            ));
            test(AxisTransform2d::from_scale_and_translation(
                Vector2dF::new(mv, mv),
                Vector2dF::new(0.0, 0.0),
            ));
            test(AxisTransform2d::from_scale_and_translation(
                Vector2dF::new(1.0, 1.0),
                Vector2dF::new(mv, mv),
            ));
        }
    }

    #[test]
    fn the_default_is_the_identity() {
        let t = AxisTransform2d::default();
        assert_eq!(t.map_point(PointF::new(3.0, -4.0)), PointF::new(3.0, -4.0));
        assert_eq!(t.determinant(), 1.0);
        assert!(t.is_invertible());
    }

    #[test]
    fn invertibility_needs_a_normal_determinant() {
        let zero = AxisTransform2d::new(0.0, Vector2dF::new(1.0, 1.0));
        assert!(!zero.is_invertible());
        assert_eq!(zero.determinant(), 0.0);
    }

    /// Port of `AxisTransform2d::ToString`, which has no unit test in the C++.
    /// The expected string comes from `"[%s, %s]"` with each `Vector2dF`
    /// printed as `"[%g %g]"`.
    #[test]
    fn to_string_cc() {
        let t = AxisTransform2d::from_scale_and_translation(
            Vector2dF::new(2.0, 3.0),
            Vector2dF::new(4.5, -1.0),
        );
        assert_eq!(t.to_string_cc(), "[[2 3], [4.5 -1]]");
    }

    /// `AxisTransform2dTest.Decompose`. The C++ test also compares the transform
    /// with `Transform::Compose(decomp)`. `Transform` is in `ui-gfx-s4`, which
    /// depends on this crate, so that part is not in this test.
    #[test]
    fn decompose() {
        {
            let transform = AxisTransform2d::from_scale_and_translation(
                Vector2dF::new(2.5, -3.75),
                Vector2dF::new(4.25, -5.5),
            );
            let decomp = transform.decompose();
            let expected = DecomposedTransform {
                translate: [4.25, -5.5, 0.0],
                scale: [2.5, -3.75, 1.0],
                skew: [0.0, 0.0, 0.0],
                perspective: [0.0, 0.0, 0.0, 1.0],
                quaternion: Quaternion::new(0.0, 0.0, 0.0, 1.0),
            };
            assert_eq!(expected, decomp);
        }
        {
            let transform = AxisTransform2d::from_scale_and_translation(
                Vector2dF::new(-2.5, -3.75),
                Vector2dF::new(4.25, -5.5),
            );
            let decomp = transform.decompose();
            let expected = DecomposedTransform {
                translate: [4.25, -5.5, 0.0],
                scale: [2.5, 3.75, 1.0],
                skew: [0.0, 0.0, 0.0],
                perspective: [0.0, 0.0, 0.0, 1.0],
                quaternion: Quaternion::new(0.0, 0.0, 1.0, 0.0),
            };
            assert_eq!(expected, decomp);
        }
        {
            let transform = AxisTransform2d::from_scale_and_translation(
                Vector2dF::default(),
                Vector2dF::default(),
            );
            let decomp = transform.decompose();
            let expected = DecomposedTransform {
                translate: [0.0, 0.0, 0.0],
                scale: [0.0, 0.0, 1.0],
                skew: [0.0, 0.0, 0.0],
                perspective: [0.0, 0.0, 0.0, 1.0],
                quaternion: Quaternion::new(0.0, 0.0, 0.0, 1.0),
            };
            assert_eq!(expected, decomp);
        }
    }
}
