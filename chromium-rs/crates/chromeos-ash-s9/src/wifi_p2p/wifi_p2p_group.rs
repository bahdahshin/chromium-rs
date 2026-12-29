// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/wifi_p2p/wifi_p2p_group.h` and `.cc`.

/// Metadata of a Wi-Fi P2P group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WifiP2PGroup {
    shill_id: i32,
    frequency: u32,
    network_id: i32,
    ipv4_address: String,
    ssid: String,
    passphrase: String,
    is_owner: bool,
}

impl WifiP2PGroup {
    pub fn new(
        shill_id: i32,
        frequency: u32,
        network_id: i32,
        ipv4_address: &str,
        ssid: &str,
        passphrase: &str,
        is_owner: bool,
    ) -> Self {
        WifiP2PGroup {
            shill_id,
            frequency,
            network_id,
            ipv4_address: ipv4_address.to_string(),
            ssid: ssid.to_string(),
            passphrase: passphrase.to_string(),
            is_owner,
        }
    }

    /// The unique ID of the Wi-Fi P2P group, from Shill.
    pub fn shill_id(&self) -> i32 {
        self.shill_id
    }

    /// The operating frequency of the Wi-Fi P2P group network.
    pub fn frequency(&self) -> u32 {
        self.frequency
    }

    /// The unique ID of the network in Patchpanel.
    pub fn network_id(&self) -> i32 {
        self.network_id
    }

    /// The IPv4 address of the Wi-Fi P2P group.
    pub fn ipv4_address(&self) -> &str {
        &self.ipv4_address
    }

    /// The SSID of the Wi-Fi P2P group.
    pub fn ssid(&self) -> &str {
        &self.ssid
    }

    /// The passphrase of the Wi-Fi P2P group.
    pub fn passphrase(&self) -> &str {
        &self.passphrase
    }

    /// Whether the device is the group owner of the group.
    pub fn is_owner(&self) -> bool {
        self.is_owner
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_accessors() {
        let group = WifiP2PGroup::new(7, 2412, 3, "192.168.49.1", "DIRECT-ab", "secret", true);
        assert_eq!(7, group.shill_id());
        assert_eq!(2412, group.frequency());
        assert_eq!(3, group.network_id());
        assert_eq!("192.168.49.1", group.ipv4_address());
        assert_eq!("DIRECT-ab", group.ssid());
        assert_eq!("secret", group.passphrase());
        assert!(group.is_owner());
        assert_eq!(group.clone(), group);
    }
}
