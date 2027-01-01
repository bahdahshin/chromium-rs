// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/message_center/arc_notification_manager_base.h` and `.cc`:
//! the interface of the ARC notification manager.
//!
//! The C++ `MessageCenter` and `ArcNotificationManagerDelegate` are defined
//! outside this slice, so they are marker traits here.

use std::rc::Rc;

use components_user_manager_s1::account_id::AccountId;

/// `message_center::MessageCenter`, which is outside this slice.
pub trait MessageCenter {}

/// `ash::ArcNotificationManagerDelegate`, which is outside this slice.
pub trait ArcNotificationManagerDelegate {}

/// `ash::ArcNotificationManagerBase::Observer`.
pub trait ArcNotificationManagerBaseObserver {
    /// The notification with `notification_id` is posted or updated.
    fn on_notification_updated(&self, notification_id: &str, app_id: &str);

    /// The notification with `notification_id` is removed.
    fn on_notification_removed(&self, notification_id: &str);

    /// The manager is about to be destroyed. The observer must remove itself.
    fn on_arc_notification_manager_destroyed(&self, manager: &dyn ArcNotificationManagerBase);
}

/// `ash::ArcNotificationManagerBase`.
pub trait ArcNotificationManagerBase {
    /// Initializes the manager with `delegate`, for the profile `profile_id`.
    fn init(
        &self,
        delegate: Box<dyn ArcNotificationManagerDelegate>,
        profile_id: &AccountId,
        message_center: &dyn MessageCenter,
    );

    /// Adds an observer.
    fn add_observer(&self, observer: Rc<dyn ArcNotificationManagerBaseObserver>);

    /// Removes an observer.
    fn remove_observer(&self, observer: &Rc<dyn ArcNotificationManagerBaseObserver>);
}
