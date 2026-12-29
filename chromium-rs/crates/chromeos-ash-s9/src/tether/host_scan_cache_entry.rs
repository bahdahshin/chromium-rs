// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/host_scan_cache_entry.h` and `.cc`.

/// A tether host that a scan found. The fields are the C++ `const` members.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostScanCacheEntry {
    pub tether_network_guid: String,
    pub device_name: String,
    pub carrier: String,
    pub battery_percentage: i32,
    pub signal_strength: i32,
    pub setup_required: bool,
}

/// `HostScanCacheEntry::Builder`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Builder {
    tether_network_guid: String,
    device_name: String,
    carrier: String,
    battery_percentage: i32,
    signal_strength: i32,
    setup_required: bool,
}

impl Default for Builder {
    fn default() -> Self {
        Builder {
            tether_network_guid: String::new(),
            device_name: String::new(),
            carrier: String::new(),
            battery_percentage: 100,
            signal_strength: 100,
            setup_required: false,
        }
    }
}

impl Builder {
    pub fn new() -> Self {
        Self::default()
    }

    /// `Build()`. The C++ checks that the GUID is not empty with a DCHECK.
    pub fn build(&self) -> HostScanCacheEntry {
        debug_assert!(!self.tether_network_guid.is_empty());
        HostScanCacheEntry {
            tether_network_guid: self.tether_network_guid.clone(),
            device_name: self.device_name.clone(),
            carrier: self.carrier.clone(),
            battery_percentage: self.battery_percentage,
            signal_strength: self.signal_strength,
            setup_required: self.setup_required,
        }
    }

    pub fn set_tether_network_guid(mut self, guid: &str) -> Self {
        self.tether_network_guid = guid.to_string();
        self
    }

    pub fn set_device_name(mut self, name: &str) -> Self {
        self.device_name = name.to_string();
        self
    }

    pub fn set_carrier(mut self, carrier: &str) -> Self {
        self.carrier = carrier.to_string();
        self
    }

    pub fn set_battery_percentage(mut self, percentage: i32) -> Self {
        self.battery_percentage = percentage;
        self
    }

    pub fn set_signal_strength(mut self, strength: i32) -> Self {
        self.signal_strength = strength;
        self
    }

    pub fn set_setup_required(mut self, required: bool) -> Self {
        self.setup_required = required;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_builder_defaults_and_setters() {
        let entry = Builder::new()
            .set_tether_network_guid("guid")
            .set_device_name("name")
            .set_carrier("carrier")
            .set_battery_percentage(42)
            .set_signal_strength(7)
            .set_setup_required(true)
            .build();
        assert_eq!(
            entry,
            HostScanCacheEntry {
                tether_network_guid: "guid".to_string(),
                device_name: "name".to_string(),
                carrier: "carrier".to_string(),
                battery_percentage: 42,
                signal_strength: 7,
                setup_required: true,
            }
        );
        let defaults = Builder::new().set_tether_network_guid("g").build();
        assert_eq!(
            (
                defaults.battery_percentage,
                defaults.signal_strength,
                defaults.setup_required
            ),
            (100, 100, false)
        );
    }
}
