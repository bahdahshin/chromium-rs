// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/tether_controller.h` and `.cc`.
//!
//! The C++ base class has an observer list and two notify functions. Here the
//! implementation keeps the observer list, and the trait supplies the rest.

use std::fmt;
use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `TetherController::Status`. The numbers match the debug UI, so they are
/// kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    /// The device is ineligible for Instant Tethering, potentially due to the
    /// flag being disabled (on Chrome OS or on the phone) or due to an
    /// enterprise policy.
    IneligibleForFeature = 0,
    /// Instant Tethering is available for use, but currently a connection is
    /// unavailable.
    ConnectionUnavailable = 1,
    /// It is possible to connect, but no connection is active or in progress.
    ConnectionAvailable = 2,
    /// Initiating an Instant Tethering connection.
    Connecting = 3,
    /// Connected via Instant Tethering.
    Connected = 4,
    /// The phone has no reception (including no SIM).
    NoReception = 5,
}

impl fmt::Display for Status {
    /// `operator<<(std::ostream&, TetherController::Status)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Status::IneligibleForFeature => "[Ineligible for feature]",
            Status::ConnectionUnavailable => "[Connection unavailable]",
            Status::ConnectionAvailable => "[Connection available]",
            Status::Connecting => "[Connecting]",
            Status::Connected => "[Connected]",
            Status::NoReception => "[No Reception]",
        };
        f.write_str(text)
    }
}

/// `TetherController::Observer`.
pub trait Observer {
    /// Called when the status has changed. Use `get_status()` for the new
    /// status.
    fn on_tether_status_changed(&self);

    /// Called when `attempt_connection()` is called, a scan for a tether
    /// network is requested, but no tether network was found.
    fn on_attempt_connection_scan_failed(&self) {}
}

/// `ash::phonehub::TetherController`.
pub trait TetherController {
    /// The observer list that the implementation keeps.
    fn observers(&self) -> &ObserverList<dyn Observer>;

    fn get_status(&self) -> Status;

    /// Attempts to find an available Instant Tethering connection. For a
    /// connection to be available, the phone must be nearby, have reception,
    /// and have Google Play Services notifications enabled. This function is a
    /// no-op if the state is not `ConnectionUnavailable`.
    fn scan_for_available_connection(&self);

    /// Initiates an Instant Tethering connection. This function is a no-op if
    /// the state is not one of `ConnectionUnavailable` or `ConnectionAvailable`.
    fn attempt_connection(&self);

    /// Disconnects from an active Instant Tethering connection or connection
    /// attempt. This function is a no-op if the state is not one of
    /// `Connecting` or `Connected`.
    fn disconnect(&self);

    fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers().add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers().remove(observer);
    }

    /// `NotifyStatusChanged()`.
    fn notify_status_changed(&self) {
        self.observers()
            .notify(|observer| observer.on_tether_status_changed());
    }

    /// `NotifyAttemptConnectionScanFailed()`.
    fn notify_attempt_connection_scan_failed(&self) {
        self.observers()
            .notify(|observer| observer.on_attempt_connection_scan_failed());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_text_matches_the_cpp_stream_output() {
        assert_eq!(
            Status::IneligibleForFeature.to_string(),
            "[Ineligible for feature]"
        );
        assert_eq!(
            Status::ConnectionUnavailable.to_string(),
            "[Connection unavailable]"
        );
        assert_eq!(
            Status::ConnectionAvailable.to_string(),
            "[Connection available]"
        );
        assert_eq!(Status::Connecting.to_string(), "[Connecting]");
        assert_eq!(Status::Connected.to_string(), "[Connected]");
        assert_eq!(Status::NoReception.to_string(), "[No Reception]");
    }

    #[test]
    fn status_numbers_match_the_debug_ui() {
        assert_eq!(Status::IneligibleForFeature as i32, 0);
        assert_eq!(Status::ConnectionUnavailable as i32, 1);
        assert_eq!(Status::ConnectionAvailable as i32, 2);
        assert_eq!(Status::Connecting as i32, 3);
        assert_eq!(Status::Connected as i32, 4);
        assert_eq!(Status::NoReception as i32, 5);
    }
}
