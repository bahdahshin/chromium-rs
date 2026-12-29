// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/disconnect_tethering_request_sender.h`
//! and `.cc`.

use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `DisconnectTetheringRequestSender::Observer`.
pub trait Observer {
    /// No disconnect request is being sent any more. The default does nothing, as
    /// in C++.
    fn on_pending_disconnect_requests_complete(&self) {}
}

/// Sends a `DisconnectTetheringRequest` to the formerly active host. Several
/// messages can be sent at the same time. The C++ protected member is a public
/// method here.
pub trait DisconnectTetheringRequestSender {
    /// The observers of this sender.
    fn observers(&self) -> &ObserverList<dyn Observer>;

    /// Sends a `DisconnectTetheringRequest` to the device with `device_id`.
    fn send_disconnect_request_to_device(&self, device_id: &str);

    /// Whether at least one request is still being sent.
    fn has_pending_requests(&self) -> bool;

    /// `AddObserver`.
    fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers().add(observer);
    }

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers().remove(observer);
    }

    /// `NotifyPendingDisconnectRequestsComplete`.
    fn notify_pending_disconnect_requests_complete(&self) {
        self.observers()
            .notify(|observer| observer.on_pending_disconnect_requests_complete());
    }
}
