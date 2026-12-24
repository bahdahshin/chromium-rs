// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `bluetooth_gatt_connection_floss.{h,cc}`: the connected flag of
//! one GATT connection, and how it follows Floss events.
//!
//! The C++ class also registers itself as an observer of the adapter client
//! and the GATT client, and it derives from the `device` base class. Those
//! parts stay with the caller. The caller calls [`GattConnection::disconnect`]
//! from its own disconnect path and from its destructor, and forwards the
//! two Floss events below.

/// The state of one GATT connection to a device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GattConnection {
    /// The address this connection belongs to. Events for other addresses
    /// are ignored.
    address: String,
    /// True while the connection is active.
    connected: bool,
}

impl GattConnection {
    /// Starts a connection that is active at once, as the C++ constructor
    /// does. The C++ `DCHECK` that the address is not empty is not kept,
    /// because a check that only applies in debug builds would change the
    /// behaviour of a release build.
    pub fn new(address: &str) -> Self {
        Self {
            address: address.to_owned(),
            connected: true,
        }
    }

    /// The address of the device this connection belongs to.
    pub fn address(&self) -> &str {
        &self.address
    }

    /// `IsConnected()`.
    pub fn is_connected(&self) -> bool {
        self.connected
    }

    /// `Disconnect()`. Returns true when the connection was active, so the
    /// caller must run the base class's disconnect too. When the connection
    /// was already inactive, nothing happens and the base class is not called.
    pub fn disconnect(&mut self) -> bool {
        if !self.connected {
            return false;
        }
        self.connected = false;
        true
    }

    /// `AdapterDeviceDisconnected()`: the adapter reports that a device has
    /// disconnected. Only the device at this connection's address matters.
    pub fn adapter_device_disconnected(&mut self, address: &str) {
        if address != self.address {
            return;
        }
        self.connected = false;
    }

    /// `GattClientConnectionState()`: the GATT client reports a connection
    /// change. The status is not used by the C++ either.
    pub fn gatt_client_connection_state(&mut self, address: &str, connected: bool) {
        if address != self.address {
            return;
        }
        self.connected = connected;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_connected() {
        let conn = GattConnection::new("00:11:22:33:44:55");
        assert!(conn.is_connected());
        assert_eq!(conn.address(), "00:11:22:33:44:55");
    }

    #[test]
    fn disconnect_once_reports_base_disconnect_needed() {
        let mut conn = GattConnection::new("aa");
        assert!(conn.disconnect());
        assert!(!conn.is_connected());
        // Already inactive: nothing to do, the base class is not called.
        assert!(!conn.disconnect());
        assert!(!conn.is_connected());
    }

    #[test]
    fn adapter_disconnect_for_other_device_is_ignored() {
        let mut conn = GattConnection::new("aa");
        conn.adapter_device_disconnected("bb");
        assert!(conn.is_connected());
        conn.adapter_device_disconnected("aa");
        assert!(!conn.is_connected());
    }

    #[test]
    fn client_state_follows_only_its_own_address() {
        let mut conn = GattConnection::new("aa");
        conn.gatt_client_connection_state("bb", false);
        assert!(conn.is_connected());
        conn.gatt_client_connection_state("aa", false);
        assert!(!conn.is_connected());
        conn.gatt_client_connection_state("aa", true);
        assert!(conn.is_connected());
    }

    #[test]
    fn disconnect_after_client_drop_reports_nothing_to_do() {
        let mut conn = GattConnection::new("aa");
        conn.gatt_client_connection_state("aa", false);
        assert!(!conn.disconnect());
    }
}
