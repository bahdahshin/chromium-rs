// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/arc/message_center/arc_notification_surface.h`.
//!
//! The header is an interface. The window and native host types belong to the
//! views and aura layers, which no crate has, so they are associated types.

use ui_gfx_s1::geometry::size::Size;

/// The surface of an Android notification.
pub trait ArcNotificationSurface {
    /// `aura::Window`.
    type Window;
    /// `views::NativeViewHost`.
    type NativeViewHost;

    /// Returns the content size of the notification surface.
    fn get_size(&self) -> Size;

    /// Returns the window of the notification surface.
    fn get_window(&self) -> Option<&Self::Window>;

    /// Returns the window of the inner surface.
    fn get_content_window(&self) -> Option<&Self::Window>;

    /// Returns the notification key which is associated with the Android notification.
    fn get_notification_key(&self) -> &str;

    /// Attaches the surface window to the native host.
    fn attach(&mut self, native_view_host: &Self::NativeViewHost);

    /// Detaches the surface window from the native host. A surface window must
    /// be attached before this is called.
    fn detach(&mut self);

    /// True if the surface window is attached to the native host.
    fn is_attached(&self) -> bool;

    /// Returns the native host which the surface window attaches to, or `None`.
    fn get_attached_host(&self) -> Option<&Self::NativeViewHost>;

    /// Focuses the surface window manually.
    fn focus_surface_window(&mut self);

    /// Sets the accessibility tree id of this surface.
    fn set_ax_tree_id(&mut self, ax_tree_id: ui_accessibility_s1::ax_tree_id::AXTreeID);

    /// Returns the accessibility tree id of this surface.
    fn get_ax_tree_id(&self) -> ui_accessibility_s1::ax_tree_id::AXTreeID;
}
