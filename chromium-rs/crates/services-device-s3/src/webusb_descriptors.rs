// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/usb/webusb_descriptors.h` and
//! `webusb_descriptors.cc`.
//!
//! The WebUSB landing page is read from the device's Binary Object Store
//! (BOS) descriptor, and then from a vendor request. The result is a `GURL`.
//! The C++ logs its failures with `USB_LOG`. The logs are not ported, and the
//! callbacks and results are.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_mojom::services::device::public::mojom::usb_device::{
    UsbControlTransferRecipient, UsbControlTransferType, UsbTransferDirection, UsbTransferStatus,
};
use services_device_s2::usb_device_handle::{RefCountedBytes, UsbDeviceHandle};
use url_parse_s1::Url;
use url_s2::gurl::GURL;

// These constants are defined by the Universal Serial Bus 3.0 Specification
// Revision 1.0.
const GET_DESCRIPTOR_REQUEST: u8 = 0x06;

const BOS_DESCRIPTOR_TYPE: u8 = 0x0F;
const DEVICE_CAPABILITY_DESCRIPTOR_TYPE: u8 = 0x10;

const PLATFORM_DEV_CAPABILITY_TYPE: u8 = 0x05;

// These constants are defined by the WebUSB specification:
// http://wicg.github.io/webusb/
const GET_URL_REQUEST: u8 = 0x02;

/// Little-endian encoding of {3408b638-09a9-47a0-8bfd-a0768815b665}.
const WEBUSB_CAPABILITY_UUID: [u8; 16] = [
    0x38, 0xB6, 0x08, 0x34, 0xA9, 0x09, 0xA0, 0x47, 0x8B, 0xFD, 0xA0, 0x76, 0x88, 0x15, 0xB6, 0x65,
];

const MAX_CONTROL_TRANSFER_LENGTH: usize = u8::MAX as usize;
const CONTROL_TRANSFER_TIMEOUT_MS: u32 = 2000; // 2 seconds

/// `WebUsbPlatformCapabilityDescriptor`: the WebUSB platform capability, read
/// from the BOS descriptor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebUsbPlatformCapabilityDescriptor {
    pub version: u16,
    pub vendor_code: u8,
    pub landing_page_id: u8,
}

impl WebUsbPlatformCapabilityDescriptor {
    /// `WebUsbPlatformCapabilityDescriptor()`: all fields start at 0.
    pub fn new() -> Self {
        Self::default()
    }

    /// `ParseFromBosDescriptor(bytes)`: finds the WebUSB capability in the BOS
    /// descriptor `bytes`, and sets this struct from it. Returns `false` if
    /// there is none, or if the descriptors are malformed.
    pub fn parse_from_bos_descriptor(&mut self, bytes: &[u8]) -> bool {
        if bytes.len() < 5 {
            // Too short for the BOS descriptor header.
            return false;
        }

        // Validate the BOS descriptor, defined in Table 9-12 of the Universal
        // Serial Bus 3.1 Specification, Revision 1.0.
        let total_length = usize::from(u16_le(bytes, 2)); // wTotalLength
        if at(bytes, 0) != 5 // bLength
            || at(bytes, 1) != BOS_DESCRIPTOR_TYPE // bDescriptorType
            || 5 > total_length
            || total_length > bytes.len()
        {
            return false;
        }

        let num_device_caps = at(bytes, 4);
        let mut caps = bytes
            .get(..total_length)
            .unwrap_or(bytes)
            .get(5..)
            .unwrap_or(&[]);

        for _ in 0..num_device_caps {
            if caps.is_empty() {
                return false;
            }

            // Validate the Device Capability descriptor, defined in Table 9-13
            // of the Universal Serial Bus 3.1 Specification, Revision 1.0.
            let length = usize::from(at(caps, 0)); // bLength
            if length < 3 || caps.len() < length || at(caps, 1) != DEVICE_CAPABILITY_DESCRIPTOR_TYPE
            {
                // bDescriptorType
                return false;
            }

            let cap = &caps[..length];
            caps = &caps[length..];

            if at(cap, 2) != PLATFORM_DEV_CAPABILITY_TYPE {
                // bDevCapabilityType
                continue;
            }

            // Validate the Platform Capability Descriptor, defined in Table 9-18
            // of the Universal Serial Bus 3.1 Specification, Revision 1.0.
            if length < 20 {
                // Platform capability descriptors must be at least 20 bytes.
                return false;
            }

            if cap.get(4..20) != Some(&WEBUSB_CAPABILITY_UUID[..]) {
                // PlatformCapabilityUUID
                continue;
            }

            if length < 22 {
                // The WebUSB capability descriptor must be at least 22 bytes (to
                // allow for future versions).
                return false;
            }

            self.version = u16_le(cap, 20); // bcdVersion
            if self.version < 0x0100 {
                continue;
            }

            // Version 1.0 defines two fields for a total length of 24 bytes.
            if length != 24 {
                return false;
            }

            self.vendor_code = at(cap, 22);
            self.landing_page_id = at(cap, 23);
            return true;
        }

        false
    }
}

/// `ParseWebUsbUrlDescriptor(bytes, output)`: parses a WebUSB URL descriptor
/// into `output`. Returns whether the URL is valid. `output` is set even when
/// the URL is not valid, as in the C++.
///
/// The descriptor is laid out as
/// `length, type, prefix, data[0], data[1], ...`.
pub fn parse_webusb_url_descriptor(bytes: &[u8], output: &mut GURL) -> bool {
    const DESCRIPTOR_TYPE: u8 = 0x03;
    const DESCRIPTOR_MIN_LENGTH: usize = 3;

    if bytes.len() < DESCRIPTOR_MIN_LENGTH {
        return false;
    }

    // Validate that the length is consistent and fits within the buffer.
    let length = usize::from(at(bytes, 0));
    if length < DESCRIPTOR_MIN_LENGTH || length > bytes.len() || at(bytes, 1) != DESCRIPTOR_TYPE {
        return false;
    }

    // Look up the URL prefix and append the rest of the data in the descriptor.
    let mut url: Vec<u8> = Vec::new();
    match at(bytes, 2) {
        0 => url.extend_from_slice(b"http://"),
        1 => url.extend_from_slice(b"https://"),
        // 255 indicates that the entire URL is encoded in the URL field.
        255 => {}
        _ => return false,
    }
    // `length` is at least 3, so the data starts inside the descriptor.
    url.extend_from_slice(bytes.get(3..length).unwrap_or(&[]));

    *output = GURL::from_bytes(&Url::default(), &url);
    output.is_valid()
}

/// `OnReadLandingPage`: parses the URL that the vendor request returned.
fn on_read_landing_page(
    _landing_page_id: u8,
    callback: Box<dyn FnOnce(GURL)>,
    status: UsbTransferStatus,
    buffer: RefCountedBytes,
    length: usize,
) {
    if status != UsbTransferStatus::COMPLETED {
        // The C++ logs "Failed to read WebUSB URL descriptor" with the id.
        callback(GURL::default());
        return;
    }

    let mut url = GURL::default();
    let bytes = buffer.borrow();
    let end = length.min(bytes.len());
    parse_webusb_url_descriptor(&bytes[..end], &mut url);
    drop(bytes);
    callback(url);
}

/// `OnReadBosDescriptor`: parses the whole BOS descriptor.
fn on_read_bos_descriptor(
    callback: Box<dyn FnOnce(Option<WebUsbPlatformCapabilityDescriptor>)>,
    status: UsbTransferStatus,
    buffer: RefCountedBytes,
    length: usize,
) {
    if status != UsbTransferStatus::COMPLETED {
        // The C++ logs "Failed to read BOS descriptor".
        callback(None);
        return;
    }

    let mut descriptor = WebUsbPlatformCapabilityDescriptor::new();
    let bytes = buffer.borrow();
    let end = length.min(bytes.len());
    if !descriptor.parse_from_bos_descriptor(&bytes[..end]) {
        drop(bytes);
        callback(None);
        return;
    }
    drop(bytes);

    callback(Some(descriptor));
}

/// `OnReadBosDescriptorHeader`: reads the length of the BOS descriptor, and
/// then reads the whole of it.
fn on_read_bos_descriptor_header(
    device_handle: Rc<dyn UsbDeviceHandle>,
    callback: Box<dyn FnOnce(Option<WebUsbPlatformCapabilityDescriptor>)>,
    status: UsbTransferStatus,
    buffer: RefCountedBytes,
    length: usize,
) {
    if status != UsbTransferStatus::COMPLETED || length != 5 {
        // The C++ logs "Failed to read BOS descriptor header".
        callback(None);
        return;
    }

    let new_length = usize::from(u16_le(&buffer.borrow(), 2));
    let new_buffer = new_bytes(new_length);
    device_handle.control_transfer(
        UsbTransferDirection::INBOUND,
        UsbControlTransferType::STANDARD,
        UsbControlTransferRecipient::DEVICE,
        GET_DESCRIPTOR_REQUEST,
        u16::from(BOS_DESCRIPTOR_TYPE) << 8,
        0,
        new_buffer,
        CONTROL_TRANSFER_TIMEOUT_MS,
        Box::new(move |status, buffer, length| {
            on_read_bos_descriptor(callback, status, buffer, length)
        }),
    );
}

/// `OnReadWebUsbCapabilityDescriptor`: reads the landing page, if the device
/// has one.
fn on_read_webusb_capability_descriptor(
    device_handle: Rc<dyn UsbDeviceHandle>,
    callback: Box<dyn FnOnce(GURL)>,
    descriptor: Option<WebUsbPlatformCapabilityDescriptor>,
) {
    match descriptor {
        Some(descriptor) if descriptor.landing_page_id != 0 => {
            read_webusb_landing_page(
                descriptor.vendor_code,
                descriptor.landing_page_id,
                device_handle,
                callback,
            );
        }
        _ => callback(GURL::default()),
    }
}

/// `ReadWebUsbLandingPage`: asks the device for its landing page URL.
pub fn read_webusb_landing_page(
    vendor_code: u8,
    landing_page_id: u8,
    device_handle: Rc<dyn UsbDeviceHandle>,
    callback: Box<dyn FnOnce(GURL)>,
) {
    let buffer = new_bytes(MAX_CONTROL_TRANSFER_LENGTH);
    device_handle.control_transfer(
        UsbTransferDirection::INBOUND,
        UsbControlTransferType::VENDOR,
        UsbControlTransferRecipient::DEVICE,
        vendor_code,
        u16::from(landing_page_id),
        u16::from(GET_URL_REQUEST),
        buffer,
        CONTROL_TRANSFER_TIMEOUT_MS,
        Box::new(move |status, buffer, length| {
            on_read_landing_page(landing_page_id, callback, status, buffer, length)
        }),
    );
}

/// `ReadWebUsbCapabilityDescriptor`: reads the BOS descriptor, and passes the
/// WebUSB platform capability in it to `callback`.
pub fn read_webusb_capability_descriptor(
    device_handle: Rc<dyn UsbDeviceHandle>,
    callback: Box<dyn FnOnce(Option<WebUsbPlatformCapabilityDescriptor>)>,
) {
    let buffer = new_bytes(5);
    let device = device_handle.clone();
    device_handle.control_transfer(
        UsbTransferDirection::INBOUND,
        UsbControlTransferType::STANDARD,
        UsbControlTransferRecipient::DEVICE,
        GET_DESCRIPTOR_REQUEST,
        u16::from(BOS_DESCRIPTOR_TYPE) << 8,
        0,
        buffer,
        CONTROL_TRANSFER_TIMEOUT_MS,
        Box::new(move |status, buffer, length| {
            on_read_bos_descriptor_header(device, callback, status, buffer, length)
        }),
    );
}

/// `ReadWebUsbDescriptors`: passes the landing page URL to `callback`. The URL
/// is empty if the device has none, or if reading it failed.
pub fn read_webusb_descriptors(
    device_handle: Rc<dyn UsbDeviceHandle>,
    callback: Box<dyn FnOnce(GURL)>,
) {
    let device = device_handle.clone();
    read_webusb_capability_descriptor(
        device_handle,
        Box::new(move |descriptor| {
            on_read_webusb_capability_descriptor(device, callback, descriptor)
        }),
    );
}

/// Allocates a zeroed transfer buffer, `base::MakeRefCounted<RefCountedBytes>(n)`.
fn new_bytes(size: usize) -> RefCountedBytes {
    Rc::new(RefCell::new(vec![0u8; size]))
}

/// Reads one byte of `data`, or 0 past its end.
fn at(data: &[u8], index: usize) -> u8 {
    data.get(index).copied().unwrap_or(0)
}

/// `base::U16FromLittleEndian(data.subspan<index, 2>())`. Zero past the end.
fn u16_le(data: &[u8], index: usize) -> u16 {
    u16::from_le_bytes([at(data, index), at(data, index + 1)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_handle::{ControlKey, FakeHandle};
    use std::cell::RefCell;

    // clang-format off
    const EXAMPLE_BOS_DESCRIPTOR: [u8; 77] = [
        // BOS descriptor.
        0x05, 0x0F, 0x4C, 0x00, 0x03, // Container ID descriptor.
        0x14, 0x10, 0x04, 0x00, 0x2A, 0xF9, 0xF6, 0xC2, 0x98, 0x10, 0x2B, 0x49, 0x8E, 0x64, 0xFF,
        0x01, 0x0C, 0x7F, 0x94, 0xE1, // WebUSB Platform Capability descriptor.
        0x18, 0x10, 0x05, 0x00, 0x38, 0xB6, 0x08, 0x34, 0xA9, 0x09, 0xA0, 0x47, 0x8B, 0xFD, 0xA0,
        0x76, 0x88, 0x15, 0xB6, 0x65, 0x00, 0x01, 0x42, 0x01,
        // Microsoft OS 2.0 Platform Capability descriptor.
        0x1C, 0x10, 0x05, 0x00, 0xDF, 0x60, 0xDD, 0xD8, 0x89, 0x45, 0xC7, 0x4C, 0x9C, 0xD2, 0x65,
        0x9D, 0x9E, 0x64, 0x8A, 0x9F, 0x00, 0x00, 0x03, 0x06, 0x00, 0x00, 0x01, 0x00,
    ];

    const EXAMPLE_URL_DESCRIPTOR1: [u8; 25] = [
        0x19, 0x03, 0x01, b'e', b'x', b'a', b'm', b'p', b'l', b'e', b'.', b'c', b'o', b'm', b'/',
        b'i', b'n', b'd', b'e', b'x', b'.', b'h', b't', b'm', b'l',
    ];

    const EXAMPLE_URL_DESCRIPTOR255: [u8; 46] = [
        0x2E, 0x03, 0xFF, b'c', b'h', b'r', b'o', b'm', b'e', b'-', b'e', b'x', b't', b'e', b'n',
        b's', b'i', b'o', b'n', b':', b'/', b'/', b'e', b'x', b't', b'e', b'n', b's', b'i', b'o',
        b'n', b'i', b'd', b'/', b'e', b'x', b'a', b'm', b'p', b'l', b'e', b'.', b'h', b't', b'm',
        b'l',
    ];
    // clang-format on

    fn spec_is(url: &GURL, expected: &str) -> bool {
        url.spec() == expected.as_bytes()
    }

    #[test]
    fn platform_capability_descriptor() {
        let mut descriptor = WebUsbPlatformCapabilityDescriptor::new();
        assert!(descriptor.parse_from_bos_descriptor(&EXAMPLE_BOS_DESCRIPTOR));
        assert_eq!(descriptor.version, 0x0100);
        assert_eq!(descriptor.vendor_code, 0x42);
    }

    #[test]
    fn short_bos_descriptor_header() {
        // This BOS descriptor is just too short.
        let buffer = [0x03, 0x0F, 0x03];
        let mut descriptor = WebUsbPlatformCapabilityDescriptor::new();
        assert!(!descriptor.parse_from_bos_descriptor(&buffer));
    }

    #[test]
    fn long_bos_descriptor_header() {
        // BOS descriptor's bLength is too large.
        let buffer = [0x06, 0x0F, 0x05, 0x00, 0x01];
        let mut descriptor = WebUsbPlatformCapabilityDescriptor::new();
        assert!(!descriptor.parse_from_bos_descriptor(&buffer));
    }

    #[test]
    fn invalid_bos_descriptor() {
        let mut descriptor = WebUsbPlatformCapabilityDescriptor::new();
        assert!(!descriptor.parse_from_bos_descriptor(&EXAMPLE_URL_DESCRIPTOR1));
    }

    #[test]
    fn short_bos_descriptor() {
        // wTotalLength is less than bLength. bNumDeviceCaps == 1 to expose
        // buffer length checking bugs.
        let buffer = [0x05, 0x0F, 0x04, 0x00, 0x01];
        let mut descriptor = WebUsbPlatformCapabilityDescriptor::new();
        assert!(!descriptor.parse_from_bos_descriptor(&buffer));
    }

    #[test]
    fn long_bos_descriptor() {
        // wTotalLength is too large. bNumDeviceCaps == 1 to expose buffer
        // length checking bugs.
        let buffer = [0x05, 0x0F, 0x06, 0x00, 0x01];
        let mut descriptor = WebUsbPlatformCapabilityDescriptor::new();
        assert!(!descriptor.parse_from_bos_descriptor(&buffer));
    }

    #[test]
    fn unexpectedly_empty_bos_descriptor() {
        // bNumDeviceCaps == 1 but there are no actual descriptors.
        let buffer = [0x05, 0x0F, 0x05, 0x00, 0x01];
        let mut descriptor = WebUsbPlatformCapabilityDescriptor::new();
        assert!(!descriptor.parse_from_bos_descriptor(&buffer));
    }

    #[test]
    fn short_capability_descriptor() {
        // The single capability descriptor in the BOS descriptor is too short.
        let buffer = [0x05, 0x0F, 0x06, 0x00, 0x01, 0x02, 0x10];
        let mut descriptor = WebUsbPlatformCapabilityDescriptor::new();
        assert!(!descriptor.parse_from_bos_descriptor(&buffer));
    }

    #[test]
    fn long_capability_descriptor() {
        // The bLength on a capability descriptor in the BOS descriptor is longer
        // than the remaining space defined by wTotalLength.
        let buffer = [0x05, 0x0F, 0x08, 0x00, 0x01, 0x04, 0x10, 0x05];
        let mut descriptor = WebUsbPlatformCapabilityDescriptor::new();
        assert!(!descriptor.parse_from_bos_descriptor(&buffer));
    }

    #[test]
    fn not_a_capability_descriptor() {
        // There is something other than a device capability descriptor in the
        // BOS descriptor.
        let buffer = [0x05, 0x0F, 0x08, 0x00, 0x01, 0x03, 0x0F, 0x05];
        let mut descriptor = WebUsbPlatformCapabilityDescriptor::new();
        assert!(!descriptor.parse_from_bos_descriptor(&buffer));
    }

    #[test]
    fn no_platform_capability_descriptor() {
        // The BOS descriptor only contains a Container ID descriptor.
        const BUFFER: [u8; 25] = [
            0x05, 0x0F, 0x19, 0x00, 0x01, 0x14, 0x10, 0x04, 0x00, 0x2A, 0xF9, 0xF6, 0xC2, 0x98,
            0x10, 0x2B, 0x49, 0x8E, 0x64, 0xFF, 0x01, 0x0C, 0x7F, 0x94, 0xE1,
        ];
        let mut descriptor = WebUsbPlatformCapabilityDescriptor::new();
        assert!(!descriptor.parse_from_bos_descriptor(&BUFFER));
    }

    #[test]
    fn short_platform_capability_descriptor() {
        // The platform capability descriptor is too short to contain a UUID.
        const BUFFER: [u8; 24] = [
            0x05, 0x0F, 0x18, 0x00, 0x01, 0x13, 0x10, 0x05, 0x00, 0x2A, 0xF9, 0xF6, 0xC2, 0x98,
            0x10, 0x2B, 0x49, 0x8E, 0x64, 0xFF, 0x01, 0x0C, 0x7F, 0x94,
        ];
        let mut descriptor = WebUsbPlatformCapabilityDescriptor::new();
        assert!(!descriptor.parse_from_bos_descriptor(&BUFFER));
    }

    #[test]
    fn no_webusb_capability_descriptor() {
        // The BOS descriptor only contains another kind of platform capability
        // descriptor.
        const BUFFER: [u8; 25] = [
            0x05, 0x0F, 0x19, 0x00, 0x01, 0x14, 0x10, 0x05, 0x00, 0x2A, 0xF9, 0xF6, 0xC2, 0x98,
            0x10, 0x2B, 0x49, 0x8E, 0x64, 0xFF, 0x01, 0x0C, 0x7F, 0x94, 0xE1,
        ];
        let mut descriptor = WebUsbPlatformCapabilityDescriptor::new();
        assert!(!descriptor.parse_from_bos_descriptor(&BUFFER));
    }

    #[test]
    fn short_webusb_platform_capability_descriptor() {
        // The WebUSB Platform Capability Descriptor is too short.
        const BUFFER: [u8; 25] = [
            0x05, 0x0F, 0x19, 0x00, 0x01, 0x14, 0x10, 0x05, 0x00, 0x38, 0xB6, 0x08, 0x34, 0xA9,
            0x09, 0xA0, 0x47, 0x8B, 0xFD, 0xA0, 0x76, 0x88, 0x15, 0xB6, 0x65,
        ];
        let mut descriptor = WebUsbPlatformCapabilityDescriptor::new();
        assert!(!descriptor.parse_from_bos_descriptor(&BUFFER));
    }

    #[test]
    fn webusb_platform_capability_descriptor_out_of_date() {
        // The WebUSB Platform Capability Descriptor is version 0.9 (too old).
        const BUFFER: [u8; 28] = [
            0x05, 0x0F, 0x1C, 0x00, 0x01, 0x17, 0x10, 0x05, 0x00, 0x38, 0xB6, 0x08, 0x34, 0xA9,
            0x09, 0xA0, 0x47, 0x8B, 0xFD, 0xA0, 0x76, 0x88, 0x15, 0xB6, 0x65, 0x90, 0x00, 0x01,
        ];
        let mut descriptor = WebUsbPlatformCapabilityDescriptor::new();
        assert!(!descriptor.parse_from_bos_descriptor(&BUFFER));
    }

    #[test]
    fn url_descriptor() {
        let mut url = GURL::default();
        assert!(parse_webusb_url_descriptor(
            &EXAMPLE_URL_DESCRIPTOR1,
            &mut url
        ));
        assert!(spec_is(&url, "https://example.com/index.html"));
    }

    #[test]
    fn entire_url_descriptor() {
        let mut url = GURL::default();
        assert!(parse_webusb_url_descriptor(
            &EXAMPLE_URL_DESCRIPTOR255,
            &mut url
        ));
        assert!(spec_is(&url, "chrome-extension://extensionid/example.html"));
    }

    #[test]
    fn short_url_descriptor_header() {
        // The buffer is just too darn short.
        let mut url = GURL::default();
        assert!(!parse_webusb_url_descriptor(&[0x01], &mut url));
    }

    #[test]
    fn short_url_descriptor() {
        // bLength is too short.
        let mut url = GURL::default();
        assert!(!parse_webusb_url_descriptor(&[0x01, 0x03], &mut url));
    }

    #[test]
    fn long_url_descriptor() {
        // bLength is too long.
        let mut url = GURL::default();
        assert!(!parse_webusb_url_descriptor(&[0x03, 0x03], &mut url));
    }

    #[test]
    fn empty_url() {
        // The URL in this descriptor set is the empty string.
        let mut url = GURL::default();
        assert!(!parse_webusb_url_descriptor(&[0x03, 0x03, 0x00], &mut url));
    }

    #[test]
    fn invalid_url() {
        // The URL in this descriptor set is not a valid URL: "http://???"
        let mut url = GURL::default();
        assert!(!parse_webusb_url_descriptor(
            &[0x06, 0x03, 0x00, b'?', b'?', b'?'],
            &mut url
        ));
    }

    fn get_key(
        request_type: UsbControlTransferType,
        request: u8,
        value: u16,
        index: u16,
    ) -> ControlKey {
        ControlKey {
            direction: UsbTransferDirection::INBOUND,
            request_type,
            recipient: UsbControlTransferRecipient::DEVICE,
            request,
            value,
            index,
        }
    }

    #[test]
    fn read_descriptors() {
        let handle = FakeHandle::new();
        handle.expect_control(
            get_key(UsbControlTransferType::STANDARD, 0x06, 0x0F00, 0x0000),
            &EXAMPLE_BOS_DESCRIPTOR,
            2,
        );
        handle.expect_control(
            get_key(UsbControlTransferType::VENDOR, 0x42, 0x0001, 0x0002),
            &EXAMPLE_URL_DESCRIPTOR1,
            1,
        );

        let result: Rc<RefCell<Option<GURL>>> = Rc::new(RefCell::new(None));
        let out = result.clone();
        read_webusb_descriptors(
            handle.clone(),
            Box::new(move |landing_page| *out.borrow_mut() = Some(landing_page)),
        );
        handle.assert_satisfied();
        let landing_page = result.borrow_mut().take().unwrap_or_default();
        assert!(spec_is(&landing_page, "https://example.com/index.html"));
    }
}
