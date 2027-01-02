// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/devices/keyboard_device.h` and `.cc`: the state of a keyboard.

use std::ops::{Deref, DerefMut};
use std::path::PathBuf;

use ui_events_s1::input_device::{InputDevice, InputDeviceType};

/// `ui::KeyboardDevice`: an `InputDevice` with the keys that the keyboard
/// claims to have. The C++ base class is reached through `Deref`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeyboardDevice {
    /// The input device that this keyboard is.
    pub input_device: InputDevice,
    /// Whether or not the keyboard claims to have the assistant key.
    pub has_assistant_key: bool,
    /// Whether or not the keyboard claims to have the function key.
    pub has_function_key: bool,
}

impl KeyboardDevice {
    /// `KeyboardDevice(int id, InputDeviceType type, const std::string& name,
    /// bool has_assistant_key, bool has_function_key)`.
    pub fn new(
        id: i32,
        device_type: InputDeviceType,
        name: &str,
        has_assistant_key: bool,
        has_function_key: bool,
    ) -> Self {
        Self {
            input_device: InputDevice::new(id, device_type, name),
            has_assistant_key,
            has_function_key,
        }
    }

    /// The constructor of the C++ class that takes the phys, sys path and the
    /// USB identifiers as well.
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
        has_assistant_key: bool,
        has_function_key: bool,
    ) -> Self {
        Self {
            input_device: InputDevice::with_details(
                id,
                device_type,
                name,
                phys,
                sys_path,
                vendor,
                product,
                version,
            ),
            has_assistant_key,
            has_function_key,
        }
    }

    /// `explicit KeyboardDevice(InputDevice input_device, bool, bool)`.
    pub fn from_input_device(
        input_device: InputDevice,
        has_assistant_key: bool,
        has_function_key: bool,
    ) -> Self {
        Self {
            input_device,
            has_assistant_key,
            has_function_key,
        }
    }
}

impl Deref for KeyboardDevice {
    type Target = InputDevice;

    fn deref(&self) -> &InputDevice {
        &self.input_device
    }
}

impl DerefMut for KeyboardDevice {
    fn deref_mut(&mut self) -> &mut InputDevice {
        &mut self.input_device
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_an_invalid_keyboard() {
        let keyboard = KeyboardDevice::default();
        assert_eq!(keyboard.id, InputDevice::INVALID_ID);
        assert!(!keyboard.has_assistant_key);
        assert!(!keyboard.has_function_key);
    }

    #[test]
    fn keys_and_base_fields() {
        let keyboard =
            KeyboardDevice::new(7, InputDeviceType::INPUT_DEVICE_USB, "kbd", true, false);
        assert_eq!(keyboard.id, 7);
        assert_eq!(keyboard.name, "kbd");
        assert!(keyboard.has_assistant_key);
        assert!(!keyboard.has_function_key);
    }
}
