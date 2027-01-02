// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/media/router/discovery/discovery_network_info.h`
//! and `.cc`.

/// A single network interface that can be used for local discovery.
/// `media_router::DiscoveryNetworkInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscoveryNetworkInfo {
    /// The name of the network interface, for example `eth0` or `wlan0`.
    pub name: String,
    /// Some form of identifier for the network to which this interface is
    /// connected. For WiFi the associated SSID identifies the connected
    /// network. For Ethernet the MAC address of the interface identifies it.
    pub network_id: String,
}

impl DiscoveryNetworkInfo {
    /// `DiscoveryNetworkInfo(const std::string& name, const std::string&
    /// network_id)`.
    pub fn new(name: &str, network_id: &str) -> Self {
        Self {
            name: name.to_owned(),
            network_id: network_id.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_empty() {
        let info = DiscoveryNetworkInfo::default();
        assert_eq!(info.name, "");
        assert_eq!(info.network_id, "");
    }

    #[test]
    fn constructor_sets_both_fields() {
        let info = DiscoveryNetworkInfo::new("wlan0", "HomeWifi");
        assert_eq!(info.name, "wlan0");
        assert_eq!(info.network_id, "HomeWifi");
    }

    #[test]
    fn equality_compares_both_fields() {
        let a = DiscoveryNetworkInfo::new("eth0", "00:11:22:33:44:55");
        let b = a.clone();
        assert_eq!(a, b);
        assert_ne!(a, DiscoveryNetworkInfo::new("eth1", "00:11:22:33:44:55"));
        assert_ne!(a, DiscoveryNetworkInfo::new("eth0", "66:77:88:99:aa:bb"));
    }
}
