// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/find_my_device_controller.h` and
//! `.cc`.

use std::fmt;
use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `FindMyDeviceController::Observer`.
pub trait Observer {
    fn on_phone_ringing_state_changed(&self);
}

/// `FindMyDeviceController::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Ringing is not available while the phone's DND mode is on.
    RingingNotAvailable = 0,
    /// The connected phone is not ringing.
    RingingOff = 1,
    /// The connected phone is ringing.
    RingingOn = 2,
}

/// Rings the connected phone with the Find My Device feature. Use the observers
/// to learn when the state changes. The C++ protected members are public methods
/// here.
pub trait FindMyDeviceController {
    /// The observers of this controller.
    fn observers(&self) -> &ObserverList<dyn Observer>;

    /// Requests that the phone starts or stops ringing.
    fn request_new_phone_ringing_state(&self, ringing: bool);

    /// The ringing state of the phone that Find My Device sets. It is not true
    /// when the phone rings for another reason, such as a call.
    fn get_phone_ringing_status(&self) -> Status;

    /// Sets the ringing state without sending a request to the phone.
    fn set_phone_ringing_status_internal(&self, status: Status);

    /// `AddObserver`.
    fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers().add(observer);
    }

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers().remove(observer);
    }

    /// `NotifyPhoneRingingStateChanged`.
    fn notify_phone_ringing_state_changed(&self) {
        self.observers()
            .notify(|observer| observer.on_phone_ringing_state_changed());
    }
}

/// `operator<<(std::ostream&, FindMyDeviceController::Status)`.
impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::RingingOff => "[Ringing Off]",
            Self::RingingOn => "[Ringing On]",
            Self::RingingNotAvailable => "[Ringing Not Available]",
        })
    }
}
