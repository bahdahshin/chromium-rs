// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/geometry/mojom/geometry_mojom_traits.h`: the conversions between
//! the geometry types and their mojom structs.
//!
//! Each C++ `StructTraits` specialization gives its getters (`top`, `x`, ...)
//! and `Read`. The getters are functions that take the value and return the
//! field. `Read` is a function that takes the mojom struct and returns `None`
//! when the C++ `Read` returns `false`, so the caller rejects the message.
//! The reads check that the values are finite, and that sizes and rectangles
//! have no negative width or height, as the C++ does.
//!
//! The C++ `Read` of `Insets`, `Point`, `Vector2d` and `Quaternion` check
//! nothing, so those always succeed here.

use chromium_mojom::ui::gfx::geometry::mojom::geometry as mojom;
use ui_gfx_s1::geometry::{Insets, InsetsF, Point, PointF, Size, SizeF, Vector2d, Vector2dF};
use ui_gfx_s2::geometry::{Rect, RectF};
use ui_gfx_s3::geometry::axis_transform2d::AxisTransform2d;
use ui_gfx_s3::geometry::quaternion::Quaternion;
use ui_gfx_s3::geometry::vector3d_f::Vector3dF;
use ui_gfx_s4::geometry::point3_f::Point3F;
use ui_gfx_s4::geometry::quad_f::QuadF;

/// `std::isfinite` of each value.
fn all_finite(values: &[f32]) -> bool {
    values.iter().all(|v| v.is_finite())
}

// Insets.

/// `StructTraits<InsetsDataView, Insets>::top`.
pub fn insets_top(p: &Insets) -> i32 {
    p.top()
}

/// `StructTraits<InsetsDataView, Insets>::left`.
pub fn insets_left(p: &Insets) -> i32 {
    p.left()
}

/// `StructTraits<InsetsDataView, Insets>::bottom`.
pub fn insets_bottom(p: &Insets) -> i32 {
    p.bottom()
}

/// `StructTraits<InsetsDataView, Insets>::right`.
pub fn insets_right(p: &Insets) -> i32 {
    p.right()
}

/// `StructTraits<InsetsDataView, Insets>::Read`.
pub fn read_insets(data: &mojom::Insets) -> Option<Insets> {
    Some(Insets::tlbr(data.top, data.left, data.bottom, data.right))
}

// InsetsF.

/// `StructTraits<InsetsFDataView, InsetsF>::top`.
pub fn insets_f_top(p: &InsetsF) -> f32 {
    p.top()
}

/// `StructTraits<InsetsFDataView, InsetsF>::left`.
pub fn insets_f_left(p: &InsetsF) -> f32 {
    p.left()
}

/// `StructTraits<InsetsFDataView, InsetsF>::bottom`.
pub fn insets_f_bottom(p: &InsetsF) -> f32 {
    p.bottom()
}

/// `StructTraits<InsetsFDataView, InsetsF>::right`.
pub fn insets_f_right(p: &InsetsF) -> f32 {
    p.right()
}

/// `StructTraits<InsetsFDataView, InsetsF>::Read`: the values must be finite.
pub fn read_insets_f(data: &mojom::InsetsF) -> Option<InsetsF> {
    if !all_finite(&[data.top, data.left, data.bottom, data.right]) {
        return None;
    }
    Some(InsetsF::tlbr(data.top, data.left, data.bottom, data.right))
}

// Point.

/// `StructTraits<PointDataView, Point>::x`.
pub fn point_x(p: &Point) -> i32 {
    p.x()
}

/// `StructTraits<PointDataView, Point>::y`.
pub fn point_y(p: &Point) -> i32 {
    p.y()
}

/// `StructTraits<PointDataView, Point>::Read`.
pub fn read_point(data: &mojom::Point) -> Option<Point> {
    Some(Point::new(data.x, data.y))
}

// PointF.

/// `StructTraits<PointFDataView, PointF>::x`.
pub fn point_f_x(p: &PointF) -> f32 {
    p.x()
}

/// `StructTraits<PointFDataView, PointF>::y`.
pub fn point_f_y(p: &PointF) -> f32 {
    p.y()
}

/// `StructTraits<PointFDataView, PointF>::Read`: the values must be finite.
pub fn read_point_f(data: &mojom::PointF) -> Option<PointF> {
    if !all_finite(&[data.x, data.y]) {
        return None;
    }
    Some(PointF::new(data.x, data.y))
}

// Point3F.

/// `StructTraits<Point3FDataView, Point3F>::x`.
pub fn point3_f_x(p: &Point3F) -> f32 {
    p.x()
}

/// `StructTraits<Point3FDataView, Point3F>::y`.
pub fn point3_f_y(p: &Point3F) -> f32 {
    p.y()
}

/// `StructTraits<Point3FDataView, Point3F>::z`.
pub fn point3_f_z(p: &Point3F) -> f32 {
    p.z()
}

/// `StructTraits<Point3FDataView, Point3F>::Read`: the values must be finite.
pub fn read_point3_f(data: &mojom::Point3F) -> Option<Point3F> {
    if !all_finite(&[data.x, data.y, data.z]) {
        return None;
    }
    Some(Point3F::new(data.x, data.y, data.z))
}

// Rect.

/// `StructTraits<RectDataView, Rect>::x`.
pub fn rect_x(p: &Rect) -> i32 {
    p.x()
}

/// `StructTraits<RectDataView, Rect>::y`.
pub fn rect_y(p: &Rect) -> i32 {
    p.y()
}

/// `StructTraits<RectDataView, Rect>::width`.
pub fn rect_width(p: &Rect) -> i32 {
    p.width()
}

/// `StructTraits<RectDataView, Rect>::height`.
pub fn rect_height(p: &Rect) -> i32 {
    p.height()
}

/// `StructTraits<RectDataView, Rect>::Read`: the width and height must not be
/// negative.
pub fn read_rect(data: &mojom::Rect) -> Option<Rect> {
    if data.width < 0 || data.height < 0 {
        return None;
    }
    Some(Rect::from_xywh(data.x, data.y, data.width, data.height))
}

// RectF.

/// `StructTraits<RectFDataView, RectF>::x`.
pub fn rect_f_x(p: &RectF) -> f32 {
    p.x()
}

/// `StructTraits<RectFDataView, RectF>::y`.
pub fn rect_f_y(p: &RectF) -> f32 {
    p.y()
}

/// `StructTraits<RectFDataView, RectF>::width`.
pub fn rect_f_width(p: &RectF) -> f32 {
    p.width()
}

/// `StructTraits<RectFDataView, RectF>::height`.
pub fn rect_f_height(p: &RectF) -> f32 {
    p.height()
}

/// `StructTraits<RectFDataView, RectF>::Read`: the values must be finite, and
/// the width and height must not be negative.
pub fn read_rect_f(data: &mojom::RectF) -> Option<RectF> {
    if !all_finite(&[data.x, data.y, data.width, data.height]) {
        return None;
    }
    if data.width < 0.0 || data.height < 0.0 {
        return None;
    }
    Some(RectF::from_xywh(data.x, data.y, data.width, data.height))
}

// Size.

/// `StructTraits<SizeDataView, Size>::width`.
pub fn size_width(p: &Size) -> i32 {
    p.width()
}

/// `StructTraits<SizeDataView, Size>::height`.
pub fn size_height(p: &Size) -> i32 {
    p.height()
}

/// `StructTraits<SizeDataView, Size>::Read`: the width and height must not be
/// negative.
pub fn read_size(data: &mojom::Size) -> Option<Size> {
    if data.width < 0 || data.height < 0 {
        return None;
    }
    Some(Size::new(data.width, data.height))
}

// SizeF.

/// `StructTraits<SizeFDataView, SizeF>::width`.
pub fn size_f_width(p: &SizeF) -> f32 {
    p.width()
}

/// `StructTraits<SizeFDataView, SizeF>::height`.
pub fn size_f_height(p: &SizeF) -> f32 {
    p.height()
}

/// `StructTraits<SizeFDataView, SizeF>::Read`: the values must be finite, and
/// not negative.
pub fn read_size_f(data: &mojom::SizeF) -> Option<SizeF> {
    if !all_finite(&[data.width, data.height]) {
        return None;
    }
    if data.width < 0.0 || data.height < 0.0 {
        return None;
    }
    Some(SizeF::new(data.width, data.height))
}

// Vector2d.

/// `StructTraits<Vector2dDataView, Vector2d>::x`.
pub fn vector2d_x(v: &Vector2d) -> i32 {
    v.x()
}

/// `StructTraits<Vector2dDataView, Vector2d>::y`.
pub fn vector2d_y(v: &Vector2d) -> i32 {
    v.y()
}

/// `StructTraits<Vector2dDataView, Vector2d>::Read`.
pub fn read_vector2d(data: &mojom::Vector2d) -> Option<Vector2d> {
    Some(Vector2d::new(data.x, data.y))
}

// Vector2dF.

/// `StructTraits<Vector2dFDataView, Vector2dF>::x`.
pub fn vector2d_f_x(v: &Vector2dF) -> f32 {
    v.x()
}

/// `StructTraits<Vector2dFDataView, Vector2dF>::y`.
pub fn vector2d_f_y(v: &Vector2dF) -> f32 {
    v.y()
}

/// `StructTraits<Vector2dFDataView, Vector2dF>::Read`: the values must be
/// finite.
pub fn read_vector2d_f(data: &mojom::Vector2dF) -> Option<Vector2dF> {
    if !all_finite(&[data.x, data.y]) {
        return None;
    }
    Some(Vector2dF::new(data.x, data.y))
}

// Vector3dF.

/// `StructTraits<Vector3dFDataView, Vector3dF>::x`.
pub fn vector3d_f_x(v: &Vector3dF) -> f32 {
    v.x()
}

/// `StructTraits<Vector3dFDataView, Vector3dF>::y`.
pub fn vector3d_f_y(v: &Vector3dF) -> f32 {
    v.y()
}

/// `StructTraits<Vector3dFDataView, Vector3dF>::z`.
pub fn vector3d_f_z(v: &Vector3dF) -> f32 {
    v.z()
}

/// `StructTraits<Vector3dFDataView, Vector3dF>::Read`: the values must be
/// finite.
pub fn read_vector3d_f(data: &mojom::Vector3dF) -> Option<Vector3dF> {
    if !all_finite(&[data.x, data.y, data.z]) {
        return None;
    }
    Some(Vector3dF::new(data.x, data.y, data.z))
}

// Quaternion.

/// `StructTraits<QuaternionDataView, Quaternion>::x`.
pub fn quaternion_x(q: &Quaternion) -> f64 {
    q.x()
}

/// `StructTraits<QuaternionDataView, Quaternion>::y`.
pub fn quaternion_y(q: &Quaternion) -> f64 {
    q.y()
}

/// `StructTraits<QuaternionDataView, Quaternion>::z`.
pub fn quaternion_z(q: &Quaternion) -> f64 {
    q.z()
}

/// `StructTraits<QuaternionDataView, Quaternion>::w`.
pub fn quaternion_w(q: &Quaternion) -> f64 {
    q.w()
}

/// `StructTraits<QuaternionDataView, Quaternion>::Read`: the values must be
/// finite.
pub fn read_quaternion(data: &mojom::Quaternion) -> Option<Quaternion> {
    if !data.x.is_finite() || !data.y.is_finite() || !data.z.is_finite() || !data.w.is_finite() {
        return None;
    }
    Some(Quaternion::new(data.x, data.y, data.z, data.w))
}

// QuadF.

/// `StructTraits<QuadFDataView, QuadF>::p1`.
pub fn quad_f_p1(q: &QuadF) -> PointF {
    q.p1()
}

/// `StructTraits<QuadFDataView, QuadF>::p2`.
pub fn quad_f_p2(q: &QuadF) -> PointF {
    q.p2()
}

/// `StructTraits<QuadFDataView, QuadF>::p3`.
pub fn quad_f_p3(q: &QuadF) -> PointF {
    q.p3()
}

/// `StructTraits<QuadFDataView, QuadF>::p4`.
pub fn quad_f_p4(q: &QuadF) -> PointF {
    q.p4()
}

/// `StructTraits<QuadFDataView, QuadF>::Read`: each point is read with
/// [`read_point_f`], and the first failure rejects the quad.
pub fn read_quad_f(data: &mojom::QuadF) -> Option<QuadF> {
    let p1 = read_point_f(&data.p1)?;
    let p2 = read_point_f(&data.p2)?;
    let p3 = read_point_f(&data.p3)?;
    let p4 = read_point_f(&data.p4)?;
    Some(QuadF::new(p1, p2, p3, p4))
}

// AxisTransform2d.

/// `StructTraits<AxisTransform2dDataView, AxisTransform2d>::scale`.
pub fn axis_transform2d_scale(a: &AxisTransform2d) -> &Vector2dF {
    a.scale()
}

/// `StructTraits<AxisTransform2dDataView, AxisTransform2d>::translation`.
pub fn axis_transform2d_translation(a: &AxisTransform2d) -> &Vector2dF {
    a.translation()
}

/// `StructTraits<AxisTransform2dDataView, AxisTransform2d>::Read`: the scale
/// and the translation are read with [`read_vector2d_f`].
pub fn read_axis_transform2d(data: &mojom::AxisTransform2d) -> Option<AxisTransform2d> {
    let scale = read_vector2d_f(&data.scale)?;
    let translation = read_vector2d_f(&data.translation)?;
    Some(AxisTransform2d::from_scale_and_translation(
        scale,
        translation,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_with_negative_size_is_rejected() {
        let bad = mojom::Rect {
            x: 1,
            y: 2,
            width: -1,
            height: 3,
        };
        assert!(read_rect(&bad).is_none());
        let good = mojom::Rect {
            x: 1,
            y: 2,
            width: 3,
            height: 4,
        };
        assert_eq!(read_rect(&good), Some(Rect::from_xywh(1, 2, 3, 4)));
    }

    #[test]
    fn non_finite_float_is_rejected() {
        let bad = mojom::PointF {
            x: f32::NAN,
            y: 0.0,
        };
        assert!(read_point_f(&bad).is_none());
        let inf = mojom::InsetsF {
            top: f32::INFINITY,
            left: 0.0,
            bottom: 0.0,
            right: 0.0,
        };
        assert!(read_insets_f(&inf).is_none());
    }

    #[test]
    fn negative_size_is_rejected() {
        assert!(read_size(&mojom::Size {
            width: -1,
            height: 0
        })
        .is_none());
        assert!(read_size_f(&mojom::SizeF {
            width: 0.0,
            height: -0.5
        })
        .is_none());
        assert!(read_rect_f(&mojom::RectF {
            x: 0.0,
            y: 0.0,
            width: -1.0,
            height: 1.0
        })
        .is_none());
    }

    #[test]
    fn quad_is_rejected_when_one_point_is_not_finite() {
        let ok = mojom::PointF { x: 1.0, y: 2.0 };
        let nan = mojom::PointF {
            x: f32::NAN,
            y: 2.0,
        };
        let quad = mojom::QuadF {
            p1: ok.clone(),
            p2: ok.clone(),
            p3: nan,
            p4: ok.clone(),
        };
        assert!(read_quad_f(&quad).is_none());
        let quad = mojom::QuadF {
            p1: ok.clone(),
            p2: ok.clone(),
            p3: ok.clone(),
            p4: ok,
        };
        assert!(read_quad_f(&quad).is_some());
    }

    #[test]
    fn axis_transform_reads_scale_and_translation() {
        let data = mojom::AxisTransform2d {
            scale: mojom::Vector2dF { x: 2.0, y: 3.0 },
            translation: mojom::Vector2dF { x: 4.0, y: 5.0 },
        };
        let t = read_axis_transform2d(&data).expect("valid transform");
        assert_eq!(t.scale(), &Vector2dF::new(2.0, 3.0));
        assert_eq!(t.translation(), &Vector2dF::new(4.0, 5.0));
        let bad = mojom::AxisTransform2d {
            scale: mojom::Vector2dF {
                x: f32::NAN,
                y: 3.0,
            },
            translation: mojom::Vector2dF { x: 4.0, y: 5.0 },
        };
        assert!(read_axis_transform2d(&bad).is_none());
    }
}
