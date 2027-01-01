// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/serial/serial_blocklist.{h,cc}`.
//!
//! The blocklist holds a fixed list of static entries and a list of dynamic
//! entries that come from the `BlocklistAdditions` parameter of the
//! `WebSerialBlocklist` feature. The C++ singleton reads that parameter from the
//! process-wide feature list. This port takes the [`FeatureList`] as an
//! argument instead, so [`SerialBlocklist::new`] and
//! [`SerialBlocklist::reset_to_default_values_for_testing`] receive it.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::strings::trim_ascii_whitespace;
use chromium_mojom::services::device::public::mojom::serial::SerialPortInfo;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;
use services_device_s1::bluetooth_utils::get_serial_port_profile_uuid;

const ENTRY_KEY_USB: &str = "usb";
const ENTRY_KEY_BLUETOOTH: &str = "bluetooth";
/// The part of a Bluetooth standard UUID after the 16 or 32 bit prefix.
const BLUETOOTH_STANDARD_UUID: &str = "0000-1000-8000-00805f9b34fb";

/// Feature used to configure entries in the Web Serial API blocklist which can
/// be deployed using a server configuration. Enabled by default.
pub static WEB_SERIAL_BLOCKLIST: Feature = Feature {
    name: "WebSerialBlocklist",
    enabled_by_default: true,
};

/// Dynamic additions to the Web Serial API device blocklist. The string is a
/// comma-separated list of entries, each starting with a type identifier:
/// `usb:[vendor_id]:[product_id]` with two 4-digit hexadecimal numbers, or
/// `bluetooth:[UUID]`. Invalid entries are ignored.
pub static WEB_SERIAL_BLOCKLIST_ADDITIONS: FeatureParam<&'static str> = FeatureParam {
    feature: &WEB_SERIAL_BLOCKLIST,
    name: "BlocklistAdditions",
    default: "",
};

/// Returns true if the passed string is exactly 4 digits long and only contains
/// valid hexadecimal characters (no leading 0x).
fn is_hex_component(text: &str) -> bool {
    text.len() == 4 && text.bytes().all(|c| c.is_ascii_hexdigit())
}

/// Parses the text of a component that [`is_hex_component`] accepted.
fn parse_hex_component(text: &str) -> Option<u16> {
    u16::from_str_radix(text, 16).ok()
}

/// An entry in the blocklist. Represents a device that should not be accessible
/// using the Web Serial API.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Entry {
    /// Matched against the idVendor field of the USB Device Descriptor.
    pub usb_vendor_id: u16,
    /// Matched against the idProduct field of the USB Device Descriptor.
    pub usb_product_id: u16,
    /// Matched against the service class ID of a Bluetooth serial port.
    pub bluetooth_service_class_id: String,
}

impl Entry {
    pub fn new(
        usb_vendor_id: u16,
        usb_product_id: u16,
        bluetooth_service_class_id: String,
    ) -> Self {
        Self {
            usb_vendor_id,
            usb_product_id,
            bluetooth_service_class_id,
        }
    }
}

/// `CompareEntry`: orders by vendor, product, then Bluetooth service class.
fn compare_entry(a: &Entry, b: &Entry) -> std::cmp::Ordering {
    a.cmp(b)
}

/// Returns true if an entry in `entries` matches `entry`. `entries` must be
/// sorted with [`compare_entry`].
fn entry_matches(entries: &[Entry], entry: &Entry) -> bool {
    // `std::lower_bound`: the first element that is not less than `entry`.
    let index = entries.partition_point(|e| compare_entry(e, entry) == std::cmp::Ordering::Less);
    let Some(found) = entries.get(index) else {
        return false;
    };
    if found.bluetooth_service_class_id.is_empty() {
        // USB devices.
        found.usb_vendor_id == entry.usb_vendor_id && found.usb_product_id == entry.usb_product_id
    } else {
        // Bluetooth devices.
        found.bluetooth_service_class_id == entry.bluetooth_service_class_id
    }
}

/// The blocklist of devices that the Web Serial API must not access.
#[derive(Clone, Debug)]
pub struct SerialBlocklist {
    /// Set of static blocklist entries. Sorted.
    static_entries: Vec<Entry>,
    /// Set of blocklist entries from the server. Sorted.
    dynamic_entries: Vec<Entry>,
}

impl SerialBlocklist {
    /// Creates the blocklist with the static entries and the entries from the
    /// `BlocklistAdditions` parameter in `features`.
    pub fn new(features: &FeatureList) -> Self {
        let static_entries = vec![
            // Test entry: GOOGLE_HID_ECHO_GADGET
            Entry::new(0x18D1, 0x58F3, String::new()),
        ];
        // C++ CHECKs that the static entries are sorted.
        assert!(
            static_entries
                .windows(2)
                .all(|pair| compare_entry(&pair[0], &pair[1]) != std::cmp::Ordering::Greater),
            "static entries must be sorted"
        );
        let mut blocklist = Self {
            static_entries,
            dynamic_entries: Vec::new(),
        };
        blocklist.populate_with_server_provided_values(features);
        blocklist
    }

    /// Returns true if a device is excluded from access.
    pub fn is_excluded(&self, port_info: &SerialPortInfo) -> bool {
        if !((port_info.has_vendor_id && port_info.has_product_id)
            || port_info.bluetooth_service_class_id.is_some())
        {
            return false;
        }
        // All Bluetooth specified services except the Serial Port Profile are
        // excluded, regardless of the blocklist, for security.
        if let Some(bluetooth_id) = &port_info.bluetooth_service_class_id {
            let uuid = BluetoothUuid::new(bluetooth_id.uuid.as_bytes());
            if uuid.is_valid()
                && uuid != *get_serial_port_profile_uuid()
                && uuid.canonical_value().get(9..36) == Some(BLUETOOTH_STANDARD_UUID)
            {
                return true;
            }
        }
        let entry = Entry::new(
            if port_info.has_vendor_id {
                port_info.vendor_id
            } else {
                0
            },
            if port_info.has_product_id {
                port_info.product_id
            } else {
                0
            },
            match &port_info.bluetooth_service_class_id {
                Some(bluetooth_id) => BluetoothUuid::new(bluetooth_id.uuid.as_bytes())
                    .canonical_value()
                    .to_owned(),
                None => String::new(),
            },
        );
        entry_matches(&self.static_entries, &entry) || entry_matches(&self.dynamic_entries, &entry)
    }

    /// Size of the dynamic part of the blocklist.
    pub fn get_dynamic_entry_count_for_testing(&self) -> usize {
        self.dynamic_entries.len()
    }

    /// Reloads the blocklist from `features`, for testing purposes.
    pub fn reset_to_default_values_for_testing(&mut self, features: &FeatureList) {
        self.dynamic_entries.clear();
        self.populate_with_server_provided_values(features);
    }

    /// Populates the blocklist with the values of the `BlocklistAdditions`
    /// parameter. Entries that are not valid are skipped.
    fn populate_with_server_provided_values(&mut self, features: &FeatureList) {
        let blocklist_string = WEB_SERIAL_BLOCKLIST_ADDITIONS.get_string(features);
        for entry in blocklist_string.split(',') {
            // `TRIM_WHITESPACE` and `SPLIT_WANT_NONEMPTY`: whitespace-only
            // entries are dropped.
            let entry = trim_ascii_whitespace(entry);
            if entry.is_empty() {
                continue;
            }
            // `KEEP_WHITESPACE` and `SPLIT_WANT_ALL`.
            let components: Vec<&str> = entry.split(':').collect();
            // The entry must at least indicate the type.
            let Some(&entry_type) = components.first() else {
                continue;
            };
            if entry_type == ENTRY_KEY_USB {
                let [_, vendor, product] = components.as_slice() else {
                    continue;
                };
                if !is_hex_component(vendor) || !is_hex_component(product) {
                    continue;
                }
                let (Some(vendor_id), Some(product_id)) =
                    (parse_hex_component(vendor), parse_hex_component(product))
                else {
                    continue;
                };
                self.dynamic_entries
                    .push(Entry::new(vendor_id, product_id, String::new()));
            } else if entry_type == ENTRY_KEY_BLUETOOTH {
                let [_, uuid_text] = components.as_slice() else {
                    continue;
                };
                let uuid = BluetoothUuid::new(uuid_text.as_bytes());
                if !uuid.is_valid() {
                    continue;
                }
                self.dynamic_entries
                    .push(Entry::new(0, 0, uuid.canonical_value().to_owned()));
            }
        }
        self.dynamic_entries.sort_by(compare_entry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::device::bluetooth::public::mojom::uuid::UUID;
    use chromium_mojom::mojo::public::mojom::base::file_path::FilePath;
    use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken;
    use chromium_mojom::services::device::public::mojom::serial::SerialPortType;

    fn features_with_additions(value: &str) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&WEB_SERIAL_BLOCKLIST, true);
        features.set_param(&WEB_SERIAL_BLOCKLIST, "BlocklistAdditions", value);
        features
    }

    fn port_info_base() -> SerialPortInfo {
        SerialPortInfo {
            token: UnguessableToken::default(),
            path: FilePath::default(),
            r#type: SerialPortType::default(),
            vendor_id: 0,
            has_vendor_id: false,
            product_id: 0,
            has_product_id: false,
            bluetooth_service_class_id: None,
            display_name: None,
            serial_number: None,
            connected: false,
        }
    }

    fn usb_port_info(vendor_id: u16, product_id: u16) -> SerialPortInfo {
        SerialPortInfo {
            vendor_id,
            has_vendor_id: true,
            product_id,
            has_product_id: true,
            ..port_info_base()
        }
    }

    fn bluetooth_port_info(uuid: &str) -> SerialPortInfo {
        SerialPortInfo {
            bluetooth_service_class_id: Some(UUID {
                uuid: uuid.to_owned(),
            }),
            ..port_info_base()
        }
    }

    fn blocklist(value: &str) -> SerialBlocklist {
        SerialBlocklist::new(&features_with_additions(value))
    }

    #[test]
    fn basic_exclusions() {
        let blocklist = blocklist("usb:18D1:58F0,bluetooth:12345678-9ABC-DEF0-1234-56789ABCDEF0");
        assert!(blocklist.is_excluded(&usb_port_info(0x18D1, 0x58F0)));
        assert!(blocklist.is_excluded(&bluetooth_port_info("12345678-9ABC-DEF0-1234-56789ABCDEF0")));
        // Devices with nearby vendor and product IDs are not blocked.
        assert!(!blocklist.is_excluded(&usb_port_info(0x18D1, 0x58F1)));
        assert!(!blocklist.is_excluded(&usb_port_info(0x18D1, 0x58EF)));
        assert!(!blocklist.is_excluded(&usb_port_info(0x18D0, 0x58F0)));
        assert!(!blocklist.is_excluded(&usb_port_info(0x18D2, 0x58F0)));
        assert!(
            !blocklist.is_excluded(&bluetooth_port_info("22345678-9ABC-DEF0-1234-56789ABCDEF0"))
        );
    }

    #[test]
    fn strings_with_no_valid_entries() {
        for value in [
            "",
            "~!@#$%^&*()-_=+[]{}/*-",
            ":",
            "::",
            ",",
            ",,",
            ",::,",
            "usb:2:3",
            "usb:18D1:2",
            "usb:0000:0x00",
            "usb:0000:   0",
            "usb:000g:0000",
            "bluetooth:0000:0000",
            "☯",
        ] {
            assert_eq!(
                0,
                blocklist(value).get_dynamic_entry_count_for_testing(),
                "{value}"
            );
        }
    }

    #[test]
    fn strings_with_one_valid_entry() {
        for value in [
            "usb:18D1:58F0",
            " usb:18D1:58F0  ",
            ", usb:18D1:58F0,  ",
            "usb:18D1:58F0, bluetooth:18D1:58F1",
        ] {
            let blocklist = blocklist(value);
            assert_eq!(
                1,
                blocklist.get_dynamic_entry_count_for_testing(),
                "{value}"
            );
            assert!(
                blocklist.is_excluded(&usb_port_info(0x18D1, 0x58F0)),
                "{value}"
            );
        }
    }

    #[test]
    fn static_entries() {
        let blocklist = blocklist("");
        assert!(blocklist.is_excluded(&usb_port_info(0x18D1, 0x58F3)));
        // Serial Port Profile is allowed.
        assert!(
            !blocklist.is_excluded(&bluetooth_port_info("00001101-0000-1000-8000-00805f9b34fb"))
        );
        // All other Bluetooth services using a standard Bluetooth UUID are
        // blocked.
        assert!(blocklist.is_excluded(&bluetooth_port_info("00001103-0000-1000-8000-00805f9b34fb")));
        // Devices with nearby vendor and product IDs are not blocked.
        assert!(!blocklist.is_excluded(&usb_port_info(0x18D1, 0x58F4)));
        assert!(!blocklist.is_excluded(&usb_port_info(0x18D1, 0x58F2)));
        assert!(!blocklist.is_excluded(&usb_port_info(0x18D0, 0x58F3)));
        assert!(!blocklist.is_excluded(&usb_port_info(0x18D2, 0x58F3)));
        // Non-standard Bluetooth UUIDs are fine.
        assert!(
            !blocklist.is_excluded(&bluetooth_port_info("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"))
        );
    }

    #[test]
    fn reset_reads_the_new_parameter() {
        let mut blocklist = blocklist("usb:18D1:58F0");
        assert!(blocklist.is_excluded(&usb_port_info(0x18D1, 0x58F0)));
        blocklist.reset_to_default_values_for_testing(&features_with_additions(""));
        assert_eq!(0, blocklist.get_dynamic_entry_count_for_testing());
        assert!(!blocklist.is_excluded(&usb_port_info(0x18D1, 0x58F0)));
    }
}
