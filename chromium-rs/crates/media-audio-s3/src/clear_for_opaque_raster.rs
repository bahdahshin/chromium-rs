// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/paint/clear_for_opaque_raster.h` and `.cc`: which texels of a raster
//! canvas must be cleared before content is drawn over them.

use ui_gfx_s1::geometry::{Insets, Size, Vector2dF};
use ui_gfx_s2::geometry::Rect;

/// `CalculateClearForOpaqueRasterRects`. Returns false when nothing needs to
/// be cleared. Otherwise `outer_rect` and `inner_rect` are set in the device
/// space of the canvas bitmap.
pub fn calculate_clear_for_opaque_raster_rects(
    translation: Vector2dF,
    scale: Vector2dF,
    content_size: Size,
    canvas_bitmap_rect: Rect,
    canvas_playback_rect: Rect,
    outer_rect: &mut Rect,
    inner_rect: &mut Rect,
) -> bool {
    // If there is translation, the top and/or left texels are not guaranteed to
    // be fully opaque.
    debug_assert!(translation.x() >= 0.0);
    debug_assert!(translation.y() >= 0.0);
    debug_assert!(translation.x() < 1.0);
    debug_assert!(translation.y() < 1.0);
    let left_opaque = translation.x() == 0.0;
    let top_opaque = translation.y() == 0.0;
    // If there is scale, the right and/or bottom texels are not guaranteed to
    // be fully opaque.
    let right_opaque = scale.x() == 1.0;
    let bottom_opaque = scale.y() == 1.0;
    if left_opaque && top_opaque && right_opaque && bottom_opaque {
        return false;
    }

    // `outer_rect` is the bounds of all texels affected by content.
    *outer_rect = Rect::from_size(content_size);
    // `inner_rect` is the opaque coverage of the content.
    *inner_rect = *outer_rect;
    // If not fully covered, one texel inside the content rect may not be opaque
    // (because of blending during raster) and, for scale, one texel outside
    // (because of bilinear filtering during draw) may not be opaque.
    outer_rect.inset(Insets::tlbr(
        0,
        0,
        if bottom_opaque { 0 } else { -1 },
        if right_opaque { 0 } else { -1 },
    ));
    inner_rect.inset(Insets::tlbr(
        if top_opaque { 0 } else { 1 },
        if left_opaque { 0 } else { 1 },
        if bottom_opaque { 0 } else { 1 },
        if right_opaque { 0 } else { 1 },
    ));

    // If the playback rect is touching either edge of the content rect, extend
    // it by one to include the extra texel outside that was added to
    // `outer_rect` above.
    let touches_left_edge = !left_opaque && canvas_playback_rect.x() == 0;
    let touches_top_edge = !top_opaque && canvas_playback_rect.y() == 0;
    let touches_right_edge = !right_opaque && content_size.width() == canvas_playback_rect.right();
    let touches_bottom_edge =
        !bottom_opaque && content_size.height() == canvas_playback_rect.bottom();
    let mut adjusted_playback_rect = canvas_playback_rect;
    adjusted_playback_rect.inset(Insets::tlbr(
        if touches_top_edge { -1 } else { 0 },
        if touches_left_edge { -1 } else { 0 },
        if touches_bottom_edge { -1 } else { 0 },
        if touches_right_edge { -1 } else { 0 },
    ));

    // No need to clear if the playback area is fully covered by the opaque
    // content.
    if inner_rect.contains_rect(&adjusted_playback_rect) {
        return false;
    }

    if !outer_rect.intersects(&adjusted_playback_rect) {
        return false;
    }

    outer_rect.intersect(&adjusted_playback_rect);
    inner_rect.intersect(&adjusted_playback_rect);
    // `inner_rect` can be empty if the content is very small.

    // Move the rects into the device space.
    let origin = canvas_bitmap_rect.origin();
    outer_rect.offset(-origin.x(), -origin.y());
    inner_rect.offset(-origin.x(), -origin.y());
    inner_rect != outer_rect
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_transform() {
        let translation = Vector2dF::new(0.0, 0.0);
        let scale = Vector2dF::new(1.0, 1.0);
        let content_size = Size::new(100, 100);
        let bitmap_rect = Rect::from_size(content_size);
        let mut inner_rect = Rect::default();
        let mut outer_rect = Rect::default();
        assert!(!calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            bitmap_rect,
            bitmap_rect,
            &mut outer_rect,
            &mut inner_rect
        ));
        assert!(!calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            bitmap_rect,
            Rect::from_xywh(25, 25, 50, 50),
            &mut outer_rect,
            &mut inner_rect
        ));
    }

    #[test]
    fn with_translation() {
        let translation = Vector2dF::new(0.3, 0.7);
        let scale = Vector2dF::new(1.0, 1.0);
        let content_size = Size::new(100, 100);
        let bitmap_rect = Rect::from_size(content_size);
        let mut inner_rect = Rect::default();
        let mut outer_rect = Rect::default();

        // Full playback (touching all edges).
        assert!(calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            bitmap_rect,
            bitmap_rect,
            &mut outer_rect,
            &mut inner_rect
        ));
        assert_eq!(Rect::from_xywh(0, 0, 100, 100), outer_rect);
        assert_eq!(Rect::from_xywh(1, 1, 99, 99), inner_rect);

        // Touches the left edge only.
        assert!(calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            bitmap_rect,
            Rect::from_xywh(0, 25, 50, 50),
            &mut outer_rect,
            &mut inner_rect
        ));
        assert_eq!(Rect::from_xywh(0, 25, 50, 50), outer_rect);
        assert_eq!(Rect::from_xywh(1, 25, 49, 50), inner_rect);

        // Touches the top edge only.
        assert!(calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            bitmap_rect,
            Rect::from_xywh(25, 0, 50, 50),
            &mut outer_rect,
            &mut inner_rect
        ));
        assert_eq!(Rect::from_xywh(25, 0, 50, 50), outer_rect);
        assert_eq!(Rect::from_xywh(25, 1, 50, 49), inner_rect);

        // Touches the right edge only.
        assert!(!calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            bitmap_rect,
            Rect::from_xywh(50, 25, 50, 50),
            &mut outer_rect,
            &mut inner_rect
        ));

        // Touches the bottom edge only.
        assert!(!calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            bitmap_rect,
            Rect::from_xywh(25, 50, 50, 50),
            &mut outer_rect,
            &mut inner_rect
        ));

        // Touches no edges.
        assert!(!calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            bitmap_rect,
            Rect::from_xywh(1, 1, 98, 98),
            &mut outer_rect,
            &mut inner_rect
        ));
    }

    #[test]
    fn with_scale() {
        let translation = Vector2dF::new(0.0, 0.0);
        let scale = Vector2dF::new(1.5, 1.5);
        let content_size = Size::new(100, 100);
        let bitmap_rect = Rect::from_size(content_size);
        let mut inner_rect = Rect::default();
        let mut outer_rect = Rect::default();

        // Full playback (touching all edges).
        assert!(calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            bitmap_rect,
            bitmap_rect,
            &mut outer_rect,
            &mut inner_rect
        ));
        assert_eq!(Rect::from_xywh(0, 0, 101, 101), outer_rect);
        assert_eq!(Rect::from_xywh(0, 0, 99, 99), inner_rect);

        // Touches the left edge only.
        assert!(!calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            bitmap_rect,
            Rect::from_xywh(0, 25, 50, 50),
            &mut outer_rect,
            &mut inner_rect
        ));

        // Touches the top edge only.
        assert!(!calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            bitmap_rect,
            Rect::from_xywh(25, 0, 50, 50),
            &mut outer_rect,
            &mut inner_rect
        ));

        // Touches the right edge only.
        assert!(calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            bitmap_rect,
            Rect::from_xywh(50, 25, 50, 50),
            &mut outer_rect,
            &mut inner_rect
        ));
        assert_eq!(Rect::from_xywh(50, 25, 51, 50), outer_rect);
        assert_eq!(Rect::from_xywh(50, 25, 49, 50), inner_rect);

        // Touches the bottom edge only.
        assert!(calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            bitmap_rect,
            Rect::from_xywh(25, 50, 50, 50),
            &mut outer_rect,
            &mut inner_rect
        ));
        assert_eq!(Rect::from_xywh(25, 50, 50, 51), outer_rect);
        assert_eq!(Rect::from_xywh(25, 50, 50, 49), inner_rect);

        // Touches no edges.
        assert!(!calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            bitmap_rect,
            Rect::from_xywh(1, 1, 98, 98),
            &mut outer_rect,
            &mut inner_rect
        ));
    }

    #[test]
    fn with_translation_and_scale() {
        let translation = Vector2dF::new(0.3, 0.7);
        let scale = Vector2dF::new(1.5, 1.5);
        let content_size = Size::new(100, 100);
        let bitmap_rect = Rect::from_size(content_size);
        let mut inner_rect = Rect::default();
        let mut outer_rect = Rect::default();

        // Full playback (touching all edges).
        assert!(calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            bitmap_rect,
            bitmap_rect,
            &mut outer_rect,
            &mut inner_rect
        ));
        assert_eq!(Rect::from_xywh(0, 0, 101, 101), outer_rect);
        assert_eq!(Rect::from_xywh(1, 1, 98, 98), inner_rect);

        // Touches the left edge only.
        assert!(calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            bitmap_rect,
            Rect::from_xywh(0, 25, 50, 50),
            &mut outer_rect,
            &mut inner_rect
        ));
        assert_eq!(Rect::from_xywh(0, 25, 50, 50), outer_rect);
        assert_eq!(Rect::from_xywh(1, 25, 49, 50), inner_rect);

        // Touches the top edge only.
        assert!(calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            bitmap_rect,
            Rect::from_xywh(25, 0, 50, 50),
            &mut outer_rect,
            &mut inner_rect
        ));
        assert_eq!(Rect::from_xywh(25, 0, 50, 50), outer_rect);
        assert_eq!(Rect::from_xywh(25, 1, 50, 49), inner_rect);

        // Touches the right edge only.
        assert!(calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            bitmap_rect,
            Rect::from_xywh(50, 25, 50, 50),
            &mut outer_rect,
            &mut inner_rect
        ));
        assert_eq!(Rect::from_xywh(50, 25, 51, 50), outer_rect);
        assert_eq!(Rect::from_xywh(50, 25, 49, 50), inner_rect);

        // Touches the bottom edge only.
        assert!(calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            bitmap_rect,
            Rect::from_xywh(25, 50, 50, 50),
            &mut outer_rect,
            &mut inner_rect
        ));
        assert_eq!(Rect::from_xywh(25, 50, 50, 51), outer_rect);
        assert_eq!(Rect::from_xywh(25, 50, 50, 49), inner_rect);

        // Touches no edges.
        assert!(!calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            bitmap_rect,
            Rect::from_xywh(1, 1, 98, 98),
            &mut outer_rect,
            &mut inner_rect
        ));

        // With `bitmap_rect` non-zero offset.
        assert!(calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            Rect::from_xywh(25, 25, 75, 75),
            Rect::from_xywh(50, 50, 50, 50),
            &mut outer_rect,
            &mut inner_rect
        ));
        assert_eq!(Rect::from_xywh(25, 25, 51, 51), outer_rect);
        assert_eq!(Rect::from_xywh(25, 25, 49, 49), inner_rect);
    }

    #[test]
    fn playback_rect_below_content_rect() {
        let translation = Vector2dF::new(0.0, 0.1);
        let scale = Vector2dF::new(1.0, 1.0);
        let content_size = Size::new(100, 100);
        let bitmap_rect = Rect::from_xywh(50, 50, 100, 100);
        let playback_rect = Rect::from_xywh(50, 100, 100, 3);
        let mut inner_rect = Rect::default();
        let mut outer_rect = Rect::default();

        assert!(!calculate_clear_for_opaque_raster_rects(
            translation,
            scale,
            content_size,
            bitmap_rect,
            playback_rect,
            &mut outer_rect,
            &mut inner_rect
        ));
    }
}
