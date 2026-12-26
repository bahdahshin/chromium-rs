// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/user_action_recorder.h`.

/// Records actions that a user takes through Phone Hub.
///
/// The C++ methods are not const. Here they take `&self`, so that one recorder
/// can be shared by several owners. A recorder that keeps state uses `Cell` or
/// `RefCell`.
pub trait UserActionRecorder {
    /// The Phone Hub UI was opened.
    fn record_ui_opened(&self);

    /// An Instant Tethering connection was attempted from the Phone Hub UI.
    fn record_tether_connection_attempt(&self);

    /// A change of the Do Not Disturb status was attempted from the Phone Hub UI.
    fn record_dnd_attempt(&self);

    /// Ringing of the phone through Find My Device was attempted from the UI.
    fn record_find_my_device_attempt(&self);

    /// The user opened a browser tab that is synced by task continuation.
    fn record_browser_tab_opened(&self);

    /// An attempt to dismiss a notification from Phone Hub was made.
    fn record_notification_dismiss_attempt(&self);

    /// An attempt to reply to a notification from Phone Hub was made.
    fn record_notification_reply_attempt(&self);

    /// An attempt to download a camera roll item was made.
    fn record_camera_roll_download_attempt(&self);

    /// The app stream launcher was opened.
    fn record_app_stream_launcher_opened(&self);
}
