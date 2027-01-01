// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/bluetooth_config/public/cpp/cros_bluetooth_config_util.{h,cc}`.

use chromium_mojom::chromeos::ash::services::bluetooth_config::public::mojom::cros_bluetooth_config::{
    BluetoothSystemState, PairedBluetoothDeviceProperties,
};

/// Returns true if Bluetooth is enabled or in the process of being enabled.
pub fn is_bluetooth_enabled_or_enabling(system_state: BluetoothSystemState) -> bool {
    system_state == BluetoothSystemState::kEnabled
        || system_state == BluetoothSystemState::kEnabling
}

/// Returns true if Bluetooth is enabled.
pub fn is_bluetooth_enabled(system_state: BluetoothSystemState) -> bool {
    system_state == BluetoothSystemState::kEnabled
}

/// Returns the nickname of a paired device if it has one, otherwise its public
/// name. The result is UTF-16, as the C++ `std::u16string`.
pub fn get_paired_device_name(
    paired_device_properties: &PairedBluetoothDeviceProperties,
) -> Vec<u16> {
    match &paired_device_properties.nickname {
        Some(nickname) => nickname.encode_utf16().collect(),
        None => paired_device_properties
            .device_properties
            .public_name
            .encode_utf16()
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::chromeos::ash::services::bluetooth_config::public::mojom::cros_bluetooth_config::BluetoothDeviceProperties;

    fn device_with_public_name(public_name: &str) -> PairedBluetoothDeviceProperties {
        PairedBluetoothDeviceProperties {
            device_properties: BluetoothDeviceProperties {
                public_name: public_name.to_owned(),
                ..Default::default()
            },
            nickname: None,
        }
    }

    #[test]
    fn is_bluetooth_enabled_or_enabling_states() {
        assert!(is_bluetooth_enabled_or_enabling(
            BluetoothSystemState::kEnabled
        ));
        assert!(is_bluetooth_enabled_or_enabling(
            BluetoothSystemState::kEnabling
        ));
        assert!(!is_bluetooth_enabled_or_enabling(
            BluetoothSystemState::kDisabled
        ));
        assert!(!is_bluetooth_enabled_or_enabling(
            BluetoothSystemState::kDisabling
        ));
        assert!(!is_bluetooth_enabled_or_enabling(
            BluetoothSystemState::kUnavailable
        ));
    }

    #[test]
    fn is_bluetooth_enabled_states() {
        assert!(is_bluetooth_enabled(BluetoothSystemState::kEnabled));
        assert!(!is_bluetooth_enabled(BluetoothSystemState::kEnabling));
        assert!(!is_bluetooth_enabled(BluetoothSystemState::kDisabled));
        assert!(!is_bluetooth_enabled(BluetoothSystemState::kUnavailable));
    }

    const TEST_PUBLIC_NAME: &str = "Public Name";

    #[test]
    fn get_paired_device_name_no_nickname() {
        let device = device_with_public_name(TEST_PUBLIC_NAME);
        let expected: Vec<u16> = "Public Name".encode_utf16().collect();
        assert_eq!(get_paired_device_name(&device), expected);
    }

    #[test]
    fn get_paired_device_name_nickname() {
        let mut device = device_with_public_name(TEST_PUBLIC_NAME);
        device.nickname = Some("Nickname \u{1F7E3}".to_owned());
        // U+1F7E3 is outside the BMP, so it is a surrogate pair in UTF-16.
        let expected: Vec<u16> = "Nickname \u{1F7E3}".encode_utf16().collect();
        assert_eq!(get_paired_device_name(&device), expected);
    }
}
