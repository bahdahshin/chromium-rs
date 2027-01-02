// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/arc/message_center/arc_notification_item.h`.
//!
//! This file has only the interface, so it is the trait [`ArcNotificationItem`]
//! and its observer trait. The `arc::mojom` notification enums it uses are from
//! `chromeos/ash/experiences/arc/mojom/notifications.mojom`, whose Rust bindings
//! are not in `chromium-mojom`. The data of a notification is the associated
//! type `NotificationData`, the `arc::mojom::ArcNotificationData` of the C++ code.
//!
//! The methods take `&self`, as the C++ object is shared through pointers and
//! its implementation keeps its state in cells.

use std::rc::Rc;

use ui_gfx_s1::image_skia::ImageSkia;
use ui_gfx_s2::geometry::rect::Rect;

/// `arc::mojom::ArcNotificationShownContents`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ArcNotificationShownContents {
    /// The normal notification contents are shown.
    ContentsShown = 0,
    /// The notification settings view is shown.
    SettingsShown = 1,
    /// The notification snooze settings view is shown.
    SnoozeShown = 2,
}

/// `arc::mojom::ArcNotificationType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ArcNotificationType {
    Simple = 0,
    DeprecatedImage = 1,
    DeprecatedProgress = 2,
    DeprecatedList = 3,
    Bundled = 4,
}

/// `arc::mojom::ArcNotificationExpandState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ArcNotificationExpandState {
    FixedSize = 0,
    Collapsed = 1,
    Expanded = 2,
}

/// `ArcNotificationItem::Observer`. The methods with a default body are those
/// the C++ class gives one.
pub trait ArcNotificationItemObserver {
    /// Invoked when the item is being destroyed.
    fn on_item_destroying(&self);

    /// Invoked when the type of the shown content is changed.
    fn on_item_content_changed(&self, _content: ArcNotificationShownContents) {}

    /// Invoked when the remote input textbox on the notification is activated or
    /// deactivated.
    fn on_remote_input_activation_changed(&self, _activated: bool) {}
}

/// `ash::ArcNotificationItem`: a notification that comes from Android.
pub trait ArcNotificationItem {
    /// `arc::mojom::ArcNotificationData`: the data of a notification.
    type NotificationData;

    /// Called when the notification is closed on the Android side. Called from
    /// `ArcNotificationManager`.
    fn on_closed_from_android(&self);

    /// Called when the notification is updated on the Android side. Called from
    /// `ArcNotificationManager`.
    fn on_updated_from_android(&self, data: Self::NotificationData, app_id: &str);

    /// Called when the notification is closed on the Chrome side. Called from
    /// `ArcNotificationDelegate`.
    fn close(&self, by_user: bool);

    /// Called when the notification is clicked by the user. Called from
    /// `ArcNotificationDelegate`.
    fn click(&self);

    /// Called when the notification button is clicked by the user. Called from
    /// `ArcNotificationDelegate`.
    fn click_button(&self, button_index: i32, input: &str);

    /// Called when the user wants to open an intrinsic setting of the
    /// notification. Called from `ArcNotificationDelegate`.
    fn open_settings(&self);

    /// Called when the user clicks the "turn off notifications" button in the
    /// inline settings view on the Chrome side, in Chrome rendered ARC
    /// notifications. Pops up the app notification settings page, which allows
    /// users to disable app notifications. Called from `ArcNotificationDelegate`.
    fn disable_notification(&self);

    /// Called when the user wants to open an intrinsic snooze setting of the
    /// notification. Called from `ArcNotificationDelegate`.
    fn open_snooze(&self);

    /// Called when the user wants to toggle the expansion of the notification.
    /// Called from `ArcNotificationView`.
    fn toggle_expansion(&self);

    /// Called when the user wants to set the expand state of the notification.
    /// Called from `ArcNotificationDelegate`.
    fn set_expand_state(&self, expanded: bool);

    /// Called when the notification is activated, that is, when it starts
    /// accepting input for an inline reply. Called from
    /// `ArcNotificationContentView`.
    fn on_window_activated(&self, activated: bool);

    /// Called from `ArcNotificationManager` when the remote input textbox on the
    /// notification is activated or deactivated.
    fn on_remote_input_activation_changed(&self, activate: bool);

    /// Adds an observer.
    fn add_observer(&self, observer: Rc<dyn ArcNotificationItemObserver>);

    /// Removes an observer.
    fn remove_observer(&self, observer: &Rc<dyn ArcNotificationItemObserver>);

    /// Increments the window reference count. A `CreateNotificationWindow` request
    /// is sent when it goes from zero to one.
    fn increment_window_ref_count(&self);

    /// Decrements the window reference count. A `CloseNotificationWindow` request
    /// is sent when it goes from one to zero.
    fn decrement_window_ref_count(&self);

    /// Returns the current snapshot.
    fn get_snapshot(&self) -> &ImageSkia;

    /// Returns the notification type.
    fn get_notification_type(&self) -> ArcNotificationType;

    /// Returns the current expand state.
    fn get_expand_state(&self) -> ArcNotificationExpandState;

    /// Returns true if the user has expanded or collapsed the notification.
    fn is_manually_expanded_or_collapsed(&self) -> bool;

    /// Cancels the long press operation on the Android side.
    fn cancel_press(&self);

    /// Returns the rect for which Android wants to handle all swipe events. It is
    /// the empty rectangle by default.
    fn get_swipe_input_rect(&self) -> Rect;

    /// Returns the notification key passed from the Android side.
    fn get_notification_key(&self) -> &str;

    /// Returns the notification ID used in the Chrome message center.
    fn get_notification_id(&self) -> &str;
}
