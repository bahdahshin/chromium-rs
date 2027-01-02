// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/quick_insert/views/quick_insert_positioning.h` and `.cc`: the anchor
//! bounds of the Quick Insert menu.

use ui_gfx_s1::geometry::{Outsets, Point, Size};
use ui_gfx_s2::geometry::rect::Rect;

/// `QuickInsertPositionType`: where the menu is placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickInsertPositionType {
    /// Near the anchor bounds.
    NearAnchor,
    /// Centered on the display containing the anchor bounds.
    Centered,
}

/// The space around the caret that is part of the anchor.
const PADDING_AROUND_CARET: i32 = 4;

/// `GetQuickInsertAnchorBounds`. When the caret bounds are not empty and lie
/// inside the focused window, the anchor is the caret bounds with padding
/// around them. Otherwise the anchor is an empty rect at the cursor point.
pub fn get_quick_insert_anchor_bounds(
    caret_bounds: &Rect,
    cursor_point: &Point,
    focused_window_bounds: &Rect,
) -> Rect {
    if *caret_bounds != Rect::default() && focused_window_bounds.contains_rect(caret_bounds) {
        let mut anchor_rect = *caret_bounds;
        anchor_rect.outset(Outsets::new(PADDING_AROUND_CARET));
        anchor_rect
    } else {
        Rect::from_origin_size(*cursor_point, Size::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_cursor_point() -> Point {
        Point::new(42, 42)
    }

    fn window() -> Rect {
        Rect::new(500, 500)
    }

    #[test]
    fn uses_caret_bounds_when_caret_bounds_is_within_window_bounds() {
        let caret_bounds = Rect::from_xywh(100, 200, 5, 5);
        let anchor_bounds =
            get_quick_insert_anchor_bounds(&caret_bounds, &default_cursor_point(), &window());
        let mut expected = caret_bounds;
        expected.outset(Outsets::new(PADDING_AROUND_CARET));
        assert_eq!(anchor_bounds, expected);
    }

    #[test]
    fn uses_cursor_point_when_caret_bounds_is_outside_window_bounds() {
        let anchor_bounds = get_quick_insert_anchor_bounds(
            &Rect::from_xywh(600, 200, 5, 5),
            &default_cursor_point(),
            &window(),
        );
        assert_eq!(*anchor_bounds.origin(), default_cursor_point());
        assert_eq!(anchor_bounds.width(), 0);
        assert_eq!(anchor_bounds.height(), 0);
    }

    #[test]
    fn uses_cursor_point_when_caret_bounds_is_empty() {
        let anchor_bounds =
            get_quick_insert_anchor_bounds(&Rect::default(), &default_cursor_point(), &window());
        assert_eq!(*anchor_bounds.origin(), default_cursor_point());
        assert_eq!(anchor_bounds.width(), 0);
        assert_eq!(anchor_bounds.height(), 0);
    }
}
