// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/public/cpp/usb/usb_utils.cc` and `.h`.
//!
//! C++ overloads `ConvertEndpointNumberToAddress` are two functions here:
//! [`convert_endpoint_number_to_address`] and
//! [`convert_endpoint_info_to_address`].

use chromium_mojom::services::device::public::mojom::usb_device::{
    UsbDeviceInfo, UsbEndpointInfo, UsbIsochronousPacket, UsbTransferDirection, UsbTransferStatus,
};
use chromium_mojom::services::device::public::mojom::usb_enumeration_options::UsbDeviceFilter;

/// `device::UsbDeviceFilterMatches`: whether `device_info` matches `filter`.
pub fn usb_device_filter_matches(filter: &UsbDeviceFilter, device_info: &UsbDeviceInfo) -> bool {
    if let Some(vendor_id) = filter.vendor_id {
        if device_info.vendor_id != vendor_id {
            return false;
        }
        // The product check is inside the vendor check, as in the C++.
        if let Some(product_id) = filter.product_id {
            if device_info.product_id != product_id {
                return false;
            }
        }
    }
    if let Some(serial_number) = &filter.serial_number {
        if device_info.serial_number.as_ref() != Some(serial_number) {
            return false;
        }
    }
    if let Some(class_code) = filter.class_code {
        // The subclass and protocol filters only apply when the subclass filter
        // is set, as in the C++.
        let matches_subclass_and_protocol = |subclass: u8, protocol: u8| match filter.subclass_code
        {
            None => true,
            Some(expected) => {
                expected == subclass && filter.protocol_code.is_none_or(|p| p == protocol)
            }
        };
        if device_info.class_code == class_code
            && matches_subclass_and_protocol(device_info.subclass_code, device_info.protocol_code)
        {
            return true;
        }
        for config in &device_info.configurations {
            for iface in &config.interfaces {
                for alternate in &iface.alternates {
                    if alternate.class_code == class_code
                        && matches_subclass_and_protocol(
                            alternate.subclass_code,
                            alternate.protocol_code,
                        )
                    {
                        return true;
                    }
                }
            }
        }
        return false;
    }
    true
}

/// `device::UsbDeviceFilterMatchesAny`: an empty list of filters matches every
/// device.
pub fn usb_device_filter_matches_any(
    filters: &[UsbDeviceFilter],
    device_info: &UsbDeviceInfo,
) -> bool {
    if filters.is_empty() {
        return true;
    }
    filters
        .iter()
        .any(|filter| usb_device_filter_matches(filter, device_info))
}

/// `device::BuildIsochronousPacketArray`: one packet per length, each with
/// `status`. The transferred length is 0.
pub fn build_isochronous_packet_array(
    packet_lengths: &[u32],
    status: UsbTransferStatus,
) -> Vec<UsbIsochronousPacket> {
    packet_lengths
        .iter()
        .map(|&length| UsbIsochronousPacket {
            length,
            transferred_length: 0,
            status,
        })
        .collect()
}

/// `device::ConvertEndpointAddressToNumber`: the low four bits.
pub fn convert_endpoint_address_to_number(address: u8) -> u8 {
    address & 0x0F
}

/// `device::ConvertEndpointNumberToAddress(uint8_t, direction)`.
pub fn convert_endpoint_number_to_address(
    endpoint_number: u8,
    direction: UsbTransferDirection,
) -> u8 {
    endpoint_number
        | match direction {
            UsbTransferDirection::INBOUND => 0x80,
            UsbTransferDirection::OUTBOUND => 0x00,
        }
}

/// `device::ConvertEndpointNumberToAddress(const UsbEndpointInfo&)`.
pub fn convert_endpoint_info_to_address(mojo_endpoint: &UsbEndpointInfo) -> u8 {
    convert_endpoint_number_to_address(mojo_endpoint.endpoint_number, mojo_endpoint.direction)
}

/// `device::GetUsbVersion`: `major << 8 | minor << 4 | subminor`.
pub fn get_usb_version(device_info: &UsbDeviceInfo) -> u16 {
    u16::from(device_info.usb_version_major) << 8
        | u16::from(device_info.usb_version_minor) << 4
        | u16::from(device_info.usb_version_subminor)
}

/// `device::GetDeviceVersion`: `major << 8 | minor << 4 | subminor`.
pub fn get_device_version(device_info: &UsbDeviceInfo) -> u16 {
    u16::from(device_info.device_version_major) << 8
        | u16::from(device_info.device_version_minor) << 4
        | u16::from(device_info.device_version_subminor)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::services::device::public::mojom::usb_device::{
        UsbAlternateInterfaceInfo, UsbConfigurationInfo, UsbInterfaceInfo,
    };

    fn device() -> UsbDeviceInfo {
        UsbDeviceInfo {
            vendor_id: 0x1234,
            product_id: 0x5678,
            class_code: 0x00,
            ..UsbDeviceInfo::default()
        }
    }

    #[test]
    fn empty_filter_matches_everything() {
        assert!(usb_device_filter_matches(
            &UsbDeviceFilter::default(),
            &device()
        ));
        assert!(usb_device_filter_matches_any(&[], &device()));
    }

    #[test]
    fn product_is_ignored_without_vendor() {
        let filter = UsbDeviceFilter {
            product_id: Some(0x9999),
            ..UsbDeviceFilter::default()
        };
        assert!(usb_device_filter_matches(&filter, &device()));
        let filter = UsbDeviceFilter {
            vendor_id: Some(0x1234),
            product_id: Some(0x9999),
            ..UsbDeviceFilter::default()
        };
        assert!(!usb_device_filter_matches(&filter, &device()));
    }

    #[test]
    fn serial_number_must_be_present_and_equal() {
        let filter = UsbDeviceFilter {
            serial_number: Some("abc".to_string()),
            ..UsbDeviceFilter::default()
        };
        assert!(!usb_device_filter_matches(&filter, &device()));
        let mut with_serial = device();
        with_serial.serial_number = Some("abc".to_string());
        assert!(usb_device_filter_matches(&filter, &with_serial));
    }

    #[test]
    fn class_code_matches_interface_alternates() {
        let mut info = device();
        info.configurations = vec![UsbConfigurationInfo {
            interfaces: vec![UsbInterfaceInfo {
                alternates: vec![UsbAlternateInterfaceInfo {
                    class_code: 0x03,
                    subclass_code: 0x01,
                    protocol_code: 0x02,
                    ..UsbAlternateInterfaceInfo::default()
                }],
                ..UsbInterfaceInfo::default()
            }],
            ..UsbConfigurationInfo::default()
        }];
        let class_only = UsbDeviceFilter {
            class_code: Some(0x03),
            ..UsbDeviceFilter::default()
        };
        assert!(usb_device_filter_matches(&class_only, &info));
        let wrong_protocol = UsbDeviceFilter {
            class_code: Some(0x03),
            subclass_code: Some(0x01),
            protocol_code: Some(0x09),
            ..UsbDeviceFilter::default()
        };
        assert!(!usb_device_filter_matches(&wrong_protocol, &info));
        let no_class = UsbDeviceFilter {
            class_code: Some(0x08),
            ..UsbDeviceFilter::default()
        };
        assert!(!usb_device_filter_matches(&no_class, &device()));
    }

    #[test]
    fn isochronous_packets_take_length_and_status() {
        let packets = build_isochronous_packet_array(&[4, 8], UsbTransferStatus::COMPLETED);
        assert_eq!(packets.len(), 2);
        assert_eq!(packets[1].length, 8);
        assert_eq!(packets[1].status, UsbTransferStatus::COMPLETED);
        assert_eq!(packets[1].transferred_length, 0);
    }

    #[test]
    fn endpoint_addresses() {
        assert_eq!(convert_endpoint_address_to_number(0x83), 3);
        assert_eq!(
            convert_endpoint_number_to_address(3, UsbTransferDirection::INBOUND),
            0x83
        );
        assert_eq!(
            convert_endpoint_number_to_address(3, UsbTransferDirection::OUTBOUND),
            0x03
        );
    }

    #[test]
    fn versions_pack_nibbles() {
        let info = UsbDeviceInfo {
            usb_version_major: 2,
            usb_version_minor: 1,
            usb_version_subminor: 0,
            device_version_major: 1,
            device_version_minor: 2,
            device_version_subminor: 3,
            ..UsbDeviceInfo::default()
        };
        assert_eq!(get_usb_version(&info), 0x0210);
        assert_eq!(get_device_version(&info), 0x0123);
    }

    fn phone() -> UsbDeviceInfo {
        let alternate = UsbAlternateInterfaceInfo {
            alternate_setting: 0,
            class_code: 0xff,
            subclass_code: 0x42,
            protocol_code: 0x01,
            endpoints: vec![
                UsbEndpointInfo {
                    endpoint_number: 0x01,
                    direction: UsbTransferDirection::INBOUND,
                    ..UsbEndpointInfo::default()
                },
                UsbEndpointInfo {
                    endpoint_number: 0x02,
                    direction: UsbTransferDirection::OUTBOUND,
                    ..UsbEndpointInfo::default()
                },
            ],
            ..UsbAlternateInterfaceInfo::default()
        };
        // The fixture of the C++ `FakeUsbDeviceInfo(vendor, product, strings,
        // configurations)` constructor: device class, subclass and protocol
        // 0xff, USB version 2.00 and device version 1.00.
        UsbDeviceInfo {
            vendor_id: 0x18d1,
            product_id: 0x4ee2,
            class_code: 0xff,
            subclass_code: 0xff,
            protocol_code: 0xff,
            usb_version_major: 0x02,
            usb_version_minor: 0x00,
            usb_version_subminor: 0x00,
            device_version_major: 0x01,
            device_version_minor: 0x00,
            device_version_subminor: 0x00,
            serial_number: Some("ABC123".to_string()),
            configurations: vec![UsbConfigurationInfo {
                interfaces: vec![UsbInterfaceInfo {
                    alternates: vec![alternate],
                    ..UsbInterfaceInfo::default()
                }],
                ..UsbConfigurationInfo::default()
            }],
            ..UsbDeviceInfo::default()
        }
    }

    fn filter() -> UsbDeviceFilter {
        UsbDeviceFilter::default()
    }

    // One test per TEST_F of usb_utils_unittest.cc, with the same inputs and
    // expected values.

    #[test]
    fn match_any() {
        assert!(usb_device_filter_matches(&filter(), &phone()));
    }

    #[test]
    fn match_vendor_id() {
        let f = UsbDeviceFilter {
            vendor_id: Some(0x18d1),
            ..filter()
        };
        assert!(usb_device_filter_matches(&f, &phone()));
    }

    #[test]
    fn match_vendor_id_negative() {
        let f = UsbDeviceFilter {
            vendor_id: Some(0x1d6b),
            ..filter()
        };
        assert!(!usb_device_filter_matches(&f, &phone()));
    }

    #[test]
    fn match_product_id() {
        let f = UsbDeviceFilter {
            vendor_id: Some(0x18d1),
            product_id: Some(0x4ee2),
            ..filter()
        };
        assert!(usb_device_filter_matches(&f, &phone()));
    }

    #[test]
    fn match_product_id_negative() {
        let f = UsbDeviceFilter {
            vendor_id: Some(0x18d1),
            product_id: Some(0x4ee1),
            ..filter()
        };
        assert!(!usb_device_filter_matches(&f, &phone()));
    }

    #[test]
    fn match_interface_class() {
        let f = UsbDeviceFilter {
            class_code: Some(0xff),
            ..filter()
        };
        assert!(usb_device_filter_matches(&f, &phone()));
    }

    #[test]
    fn match_interface_class_negative() {
        let f = UsbDeviceFilter {
            class_code: Some(0xe0),
            ..filter()
        };
        assert!(!usb_device_filter_matches(&f, &phone()));
    }

    #[test]
    fn match_interface_subclass() {
        let f = UsbDeviceFilter {
            class_code: Some(0xff),
            subclass_code: Some(0x42),
            ..filter()
        };
        assert!(usb_device_filter_matches(&f, &phone()));
    }

    #[test]
    fn match_interface_subclass_negative() {
        let f = UsbDeviceFilter {
            class_code: Some(0xff),
            subclass_code: Some(0x01),
            ..filter()
        };
        assert!(!usb_device_filter_matches(&f, &phone()));
    }

    #[test]
    fn match_interface_protocol() {
        let f = UsbDeviceFilter {
            class_code: Some(0xff),
            subclass_code: Some(0x42),
            protocol_code: Some(0x01),
            ..filter()
        };
        assert!(usb_device_filter_matches(&f, &phone()));
    }

    #[test]
    fn match_interface_protocol_negative() {
        let f = UsbDeviceFilter {
            class_code: Some(0xff),
            subclass_code: Some(0x42),
            protocol_code: Some(0x02),
            ..filter()
        };
        assert!(!usb_device_filter_matches(&f, &phone()));
    }

    #[test]
    fn match_serial_number() {
        let mut f = UsbDeviceFilter {
            serial_number: Some("ABC123".to_string()),
            ..filter()
        };
        assert!(usb_device_filter_matches(&f, &phone()));
        f.vendor_id = Some(0x18d1);
        assert!(usb_device_filter_matches(&f, &phone()));
        f.vendor_id = Some(0x18d2);
        assert!(!usb_device_filter_matches(&f, &phone()));
        f.vendor_id = Some(0x18d1);
        f.serial_number = Some("DIFFERENT".to_string());
        assert!(!usb_device_filter_matches(&f, &phone()));
    }

    #[test]
    fn match_device_class() {
        let device_info = UsbDeviceInfo {
            class_code: 1,
            subclass_code: 2,
            protocol_code: 3,
            ..UsbDeviceInfo::default()
        };
        let class = |class_code, subclass_code, protocol_code| UsbDeviceFilter {
            class_code: Some(class_code),
            subclass_code,
            protocol_code,
            ..filter()
        };
        assert!(usb_device_filter_matches(
            &class(1, None, None),
            &device_info
        ));
        assert!(!usb_device_filter_matches(
            &class(2, None, None),
            &device_info
        ));
        assert!(usb_device_filter_matches(
            &class(1, Some(2), None),
            &device_info
        ));
        assert!(!usb_device_filter_matches(
            &class(1, Some(3), None),
            &device_info
        ));
        assert!(usb_device_filter_matches(
            &class(1, Some(2), Some(3)),
            &device_info
        ));
        assert!(!usb_device_filter_matches(
            &class(1, Some(2), Some(1)),
            &device_info
        ));
        // Without a subclass filter the protocol filter is ignored.
        assert!(usb_device_filter_matches(
            &class(1, None, Some(2)),
            &device_info
        ));
    }

    #[test]
    fn match_any_empty_list() {
        assert!(usb_device_filter_matches_any(&[], &phone()));
    }

    #[test]
    fn matches_any_vendor_id() {
        let f = UsbDeviceFilter {
            vendor_id: Some(0x18d1),
            ..filter()
        };
        assert!(usb_device_filter_matches_any(&[f], &phone()));
    }

    #[test]
    fn matches_any_vendor_id_negative() {
        let f = UsbDeviceFilter {
            vendor_id: Some(0x1d6b),
            ..filter()
        };
        assert!(!usb_device_filter_matches_any(&[f], &phone()));
    }

    #[test]
    fn endpoint_direction_number_conversion() {
        let info = phone();
        let alternate = &info.configurations[0].interfaces[0].alternates[0];
        assert_eq!(alternate.endpoints.len(), 2);
        assert_eq!(
            convert_endpoint_info_to_address(&alternate.endpoints[0]),
            0x81
        );
        assert_eq!(convert_endpoint_address_to_number(0x81), 0x01);
        assert_eq!(
            convert_endpoint_info_to_address(&alternate.endpoints[1]),
            0x02
        );
        assert_eq!(convert_endpoint_address_to_number(0x02), 0x02);
    }
}
