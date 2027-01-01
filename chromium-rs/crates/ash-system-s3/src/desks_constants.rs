// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/wm/desks/desks_constants.h`.
//!
//! `gfx::Insets` and `gfx::Size` have no `const` constructor in `ui-gfx-s1`, so
//! the constants that hold them are functions. The sizes that are sums of
//! insets are written out, and the sum is given in a comment.

use chromium_base::time::TimeDelta;
use ui_gfx_s1::geometry::{Insets, Size};

/// The space between the starting and ending desks screenshots in dips.
pub const DESKS_SPACING: i32 = 50;

/// When the user navigates in a direction where there is no desk, the desk can
/// shift by a percentage of the root window's width. This is used by the hit
/// the wall animation and while swiping.
pub const EDGE_PADDING_RATIO: f32 = 0.1;

/// In touchpad units, a swipe of this length is a full desk change.
pub const TOUCHPAD_SWIPE_LENGTH_FOR_DESK_CHANGE: i32 = 420;

/// The height of the elements other than the desk preview (the desk name view
/// and the vertical paddings).
pub const DESK_BAR_NON_PREVIEW_ALLOCATED_HEIGHT: i32 = 48;

pub const EXPANDED_DESK_BAR_HEIGHT: i32 = DESK_BAR_NON_PREVIEW_ALLOCATED_HEIGHT + 16;

/// The desk bar height for the zero state.
pub const DESK_BAR_ZERO_STATE_HEIGHT: i32 = 40;

pub const DESK_BAR_GRADIENT_ZONE_LENGTH: i32 = 40;

pub const DESK_BAR_DESK_PREVIEW_VIEW_FOCUS_RING_THICKNESS_AND_PADDING: i32 = 4;

/// The minimum horizontal padding of the scroll view, for the scroll buttons.
pub const DESK_BAR_SCROLL_VIEW_MINIMUM_HORIZONTAL_PADDING_OVERVIEW: i32 = 32;

pub const DESK_BAR_SCROLL_VIEW_MINIMUM_HORIZONTAL_PADDING_DESK_BUTTON: i32 = 16;

/// The corner radius of the desk bar.
pub const DESK_BAR_CORNER_RADIUS_OVERVIEW_DESK_BUTTON: f32 = 16.0;

pub const DESK_BAR_SCROLL_BUTTON_WIDTH: i32 = 36;

/// The duration of scrolling one page.
pub const DESK_BAR_SCROLL_DURATION: TimeDelta = TimeDelta::from_millis(250);

pub const DESK_BAR_MINI_VIEWS_Y: i32 = 16;

/// Spacing between mini views.
pub const DESK_BAR_MINI_VIEWS_SPACING: i32 = 12;

/// Spacing between the zero state default desk button and the new desk button.
pub const DESK_BAR_ZERO_STATE_BUTTON_SPACING: i32 = 8;

/// The local Y coordinate of the zero state desk buttons.
pub const DESK_BAR_ZERO_STATE_Y: i32 = 6;

pub const DESK_BAR_DESK_ICON_BUTTON_AND_LABEL_SPACING: i32 = 8;

/// For the desk button desk bar, the spacing between the shelf and the desk bar.
pub const DESK_BAR_SHELF_AND_BAR_SPACING: i32 = 8;

/// For the desk button desk bar, the number of desk activation shortcuts.
pub const DESK_BAR_MAX_DESK_SHORTCUT: i32 = 8;

/// For the desk button desk bar, the time from the enter event to the next
/// frame shown to the user.
pub const DESK_BAR_ENTER_PRESENTATION_HISTOGRAM: &str =
    "Ash.Desks.DeskButton.DeskBar.Enter.PresentationTime";

/// For the desk button desk bar, the time from the exit event to the next
/// frame shown to the user.
pub const DESK_BAR_EXIT_PRESENTATION_HISTOGRAM: &str =
    "Ash.Desks.DeskButton.DeskBar.Exit.PresentationTime";

/// For the desk button desk bar, the maximum latency of entering or exiting it.
pub const DESK_BAR_ENTER_EXIT_PRESENTATION_MAX_LATENCY: TimeDelta = TimeDelta::from_secs(2);

pub const DESK_BUTTON_CORNER_RADIUS: i32 = 28;
pub const DESK_BUTTON_FOCUS_RING_HALO_INSET: i32 = -3;
pub const DESK_BUTTON_HEIGHT_VERTICAL: i32 = 36;
pub const DESK_BUTTON_WIDTH_VERTICAL: i32 = 36;
pub const DESK_BUTTON_HEIGHT_HORIZONTAL: i32 = 28;
pub const DESK_BUTTON_WIDTH_HORIZONTAL_ZERO_NO_AVATAR: i32 = 28;
pub const DESK_BUTTON_WIDTH_HORIZONTAL_ZERO_WITH_AVATAR: i32 = 48;
pub const DESK_BUTTON_WIDTH_HORIZONTAL_EXPANDED_NO_AVATAR: i32 = 128;
pub const DESK_BUTTON_WIDTH_HORIZONTAL_EXPANDED_WITH_AVATAR: i32 = 144;
pub const DESK_BUTTON_CHILD_SPACING_HORIZONTAL_ZERO: i32 = 4;
pub const DESK_BUTTON_CHILD_SPACING_HORIZONTAL_EXPANDED: i32 = 8;

/// `kDeskButtonAvatarSize`.
pub fn desk_button_avatar_size() -> Size {
    Size::new(20, 20)
}

/// `kDeskButtonInsetVerticalNoAvatar`.
pub fn desk_button_inset_vertical_no_avatar() -> Insets {
    Insets::tlbr(4, 4, 4, 4)
}

/// `kDeskButtonInsetHorizontalZeroWithAvatar`.
pub fn desk_button_inset_horizontal_zero_with_avatar() -> Insets {
    Insets::tlbr(0, 4, 0, 4)
}

/// `kDeskButtonInsetHorizontalZeroNoAvatar`.
pub fn desk_button_inset_horizontal_zero_no_avatar() -> Insets {
    Insets::tlbr(0, 0, 0, 0)
}

/// `kDeskButtonInsetHorizontalExpandedWithAvatar`.
pub fn desk_button_inset_horizontal_expanded_with_avatar() -> Insets {
    Insets::tlbr(0, 4, 0, 10)
}

/// `kDeskButtonInsetHorizontalExpandedNoAvatar`.
pub fn desk_button_inset_horizontal_expanded_no_avatar() -> Insets {
    Insets::tlbr(0, 10, 0, 10)
}

pub const DESK_BUTTON_SWITCH_BUTTON_CORNER_RADIUS: i32 = 4;
pub const DESK_BUTTON_SWITCH_BUTTON_WIDTH: i32 = 20;
pub const DESK_BUTTON_SWITCH_BUTTON_HEIGHT_VERTICAL: i32 = 36;
pub const DESK_BUTTON_SWITCH_BUTTON_HEIGHT_HORIZONTAL: i32 = 28;
pub const DESK_BUTTON_SWITCH_BUTTON_SPACING: i32 = 2;
pub const DESK_BUTTON_SWITCH_BUTTON_FOCUS_RING_HALO_INSET: i32 = 0;

pub const DESK_BUTTON_CONTAINER_CORNER_RADIUS: i32 = 36;

/// `kDeskButtonContainerInsetsVertical`.
pub fn desk_button_container_insets_vertical() -> Insets {
    Insets::tlbr(0, 0, 0, 0)
}

/// `kDeskButtonContainerHeightVertical`: the button height plus the vertical
/// insets, which are zero.
pub const DESK_BUTTON_CONTAINER_HEIGHT_VERTICAL: i32 = 36;

/// `kDeskButtonContainerWidthVertical`: the button height plus the insets'
/// width, which is zero.
pub const DESK_BUTTON_CONTAINER_WIDTH_VERTICAL: i32 = 36;

/// `kDeskButtonContainerInsetsHorizontal`.
pub fn desk_button_container_insets_horizontal() -> Insets {
    Insets::tlbr(4, 4, 4, 4)
}

/// `kDeskButtonContainerHeightHorizontal`: the button height (28) plus the
/// insets' height (4 + 4).
pub const DESK_BUTTON_CONTAINER_HEIGHT_HORIZONTAL: i32 = 36;

pub const DESK_BUTTON_CONTAINER_CHILD_SPACING_HORIZONTAL: i32 = 4;
pub const DESK_BUTTON_CONTAINER_WIDTH_HORIZONTAL_ZERO_NO_AVATAR: i32 = 82;
pub const DESK_BUTTON_CONTAINER_WIDTH_HORIZONTAL_EXPANDED_NO_AVATAR: i32 = 182;
pub const DESK_BUTTON_CONTAINER_WIDTH_HORIZONTAL_ZERO_WITH_AVATAR: i32 = 102;
pub const DESK_BUTTON_CONTAINER_WIDTH_HORIZONTAL_EXPANDED_WITH_AVATAR: i32 = 198;

/// `kDeskButtonWidgetInsetsVertical`.
pub fn desk_button_widget_insets_vertical() -> Insets {
    Insets::tlbr(3, 6, 14, 6)
}

/// `kDeskButtonWidgetInsetsHorizontal`.
pub fn desk_button_widget_insets_horizontal() -> Insets {
    Insets::tlbr(6, 4, 6, 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn container_sizes_are_the_button_plus_insets() {
        assert_eq!(
            DESK_BUTTON_CONTAINER_HEIGHT_HORIZONTAL,
            DESK_BUTTON_HEIGHT_HORIZONTAL + desk_button_container_insets_horizontal().height()
        );
        assert_eq!(
            DESK_BUTTON_CONTAINER_HEIGHT_VERTICAL,
            DESK_BUTTON_HEIGHT_VERTICAL + desk_button_container_insets_vertical().height()
        );
        assert_eq!(
            DESK_BUTTON_CONTAINER_WIDTH_VERTICAL,
            DESK_BUTTON_HEIGHT_VERTICAL + desk_button_container_insets_vertical().width()
        );
    }

    #[test]
    fn expanded_desk_bar_height_adds_sixteen() {
        assert_eq!(EXPANDED_DESK_BAR_HEIGHT, 64);
        assert_eq!(DESK_BAR_SCROLL_DURATION, TimeDelta::from_millis(250));
    }
}
