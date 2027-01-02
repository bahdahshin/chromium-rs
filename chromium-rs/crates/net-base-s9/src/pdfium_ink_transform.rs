// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/pdfium/pdfium_ink_transform.h` and
//! `pdf/pdfium/pdfium_ink_transform.cc`.
//!
//! `CalculateTextBoxTransform` gives the matrix that places the text of an ink
//! text box on the page. The pdfium header that defines `FS_MATRIX` is not in
//! the source tree, so [`FsMatrix`] has the six fields of that struct, in the
//! order of its brace initializer: `a, b, c, d, e, f`.
//!
//! `NOTREACHED()` for an orientation other than 0 to 3 is a panic here.

use printing_s1::units::K_UNIT_CONVERSION_FACTOR_PIXELS_TO_POINTS;
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;
use ui_gfx_s2::geometry::rect_f::RectF;
use ui_gfx_s3::geometry::vector3d_f::Vector3dF;
use ui_gfx_s4::geometry::transform::Transform;

/// `FS_MATRIX` of pdfium: a matrix of six numbers, `[a b c d e f]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FsMatrix {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub e: f32,
    pub f: f32,
}

/// `CalculateTextBoxTransform`: the matrix of the text of a text box that is
/// `textbox_page_rect`, in page coordinates, turned by `orientation`.
///
/// `orientation` is 0 to 3: text reads left-to-right with its ascent up (0),
/// top-to-bottom with its ascent to the right (1), right-to-left with its
/// ascent down (2), or bottom-to-top with its ascent to the left (3).
///
/// # Panics
///
/// If `orientation` is not in `0..=3`.
pub fn calculate_text_box_transform(
    textbox_page_rect: &RectF,
    orientation: i32,
    canonical_to_pdf_transform: &Transform,
) -> FsMatrix {
    let (textbox_page_origin, text_direction_vector, text_ascent_vector): (
        PointF,
        Vector2dF,
        Vector2dF,
    ) = match orientation {
        // The origin is at the top-left. Text reads left-to-right, and the
        // ascent points up.
        0 => (
            *textbox_page_rect.origin(),
            Vector2dF::new(1.0, 0.0),
            Vector2dF::new(0.0, -1.0),
        ),
        // The origin is at the top-right. Text reads top-to-bottom, and the
        // ascent points right.
        1 => (
            textbox_page_rect.top_right(),
            Vector2dF::new(0.0, 1.0),
            Vector2dF::new(1.0, 0.0),
        ),
        // The origin is at the bottom-right. Text reads right-to-left, and the
        // ascent points down.
        2 => (
            textbox_page_rect.bottom_right(),
            Vector2dF::new(-1.0, 0.0),
            Vector2dF::new(0.0, 1.0),
        ),
        // The origin is at the bottom-left. Text reads bottom-to-top, and the
        // ascent points left.
        3 => (
            textbox_page_rect.bottom_left(),
            Vector2dF::new(0.0, -1.0),
            Vector2dF::new(-1.0, 0.0),
        ),
        _ => panic!("the orientation must be 0 to 3"),
    };

    let textbox_pdf_origin = canonical_to_pdf_transform.map_point(textbox_page_origin);

    let mut unscaled_transform = *canonical_to_pdf_transform;
    unscaled_transform.scale_uniform(1.0 / K_UNIT_CONVERSION_FACTOR_PIXELS_TO_POINTS);

    let text_pdf_direction = unscaled_transform.map_vector(Vector3dF::new(
        text_direction_vector.x(),
        text_direction_vector.y(),
        0.0,
    ));
    let text_pdf_ascent = unscaled_transform.map_vector(Vector3dF::new(
        text_ascent_vector.x(),
        text_ascent_vector.y(),
        0.0,
    ));

    FsMatrix {
        a: text_pdf_direction.x(),
        b: text_pdf_direction.y(),
        c: text_pdf_ascent.x(),
        d: text_pdf_ascent.y(),
        e: textbox_pdf_origin.x(),
        f: textbox_pdf_origin.y(),
    }
}
