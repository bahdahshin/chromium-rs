// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/usb/usb_error.h` and `.cc`.

use crate::usb_context::LibUsb;

/// `device::ConvertPlatformUsbErrorToString()`: the libusb text for `errcode`.
pub fn convert_platform_usb_error_to_string(lib: &dyn LibUsb, errcode: i32) -> String {
    lib.strerror(errcode)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Strerror;

    impl LibUsb for Strerror {
        fn strerror(&self, errcode: i32) -> String {
            format!("libusb error {errcode}")
        }
        fn handle_events(&self, _context: crate::usb_context::PlatformUsbContext) -> i32 {
            0
        }
        fn interrupt_handle_event(&self, _context: crate::usb_context::PlatformUsbContext) {}
        fn exit(&self, _context: crate::usb_context::PlatformUsbContext) {}
    }

    #[test]
    fn uses_libusb_text() {
        assert_eq!(
            convert_platform_usb_error_to_string(&Strerror, -3),
            "libusb error -3"
        );
    }
}
