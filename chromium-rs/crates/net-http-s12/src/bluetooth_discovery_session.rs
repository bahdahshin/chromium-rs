// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/discovery_session.h` and
//! `device/bluetooth/discovery_session.cc`: the Mojo `DiscoverySession` of the
//! bluetooth adapter. It answers requests about a platform discovery session.

use device_bluetooth_s6::bluetooth_discovery_session::BluetoothDiscoverySession;

use chromium_mojom::device::bluetooth::public::mojom::adapter::DiscoverySession as DiscoverySessionMojom;

/// `bluetooth::DiscoverySession`: the discovery session of one client. The
/// platform session is stopped when the platform value is dropped.
pub struct DiscoverySession {
    discovery_session: BluetoothDiscoverySession,
}

impl DiscoverySession {
    /// Takes ownership of `session`.
    pub fn new(session: BluetoothDiscoverySession) -> Self {
        Self {
            discovery_session: session,
        }
    }
}

impl DiscoverySessionMojom for DiscoverySession {
    /// `IsActive`: replies with whether the platform session is active.
    fn is_active(&self, callback: Box<dyn FnOnce(bool)>) {
        callback(self.discovery_session.is_active());
    }

    /// `Stop`: stops the platform session, and replies with success.
    fn stop(&self, callback: Box<dyn FnOnce(bool)>) {
        self.discovery_session
            .stop(Box::new(|| {}), Box::new(|| {}));
        callback(true);
    }
}
