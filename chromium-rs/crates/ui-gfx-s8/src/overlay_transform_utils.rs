// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/overlay_transform_utils.h` and `.cc`: the transforms of overlays,
//! as matrices, and the inverse and composition of the overlay transforms.

use ui_gfx_s1::geometry::size_f::SizeF;
use ui_gfx_s4::geometry::transform::Transform;
use ui_gfx_s4::overlay_transform::OverlayTransform;

/// `OverlayTransformToTransform`: the matrix of `overlay_transform` for a
/// viewport of `viewport_bounds`.
///
/// # Panics
///
/// Panics on `OverlayTransform::Invalid`, where the C++ code reaches
/// `NOTREACHED()`.
pub fn overlay_transform_to_transform(
    overlay_transform: OverlayTransform,
    viewport_bounds: SizeF,
) -> Transform {
    let w = f64::from(viewport_bounds.width());
    let h = f64::from(viewport_bounds.height());
    match overlay_transform {
        OverlayTransform::Invalid => unreachable!("OverlayTransformToTransform(Invalid)"),
        OverlayTransform::None => Transform::default(),
        OverlayTransform::FlipHorizontal => Transform::affine(-1.0, 0.0, 0.0, 1.0, w, 0.0),
        OverlayTransform::FlipVertical => Transform::affine(1.0, 0.0, 0.0, -1.0, 0.0, h),
        OverlayTransform::RotateClockwise90 => Transform::affine(0.0, 1.0, -1.0, 0.0, h, 0.0),
        OverlayTransform::RotateClockwise180 => Transform::affine(-1.0, 0.0, 0.0, -1.0, w, h),
        OverlayTransform::RotateClockwise270 => Transform::affine(0.0, -1.0, 1.0, 0.0, 0.0, w),
        OverlayTransform::FlipVerticalClockwise90 => {
            Transform::affine(0.0, 1.0, 1.0, 0.0, 0.0, 0.0)
        }
        OverlayTransform::FlipVerticalClockwise270 => Transform::affine(0.0, -1.0, -1.0, 0.0, h, w),
    }
}

/// `InvertOverlayTransform`: the transform that undoes `transform`.
///
/// # Panics
///
/// Panics on `OverlayTransform::Invalid`, where the C++ code reaches
/// `NOTREACHED()`.
pub fn invert_overlay_transform(transform: OverlayTransform) -> OverlayTransform {
    match transform {
        OverlayTransform::Invalid => unreachable!("InvertOverlayTransform(Invalid)"),
        OverlayTransform::None => OverlayTransform::None,
        OverlayTransform::FlipHorizontal => OverlayTransform::FlipHorizontal,
        OverlayTransform::FlipVertical => OverlayTransform::FlipVertical,
        OverlayTransform::RotateClockwise90 => OverlayTransform::RotateClockwise270,
        OverlayTransform::RotateClockwise180 => OverlayTransform::RotateClockwise180,
        OverlayTransform::RotateClockwise270 => OverlayTransform::RotateClockwise90,
        OverlayTransform::FlipVerticalClockwise90 => OverlayTransform::FlipVerticalClockwise90,
        OverlayTransform::FlipVerticalClockwise270 => OverlayTransform::FlipVerticalClockwise270,
    }
}

/// The decomposition of an overlay transform: a vertical flip, then a clockwise
/// rotation in quarter turns.
struct Decomposed {
    vflip: bool,
    /// Quarter turns clockwise, from 0 to 3.
    rotation: u8,
}

/// `decompose` in `OverlayTransformsConcat`. `Invalid` is handled by the caller.
fn decompose(transform: OverlayTransform) -> Decomposed {
    let (vflip, rotation) = match transform {
        OverlayTransform::None => (false, 0),
        OverlayTransform::FlipHorizontal => (true, 2),
        OverlayTransform::FlipVertical => (true, 0),
        OverlayTransform::RotateClockwise90 => (false, 1),
        OverlayTransform::RotateClockwise180 => (false, 2),
        OverlayTransform::RotateClockwise270 => (false, 3),
        OverlayTransform::FlipVerticalClockwise90 => (true, 1),
        OverlayTransform::FlipVerticalClockwise270 => (true, 3),
        OverlayTransform::Invalid => unreachable!("decompose(Invalid)"),
    };
    Decomposed { vflip, rotation }
}

/// `OverlayTransformsConcat`: the transform that is `t1` followed by `t2`. The
/// result is `Invalid` if either argument is.
pub fn overlay_transforms_concat(t1: OverlayTransform, t2: OverlayTransform) -> OverlayTransform {
    if t1 == OverlayTransform::Invalid || t2 == OverlayTransform::Invalid {
        return OverlayTransform::Invalid;
    }

    // Step 1: decompose both arguments.
    let decomposed1 = decompose(t1);
    let decomposed2 = decompose(t2);

    // Step 2: the flips combine with XOR. The rotation of `t1` is subtracted
    // when `t2` has a flip.
    let result_vflip = decomposed1.vflip != decomposed2.vflip;
    let result_rotation = if decomposed2.vflip {
        (decomposed2.rotation + 4 - decomposed1.rotation) % 4
    } else {
        (decomposed2.rotation + decomposed1.rotation) % 4
    };

    // Step 3: rebuild the transform.
    match (result_rotation, result_vflip) {
        (0, false) => OverlayTransform::None,
        (0, true) => OverlayTransform::FlipVertical,
        (1, false) => OverlayTransform::RotateClockwise90,
        (1, true) => OverlayTransform::FlipVerticalClockwise90,
        (2, false) => OverlayTransform::RotateClockwise180,
        (2, true) => OverlayTransform::FlipHorizontal,
        (3, false) => OverlayTransform::RotateClockwise270,
        (3, true) => OverlayTransform::FlipVerticalClockwise270,
        _ => unreachable!("the rotation is taken modulo 4"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui_gfx_s1::geometry::point_f::PointF;
    use ui_gfx_s1::geometry::size::Size;
    use ui_gfx_s2::geometry::rect::Rect;
    use ui_gfx_s2::geometry::rect_conversions::to_enclosed_rect;
    use ui_gfx_s2::geometry::rect_f::RectF;

    /// `cc::MathUtil::MapEnclosedRectWith2dAxisAlignedTransform`, from
    /// `cc/base/math_util.cc`, which no slice ports. The test needs it for the
    /// transforms used here. Those are affine, so the homogeneous coordinate
    /// that the C++ code uses has w = 1, and the point is mapped directly.
    fn map_enclosed_rect_with_2d_axis_aligned_transform(transform: &Transform, rect: Rect) -> Rect {
        if transform.is_identity_or_integer_translation() {
            let translation = transform.to_2d_translation();
            return Rect::from_xywh(
                rect.x() + translation.x().floor() as i32,
                rect.y() + translation.y().floor() as i32,
                rect.width(),
                rect.height(),
            );
        }
        if transform.is_identity_or_translation() {
            let translation = transform.to_2d_translation();
            let moved = RectF::from_xywh(
                rect.x() as f32 + translation.x(),
                rect.y() as f32 + translation.y(),
                rect.width() as f32,
                rect.height() as f32,
            );
            return to_enclosed_rect(&moved);
        }
        let top_left: PointF = transform.map_point(PointF::from(*rect.origin()));
        let bottom_right: PointF = transform.map_point(PointF::from(rect.bottom_right()));
        let left = top_left.x().min(bottom_right.x());
        let top = top_left.y().min(bottom_right.y());
        let right = top_left.x().max(bottom_right.x());
        let bottom = top_left.y().max(bottom_right.y());
        to_enclosed_rect(&RectF::from_xywh(left, top, right - left, bottom - top))
    }

    #[derive(Clone, Copy)]
    struct RectInViewport {
        rect: Rect,
        viewport: Size,
    }

    fn apply_overlay_transform(
        overlay_transform: OverlayTransform,
        original: RectInViewport,
    ) -> RectInViewport {
        let transform =
            overlay_transform_to_transform(overlay_transform, SizeF::from(original.viewport));
        RectInViewport {
            rect: map_enclosed_rect_with_2d_axis_aligned_transform(&transform, original.rect),
            viewport: map_enclosed_rect_with_2d_axis_aligned_transform(
                &transform,
                Rect::from_size(original.viewport),
            )
            .size()
            .to_owned(),
        }
    }

    #[test]
    fn all() {
        let viewport_bounds = Size::new(100, 200);
        let original = Rect::from_xywh(10, 10, 50, 100);
        let test_cases = [
            (OverlayTransform::None, Rect::from_xywh(10, 10, 50, 100)),
            (
                OverlayTransform::FlipHorizontal,
                Rect::from_xywh(40, 10, 50, 100),
            ),
            (
                OverlayTransform::FlipVertical,
                Rect::from_xywh(10, 90, 50, 100),
            ),
            (
                OverlayTransform::RotateClockwise90,
                Rect::from_xywh(90, 10, 100, 50),
            ),
            (
                OverlayTransform::RotateClockwise180,
                Rect::from_xywh(40, 90, 50, 100),
            ),
            (
                OverlayTransform::RotateClockwise270,
                Rect::from_xywh(10, 40, 100, 50),
            ),
            (
                OverlayTransform::FlipVerticalClockwise90,
                Rect::from_xywh(10, 10, 100, 50),
            ),
            (
                OverlayTransform::FlipVerticalClockwise270,
                Rect::from_xywh(90, 40, 100, 50),
            ),
        ];
        for (overlay_transform, transformed_expected) in test_cases {
            let transformed = apply_overlay_transform(
                overlay_transform,
                RectInViewport {
                    rect: original,
                    viewport: viewport_bounds,
                },
            );
            assert_eq!(
                transformed_expected, transformed.rect,
                "{overlay_transform:?}"
            );
            let inverted = apply_overlay_transform(
                invert_overlay_transform(overlay_transform),
                RectInViewport {
                    rect: transformed_expected,
                    viewport: transformed.viewport,
                },
            );
            assert_eq!(original, inverted.rect, "{overlay_transform:?}");
        }
    }

    #[test]
    fn concat() {
        let transforms = [
            OverlayTransform::Invalid,
            OverlayTransform::None,
            OverlayTransform::FlipHorizontal,
            OverlayTransform::FlipVertical,
            OverlayTransform::RotateClockwise90,
            OverlayTransform::RotateClockwise180,
            OverlayTransform::RotateClockwise270,
            OverlayTransform::FlipVerticalClockwise90,
            OverlayTransform::FlipVerticalClockwise270,
        ];
        for t1 in transforms {
            for t2 in transforms {
                let concat_transform = overlay_transforms_concat(t1, t2);
                if t1 == OverlayTransform::Invalid || t2 == OverlayTransform::Invalid {
                    assert_eq!(concat_transform, OverlayTransform::Invalid);
                    continue;
                }
                assert_ne!(concat_transform, OverlayTransform::Invalid);
                let original = RectInViewport {
                    rect: Rect::from_xywh(10, 10, 50, 100),
                    viewport: Size::new(100, 200),
                };
                let t1_then_t2_result =
                    apply_overlay_transform(t2, apply_overlay_transform(t1, original));
                let concat_result = apply_overlay_transform(concat_transform, original);
                assert_eq!(
                    t1_then_t2_result.rect, concat_result.rect,
                    "{t1:?} then {t2:?}"
                );
                assert_eq!(
                    t1_then_t2_result.viewport, concat_result.viewport,
                    "{t1:?} then {t2:?}"
                );
            }
        }
    }
}
