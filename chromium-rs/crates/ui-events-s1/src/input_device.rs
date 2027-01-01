// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/events/devices/input_device.h` and `input_device.cc`.

use std::fmt;
use std::io::{self, Write};
use std::path::PathBuf;

/// `ui::InputDeviceType`. The C++ enum is unscoped and accepts any `int`, so
/// this is a newtype with the four known values as constants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct InputDeviceType(pub i32);

impl InputDeviceType {
    /// Internally connected input device.
    pub const INPUT_DEVICE_INTERNAL: InputDeviceType = InputDeviceType(0);
    /// Known externally connected usb input device.
    /// On Android, Bluetooth devices might be classified as USB due to
    /// limitations in differentiating them.
    pub const INPUT_DEVICE_USB: InputDeviceType = InputDeviceType(1);
    /// Known externally connected bluetooth input device.
    pub const INPUT_DEVICE_BLUETOOTH: InputDeviceType = InputDeviceType(2);
    /// Device that may or may not be an external device.
    pub const INPUT_DEVICE_UNKNOWN: InputDeviceType = InputDeviceType(3);
}

/// `operator<<(std::ostream&, InputDeviceType)`.
impl fmt::Display for InputDeviceType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            InputDeviceType::INPUT_DEVICE_INTERNAL => {
                f.write_str("ui::InputDeviceType::INPUT_DEVICE_INTERNAL")
            }
            InputDeviceType::INPUT_DEVICE_USB => {
                f.write_str("ui::InputDeviceType::INPUT_DEVICE_USB")
            }
            InputDeviceType::INPUT_DEVICE_BLUETOOTH => {
                f.write_str("ui::InputDeviceType::INPUT_DEVICE_BLUETOOTH")
            }
            InputDeviceType::INPUT_DEVICE_UNKNOWN => {
                f.write_str("ui::InputDeviceType::INPUT_DEVICE_UNKNOWN")
            }
            // static_cast<unsigned int>(value)
            InputDeviceType(value) => {
                write!(f, "ui::InputDeviceType::unknown_value({})", value as u32)
            }
        }
    }
}

/// `ui::InputDevice`: the state of one input device.
#[derive(Clone, Debug, PartialEq)]
pub struct InputDevice {
    /// ID of the device. This ID is unique between all input devices.
    pub id: i32,
    /// The type of the input device. (`type` in C++.)
    pub device_type: InputDeviceType,
    /// Name of the device.
    pub name: String,
    /// The physical location(port) associated with the input device. This is
    /// (supposed to be) stable between reboots and hotplugs. However this may
    /// not always be set and will change when the device is connected via a
    /// different port.
    pub phys: String,
    /// If the device is enabled, and whether events should be dispatched to UI.
    pub enabled: bool,
    /// If the device is suspected to be falsely identifying as a keyboard.
    pub suspected_keyboard_imposter: bool,
    /// If the device is suspected to be falsely identifying as a mouse.
    pub suspected_mouse_imposter: bool,
    /// The path to the input device in the sysfs filesystem.
    pub sys_path: PathBuf,
    /// USB-style device identifiers, where available, or 0 if unavailable.
    pub vendor_id: u16,
    pub product_id: u16,
    pub version: u16,
}

impl InputDevice {
    /// `InputDevice::kInvalidId`.
    pub const INVALID_ID: i32 = 0;

    /// `InputDevice::InputDevice(int id, InputDeviceType type,
    /// const std::string& name)`.
    pub fn new(id: i32, device_type: InputDeviceType, name: &str) -> InputDevice {
        InputDevice {
            id,
            device_type,
            name: name.to_owned(),
            ..InputDevice::default()
        }
    }

    /// `InputDevice::InputDevice` with all identifiers.
    #[allow(clippy::too_many_arguments)]
    pub fn with_details(
        id: i32,
        device_type: InputDeviceType,
        name: &str,
        phys: &str,
        sys_path: PathBuf,
        vendor: u16,
        product: u16,
        version: u16,
    ) -> InputDevice {
        InputDevice {
            id,
            device_type,
            name: name.to_owned(),
            phys: phys.to_owned(),
            sys_path,
            vendor_id: vendor,
            product_id: product,
            version,
            ..InputDevice::default()
        }
    }

    /// `InputDevice::DescribeForLog`. Writes the same bytes as the C++
    /// `std::ostream` version, with `std::endl` as `\n`. The sys path is
    /// written as its raw bytes, as `AsUTF8Unsafe()` does.
    pub fn describe_for_log<W: Write>(&self, os: &mut W) -> io::Result<()> {
        writeln!(os, "class=ui::InputDevice id={}", self.id)?;
        writeln!(os, " input_device_type={}", self.device_type)?;
        writeln!(os, " name=\"{}\"", self.name)?;
        writeln!(os, " phys=\"{}\"", self.phys)?;
        writeln!(os, " enabled={}", u8::from(self.enabled))?;
        writeln!(
            os,
            " suspected_keyboard_imposter={}",
            u8::from(self.suspected_keyboard_imposter)
        )?;
        writeln!(
            os,
            " suspected_mouse_imposter={}",
            u8::from(self.suspected_mouse_imposter)
        )?;
        os.write_all(b" sys_path=\"")?;
        os.write_all(self.sys_path.as_os_str().as_encoded_bytes())?;
        os.write_all(b"\"\n")?;
        writeln!(os, " vendor_id={:04X}", self.vendor_id)?;
        writeln!(os, " product_id={:04X}", self.product_id)?;
        writeln!(os, " version={:04X}", self.version)?;
        Ok(())
    }
}

impl Default for InputDevice {
    /// `InputDevice::InputDevice()`: an invalid input device.
    fn default() -> InputDevice {
        InputDevice {
            id: InputDevice::INVALID_ID,
            device_type: InputDeviceType::INPUT_DEVICE_UNKNOWN,
            name: String::new(),
            phys: String::new(),
            enabled: true,
            suspected_keyboard_imposter: false,
            suspected_mouse_imposter: false,
            sys_path: PathBuf::new(),
            vendor_id: 0,
            product_id: 0,
            version: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_DESCRIPTION: &str = "class=ui::InputDevice id=12
 input_device_type=ui::InputDeviceType::INPUT_DEVICE_USB
 name=\"Name\"
 phys=\"Phys\"
 enabled=1
 suspected_keyboard_imposter=0
 suspected_mouse_imposter=0
 sys_path=\"/sys/some/path/event8\"
 vendor_id=0012
 product_id=BE00
 version=18AF
";

    fn describe(device: &InputDevice) -> Vec<u8> {
        let mut os = Vec::new();
        device.describe_for_log(&mut os).unwrap();
        os
    }

    #[test]
    fn test_description() {
        let device = InputDevice::with_details(
            12,
            InputDeviceType::INPUT_DEVICE_USB,
            "Name",
            "Phys",
            PathBuf::from("/sys/some/path/event8"),
            0x0012,
            0xBE00,
            0x18AF,
        );
        assert_eq!(describe(&device), TEST_DESCRIPTION.as_bytes());
    }

    #[test]
    fn input_device_type_descriptions() {
        let fmt = |value: InputDeviceType| value.to_string();
        assert_eq!(
            "ui::InputDeviceType::INPUT_DEVICE_INTERNAL",
            fmt(InputDeviceType::INPUT_DEVICE_INTERNAL)
        );
        assert_eq!(
            "ui::InputDeviceType::INPUT_DEVICE_USB",
            fmt(InputDeviceType::INPUT_DEVICE_USB)
        );
        assert_eq!(
            "ui::InputDeviceType::INPUT_DEVICE_BLUETOOTH",
            fmt(InputDeviceType::INPUT_DEVICE_BLUETOOTH)
        );
        assert_eq!(
            "ui::InputDeviceType::INPUT_DEVICE_UNKNOWN",
            fmt(InputDeviceType::INPUT_DEVICE_UNKNOWN)
        );
        assert_eq!(
            "ui::InputDeviceType::unknown_value(123)",
            fmt(InputDeviceType(123))
        );
    }

    #[test]
    fn default_device_is_invalid_and_enabled() {
        let device = InputDevice::default();
        assert_eq!(device.id, InputDevice::INVALID_ID);
        assert_eq!(device.device_type, InputDeviceType::INPUT_DEVICE_UNKNOWN);
        assert!(device.enabled);
        assert_eq!(device.vendor_id, 0);
    }

    #[test]
    fn new_sets_id_type_and_name_only() {
        let device = InputDevice::new(7, InputDeviceType::INPUT_DEVICE_BLUETOOTH, "Mouse");
        assert_eq!(device.id, 7);
        assert_eq!(device.device_type, InputDeviceType::INPUT_DEVICE_BLUETOOTH);
        assert_eq!(device.name, "Mouse");
        assert_eq!(device.phys, "");
        assert!(device.enabled);
    }

    #[test]
    fn describe_writes_negative_unknown_type_as_unsigned() {
        let device = InputDevice::new(1, InputDeviceType(-1), "");
        let text = String::from_utf8(describe(&device)).unwrap();
        assert!(
            text.contains(" input_device_type=ui::InputDeviceType::unknown_value(4294967295)\n")
        );
    }
}
