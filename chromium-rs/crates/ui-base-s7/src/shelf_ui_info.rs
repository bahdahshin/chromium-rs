// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash` shelf layout information: the scrollable shelf, the shelf state and
//! the hotseat.

use ash_public_s1::shelf_types::HotseatState;
use ui_gfx_s1::geometry::Point;
use ui_gfx_s2::geometry::rect::Rect;

/// `ash::ScrollableShelfInfo`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScrollableShelfInfo {
    /// Current offset on the main axis.
    pub main_axis_offset: f32,
    /// Offset required to scroll to the next shelf page.
    pub page_offset: f32,
    /// Target offset on the main axis.
    pub target_main_axis_offset: f32,
    /// Bounds of the left arrow in screen coordinates.
    pub left_arrow_bounds: Rect,
    /// Bounds of the right arrow in screen coordinates.
    pub right_arrow_bounds: Rect,
    /// True while the scrollable shelf is under a scroll animation.
    pub is_animating: bool,
    /// True while any shelf icon is under a bounds animation.
    pub icons_under_animation: bool,
    /// True while the scrollable shelf is in overflow mode.
    pub is_overflow: bool,
    /// Screen bounds of the visible shelf icons.
    pub icons_bounds_in_screen: Vec<Rect>,
    /// True while the shelf widget is animating.
    pub is_shelf_widget_animating: bool,
}

/// `ash::ShelfState`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShelfState {
    /// The distance by which the shelf scrolls.
    pub scroll_distance: f32,
}

/// `ash::HotseatSwipeDescriptor`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HotseatSwipeDescriptor {
    /// The start location of the swipe gesture, in screen coordinates.
    pub swipe_start_location: Point,
    /// The end location of the swipe gesture, in screen coordinates.
    pub swipe_end_location: Point,
}

/// `ash::HotseatInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HotseatInfo {
    /// The gesture that swipes the hotseat up from hidden to extended. It does
    /// not depend on the current hotseat state.
    pub swipe_up: HotseatSwipeDescriptor,
    /// True while the hotseat bounds are animating.
    pub is_animating: bool,
    /// The current hotseat state.
    pub hotseat_state: HotseatState,
    /// True while the hotseat is auto-hidden.
    pub is_auto_hidden: bool,
}

impl Default for HotseatInfo {
    /// `HotseatInfo()`: hidden, not animating and not auto-hidden.
    fn default() -> Self {
        Self {
            swipe_up: HotseatSwipeDescriptor::default(),
            is_animating: false,
            hotseat_state: HotseatState::Hidden,
            is_auto_hidden: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scrollable_shelf_starts_at_zero() {
        let info = ScrollableShelfInfo::default();
        assert_eq!(info.main_axis_offset, 0.0);
        assert!(!info.is_overflow);
        assert!(info.icons_bounds_in_screen.is_empty());
    }

    #[test]
    fn the_hotseat_starts_hidden() {
        let info = HotseatInfo::default();
        assert_eq!(info.hotseat_state, HotseatState::Hidden);
        assert!(!info.is_auto_hidden);
        assert_eq!(ShelfState::default().scroll_distance, 0.0);
    }
}
