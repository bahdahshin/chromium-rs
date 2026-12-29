// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/screen_lock_manager.h` and `.cc`.

use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// Status of the screen lock. The numbers are stored in prefs, so they are never
/// changed or reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LockStatus {
    /// Not yet synced from the phone.
    Unknown = 0,
    /// Screen lock is not enabled.
    LockedOff = 1,
    /// Screen lock is enabled.
    LockedOn = 2,
}

/// `ScreenLockManager::Observer`.
pub trait Observer {
    /// The lock changed. Use [`ScreenLockManager::get_lock_status`] for the new
    /// status.
    fn on_screen_lock_changed(&self);
}

/// Tracks whether the user has enabled screen lock on the phone. The C++ private
/// members are public methods here.
pub trait ScreenLockManager {
    /// The observers of this manager.
    fn observers(&self) -> &ObserverList<dyn Observer>;

    fn get_lock_status(&self) -> LockStatus;

    /// Sets the status without notifying the phone.
    fn set_lock_status_internal(&self, lock_status: LockStatus);

    /// `AddObserver`.
    fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers().add(observer);
    }

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers().remove(observer);
    }

    /// `NotifyScreenLockChanged`.
    fn notify_screen_lock_changed(&self) {
        self.observers()
            .notify(|observer| observer.on_screen_lock_changed());
    }
}
