// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/mojom/rrect_f_mojom_traits.h` and `.cc`: the mojom conversions of
//! `gfx::RRectF`.

use chromium_mojom::ui::gfx::mojom::rrect_f as mojom;
use ui_gfx_s4::geometry::rrect_f::{RRectF, RRectFCorner, RRectFType};
use ui_gfx_s4::geometry::rrect_f_builder::RRectFBuilder;

use crate::geometry_mojom::{read_rect_f, read_vector2d_f, rect_f_to_mojom, vector2d_f_to_mojom};

/// `GfxRRectFTypeToMojo`.
pub fn gfx_rrect_f_type_to_mojo(input: RRectFType) -> mojom::RRectFType {
    match input {
        RRectFType::Empty => mojom::RRectFType::kEmpty,
        RRectFType::Rect => mojom::RRectFType::kRect,
        RRectFType::Single => mojom::RRectFType::kSingle,
        RRectFType::Simple => mojom::RRectFType::kSimple,
        RRectFType::Oval => mojom::RRectFType::kOval,
        RRectFType::Complex => mojom::RRectFType::kComplex,
    }
}

/// `MojoRRectFTypeToGfx`.
pub fn mojo_rrect_f_type_to_gfx(input: mojom::RRectFType) -> RRectFType {
    match input {
        mojom::RRectFType::kEmpty => RRectFType::Empty,
        mojom::RRectFType::kRect => RRectFType::Rect,
        mojom::RRectFType::kSingle => RRectFType::Single,
        mojom::RRectFType::kSimple => RRectFType::Simple,
        mojom::RRectFType::kOval => RRectFType::Oval,
        mojom::RRectFType::kComplex => RRectFType::Complex,
    }
}

/// `type` accessor of the mojom struct.
pub fn r#type(input: &RRectF) -> mojom::RRectFType {
    gfx_rrect_f_type_to_mojo(input.get_type())
}

/// `rect` accessor of the mojom struct.
pub fn rect(input: &RRectF) -> chromium_mojom::ui::gfx::geometry::mojom::geometry::RectF {
    rect_f_to_mojom(&input.rect())
}

/// `upper_left` accessor of the mojom struct.
pub fn upper_left(input: &RRectF) -> chromium_mojom::ui::gfx::geometry::mojom::geometry::Vector2dF {
    vector2d_f_to_mojom(&input.get_corner_radii(RRectFCorner::UpperLeft))
}

/// `upper_right` accessor of the mojom struct.
pub fn upper_right(
    input: &RRectF,
) -> chromium_mojom::ui::gfx::geometry::mojom::geometry::Vector2dF {
    vector2d_f_to_mojom(&input.get_corner_radii(RRectFCorner::UpperRight))
}

/// `lower_right` accessor of the mojom struct.
pub fn lower_right(
    input: &RRectF,
) -> chromium_mojom::ui::gfx::geometry::mojom::geometry::Vector2dF {
    vector2d_f_to_mojom(&input.get_corner_radii(RRectFCorner::LowerRight))
}

/// `lower_left` accessor of the mojom struct.
pub fn lower_left(input: &RRectF) -> chromium_mojom::ui::gfx::geometry::mojom::geometry::Vector2dF {
    vector2d_f_to_mojom(&input.get_corner_radii(RRectFCorner::LowerLeft))
}

/// `StructTraits<RRectFDataView, RRectF>::Read`. Returns `None` when a rectangle
/// or a radius that the type uses is not valid.
///
/// As in C++, a field is read only when the type needs it: the rectangle for
/// `kEmpty` to `kRect`, the upper left radius for `kSingle` and `kSimple`, and
/// all four corners for the rest. A field that the type does not use is not
/// checked.
pub fn read_rrect_f(input: &mojom::RRectF) -> Option<RRectF> {
    let rect = read_rect_f(&input.rect)?;
    let rtype = input.r#type as i32;
    if rtype <= mojom::RRectFType::kRect as i32 {
        return Some(RRectFBuilder::new().set_rect(&rect).build());
    }
    let upper_left = read_vector2d_f(&input.upper_left)?;
    if rtype <= mojom::RRectFType::kSimple as i32 {
        return Some(
            RRectFBuilder::new()
                .set_rect(&rect)
                .set_radius_xy(upper_left.x(), upper_left.y())
                .build(),
        );
    }
    let upper_right = read_vector2d_f(&input.upper_right)?;
    let lower_right = read_vector2d_f(&input.lower_right)?;
    let lower_left = read_vector2d_f(&input.lower_left)?;
    Some(
        RRectFBuilder::new()
            .set_rect(&rect)
            .set_upper_left(upper_left.x(), upper_left.y())
            .set_upper_right(upper_right.x(), upper_right.y())
            .set_lower_right(lower_right.x(), lower_right.y())
            .set_lower_left(lower_left.x(), lower_left.y())
            .build(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui_gfx_s2::geometry::rect_f::RectF;

    #[test]
    fn rejects_negative_size() {
        let input = mojom::RRectF {
            r#type: mojom::RRectFType::kRect,
            rect: chromium_mojom::ui::gfx::geometry::mojom::geometry::RectF {
                x: 0.0,
                y: 0.0,
                width: -1.0,
                height: 2.0,
            },
            upper_left: Default::default(),
            upper_right: Default::default(),
            lower_right: Default::default(),
            lower_left: Default::default(),
        };
        assert!(read_rrect_f(&input).is_none());
    }

    #[test]
    fn unused_radii_are_not_checked() {
        let input = mojom::RRectF {
            r#type: mojom::RRectFType::kRect,
            rect: crate::geometry_mojom::rect_f_to_mojom(&RectF::from_xywh(0.0, 0.0, 3.0, 4.0)),
            upper_left: chromium_mojom::ui::gfx::geometry::mojom::geometry::Vector2dF {
                x: f32::NAN,
                y: 0.0,
            },
            upper_right: Default::default(),
            lower_right: Default::default(),
            lower_left: Default::default(),
        };
        let rrect = read_rrect_f(&input).expect("the radii of a plain rect are not read");
        assert_eq!(RectF::from_xywh(0.0, 0.0, 3.0, 4.0), rrect.rect());
    }

    #[test]
    fn reads_a_plain_rect() {
        let input = mojom::RRectF {
            r#type: mojom::RRectFType::kRect,
            rect: crate::geometry_mojom::rect_f_to_mojom(&RectF::from_xywh(1.0, 2.0, 3.0, 4.0)),
            upper_left: Default::default(),
            upper_right: Default::default(),
            lower_right: Default::default(),
            lower_left: Default::default(),
        };
        let rrect = read_rrect_f(&input).expect("valid rrect");
        assert_eq!(RectF::from_xywh(1.0, 2.0, 3.0, 4.0), rrect.rect());
    }
}
