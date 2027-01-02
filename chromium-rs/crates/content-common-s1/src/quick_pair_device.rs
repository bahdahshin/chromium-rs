// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/quick_pair/common/device.h` and `.cc`.
//!
//! The C++ `Device` is reference counted (`scoped_refptr<Device>`). Here the
//! owner holds it in an `Rc`, and the setters take `&mut self`.

use crate::quick_pair_protocol::Protocol;
use std::fmt;

/// `DeviceFastPairVersion`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceFastPairVersion {
    V1,
    HigherThanV1,
}

/// `ash::quick_pair::Device`: a device as seen by the higher level components.
///
/// Lower level components use `protocol`, `metadata_id`, `ble_address` and
/// `account_key` to fetch objects that hold more information.
#[derive(Debug, PartialEq, Eq)]
pub struct Device {
    /// An identifier which components can use to fetch more metadata. Its
    /// meaning depends on `protocol`. For Fast Pair it is the model ID.
    metadata_id: String,
    /// Bluetooth LE address of the device.
    ble_address: String,
    /// The Quick Pair protocol implementation that this device belongs to.
    protocol: Protocol,
    /// Bluetooth classic address of the device.
    classic_address: Option<String>,
    /// Display name. This is `None` when the device is found from a
    /// discoverable advertisement, because the initial pair notification shows
    /// the OEM default name from the device metadata.
    display_name: Option<String>,
    /// Fast Pair version number.
    version: Option<DeviceFastPairVersion>,
    /// Account key saved for eligible devices (V2 or higher), used to detect
    /// subsequent pairing scenarios.
    account_key: Option<Vec<u8>>,
    /// Flags received during a Key-based Pairing Extended Response.
    key_based_pairing_flags: Option<u8>,
}

impl Device {
    pub fn new(metadata_id: &str, ble_address: &str, protocol: Protocol) -> Self {
        Self {
            metadata_id: metadata_id.to_owned(),
            ble_address: ble_address.to_owned(),
            protocol,
            classic_address: None,
            display_name: None,
            version: None,
            account_key: None,
            key_based_pairing_flags: None,
        }
    }

    pub fn classic_address(&self) -> Option<&str> {
        self.classic_address.as_deref()
    }

    pub fn set_classic_address(&mut self, address: Option<String>) {
        self.classic_address = address;
    }

    pub fn display_name(&self) -> Option<&str> {
        self.display_name.as_deref()
    }

    pub fn set_display_name(&mut self, display_name: Option<String>) {
        self.display_name = display_name;
    }

    pub fn version(&self) -> Option<DeviceFastPairVersion> {
        self.version
    }

    pub fn set_version(&mut self, version: Option<DeviceFastPairVersion>) {
        self.version = version;
    }

    pub fn account_key(&self) -> Option<&[u8]> {
        self.account_key.as_deref()
    }

    pub fn set_account_key(&mut self, account_key: &[u8]) {
        self.account_key = Some(account_key.to_vec());
    }

    pub fn key_based_pairing_flags(&self) -> Option<u8> {
        self.key_based_pairing_flags
    }

    pub fn set_key_based_pairing_flags(&mut self, key_based_pairing_flags: u8) {
        self.key_based_pairing_flags = Some(key_based_pairing_flags);
    }

    pub fn metadata_id(&self) -> &str {
        &self.metadata_id
    }

    pub fn ble_address(&self) -> &str {
        &self.ble_address
    }

    pub fn protocol(&self) -> Protocol {
        self.protocol
    }

    /// The log text of `operator<<(std::ostream&, const Device&)`.
    ///
    /// The C++ writes the BLE address, classic address and display name only
    /// when verbose logging is on (`VLOG_IS_ON(1)`), because they are personal
    /// data. `verbose` gives that choice here. A `null` value is written as the
    /// text `null`.
    pub fn describe(&self, verbose: bool) -> String {
        let mut text = format!("[Device: metadata_id={}", self.metadata_id);
        if verbose {
            text.push_str(&format!(
                ", ble_address={}, classic_address={}, display_name={}",
                self.ble_address,
                self.classic_address.as_deref().unwrap_or("null"),
                self.display_name.as_deref().unwrap_or("null"),
            ));
        }
        text.push_str(&format!(", protocol={}]", self.protocol));
        text
    }
}

/// `operator<<(std::ostream&, const Device&)` without verbose logging.
impl fmt::Display for Device {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.describe(false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device() -> Device {
        Device::new("metadata_id", "ble_address", Protocol::FastPairInitial)
    }

    #[test]
    fn get_and_set_account_key() {
        let mut device = device();
        let data = [0u8];
        device.set_account_key(&data);
        assert_eq!(device.account_key(), Some(&data[..]));

        // Test that overriding works.
        let more_data = [1u8];
        device.set_account_key(&more_data);
        assert_eq!(device.account_key(), Some(&more_data[..]));
    }

    #[test]
    fn get_and_set_name() {
        let mut device = device();
        // Test that name returns null before any sets.
        assert!(device.display_name().is_none());

        // Test that name returns the set value.
        device.set_display_name(Some("test_name".to_owned()));
        assert_eq!(device.display_name(), Some("test_name"));

        // Test that overriding works.
        device.set_display_name(Some("new_test_name".to_owned()));
        assert_eq!(device.display_name(), Some("new_test_name"));
    }
}
