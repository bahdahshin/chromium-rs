// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/chromoting_host_services_provider.h`.

use chromium_mojom::remoting::host::mojom::chromoting_host_services::ChromotingSessionServices;

/// Interface that provides the `ChromotingHostServices` APIs.
pub trait ChromotingHostServicesProvider {
    /// Gets the session services. Returns `None` if the interface cannot be
    /// provided at the moment.
    ///
    /// Always check for `None` before using the result, since `None` is
    /// returned when the connection could not be established. When the session
    /// is not remoted, a usable interface is still returned, but all outgoing
    /// calls are silently dropped, and pending receivers, remotes and message
    /// pipes that were sent are closed. In that case the disconnect handler,
    /// if one is set, runs soon after this function is called.
    fn get_session_services(&self) -> Option<&dyn ChromotingSessionServices>;

    /// Sets a disconnect handler, which runs when the receiver of the session
    /// services disconnects, or when the IPC channel disconnects.
    fn set_disconnect_handler(&mut self, disconnect_handler: Box<dyn FnOnce()>);
}
