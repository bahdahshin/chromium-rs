// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/constants/devicetype.h` and `devicetype.cc`.
//!
//! The C++ reads the device type of the current process and the board name
//! from the system information. Here the caller passes the device type and a
//! [`SysInfo`]. The C++ hashes the Bluetooth address with `base::PersistentHash`
//! (SuperFastHash, a third-party function that is not in the source tree), so
//! the caller passes that hash as a function.

use chromeos_printing_s1::devicetype::{DeviceType, SysInfo};
use chromium_base::strings::trim_ascii_whitespace;

/// `kDefaultDeviceTypeName`: the name used when the device type has no name.
const DEFAULT_DEVICE_TYPE_NAME: &str = "Chromebook";

/// `ash::GetDeviceBluetoothName`: the device name with the lower 16 bits of the
/// hash of `bluetooth_address` appended as four upper-case hex digits, e.g.
/// `Chromebook_1A2B`.
///
/// `persistent_hash` is `base::PersistentHash` over the UTF-8 bytes of the
/// address.
pub fn get_device_bluetooth_name(
    bluetooth_address: &str,
    device_type: DeviceType,
    persistent_hash: impl Fn(&[u8]) -> u32,
) -> String {
    let device_name = device_type_to_string(device_type);
    let name = if device_name.is_empty() {
        DEFAULT_DEVICE_TYPE_NAME
    } else {
        device_name
    };
    format!(
        "{}_{:04X}",
        name,
        persistent_hash(bluetooth_address.as_bytes()) & 0xFFFF
    )
}

/// `ash::DeviceTypeToString`: the name of a device type, or an empty string
/// for an unknown device type.
pub fn device_type_to_string(device_type: DeviceType) -> &'static str {
    match device_type {
        DeviceType::Chromebase => "Chromebase",
        DeviceType::Chromebit => "Chromebit",
        DeviceType::Chromebook => "Chromebook",
        DeviceType::Chromebox => "Chromebox",
        DeviceType::Unknown => "",
    }
}

/// `ash::IsGoogleBrandedDevice`: true when the first part of the board name
/// (the part before the first `-`, with whitespace trimmed) is one of the
/// Google branded boards.
pub fn is_google_branded_device(sys: &dyn SysInfo) -> bool {
    let board = sys.lsb_release_board();
    // base::SplitString with TRIM_WHITESPACE and SPLIT_WANT_NONEMPTY: the
    // parts are trimmed, and the empty ones are dropped.
    let first = board
        .split('-')
        .map(trim_ascii_whitespace)
        .find(|part| !part.is_empty());
    matches!(first, Some("nocturne" | "eve" | "atlas" | "samus"))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeSysInfo {
        board: String,
    }

    impl SysInfo for FakeSysInfo {
        fn lsb_release_value(&self, _key: &str) -> Option<String> {
            None
        }
        fn lsb_release_board(&self) -> String {
            self.board.clone()
        }
    }

    fn fake_sys(board: &str) -> FakeSysInfo {
        FakeSysInfo {
            board: board.to_owned(),
        }
    }

    #[test]
    fn device_type_names() {
        assert_eq!(device_type_to_string(DeviceType::Chromebase), "Chromebase");
        assert_eq!(device_type_to_string(DeviceType::Chromebit), "Chromebit");
        assert_eq!(device_type_to_string(DeviceType::Chromebook), "Chromebook");
        assert_eq!(device_type_to_string(DeviceType::Chromebox), "Chromebox");
        assert_eq!(device_type_to_string(DeviceType::Unknown), "");
    }

    #[test]
    fn bluetooth_name_uses_lower_16_bits_of_hash_in_upper_hex() {
        let hash = |_: &[u8]| 0x1A2B_3C4D;
        assert_eq!(
            get_device_bluetooth_name("00:11", DeviceType::Chromebox, hash),
            "Chromebox_3C4D"
        );
    }

    #[test]
    fn bluetooth_name_falls_back_to_chromebook() {
        let hash = |_: &[u8]| 0x0000_000F;
        assert_eq!(
            get_device_bluetooth_name("00:11", DeviceType::Unknown, hash),
            "Chromebook_000F"
        );
    }

    #[test]
    fn bluetooth_name_hashes_the_address_bytes() {
        let hash = |data: &[u8]| data.len() as u32;
        assert_eq!(
            get_device_bluetooth_name("abc", DeviceType::Chromebase, hash),
            "Chromebase_0003"
        );
    }

    #[test]
    fn google_branded_boards() {
        assert!(is_google_branded_device(&fake_sys("nocturne-signed")));
        assert!(is_google_branded_device(&fake_sys("eve")));
        assert!(is_google_branded_device(&fake_sys("atlas-user")));
        assert!(is_google_branded_device(&fake_sys("samus")));
        assert!(!is_google_branded_device(&fake_sys("octopus")));
        assert!(!is_google_branded_device(&fake_sys("")));
    }

    #[test]
    fn google_branded_board_ignores_empty_and_spaced_parts() {
        assert!(is_google_branded_device(&fake_sys("-  eve -x")));
        assert!(!is_google_branded_device(&fake_sys("x-eve")));
    }
}
