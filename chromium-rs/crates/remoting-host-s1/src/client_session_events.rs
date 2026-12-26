// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Events of a client session. Ports `remoting/host/client_session_events.h`.

use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::remoting::host::mojom::chromoting_host_services::ChromotingSessionServices;
use chromium_mojom::remoting::host::mojom::remote_security_key::SecurityKeyForwarder;

/// `ClientSessionEvents`.
pub trait ClientSessionEvents {
    /// Called when the desktop session agent is attached. Only platforms with
    /// a multi-process architecture call it.
    fn on_desktop_attached(&mut self);

    /// Called when the desktop session agent is detached from the previous
    /// desktop session. Only platforms with a multi-process architecture call it.
    fn on_desktop_detached(&mut self);

    /// Called when a security key connection is established. It passes the
    /// `SecurityKeyForwarder` receiver.
    fn on_security_key_connection(&mut self, receiver: PendingReceiver<dyn SecurityKeyForwarder>);

    /// Called when a `ChromotingSessionServices` client connects. It passes the
    /// receiver.
    fn on_session_services_client_connected(
        &mut self,
        receiver: PendingReceiver<dyn ChromotingSessionServices>,
    );
}
