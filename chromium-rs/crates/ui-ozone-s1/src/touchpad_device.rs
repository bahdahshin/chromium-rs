// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/devices/touchpad_device.h` and `.cc`: `TouchpadDevice`, an
//! `InputDevice` that says whether the touchpad is haptic.

use std::ops::{Deref, DerefMut};
use std::path::PathBuf;

use ui_events_s1::input_device::{InputDevice, InputDeviceType};

/// `TouchpadDevice`: the base `InputDevice` (reached through `Deref`) and
/// whether the touchpad is a "haptic" touchpad.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TouchpadDevice {
    /// The `InputDevice` base class.
    pub base: InputDevice,
    /// Whether the touchpad is considered a "haptic" touchpad.
    pub is_haptic: bool,
}

impl TouchpadDevice {
    /// `TouchpadDevice()`: an invalid touchpad.
    pub fn new() -> Self {
        Self::default()
    }

    /// `TouchpadDevice(int id, InputDeviceType type, const std::string& name,
    /// bool is_haptic)`.
    pub fn with_id_type_name(
        id: i32,
        device_type: InputDeviceType,
        name: &str,
        is_haptic: bool,
    ) -> Self {
        TouchpadDevice {
            base: InputDevice::new(id, device_type, name),
            is_haptic,
        }
    }

    /// `TouchpadDevice(int id, InputDeviceType type, const std::string& name,
    /// const std::string& phys, const base::FilePath& sys_path, uint16_t
    /// vendor, uint16_t product, uint16_t version, bool is_haptic)`.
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
        is_haptic: bool,
    ) -> Self {
        TouchpadDevice {
            base: InputDevice::with_details(
                id,
                device_type,
                name,
                phys,
                sys_path,
                vendor,
                product,
                version,
            ),
            is_haptic,
        }
    }

    /// `explicit TouchpadDevice(const InputDevice& input_device, bool
    /// is_haptic)`: copies the base device.
    pub fn from_input_device(input_device: &InputDevice, is_haptic: bool) -> Self {
        TouchpadDevice {
            base: input_device.clone(),
            is_haptic,
        }
    }
}

impl Deref for TouchpadDevice {
    type Target = InputDevice;

    fn deref(&self) -> &InputDevice {
        &self.base
    }
}

impl DerefMut for TouchpadDevice {
    fn deref_mut(&mut self) -> &mut InputDevice {
        &mut self.base
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_invalid_and_not_haptic() {
        let device = TouchpadDevice::new();
        assert_eq!(device.id, InputDevice::INVALID_ID);
        assert!(!device.is_haptic);
    }

    #[test]
    fn constructors_set_haptic_and_base_fields() {
        let device =
            TouchpadDevice::with_id_type_name(7, InputDeviceType::INPUT_DEVICE_USB, "Pad", true);
        assert_eq!(device.id, 7);
        assert_eq!(device.name, "Pad");
        assert!(device.is_haptic);

        let base = InputDevice::new(9, InputDeviceType::INPUT_DEVICE_BLUETOOTH, "B");
        let copy = TouchpadDevice::from_input_device(&base, false);
        assert_eq!(copy.id, 9);
        assert!(!copy.is_haptic);
        assert_eq!(copy.base, base);
    }
}
