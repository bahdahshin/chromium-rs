// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/network_connection_observer.h` and
//! `.cc`.

/// `ash::ConnectToNetworkRequestVerdict`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectToNetworkRequestVerdict {
    /// Don't veto the connection attempt.
    Proceed = 0,
    /// A scan must finish for enterprise policy enforcement before a connection
    /// may be allowed.
    VetoWaitingForScan,
}

/// `ash::NetworkConnectionObserver`. The default methods do what the C++ ones
/// do: no veto, and nothing else.
pub trait NetworkConnectionObserver {
    /// Called when a connection to network `service_path` is requested by
    /// calling `NetworkConnectionHandler::ConnectToNetwork`.
    /// A `NetworkConnectionObserver` can veto the connection request (i.e. make
    /// it fail) through its return value.
    fn connect_to_network_requested(&self, service_path: &str) -> ConnectToNetworkRequestVerdict {
        let _ = service_path;
        ConnectToNetworkRequestVerdict::Proceed
    }

    /// Called when a connection request succeeds.
    /// Note that this is only called for requests that went through
    /// `NetworkConnectionHandler`, so it will not be called e.g. if shill
    /// auto-connects to a network. Use
    /// `NetworkStateHandlerObserver::NetworkConnectionStateChanged` to observe all
    /// network connection events.
    fn connect_succeeded(&self, service_path: &str) {
        let _ = service_path;
    }

    /// Called when a connection request fails. Valid error names are defined in
    /// `NetworkConnectionHandler`.
    /// Note that this is only called for requests that went through
    /// `NetworkConnectionHandler`, so it will not be called e.g. if shill
    /// attempts to auto-connect to a network. Use
    /// `NetworkStateHandlerObserver::NetworkConnectionStateChanged` to observe all
    /// network connection events.
    fn connect_failed(&self, service_path: &str, error_name: &str) {
        let _ = (service_path, error_name);
    }

    /// Called when a disconnect to network `service_path` is requested by
    /// calling `NetworkConnectionHandler::DisconnectNetwork`. Success or failure
    /// for disconnect is not tracked here, observe `NetworkStateHandler` for state
    /// changes instead.
    fn disconnect_requested(&self, service_path: &str) {
        let _ = service_path;
    }
}
