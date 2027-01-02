// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash::ShelfItem`: one item of the shelf.

use ash_public_s1::shelf_types::{AppStatus, ShelfId, ShelfItemStatus, ShelfItemType};
use third_party_api::skia::{color_set_argb, Color};
use ui_gfx_s1::image_skia::ImageSkia;

/// `SK_ColorWHITE`.
const SK_COLOR_WHITE: Color = color_set_argb(0xFF, 0xFF, 0xFF, 0xFF);

/// `ash::ShelfItem`. The C++ `ShelfID` is `ShelfId` here.
#[derive(Clone)]
pub struct ShelfItem {
    /// The type of the item.
    pub item_type: ShelfItemType,
    /// Image to display in the shelf.
    pub image: ImageSkia,
    /// Whether the image for this shelf item is a placeholder image.
    pub has_placeholder_icon: bool,
    /// If set, an image to be displayed as a badge on the main shelf image.
    pub badge_image: ImageSkia,
    /// Running status.
    pub status: ShelfItemStatus,
    /// The application id and launch id for this shelf item.
    pub id: ShelfId,
    /// The title to display for tooltips, etc.
    pub title: Vec<u16>,
    /// Text to be announced by the screenreader. If this is not explicitly
    /// set, the default value is `title`.
    pub accessible_name: Vec<u16>,
    /// The package id of the application that the item is associated with.
    pub package_id: String,
    /// The colour of the notification badge.
    pub notification_badge_color: Color,
    /// App status.
    pub app_status: AppStatus,
    /// Applicable only for promise app items. The percentage progress of an app
    /// installation, or -1.
    pub progress: f32,
    /// Whether the item is associated with a window in the currently active
    /// desk. This is valid only when the per-desk shelf feature is enabled,
    /// and is always true otherwise.
    pub is_on_active_desk: bool,
    /// Whether the tooltip is shown on hover; generally true.
    pub shows_tooltip: bool,
    /// Whether the item is pinned by a policy preference. If so, the pin state
    /// can not be changed by the user.
    pub pinned_by_policy: bool,
    /// Whether the pin state is forced by the app type. The pin state can not be
    /// changed by the user when this is set.
    pub pin_state_forced_by_type: bool,
    /// Whether the item has a notification.
    pub has_notification: bool,
    /// Whether the item represents a promise app: an app that is pending or
    /// being installed.
    pub is_promise_app: bool,
}

/// `ash::ShelfItems`.
pub type ShelfItems = Vec<ShelfItem>;

impl ShelfItem {
    /// `IsPinStateForced()`: true when the pin state is forced, by the policy
    /// or by the app type, and can not be changed.
    pub fn is_pin_state_forced(&self) -> bool {
        self.pinned_by_policy || self.pin_state_forced_by_type
    }
}

impl Default for ShelfItem {
    /// `ShelfItem()`: the default member values of the C++ struct.
    fn default() -> Self {
        Self {
            item_type: ShelfItemType::Undefined,
            image: ImageSkia::default(),
            has_placeholder_icon: false,
            badge_image: ImageSkia::default(),
            status: ShelfItemStatus::Closed,
            id: ShelfId::default(),
            title: Vec::new(),
            accessible_name: Vec::new(),
            package_id: String::new(),
            notification_badge_color: SK_COLOR_WHITE,
            app_status: AppStatus::Ready,
            progress: -1.0,
            is_on_active_desk: true,
            shows_tooltip: true,
            pinned_by_policy: false,
            pin_state_forced_by_type: false,
            has_notification: false,
            is_promise_app: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pin_state_is_forced_by_policy_or_by_type() {
        let mut item = ShelfItem::default();
        assert!(!item.is_pin_state_forced());
        item.pinned_by_policy = true;
        assert!(item.is_pin_state_forced());
        item.pinned_by_policy = false;
        item.pin_state_forced_by_type = true;
        assert!(item.is_pin_state_forced());
    }

    #[test]
    fn defaults_match_the_c_struct() {
        let item = ShelfItem::default();
        assert_eq!(item.item_type, ShelfItemType::Undefined);
        assert_eq!(item.status, ShelfItemStatus::Closed);
        assert_eq!(item.app_status, AppStatus::Ready);
        assert_eq!(item.progress, -1.0);
        assert!(item.is_on_active_desk);
        assert!(item.shows_tooltip);
    }
}
