// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/common/extensions/api/notifications/notification_style.cc`.

use ui_gfx_s1::geometry::size::Size;

// The values of `ui/message_center/public/cpp/message_center_constants.h`.
const NOTIFICATION_PREFERRED_IMAGE_WIDTH: i32 = 360;
const NOTIFICATION_PREFERRED_IMAGE_HEIGHT: i32 = 240;
const NOTIFICATION_ICON_SIZE: i32 = 80;
const NOTIFICATION_BUTTON_ICON_SIZE: i32 = 16;
const SMALL_IMAGE_SIZE: i32 = 16;

/// `NotificationBitmapSizes`: the sizes of the bitmaps of a notification.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NotificationBitmapSizes {
    pub image_size: Size,
    pub icon_size: Size,
    pub button_icon_size: Size,
    pub app_icon_mask_size: Size,
}

/// `GetNotificationBitmapSizes`: the preferred bitmap sizes of notifications.
pub fn get_notification_bitmap_sizes() -> NotificationBitmapSizes {
    NotificationBitmapSizes {
        image_size: Size::new(
            NOTIFICATION_PREFERRED_IMAGE_WIDTH,
            NOTIFICATION_PREFERRED_IMAGE_HEIGHT,
        ),
        icon_size: Size::new(NOTIFICATION_ICON_SIZE, NOTIFICATION_ICON_SIZE),
        button_icon_size: Size::new(NOTIFICATION_BUTTON_ICON_SIZE, NOTIFICATION_BUTTON_ICON_SIZE),
        app_icon_mask_size: Size::new(SMALL_IMAGE_SIZE, SMALL_IMAGE_SIZE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bitmap_sizes_match_message_center_constants() {
        let sizes = get_notification_bitmap_sizes();
        assert_eq!(sizes.image_size, Size::new(360, 240));
        assert_eq!(sizes.icon_size, Size::new(80, 80));
        assert_eq!(sizes.button_icon_size, Size::new(16, 16));
        assert_eq!(sizes.app_icon_mask_size, Size::new(16, 16));
    }

    #[test]
    fn default_sizes_are_empty() {
        let sizes = NotificationBitmapSizes::default();
        assert_eq!(sizes.image_size, Size::new(0, 0));
        assert_eq!(sizes.icon_size, Size::new(0, 0));
        assert_eq!(sizes.button_icon_size, Size::new(0, 0));
        assert_eq!(sizes.app_icon_mask_size, Size::new(0, 0));
    }
}
