// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The conversions of `PointF`, `RectF` and `Vector2dF` with their mojom
//! structs, which `ui/gfx/geometry/mojom/geometry_mojom_traits.h` gives. No
//! slice ports that header, so the parts that the traits of this crate use are
//! here.
//!
//! The reads check that the values are finite, and that a rectangle has no
//! negative size, as the C++ `Read` functions do.

use chromium_mojom::ui::gfx::geometry::mojom::geometry as mojom;
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;
use ui_gfx_s2::geometry::rect_f::RectF;

/// `StructTraits<PointFDataView, PointF>::Read`.
pub(crate) fn read_point_f(input: &mojom::PointF) -> Option<PointF> {
    if !input.x.is_finite() || !input.y.is_finite() {
        return None;
    }
    Some(PointF::new(input.x, input.y))
}

/// `StructTraits<RectFDataView, RectF>::Read`.
pub(crate) fn read_rect_f(input: &mojom::RectF) -> Option<RectF> {
    if !input.x.is_finite()
        || !input.y.is_finite()
        || !input.width.is_finite()
        || !input.height.is_finite()
    {
        return None;
    }
    if input.width < 0.0 || input.height < 0.0 {
        return None;
    }
    Some(RectF::from_xywh(
        input.x,
        input.y,
        input.width,
        input.height,
    ))
}

/// `StructTraits<Vector2dFDataView, Vector2dF>::Read`.
pub(crate) fn read_vector2d_f(input: &mojom::Vector2dF) -> Option<Vector2dF> {
    if !input.x.is_finite() || !input.y.is_finite() {
        return None;
    }
    Some(Vector2dF::new(input.x, input.y))
}

/// The mojom struct of a point.
pub(crate) fn point_f_to_mojom(input: &PointF) -> mojom::PointF {
    mojom::PointF {
        x: input.x(),
        y: input.y(),
    }
}

/// The mojom struct of a rectangle.
pub(crate) fn rect_f_to_mojom(input: &RectF) -> mojom::RectF {
    mojom::RectF {
        x: input.x(),
        y: input.y(),
        width: input.width(),
        height: input.height(),
    }
}

/// The mojom struct of a vector.
pub(crate) fn vector2d_f_to_mojom(input: &Vector2dF) -> mojom::Vector2dF {
    mojom::Vector2dF {
        x: input.x(),
        y: input.y(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_finite_values_and_negative_sizes() {
        let nan_point = mojom::PointF {
            x: f32::NAN,
            y: 0.0,
        };
        assert!(read_point_f(&nan_point).is_none());
        let infinite_vector = mojom::Vector2dF {
            x: 0.0,
            y: f32::INFINITY,
        };
        assert!(read_vector2d_f(&infinite_vector).is_none());
        let negative_width = mojom::RectF {
            x: 0.0,
            y: 0.0,
            width: -1.0,
            height: 1.0,
        };
        assert!(read_rect_f(&negative_width).is_none());
    }

    #[test]
    fn round_trips() {
        let rect = RectF::from_xywh(1.0, 2.0, 3.0, 4.0);
        let mojom_rect = rect_f_to_mojom(&rect);
        assert_eq!(Some(rect), read_rect_f(&mojom_rect));
        let point = PointF::new(5.0, 6.0);
        assert_eq!(Some(point), read_point_f(&point_f_to_mojom(&point)));
    }
}
