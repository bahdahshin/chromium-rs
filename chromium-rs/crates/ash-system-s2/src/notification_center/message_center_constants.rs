// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/notification_center/message_center_constants.h`.
//!
//! The C++ `gfx::Insets` constants are functions here, because
//! `ui_gfx_s1::geometry::Insets` has no `const` constructor.

use ui_gfx_s1::geometry::Insets;

pub const NOTIFICATION_INLINE_SETTINGS_CANCEL_BUTTON: i32 = 1101;
pub const NOTIFICATION_TURN_OFF_NOTIFICATIONS_BUTTON: i32 = 1102;
pub const GROUPED_COLLAPSED_SUMMARY_LABEL_SPACING: i32 = 6;
pub const GROUPED_COLLAPSED_SUMMARY_TITLE_LENGTH: i32 = 150;
pub const GROUPED_COLLAPSED_SUMMARY_MESSAGE_LENGTH: i32 = 250;

pub fn grouped_collapsed_summary_insets() -> Insets {
    Insets::tlbr(0, 50, 0, 16)
}

pub const GROUPED_NOTIFICATIONS_EXPANDED_SPACING: i32 = 0;
pub const GROUPED_NOTIFICATIONS_COLLAPSED_SPACING: i32 = 4;

pub fn grouped_notification_container_collapsed_insets() -> Insets {
    Insets::tlbr(0, 0, 20, 0)
}

pub fn grouped_notification_container_expanded_insets() -> Insets {
    Insets::tlbr(2, 0, 8, 0)
}

pub const MESSAGE_POPUP_CORNER_RADIUS: i32 = 16;
pub const MESSAGE_CENTER_NOTIFICATION_INNER_CORNER_RADIUS: i32 = 4;
pub const MESSAGE_CENTER_SCROLL_VIEW_CORNER_RADIUS: i32 = 16;
pub const MESSAGE_CENTER_PADDING: i32 = 8;
pub const MESSAGE_CENTER_BOTTOM_PADDING: i32 = 8;
pub const MESSAGE_LIST_NOTIFICATION_SPACING: i32 = 2;

/// `kNotificationViewPadding`, which is `gfx::Insets(4)`.
pub const NOTIFICATION_VIEW_PADDING: i32 = 4;

pub fn notification_view_padding() -> Insets {
    Insets::new(NOTIFICATION_VIEW_PADDING)
}

pub fn notification_bar_padding() -> Insets {
    Insets::tlbr(8, 0, 0, 0)
}

pub const NOTIFICATION_PILL_BUTTON_HORIZONTAL_SPACING: i32 = 12;

pub fn notification_swipe_control_padding() -> Insets {
    Insets::vh(0, 20)
}

pub const NOTIFICATION_APP_ICON_VIEW_SIZE: i32 = 24;
pub const NOTIFICATION_APP_ICON_IMAGE_SIZE: i32 = 16;
pub const NOTIFICATION_TITLE_LABEL_SIZE: i32 = 13;
pub const NOTIFICATION_MESSAGE_LABEL_SIZE: i32 = 12;
pub const NOTIFICATION_SECONDARY_LABEL_SIZE: i32 = 12;
pub const NOTIFICATION_CONTROL_BUTTONS_HORIZONTAL_SPACING: i32 = 6;

/// `kNotificationTitleRowDivider`, the bullet U+2022.
pub const NOTIFICATION_TITLE_ROW_DIVIDER: &str = "\u{2022}";

pub const DARK_MODE_MIN_CONTRAST_RATIO: f32 = 6.0;
pub const NOTIFICATION_IN_MESSAGE_CENTER_WIDTH: i32 = 384;
pub const PROGRESS_BAR_WITH_ACTION_BUTTONS_BOTTOM_PADDING: i32 = 16;

/// The bottom edge of [`notification_view_padding`].
const NOTIFICATION_VIEW_PADDING_BOTTOM: i32 = NOTIFICATION_VIEW_PADDING;

pub const PROGRESS_BAR_EXPANDED_BOTTOM_PADDING: i32 = 24 - NOTIFICATION_VIEW_PADDING_BOTTOM;
pub const PROGRESS_BAR_COLLAPSED_BOTTOM_PADDING: i32 = 22 - NOTIFICATION_VIEW_PADDING_BOTTOM;

pub fn app_icon_collapsed_padding() -> Insets {
    Insets::tlbr(24, 12, 24, 0)
}

pub fn app_icon_expanded_padding() -> Insets {
    Insets::tlbr(20, 12, 0, 0)
}

pub fn expand_button_collapsed_padding() -> Insets {
    Insets::tlbr(4, 0, 0, 12)
}

pub fn expand_button_expanded_padding() -> Insets {
    Insets::tlbr(0, 0, 0, 12)
}

pub fn message_label_in_expanded_state_padding() -> Insets {
    Insets::tlbr(0, 0, 4, 12)
}

pub fn message_label_in_expanded_state_extended_padding() -> Insets {
    Insets::tlbr(0, 0, 20, 12)
}

pub const CONTROL_BUTTONS_CONTAINER_MINIMUM_HEIGHT: i32 = 20;

pub fn control_buttons_container_expanded_padding() -> Insets {
    Insets::tlbr(6, 0, 2, 0)
}

pub fn control_buttons_container_collapsed_padding() -> Insets {
    Insets::tlbr(2, 0, 0, 0)
}

pub const EXPAND_AND_CONTROL_BUTTONS_CONTAINER_MINIMUM_WIDTH: i32 = 52;
pub const GOOGLE_SANS_FONT: &str = "Google Sans";
pub const HEADER_VIEW_LABEL_SIZE: i32 = 12;

/// `kNotificationBodyFontWeight`. The C++ value is 13 and is kept as it is.
pub const NOTIFICATION_BODY_FONT_WEIGHT: i32 = 13;

pub const TITLE_ROW_TIMESTAMP_FADE_IN_ANIMATION_DELAY_MS: i32 = 100;
pub const TITLE_ROW_TIMESTAMP_FADE_IN_ANIMATION_DURATION_MS: i32 = 100;
pub const HEADER_ROW_FADE_IN_ANIMATION_DELAY_MS: i32 = 50;
pub const HEADER_ROW_FADE_IN_ANIMATION_DURATION_MS: i32 = 150;
pub const MESSAGE_LABEL_FADE_IN_ANIMATION_DELAY_MS: i32 = 100;
pub const MESSAGE_LABEL_FADE_IN_ANIMATION_DURATION_MS: i32 = 100;
pub const MESSAGE_LABEL_IN_EXPANDED_STATE_FADE_IN_ANIMATION_DELAY_MS: i32 = 100;
pub const MESSAGE_LABEL_IN_EXPANDED_STATE_FADE_IN_ANIMATION_DURATION_MS: i32 = 183;
pub const ACTIONS_ROW_FADE_IN_ANIMATION_DELAY_MS: i32 = 50;
pub const ACTIONS_ROW_FADE_IN_ANIMATION_DURATION_MS: i32 = 100;
pub const ACTION_BUTTONS_FADE_OUT_ANIMATION_DURATION_MS: i32 = 100;
pub const INLINE_REPLY_FADE_IN_ANIMATION_DURATION_MS: i32 = 100;
pub const INLINE_REPLY_FADE_OUT_ANIMATION_DURATION_MS: i32 = 50;
pub const LARGE_IMAGE_FADE_IN_ANIMATION_DELAY_MS: i32 = 50;
pub const LARGE_IMAGE_FADE_IN_ANIMATION_DURATION_MS: i32 = 50;
pub const LARGE_IMAGE_FADE_OUT_ANIMATION_DELAY_MS: i32 = 50;
pub const LARGE_IMAGE_FADE_OUT_ANIMATION_DURATION_MS: i32 = 100;
pub const LARGE_IMAGE_SCALE_AND_TRANSLATE_DURATION_MS: i32 = 250;
pub const LARGE_IMAGE_SCALE_DOWN_DURATION_MS: i32 = 150;
pub const COLLAPSED_SUMMARY_VIEW_ANIMATION_DURATION_MS: i32 = 50;
pub const CHILD_MAIN_VIEW_FADE_IN_ANIMATION_DURATION_MS: i32 = 100;
pub const CHILD_MAIN_VIEW_FADE_OUT_ANIMATION_DURATION_MS: i32 = 50;
pub const EXPAND_BUTTON_FADE_IN_LABEL_DELAY_MS: i32 = 50;
pub const EXPAND_BUTTON_FADE_IN_LABEL_DURATION_MS: i32 = 50;
pub const EXPAND_BUTTON_FADE_OUT_LABEL_DURATION_MS: i32 = 50;
pub const EXPAND_BUTTON_SHOW_LABEL_BOUNDS_CHANGE_DURATION_MS: i32 = 200;
pub const EXPAND_BUTTON_HIDE_LABEL_BOUNDS_CHANGE_DURATION_MS: i32 = 250;
pub const TOGGLE_INLINE_SETTINGS_FADE_IN_DELAY_MS: i32 = 50;
pub const TOGGLE_INLINE_SETTINGS_FADE_IN_DURATION_MS: i32 = 100;
pub const TOGGLE_INLINE_SETTINGS_FADE_OUT_DURATION_MS: i32 = 50;
pub const CONVERT_FROM_SINGLE_TO_GROUP_FADE_OUT_DURATION_MS: i32 = 66;
pub const CONVERT_FROM_SINGLE_TO_GROUP_FADE_IN_DURATION_MS: i32 = 100;
pub const CONVERT_FROM_SINGLE_TO_GROUP_BOUNDS_CHANGE_DURATION_MS: i32 = 250;
pub const NOTIFICATION_SWIPE_CONTROL_FADE_IN_DURATION_MS: i32 = 50;
pub const LARGE_IMAGE_EXPAND_AND_COLLAPSE_ANIMATION_DURATION: i32 = 300;
pub const INLINE_REPLY_AND_GROUPED_PARENT_EXPAND_ANIMATION_DURATION: i32 = 250;
pub const INLINE_REPLY_AND_GROUPED_PARENT_COLLAPSE_ANIMATION_DURATION: i32 = 200;
pub const INLINE_SETTINGS_EXPAND_AND_COLLAPSE_ANIMATION_DURATION: i32 = 200;
pub const GENERAL_EXPAND_ANIMATION_DURATION: i32 = 300;
pub const GENERAL_COLLAPSE_ANIMATION_DURATION: i32 = 200;
pub const SLIDE_OUT_GROUPED_NOTIFICATION_ANIMATION_DURATION_MS: i32 = 200;

/// The id of the notifier for the lock screen.
pub const LOCK_SCREEN_NOTIFIER_ID: &str = "ash.lockscreen_notification_controller";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padding_values_follow_the_view_padding() {
        assert_eq!(PROGRESS_BAR_EXPANDED_BOTTOM_PADDING, 20);
        assert_eq!(PROGRESS_BAR_COLLAPSED_BOTTOM_PADDING, 18);
        assert_eq!(notification_view_padding().bottom(), 4);
        assert_eq!(notification_swipe_control_padding(), Insets::vh(0, 20));
    }
}
