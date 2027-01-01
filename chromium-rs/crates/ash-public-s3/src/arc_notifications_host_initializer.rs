// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/message_center/arc_notifications_host_initializer.h` and `.cc`.

use std::rc::Rc;

use crate::stand_ins::ArcNotificationManagerBase;

/// Observes the initialization of the ARC notification manager.
pub trait ArcNotificationsHostInitializerObserver {
    /// Called when the ARC notification manager is initialized.
    fn on_arc_notification_manager_initialized(
        &self,
        arc_notification_manager: &dyn ArcNotificationManagerBase,
    );
}

/// Sets up the ARC notifications host.
pub trait ArcNotificationsHostInitializer {
    /// Stores the ARC notification manager, which the initializer owns.
    fn set_arc_notification_manager(
        &self,
        arc_notification_manager: Box<dyn ArcNotificationManagerBase>,
    );

    /// The ARC notification manager, or `None` when there is none yet.
    fn get_arc_notification_manager(&self) -> Option<&dyn ArcNotificationManagerBase>;

    fn add_observer(&self, observer: &Rc<dyn ArcNotificationsHostInitializerObserver>);

    fn remove_observer(&self, observer: &Rc<dyn ArcNotificationsHostInitializerObserver>);
}

interface_singleton!(ArcNotificationsHostInitializer, INSTANCE, debug_assert);
