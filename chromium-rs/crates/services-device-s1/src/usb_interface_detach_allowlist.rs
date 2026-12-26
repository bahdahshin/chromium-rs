// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/usb/usb_interface_detach_allowlist.h` and `.cc`.

use std::sync::OnceLock;

use chromium_mojom::services::device::public::mojom::usb_device::{
    kUsbCommClass, kUsbMassStorageClass, UsbAlternateInterfaceInfo,
};

/// `UsbInterfaceDetachAllowlist::Protocol`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Protocol {
    pub class_code: u8,
    pub subclass_code: u8,
    pub protocol_code: u8,
}

/// `UsbInterfaceDetachAllowlist::Entry`: an element of the allowlist for
/// detaching USB kernel drivers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The name of the driver that is allowed to detach.
    pub driver_name: String,
    /// The protocols that are allowed to detach. Empty means all of them.
    pub protocols: Vec<Protocol>,
    /// If true, detaching is only permitted for internal callers that opened
    /// the device through `UsbDeviceManager::GetUnrestrictedDevice`, and not
    /// for WebUSB or Isolated Web Apps.
    pub unrestricted_only: bool,
}

impl Entry {
    /// `Entry(const std::string& driver_name, const std::vector<Protocol>&
    /// protocols, bool unrestricted_only = false)`.
    pub fn new(driver_name: &str, protocols: &[Protocol], unrestricted_only: bool) -> Self {
        Self {
            driver_name: driver_name.to_owned(),
            protocols: protocols.to_vec(),
            unrestricted_only,
        }
    }
}

/// `CDC/ACM` subclass.
const USB_CDC_SUB_CLASS_ACM: u8 = 2;
const USB_CDC_PROTO_NONE: u8 = 0;
const USB_CDC_PROTO_AT_V25TER: u8 = 1;
const USB_CDC_PROTO_AT_PCCA101: u8 = 2;
const USB_CDC_PROTO_AT_PCCA101_WAKE: u8 = 3;
const USB_CDC_PROTO_AT_GSM: u8 = 4;
const USB_CDC_PROTO_AT_3G: u8 = 5;
const USB_CDC_PROTO_AT_CDMA: u8 = 6;
/// Mass storage subclass SCSI, and the bulk-only transport protocol.
const USB_MASS_STORAGE_SUB_CLASS_SCSI: u8 = 0x06;
const USB_MASS_STORAGE_PROTO_BULK_ONLY: u8 = 0x50;

/// `device::UsbInterfaceDetachAllowlist`.
#[derive(Debug)]
pub struct UsbInterfaceDetachAllowlist {
    /// Allowlist entries.
    entries: Vec<Entry>,
}

impl UsbInterfaceDetachAllowlist {
    /// `UsbInterfaceDetachAllowlist()`: the default list of entries.
    fn with_default_entries() -> Self {
        let cdc_acm_protocols: Vec<Protocol> = [
            USB_CDC_PROTO_NONE,
            USB_CDC_PROTO_AT_V25TER,
            USB_CDC_PROTO_AT_PCCA101,
            USB_CDC_PROTO_AT_PCCA101_WAKE,
            USB_CDC_PROTO_AT_GSM,
            USB_CDC_PROTO_AT_3G,
            USB_CDC_PROTO_AT_CDMA,
        ]
        .into_iter()
        .map(|protocol_code| Protocol {
            class_code: kUsbCommClass,
            subclass_code: USB_CDC_SUB_CLASS_ACM,
            protocol_code,
        })
        .collect();
        Self::new(vec![
            // CDC/ACM (communication) devices, without a protocol or with AT
            // command sets.
            Entry::new("cdc_acm", &cdc_acm_protocols, false),
            // Printers. All protocols.
            Entry::new("usblp", &[], false),
            // FTDI serial devices. All protocols.
            Entry::new("ftdi_sio", &[], false),
            // USB Mass Storage Bulk-Only Transport devices. Restricted to
            // internal callers, such as chrome.imageWriterPrivate, and not
            // WebUSB or IWAs.
            Entry::new(
                "usb-storage",
                &[Protocol {
                    class_code: kUsbMassStorageClass,
                    subclass_code: USB_MASS_STORAGE_SUB_CLASS_SCSI,
                    protocol_code: USB_MASS_STORAGE_PROTO_BULK_ONLY,
                }],
                true,
            ),
        ])
    }

    /// `UsbInterfaceDetachAllowlist(std::vector<Entry> entries)`, for tests.
    pub fn new(entries: Vec<Entry>) -> Self {
        Self { entries }
    }

    /// `Get()`: the singleton instance of the allowlist.
    pub fn get() -> &'static Self {
        static INSTANCE: OnceLock<UsbInterfaceDetachAllowlist> = OnceLock::new();
        INSTANCE.get_or_init(Self::with_default_entries)
    }

    /// `CanDetach()`. An entry matches when the driver name is equal, the
    /// caller may detach it, and its protocols are empty or include the
    /// interface's class, subclass and protocol codes.
    pub fn can_detach(
        &self,
        driver_name: &str,
        interface_info: &UsbAlternateInterfaceInfo,
        allow_unrestricted_detach: bool,
    ) -> bool {
        self.entries.iter().any(|rule| {
            if rule.driver_name != driver_name {
                return false;
            }
            if rule.unrestricted_only && !allow_unrestricted_detach {
                return false;
            }
            if rule.protocols.is_empty() {
                return true;
            }
            rule.protocols.iter().any(|protocol| {
                protocol.class_code == interface_info.class_code
                    && protocol.subclass_code == interface_info.subclass_code
                    && protocol.protocol_code == interface_info.protocol_code
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `UsbInterfaceDetachAllowlistTest` fixture: class 1, subclass 2,
    /// protocol 3, and the driver `the_driver`.
    fn fixture_interface() -> UsbAlternateInterfaceInfo {
        UsbAlternateInterfaceInfo {
            class_code: 1,
            subclass_code: 2,
            protocol_code: 3,
            ..Default::default()
        }
    }

    const DRIVER_NAME: &str = "the_driver";

    fn p(class_code: u8, subclass_code: u8, protocol_code: u8) -> Protocol {
        Protocol {
            class_code,
            subclass_code,
            protocol_code,
        }
    }

    #[test]
    fn driver_name_match() {
        let allowlist = UsbInterfaceDetachAllowlist::new(vec![
            Entry::new("another_driver", &[], false),
            Entry::new("the_driver", &[], false),
            Entry::new("yet_another_driver", &[], false),
        ]);
        assert!(allowlist.can_detach(DRIVER_NAME, &fixture_interface(), false));
    }

    #[test]
    fn driver_name_no_match() {
        let allowlist = UsbInterfaceDetachAllowlist::new(vec![
            Entry::new("another_driver", &[], false),
            Entry::new("yet_another_driver", &[p(1, 2, 3)], false),
        ]);
        assert!(!allowlist.can_detach(DRIVER_NAME, &fixture_interface(), false));
    }

    #[test]
    fn interface_match() {
        let allowlist = UsbInterfaceDetachAllowlist::new(vec![
            Entry::new("the_driver", &[p(1, 2, 3)], false),
            Entry::new("another_driver", &[p(4, 5, 6)], false),
        ]);
        assert!(allowlist.can_detach(DRIVER_NAME, &fixture_interface(), false));
    }

    #[test]
    fn interface_no_match() {
        let allowlist = UsbInterfaceDetachAllowlist::new(vec![
            Entry::new("the_driver", &[p(0, 2, 3)], false),
            Entry::new("the_driver", &[p(1, 0, 3)], false),
            Entry::new("the_driver", &[p(1, 2, 0)], false),
            Entry::new("another_driver", &[p(1, 2, 3)], false),
        ]);
        assert!(!allowlist.can_detach(DRIVER_NAME, &fixture_interface(), false));
    }

    #[test]
    fn default_allowlist_usb_storage_bulk_only() {
        let bot_interface = UsbAlternateInterfaceInfo {
            class_code: kUsbMassStorageClass,
            subclass_code: 0x06,
            protocol_code: 0x50,
            ..Default::default()
        };
        // Restricted callers, including WebUSB and IWAs opened through
        // GetDevice, may not detach usb-storage.
        assert!(!UsbInterfaceDetachAllowlist::get().can_detach(
            "usb-storage",
            &bot_interface,
            false
        ));
        // Only internal callers opened through GetUnrestrictedDevice may.
        assert!(UsbInterfaceDetachAllowlist::get().can_detach("usb-storage", &bot_interface, true));

        let non_bot_interface = UsbAlternateInterfaceInfo {
            class_code: kUsbMassStorageClass,
            subclass_code: 0x06,
            // UAS.
            protocol_code: 0x62,
            ..Default::default()
        };
        assert!(!UsbInterfaceDetachAllowlist::get().can_detach(
            "usb-storage",
            &non_bot_interface,
            true
        ));
    }
}
