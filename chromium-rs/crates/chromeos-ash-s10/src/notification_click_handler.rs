// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/notification_click_handler.h`: an
//! observer that is told when the user clicks a PhoneHub notification with an open
//! action.

use chromeos_ash_s7::notification::AppMetadata;

/// `phonehub::NotificationClickHandler`.
pub trait NotificationClickHandler {
    /// Called when the user clicks the PhoneHub notification that has an open
    /// action.
    fn handle_notification_click(&self, notification_id: i64, app_metadata: &AppMetadata);
}
