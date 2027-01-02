// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/devices/touchscreen_device.h` and `.cc`: `TouchscreenDevice`, an
//! `InputDevice` with the size, touch point count and stylus state.

use std::io::{self, Write};
use std::ops::{Deref, DerefMut};

use ui_base_s1::display_constants::INVALID_DISPLAY_ID;
use ui_events_s1::input_device::{InputDevice, InputDeviceType};
use ui_gfx_s1::geometry::Size;

/// `TouchscreenDevice`.
#[derive(Clone, Debug, PartialEq)]
pub struct TouchscreenDevice {
    /// The `InputDevice` base class.
    pub base: InputDevice,
    /// Size of the touch screen area.
    pub size: Size,
    /// Number of touch points this device supports (0 if unknown).
    pub touch_points: i32,
    /// True if the specified touchscreen device is stylus capable.
    pub has_stylus: bool,
    /// True if there is a garage/dock switch associated with the stylus.
    pub has_stylus_garage_switch: bool,
    /// Id of the display the touch device targets. When obtained from
    /// `DeviceDataManager` this value may not have been updated.
    pub target_display_id: i64,
}

impl Default for TouchscreenDevice {
    /// `TouchscreenDevice()`: an invalid touchscreen device.
    fn default() -> Self {
        TouchscreenDevice {
            base: InputDevice::default(),
            size: Size::default(),
            touch_points: 0,
            has_stylus: false,
            has_stylus_garage_switch: false,
            target_display_id: INVALID_DISPLAY_ID,
        }
    }
}

impl TouchscreenDevice {
    /// `TouchscreenDevice(int id, InputDeviceType type, const std::string&
    /// name, const gfx::Size& size, int touch_points, bool has_stylus, bool
    /// has_stylus_garage_switch)`.
    pub fn with_id_type_name(
        id: i32,
        device_type: InputDeviceType,
        name: &str,
        size: Size,
        touch_points: i32,
        has_stylus: bool,
        has_stylus_garage_switch: bool,
    ) -> Self {
        TouchscreenDevice {
            base: InputDevice::new(id, device_type, name),
            size,
            touch_points,
            has_stylus,
            has_stylus_garage_switch,
            ..TouchscreenDevice::default()
        }
    }

    /// `TouchscreenDevice(const InputDevice& input_device, const gfx::Size&
    /// size, int touch_points, bool has_stylus, bool
    /// has_stylus_garage_switch)`: copies the base device.
    pub fn from_input_device(
        input_device: &InputDevice,
        size: Size,
        touch_points: i32,
        has_stylus: bool,
        has_stylus_garage_switch: bool,
    ) -> Self {
        TouchscreenDevice {
            base: input_device.clone(),
            size,
            touch_points,
            has_stylus,
            has_stylus_garage_switch,
            ..TouchscreenDevice::default()
        }
    }

    /// `TouchscreenDevice::DescribeForLog`. Writes the same text as the C++
    /// `std::ostream` version, with `std::endl` as `\n` and booleans as 0 or 1.
    pub fn describe_for_log<W: Write>(&self, os: &mut W) -> io::Result<()> {
        writeln!(os, "class=ui::TouchscreenDevice id={}", self.id)?;
        writeln!(os, " size={}", self.size)?;
        writeln!(os, " touch_points={}", self.touch_points)?;
        writeln!(os, " has_stylus={}", u8::from(self.has_stylus))?;
        writeln!(
            os,
            " has_stylus_garage_switch={}",
            u8::from(self.has_stylus_garage_switch)
        )?;
        os.write_all(b"base ")?;
        self.base.describe_for_log(os)
    }
}

impl Deref for TouchscreenDevice {
    type Target = InputDevice;

    fn deref(&self) -> &InputDevice {
        &self.base
    }
}

impl DerefMut for TouchscreenDevice {
    fn deref_mut(&mut self) -> &mut InputDevice {
        &mut self.base
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const TEST_DESCRIPTION: &str = r#"class=ui::TouchscreenDevice id=123
 size=1001x3008
 touch_points=4
 has_stylus=0
 has_stylus_garage_switch=1
base class=ui::InputDevice id=123
 input_device_type=ui::InputDeviceType::INPUT_DEVICE_USB
 name="Name"
 phys="Phys"
 enabled=1
 suspected_keyboard_imposter=0
 suspected_mouse_imposter=0
 sys_path="/sys/some/path/event8"
 vendor_id=0012
 product_id=BE00
 version=18AF
"#;

    #[test]
    fn description() {
        let device = TouchscreenDevice::from_input_device(
            &InputDevice::with_details(
                123,
                InputDeviceType::INPUT_DEVICE_USB,
                "Name",
                "Phys",
                PathBuf::from("/sys/some/path/event8"),
                0x0012,
                0xBE00,
                0x18AF,
            ),
            Size::new(1001, 3008),
            4,
            false,
            true,
        );
        let mut os = Vec::new();
        assert!(device.describe_for_log(&mut os).is_ok());
        assert_eq!(String::from_utf8_lossy(&os), TEST_DESCRIPTION);
    }

    #[test]
    fn default_has_invalid_display_and_no_stylus() {
        let device = TouchscreenDevice::default();
        assert_eq!(device.touch_points, 0);
        assert!(!device.has_stylus);
        assert_eq!(device.target_display_id, INVALID_DISPLAY_ID);
    }
}
