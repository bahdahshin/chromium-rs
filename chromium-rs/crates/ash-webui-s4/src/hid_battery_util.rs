// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/power/hid_battery_util.{h,cc}`: recognises the sysfs paths of the
//! batteries of HID devices, and extracts their Bluetooth address.
//!
//! Paths are byte strings, as `std::string` is in the C++ code, because they
//! come from the file system.

const HID_BATTERY_PREFIX: &[u8] = b"/sys/class/power_supply/hid-";
const HID_BATTERY_SUFFIX: &[u8] = b"-battery";
const PREFIX_AND_SUFFIX_LEN: usize = HID_BATTERY_PREFIX.len() + HID_BATTERY_SUFFIX.len();

/// The length of `AA:BB:CC:DD:EE:FF`.
const BLUETOOTH_ADDRESS_LEN: usize = 17;

/// True if `path` is the sysfs path of a HID battery, with a non-empty
/// identifier between the prefix and the suffix. The prefix and the suffix are
/// compared without regard to ASCII case.
pub fn is_hid_battery(path: &[u8]) -> bool {
    if !starts_with_ignore_ascii_case(path, HID_BATTERY_PREFIX)
        || !ends_with_ignore_ascii_case(path, HID_BATTERY_SUFFIX)
    {
        return false;
    }
    path.len() > PREFIX_AND_SUFFIX_LEN
}

/// The identifier between the prefix and the suffix of a HID battery path, or
/// an empty string if the path is too short for both.
pub fn extract_hid_battery_identifier(path: &[u8]) -> Vec<u8> {
    if path.len() <= PREFIX_AND_SUFFIX_LEN {
        return Vec::new();
    }
    let id_len = path.len() - PREFIX_AND_SUFFIX_LEN;
    path.get(HID_BATTERY_PREFIX.len()..HID_BATTERY_PREFIX.len() + id_len)
        .map(<[u8]>::to_vec)
        .unwrap_or_default()
}

/// The Bluetooth address of a HID battery path, in lower case, or an empty
/// string if the path is not a HID battery path or its identifier is not a
/// Bluetooth address.
pub fn extract_bluetooth_address_from_hid_battery_path(path: &[u8]) -> Vec<u8> {
    if !is_hid_battery(path) {
        return Vec::new();
    }
    let identifier = extract_hid_battery_identifier(path);
    if !is_bluetooth_address(&identifier) {
        return Vec::new();
    }
    identifier.to_ascii_lowercase()
}

/// Matches `^([0-9A-Fa-f]{2}:){5}([0-9A-Fa-f]{2})$`, the whole input.
fn is_bluetooth_address(text: &[u8]) -> bool {
    text.len() == BLUETOOTH_ADDRESS_LEN
        && text.iter().enumerate().all(|(index, &byte)| {
            if index % 3 == 2 {
                byte == b':'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

fn starts_with_ignore_ascii_case(text: &[u8], prefix: &[u8]) -> bool {
    text.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

fn ends_with_ignore_ascii_case(text: &[u8], suffix: &[u8]) -> bool {
    text.len() >= suffix.len()
        && text
            .get(text.len() - suffix.len()..)
            .is_some_and(|tail| tail.eq_ignore_ascii_case(suffix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_hid_battery_checks_prefix_suffix_and_identifier() {
        assert!(!is_hid_battery(b""));
        assert!(!is_hid_battery(b"invalid-path"));
        assert!(!is_hid_battery(b"/sys/class/power_supply/hid-"));
        assert!(!is_hid_battery(b"-battery"));
        assert!(!is_hid_battery(b"/sys/class/power_supply/hid--battery"));
        assert!(is_hid_battery(
            b"/sys/class/power_supply/hid-A0:b1:C2:d3:E4:f5-battery"
        ));
    }

    #[test]
    fn is_hid_battery_ignores_ascii_case_of_prefix_and_suffix() {
        assert!(is_hid_battery(
            b"/SYS/Class/Power_Supply/HID-A0:b1:C2:d3:E4:f5-BATTERY"
        ));
    }

    #[test]
    fn extract_hid_identifier() {
        assert_eq!(
            extract_hid_battery_identifier(b"invalid-path"),
            Vec::<u8>::new()
        );
        assert_eq!(
            extract_hid_battery_identifier(
                b"/sys/class/power_supply/hid-A0:b1:C2:d3:E4:f5-battery"
            ),
            b"A0:b1:C2:d3:E4:f5".to_vec()
        );
    }

    #[test]
    fn bluetooth_address_is_extracted_from_path() {
        assert_eq!(
            extract_bluetooth_address_from_hid_battery_path(b"invalid-path"),
            Vec::<u8>::new()
        );
        // 3 characters at the end of the address, "f55".
        assert_eq!(
            extract_bluetooth_address_from_hid_battery_path(
                b"/sys/class/power_supply/hid-A0:b1:C2:d3:E4:f55-battery"
            ),
            Vec::<u8>::new()
        );
        // 3 characters at the start of the address, "A00".
        assert_eq!(
            extract_bluetooth_address_from_hid_battery_path(
                b"/sys/class/power_supply/hid-A00:b1:C2:d3:E4:f5-battery"
            ),
            Vec::<u8>::new()
        );
        assert_eq!(
            extract_bluetooth_address_from_hid_battery_path(
                b"/sys/class/power_supply/hid-A0:b1:C2:d3:E4:f5-battery"
            ),
            b"a0:b1:c2:d3:e4:f5".to_vec()
        );
    }

    #[test]
    fn bluetooth_address_needs_colons_in_place_and_hex_digits() {
        assert!(is_bluetooth_address(b"00:11:22:33:44:55"));
        assert!(!is_bluetooth_address(b"00-11-22-33-44-55"));
        assert!(!is_bluetooth_address(b"00:11:22:33:44:5g"));
        assert!(!is_bluetooth_address(b"00:11:22:33:44:55\n"));
    }

    #[test]
    fn non_utf8_paths_are_kept_as_bytes() {
        let path = b"/sys/class/power_supply/hid-\xff00:11:22:33:44:55-battery";
        assert!(is_hid_battery(path));
        assert_eq!(
            extract_bluetooth_address_from_hid_battery_path(path),
            Vec::<u8>::new()
        );
    }
}
