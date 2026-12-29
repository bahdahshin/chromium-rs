// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/device_id_tether_network_guid_map.h`
//! and `.cc`.

/// Keeps a mapping between a device id and the tether network GUID for tethering
/// to that device.
///
/// This is a stub in the C++ as well: it returns the same value for both the device
/// id and the GUID. The C++ methods are virtual, but a Rust struct cannot be
/// overridden, so the trait is not made here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceIdTetherNetworkGuidMap;

impl DeviceIdTetherNetworkGuidMap {
    pub fn new() -> Self {
        Self
    }

    /// Returns the device id for a given tether network GUID.
    pub fn get_device_id_for_tether_network_guid(&self, tether_network_guid: &str) -> String {
        // The C++ stub returns its argument unchanged until a real mapping exists.
        tether_network_guid.to_owned()
    }

    /// Returns the tether network GUID for a given device id.
    pub fn get_tether_network_guid_for_device_id(&self, device_id: &str) -> String {
        // The C++ stub returns its argument unchanged until a real mapping exists.
        device_id.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_returns_the_same_value() {
        let map = DeviceIdTetherNetworkGuidMap::new();
        assert_eq!("guid", map.get_device_id_for_tether_network_guid("guid"));
        assert_eq!("id", map.get_tether_network_guid_for_device_id("id"));
    }
}
