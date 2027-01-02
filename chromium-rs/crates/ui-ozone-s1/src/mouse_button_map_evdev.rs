// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/ozone/evdev/mouse_button_map_evdev.h` and `.cc`: swaps the left
//! and right mouse buttons, per device or for all devices.
//!
//! The C++ constructor reads `BUILDFLAG(IS_CHROMEOS)` to decide whether
//! per-device settings are on. Both sides are here: `new_for_linux` has them
//! off, and `new_for_chromeos` has them on. The C++ unit tests need the
//! ChromeOS behaviour, so they use `new_for_chromeos`.

use std::collections::BTreeMap;

/// `BTN_LEFT` from `linux/input-event-codes.h` (0x110). The value was compared
/// with the system header `/usr/include/linux/input-event-codes.h`.
pub const BTN_LEFT: i32 = 0x110;

/// `BTN_RIGHT` from `linux/input-event-codes.h` (0x111). The value was compared
/// with the system header `/usr/include/linux/input-event-codes.h`.
pub const BTN_RIGHT: i32 = 0x111;

/// The id that stands for the settings shared by all devices.
const SHARED_DEVICE_SETTINGS_ID: i32 = -1;

/// `MouseButtonMapEvdev`.
#[derive(Debug)]
pub struct MouseButtonMapEvdev {
    enable_per_device_settings: bool,
    primary_button_right_map: BTreeMap<i32, bool>,
}

impl MouseButtonMapEvdev {
    /// `MouseButtonMapEvdev()` in a non-ChromeOS build: per-device settings
    /// are off.
    pub fn new_for_linux() -> Self {
        Self::with_per_device_settings(false)
    }

    /// `MouseButtonMapEvdev()` in a ChromeOS build: per-device settings are on.
    pub fn new_for_chromeos() -> Self {
        Self::with_per_device_settings(true)
    }

    /// Builds the map with the given setting for per-device settings. The C++
    /// `ShouldEnablePerDeviceSettings()` is `is_chromeos` here.
    pub fn with_per_device_settings(enable_per_device_settings: bool) -> Self {
        MouseButtonMapEvdev {
            enable_per_device_settings,
            primary_button_right_map: BTreeMap::new(),
        }
    }

    /// `SetPrimaryButtonRight`. Swaps the left and right buttons for
    /// `device_id`. If `device_id` is `None`, or per-device settings are off,
    /// the setting is the shared one.
    pub fn set_primary_button_right(&mut self, device_id: Option<i32>, primary_button_right: bool) {
        let device_id = match device_id {
            Some(id) if self.enable_per_device_settings => id,
            _ => SHARED_DEVICE_SETTINGS_ID,
        };
        self.primary_button_right_map
            .insert(device_id, primary_button_right);
    }

    /// `GetMappedButton`: the button that `button` stands for on `device_id`.
    pub fn get_mapped_button(&self, device_id: i32, button: u16) -> i32 {
        let device_id = if self.enable_per_device_settings {
            device_id
        } else {
            SHARED_DEVICE_SETTINGS_ID
        };
        let button = i32::from(button);
        match self.primary_button_right_map.get(&device_id) {
            Some(true) => {
                if button == BTN_LEFT {
                    BTN_RIGHT
                } else if button == BTN_RIGHT {
                    BTN_LEFT
                } else {
                    button
                }
            }
            _ => button,
        }
    }

    /// `RemoveDeviceFromSettings`: removes the saved setting of `device_id`.
    /// Does nothing if per-device settings are off.
    pub fn remove_device_from_settings(&mut self, device_id: i32) {
        if !self.enable_per_device_settings {
            return;
        }
        self.primary_button_right_map.remove(&device_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEVICE_ID_1: i32 = 1001;
    const DEVICE_ID_2: i32 = 1002;

    // The ChromeOS behaviour, with per-device settings on. The C++ test makes a
    // ScopedFeatureList, which enables nothing, so it is not needed here.
    #[test]
    fn per_device_mapping() {
        let mut mouse_button_map = MouseButtonMapEvdev::new_for_chromeos();

        // By default, should be identity map.
        assert_eq!(
            BTN_LEFT,
            mouse_button_map.get_mapped_button(DEVICE_ID_1, 0x110)
        );
        assert_eq!(
            BTN_LEFT,
            mouse_button_map.get_mapped_button(DEVICE_ID_2, 0x110)
        );

        mouse_button_map.set_primary_button_right(Some(DEVICE_ID_1), true);
        assert_eq!(
            BTN_RIGHT,
            mouse_button_map.get_mapped_button(DEVICE_ID_1, 0x110)
        );
        assert_eq!(
            BTN_LEFT,
            mouse_button_map.get_mapped_button(DEVICE_ID_2, 0x110)
        );

        mouse_button_map.set_primary_button_right(Some(DEVICE_ID_2), true);
        assert_eq!(
            BTN_RIGHT,
            mouse_button_map.get_mapped_button(DEVICE_ID_1, 0x110)
        );
        assert_eq!(
            BTN_RIGHT,
            mouse_button_map.get_mapped_button(DEVICE_ID_2, 0x110)
        );

        mouse_button_map.set_primary_button_right(Some(DEVICE_ID_2), false);
        assert_eq!(
            BTN_RIGHT,
            mouse_button_map.get_mapped_button(DEVICE_ID_1, 0x110)
        );
        assert_eq!(
            BTN_LEFT,
            mouse_button_map.get_mapped_button(DEVICE_ID_2, 0x110)
        );
    }

    #[test]
    fn remove_device_from_settings() {
        let mut mouse_button_map = MouseButtonMapEvdev::new_for_chromeos();

        mouse_button_map.set_primary_button_right(Some(DEVICE_ID_1), true);
        assert_eq!(
            BTN_RIGHT,
            mouse_button_map.get_mapped_button(DEVICE_ID_1, 0x110)
        );

        // When removed, it should go back to the default.
        mouse_button_map.remove_device_from_settings(DEVICE_ID_1);
        assert_eq!(
            BTN_LEFT,
            mouse_button_map.get_mapped_button(DEVICE_ID_1, 0x110)
        );
    }

    #[test]
    fn linux_uses_shared_settings_for_every_device() {
        let mut mouse_button_map = MouseButtonMapEvdev::new_for_linux();
        mouse_button_map.set_primary_button_right(Some(DEVICE_ID_1), true);
        assert_eq!(
            BTN_RIGHT,
            mouse_button_map.get_mapped_button(DEVICE_ID_2, 0x110)
        );
        mouse_button_map.remove_device_from_settings(DEVICE_ID_1);
        assert_eq!(
            BTN_RIGHT,
            mouse_button_map.get_mapped_button(DEVICE_ID_2, 0x110)
        );
        assert_eq!(
            0x112,
            mouse_button_map.get_mapped_button(DEVICE_ID_2, 0x112)
        );
    }
}
