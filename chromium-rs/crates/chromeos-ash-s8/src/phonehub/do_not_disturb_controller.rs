// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/do_not_disturb_controller.h` and
//! `.cc`.

use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `DoNotDisturbController::Observer`.
pub trait Observer {
    fn on_dnd_state_changed(&self);
}

/// Provides Do Not Disturb (DND) for the connected phone. Clients can check
/// whether DND is enabled and observe changes. Setting the state is not
/// synchronous: it sends a message to the phone.
///
/// Implementations keep the observers in the list that [`Self::observers`]
/// returns. The C++ protected members are public methods here.
pub trait DoNotDisturbController {
    /// The observers of this controller.
    fn observers(&self) -> &ObserverList<dyn Observer>;

    fn is_dnd_enabled(&self) -> bool;

    /// Whether a new DND state can be set. If false, the DND feature is being
    /// disabled on the Chrome OS device.
    fn can_request_new_dnd_state(&self) -> bool;

    /// Requests a new DND state from the phone. Observers are told when it
    /// changes.
    fn request_new_do_not_disturb_state(&self, enabled: bool);

    /// Sets the internal DND state without sending a request to the phone.
    fn set_do_not_disturb_state_internal(
        &self,
        is_dnd_enabled: bool,
        can_request_new_dnd_state: bool,
    );

    /// `AddObserver`.
    fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers().add(observer);
    }

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers().remove(observer);
    }

    /// `NotifyDndStateChanged`.
    fn notify_dnd_state_changed(&self) {
        self.observers()
            .notify(|observer| observer.on_dnd_state_changed());
    }
}
