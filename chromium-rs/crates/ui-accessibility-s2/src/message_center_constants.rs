// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/message_center/public/cpp/message_center_constants.h`.
//!
//! The C++ chooses some values with `BUILDFLAG(IS_CHROMEOS)`. Each of those is
//! ported as two constants, and the functions take the platform as a flag.

pub const NOTIFICATION_BUTTON_ICON_SIZE: i32 = 16;
pub const NOTIFICATION_ICON_SIZE: i32 = 80;
pub const QUICK_SETTING_ICON_SIZE_IN_DP: i32 = 48;
pub const NOTIFICATION_IMAGE_BORDER_SIZE: i32 = 10;
pub const NOTIFICATION_PREFERRED_IMAGE_WIDTH: i32 = 360;
pub const NOTIFICATION_PREFERRED_IMAGE_HEIGHT: i32 = 240;
pub const SMALL_IMAGE_SIZE: i32 = 16;
pub const SMALL_IMAGE_SIZE_MD: i32 = 18;
pub const SMALL_IMAGE_PADDING: i32 = 4;
pub const IMAGE_CORNER_RADIUS: i32 = 8;
pub const JELLY_IMAGE_CORNER_RADIUS: i32 = 12;
pub const MAX_VISIBLE_MESSAGE_CENTER_NOTIFICATIONS: usize = 100;
pub const MAX_VISIBLE_POPUP_NOTIFICATIONS: usize = 3;
pub const NOTIFICATION_WIDTH: i32 = 360;
pub const CHROME_OS_NOTIFICATION_WIDTH: i32 = 400;
/// H space between the icon and the title or message.
pub const ICON_TO_TEXT_PADDING: i32 = 16;
/// V space between the text elements.
pub const TEXT_TOP_PADDING: i32 = 12;
/// Minimum non-zero V space between the icon and the frame.
pub const ICON_BOTTOM_PADDING: i32 = 16;
pub const TEXT_RIGHT_PADDING: i32 = 23;
pub const TEXT_LEFT_PADDING: i32 = NOTIFICATION_ICON_SIZE + ICON_TO_TEXT_PADDING;
pub const CONTROL_BUTTON_PADDING: i32 = 2;
pub const CONTROL_BUTTON_BORDER_SIZE: i32 = 4;
/// For the title only.
pub const TITLE_FONT_SIZE: i32 = 14;
/// For the empty message only.
pub const EMPTY_CENTER_FONT_SIZE: i32 = 13;
/// In DIPs.
pub const TITLE_LINE_HEIGHT: i32 = 20;
/// For everything but the title.
pub const MESSAGE_FONT_SIZE: i32 = 12;
/// In DIPs.
pub const MESSAGE_LINE_HEIGHT: i32 = 18;
pub const MAX_TITLE_LINES: i32 = 2;
pub const MESSAGE_COLLAPSED_LINE_LIMIT: i32 = 2;
pub const MESSAGE_EXPANDED_LINE_LIMIT: i32 = 5;
pub const CONTEXT_MESSAGE_LINE_LIMIT: i32 = 1;
pub const MIN_PIXELS_PER_TITLE_CHARACTER: i32 = 4;
pub const MAX_LINES_FOR_MESSAGE_LABEL: i32 = 1;
pub const MAX_LINES_FOR_EXPANDED_MESSAGE_LABEL: i32 = 4;
pub const NOTIFICATION_MAXIMUM_ITEMS: usize = 5;
pub const AUTOCLOSE_SHORT_DELAY_SECONDS: i32 = 6;
pub const AUTOCLOSE_DEFAULT_DELAY_SECONDS: i32 = 8;
pub const AUTOCLOSE_HIGH_PRIORITY_DELAY_SECONDS: i32 = 25;
pub const AUTOCLOSE_CROS_HIGH_PRIORITY_DELAY_SECONDS: i32 = 1800;
/// In DIPs.
pub const BUTTON_HEIGHT: i32 = 38;
/// In DIPs.
pub const BUTTON_HORIZONTAL_PADDING: i32 = 16;
/// In DIPs.
pub const BUTTON_ICON_TOP_PADDING: i32 = 11;
/// In DIPs.
pub const BUTTON_ICON_TO_TITLE_PADDING: i32 = 16;
pub const MAX_LINES_FOR_STATUS_VIEW: i32 = 3;
pub const PROGRESS_BAR_TOP_PADDING: i32 = 16;
/// Only in the macOS build of C++.
pub const PROGRESS_BAR_THICKNESS: i32 = 5;
/// Only in the macOS build of C++.
pub const PROGRESS_BAR_CORNER_RADIUS: i32 = 3;
pub const NOTIFICATION_BORDER_THICKNESS: i32 = 1;
pub const MARGIN_BETWEEN_ITEMS_IN_LIST: i32 = 8;
/// The margin between popups on ChromeOS.
pub const MARGIN_BETWEEN_POPUPS_CHROMEOS: i32 = 8;
/// The margin between popups on the other platforms.
pub const MARGIN_BETWEEN_POPUPS_OTHER: i32 = 10;
pub const NOTIFICATION_CORNER_RADIUS: i32 = 2;
pub const NOTIFICATION_RESIZE_ANIMATION_DURATION_MS: i32 = 200;

/// `GetNotificationWidth()`: the ChromeOS width, or the other width.
pub const fn get_notification_width(chromeos: bool) -> i32 {
    if chromeos {
        CHROME_OS_NOTIFICATION_WIDTH
    } else {
        NOTIFICATION_WIDTH
    }
}

/// `GetMessageCharacterLimit()`.
pub const fn get_message_character_limit(chromeos: bool) -> i32 {
    get_notification_width(chromeos) * MESSAGE_EXPANDED_LINE_LIMIT / 3
}

/// `kMarginBetweenPopups`, which depends on the platform.
pub const fn margin_between_popups(chromeos: bool) -> i32 {
    if chromeos {
        MARGIN_BETWEEN_POPUPS_CHROMEOS
    } else {
        MARGIN_BETWEEN_POPUPS_OTHER
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_and_limits_depend_on_the_platform() {
        assert_eq!(get_notification_width(false), 360);
        assert_eq!(get_notification_width(true), 400);
        assert_eq!(get_message_character_limit(false), 600);
        assert_eq!(get_message_character_limit(true), 666);
        assert_eq!(margin_between_popups(true), 8);
        assert_eq!(margin_between_popups(false), 10);
        assert_eq!(TEXT_LEFT_PADDING, 96);
    }
}
