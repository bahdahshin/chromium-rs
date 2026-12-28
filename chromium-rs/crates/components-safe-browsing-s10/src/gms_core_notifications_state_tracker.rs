// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/gms_core_notifications_state_tracker.{h,cc}`.

use chromium_base::observers::ObserverList;
use std::rc::Rc;

/// `GmsCoreNotificationsStateTracker::Observer`.
pub trait GmsCoreNotificationsStateObserver {
    /// Called when the state of the "Google Play Services" notifications of
    /// some host has changed.
    fn on_gms_core_notification_state_changed(&self);
}

/// `GmsCoreNotificationsStateTracker`. An implementer keeps an
/// [`ObserverList`] and returns it from [`GmsCoreNotificationsStateTracker::observers`].
pub trait GmsCoreNotificationsStateTracker {
    /// The list of observers, as the C++ private `observer_list_`.
    fn observers(&self) -> &ObserverList<dyn GmsCoreNotificationsStateObserver>;

    /// Returns the names of all potential Tether hosts which replied that their
    /// "Google Play Services" notifications were disabled during the most recent
    /// host scan.
    fn get_gms_core_notifications_disabled_device_names(&self) -> Vec<String>;

    /// `AddObserver`.
    fn add_observer(&self, observer: &Rc<dyn GmsCoreNotificationsStateObserver>) {
        self.observers().add(observer);
    }

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn GmsCoreNotificationsStateObserver>) {
        self.observers().remove(observer);
    }

    /// `NotifyGmsCoreNotificationStateChanged`: calls every observer, in the
    /// order they were added.
    fn notify_gms_core_notification_state_changed(&self) {
        self.observers()
            .notify(|observer| observer.on_gms_core_notification_state_changed());
    }
}
