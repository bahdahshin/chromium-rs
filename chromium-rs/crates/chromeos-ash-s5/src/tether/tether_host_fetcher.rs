// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/tether_host_fetcher.h` and `.cc`.

use std::rc::Rc;

use chromeos_ash_s4::remote_device_ref::RemoteDeviceRef;
use chromium_base::observers::ObserverList;

/// `TetherHostFetcher::Observer`.
pub trait Observer {
    fn on_tether_host_updated(&self);
}

/// Fetches the RemoteDevice objects of the tether hosts that have been synced
/// through CryptAuth.
#[derive(Default)]
pub struct TetherHostFetcher {
    // The tether host. It is protected in C++, so the subclasses that fetch it set
    // it here.
    pub tether_host: Option<RemoteDeviceRef>,
    observers: ObserverList<dyn Observer>,
}

impl TetherHostFetcher {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.add(observer);
    }

    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.remove(observer);
    }

    /// Returns a copy of the tether host, or `None` if there is none.
    pub fn get_tether_host(&self) -> Option<RemoteDeviceRef> {
        self.tether_host.clone()
    }

    /// Tells every observer that the tether host has been updated.
    pub fn notify_tether_host_updated(&self) {
        self.observers
            .notify(|observer| observer.on_tether_host_updated());
    }
}
