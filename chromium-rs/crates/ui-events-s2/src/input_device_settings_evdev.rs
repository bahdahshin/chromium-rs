// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/events/ozone/evdev/input_device_settings_evdev.h` and `.cc`:
//! the settings of the evdev input devices, per device or shared.

use std::collections::BTreeMap;

use chromium_base::feature::FeatureList;
use ui_events_s1::ozone_features::ENABLE_INPUT_EVENT_LOGGING;

/// `kDefaultSensitivity`: the sensitivity that the settings start with.
pub const DEFAULT_SENSITIVITY: i32 = 3;

/// `kSharedSettingsDeviceId`: the key of the global settings, which are used
/// when per device settings are disabled.
const SHARED_SETTINGS_DEVICE_ID: i32 = -1;

/// The defaults of `TouchpadSettingsEvdev` that a getter returns for a device
/// without an entry. A getter does not store it.
static TOUCHPAD_SETTINGS_DEFAULT: TouchpadSettingsEvdev = TouchpadSettingsEvdev::DEFAULT;
/// The defaults of `MouseSettingsEvdev` that a getter returns for a device
/// without an entry. A getter does not store it.
static MOUSE_SETTINGS_DEFAULT: MouseSettingsEvdev = MouseSettingsEvdev::DEFAULT;
/// The defaults of `PointingStickSettingsEvdev` that a getter returns for a
/// device without an entry. A getter does not store it.
static POINTING_STICK_SETTINGS_DEFAULT: PointingStickSettingsEvdev =
    PointingStickSettingsEvdev::DEFAULT;

/// `ShouldEnablePerDeviceSettings`: per device settings are used on ChromeOS
/// only. `is_chromeos` says which of the two builds is being ported.
fn should_enable_per_device_settings(is_chromeos: bool) -> bool {
    is_chromeos
}

/// `MouseSettingsEvdev`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MouseSettingsEvdev {
    // The initial settings are not critical since they will be shortly be
    // changed to the user's preferences or the application's own defaults.
    pub reverse_scroll_enabled: bool,
    pub acceleration_enabled: bool,
    pub scroll_acceleration_enabled: bool,
    pub sensitivity: i32,
    pub scroll_sensitivity: i32,
}

impl MouseSettingsEvdev {
    /// The values that the member initializers of the C++ struct give.
    pub const DEFAULT: MouseSettingsEvdev = MouseSettingsEvdev {
        reverse_scroll_enabled: false,
        acceleration_enabled: true,
        scroll_acceleration_enabled: true,
        sensitivity: DEFAULT_SENSITIVITY,
        scroll_sensitivity: DEFAULT_SENSITIVITY,
    };
}

impl Default for MouseSettingsEvdev {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// `TouchpadSettingsEvdev`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TouchpadSettingsEvdev {
    // The initial settings are not critical since they will be shortly be
    // changed to the user's preferences or the application's own defaults.
    pub tap_to_click_enabled: bool,
    pub tap_dragging_enabled: bool,
    pub natural_scroll_enabled: bool,
    pub acceleration_enabled: bool,
    pub scroll_acceleration_enabled: bool,
    pub haptic_feedback_enabled: bool,
    pub sensitivity: i32,
    pub scroll_sensitivity: i32,
    pub haptic_click_sensitivity: i32,
}

impl TouchpadSettingsEvdev {
    /// The values that the member initializers of the C++ struct give.
    pub const DEFAULT: TouchpadSettingsEvdev = TouchpadSettingsEvdev {
        tap_to_click_enabled: true,
        tap_dragging_enabled: false,
        natural_scroll_enabled: false,
        acceleration_enabled: true,
        scroll_acceleration_enabled: true,
        haptic_feedback_enabled: true,
        sensitivity: DEFAULT_SENSITIVITY,
        scroll_sensitivity: DEFAULT_SENSITIVITY,
        haptic_click_sensitivity: DEFAULT_SENSITIVITY,
    };
}

impl Default for TouchpadSettingsEvdev {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// `PointingStickSettingsEvdev`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PointingStickSettingsEvdev {
    // The initial settings are not critical since they will be shortly be
    // changed to the user's preferences or the application's own defaults.
    pub acceleration_enabled: bool,
    pub sensitivity: i32,
}

impl PointingStickSettingsEvdev {
    /// The values that the member initializers of the C++ struct give.
    pub const DEFAULT: PointingStickSettingsEvdev = PointingStickSettingsEvdev {
        acceleration_enabled: true,
        sensitivity: DEFAULT_SENSITIVITY,
    };
}

impl Default for PointingStickSettingsEvdev {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// `InputDeviceSettingsEvdev`.
///
/// The C++ maps are `mutable` so that the const getters can add an entry. Here
/// a const getter returns the default without adding it: the two are not told
/// apart, since a default entry and a missing entry give the same values.
#[derive(Clone, Debug, PartialEq)]
pub struct InputDeviceSettingsEvdev {
    pub enable_per_device_settings: bool,
    // Pausing of tap to click applies to all touchpad devices.
    pub tap_to_click_paused: bool,
    // Three finger click applies to all touchpad devices.
    pub three_finger_click_enabled: bool,
    // Applies to all mice and pointing sticks.
    pub suspend_acceleration: bool,
    pub touch_event_logging_enabled: bool,
    // If false, all input is disabled.
    pub enable_devices: bool,
    pub enable_internal_touchpad: bool,
    pub enable_touch_screens: bool,
    pub enable_internal_keyboard_filter: bool,
    /// The `ui::DomCode` values of the keys that the internal keyboard filter
    /// lets through. Each entry is the `uint32_t` value of a DomCode.
    pub internal_keyboard_allowed_keys: Vec<u32>,
    pub blocked_modifiers_devices: Vec<i32>,

    touchpad_settings: BTreeMap<i32, TouchpadSettingsEvdev>,
    mouse_settings: BTreeMap<i32, MouseSettingsEvdev>,
    pointing_stick_settings: BTreeMap<i32, PointingStickSettingsEvdev>,
}

impl InputDeviceSettingsEvdev {
    /// The `InputDeviceSettingsEvdev()` constructor of the Linux build, with
    /// the default feature states.
    pub fn new() -> Self {
        Self::with_features(&FeatureList::default(), false)
    }

    /// The `InputDeviceSettingsEvdev()` constructor. `features` gives the
    /// states of the feature flags, which the C++ reads from the global
    /// `base::FeatureList`. `is_chromeos` selects the ChromeOS build.
    pub fn with_features(features: &FeatureList, is_chromeos: bool) -> Self {
        Self {
            enable_per_device_settings: should_enable_per_device_settings(is_chromeos),
            tap_to_click_paused: false,
            three_finger_click_enabled: false,
            suspend_acceleration: false,
            touch_event_logging_enabled: features.is_enabled(&ENABLE_INPUT_EVENT_LOGGING),
            enable_devices: true,
            enable_internal_touchpad: true,
            enable_touch_screens: true,
            enable_internal_keyboard_filter: false,
            internal_keyboard_allowed_keys: Vec::new(),
            blocked_modifiers_devices: Vec::new(),
            touchpad_settings: BTreeMap::new(),
            mouse_settings: BTreeMap::new(),
            pointing_stick_settings: BTreeMap::new(),
        }
    }

    /// `RemoveDeviceFromSettings`.
    pub fn remove_device_from_settings(&mut self, device_id: i32) {
        self.touchpad_settings.remove(&device_id);
        self.pointing_stick_settings.remove(&device_id);
        self.mouse_settings.remove(&device_id);
    }

    /// `GetTouchpadSettings()`, the shared settings, which are added if absent.
    pub fn get_touchpad_settings_mut(&mut self) -> &mut TouchpadSettingsEvdev {
        self.touchpad_settings
            .entry(SHARED_SETTINGS_DEVICE_ID)
            .or_default()
    }

    /// `GetTouchpadSettings() const`, the shared settings.
    pub fn get_touchpad_settings(&self) -> &TouchpadSettingsEvdev {
        self.touchpad_settings
            .get(&SHARED_SETTINGS_DEVICE_ID)
            .unwrap_or(&TOUCHPAD_SETTINGS_DEFAULT)
    }

    /// `GetMouseSettings()`, the shared settings, which are added if absent.
    pub fn get_mouse_settings_mut(&mut self) -> &mut MouseSettingsEvdev {
        self.mouse_settings
            .entry(SHARED_SETTINGS_DEVICE_ID)
            .or_default()
    }

    /// `GetMouseSettings() const`, the shared settings.
    pub fn get_mouse_settings(&self) -> &MouseSettingsEvdev {
        self.mouse_settings
            .get(&SHARED_SETTINGS_DEVICE_ID)
            .unwrap_or(&MOUSE_SETTINGS_DEFAULT)
    }

    /// `GetPointingStickSettings()`, the shared settings, which are added if
    /// absent.
    pub fn get_pointing_stick_settings_mut(&mut self) -> &mut PointingStickSettingsEvdev {
        self.pointing_stick_settings
            .entry(SHARED_SETTINGS_DEVICE_ID)
            .or_default()
    }

    /// `GetPointingStickSettings() const`, the shared settings.
    pub fn get_pointing_stick_settings(&self) -> &PointingStickSettingsEvdev {
        self.pointing_stick_settings
            .get(&SHARED_SETTINGS_DEVICE_ID)
            .unwrap_or(&POINTING_STICK_SETTINGS_DEFAULT)
    }

    /// `GetTouchpadSettings(int device_id)`. Without per device settings this
    /// is the shared entry. The entry is added if absent.
    pub fn get_touchpad_settings_for_device_mut(
        &mut self,
        device_id: i32,
    ) -> &mut TouchpadSettingsEvdev {
        if !self.enable_per_device_settings {
            return self.get_touchpad_settings_mut();
        }
        self.touchpad_settings.entry(device_id).or_default()
    }

    /// `GetTouchpadSettings(int device_id) const`.
    pub fn get_touchpad_settings_for_device(&self, device_id: i32) -> &TouchpadSettingsEvdev {
        if !self.enable_per_device_settings {
            return self.get_touchpad_settings();
        }
        self.touchpad_settings
            .get(&device_id)
            .unwrap_or(&TOUCHPAD_SETTINGS_DEFAULT)
    }

    /// `GetMouseSettings(int device_id)`. Without per device settings this is
    /// the shared entry. The entry is added if absent.
    pub fn get_mouse_settings_for_device_mut(&mut self, device_id: i32) -> &mut MouseSettingsEvdev {
        if !self.enable_per_device_settings {
            return self.get_mouse_settings_mut();
        }
        self.mouse_settings.entry(device_id).or_default()
    }

    /// `GetMouseSettings(int device_id) const`.
    pub fn get_mouse_settings_for_device(&self, device_id: i32) -> &MouseSettingsEvdev {
        if !self.enable_per_device_settings {
            return self.get_mouse_settings();
        }
        self.mouse_settings
            .get(&device_id)
            .unwrap_or(&MOUSE_SETTINGS_DEFAULT)
    }

    /// `GetPointingStickSettings(int device_id)`. Without per device settings
    /// this is the shared entry. The entry is added if absent.
    pub fn get_pointing_stick_settings_for_device_mut(
        &mut self,
        device_id: i32,
    ) -> &mut PointingStickSettingsEvdev {
        if !self.enable_per_device_settings {
            return self.get_pointing_stick_settings_mut();
        }
        self.pointing_stick_settings.entry(device_id).or_default()
    }

    /// `GetPointingStickSettings(int device_id) const`.
    pub fn get_pointing_stick_settings_for_device(
        &self,
        device_id: i32,
    ) -> &PointingStickSettingsEvdev {
        if !self.enable_per_device_settings {
            return self.get_pointing_stick_settings();
        }
        self.pointing_stick_settings
            .get(&device_id)
            .unwrap_or(&POINTING_STICK_SETTINGS_DEFAULT)
    }
}

impl Default for InputDeviceSettingsEvdev {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feature_list_with_input_event_logging() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&ENABLE_INPUT_EVENT_LOGGING, true);
        features
    }

    #[test]
    fn should_enable_per_device_settings_depends_on_the_build() {
        assert!(should_enable_per_device_settings(true));
        assert!(!should_enable_per_device_settings(false));
    }

    #[test]
    fn linux_constructor_uses_the_defaults() {
        let settings = InputDeviceSettingsEvdev::new();
        assert!(!settings.enable_per_device_settings);
        assert!(!settings.touch_event_logging_enabled);
        assert!(!settings.tap_to_click_paused);
        assert!(!settings.three_finger_click_enabled);
        assert!(!settings.suspend_acceleration);
        assert!(settings.enable_devices);
        assert!(settings.enable_internal_touchpad);
        assert!(settings.enable_touch_screens);
        assert!(!settings.enable_internal_keyboard_filter);
        assert!(settings.internal_keyboard_allowed_keys.is_empty());
        assert!(settings.blocked_modifiers_devices.is_empty());
    }

    #[test]
    fn chromeos_constructor_enables_per_device_settings() {
        let settings = InputDeviceSettingsEvdev::with_features(&FeatureList::default(), true);
        assert!(settings.enable_per_device_settings);
        assert!(!settings.touch_event_logging_enabled);
    }

    #[test]
    fn input_event_logging_comes_from_the_feature() {
        let features = feature_list_with_input_event_logging();
        let settings = InputDeviceSettingsEvdev::with_features(&features, false);
        assert!(settings.touch_event_logging_enabled);
        assert!(!settings.enable_per_device_settings);
    }

    #[test]
    fn default_settings_values() {
        assert_eq!(DEFAULT_SENSITIVITY, 3);
        assert_eq!(
            MouseSettingsEvdev::default(),
            MouseSettingsEvdev {
                reverse_scroll_enabled: false,
                acceleration_enabled: true,
                scroll_acceleration_enabled: true,
                sensitivity: 3,
                scroll_sensitivity: 3,
            }
        );
        assert_eq!(
            TouchpadSettingsEvdev::default(),
            TouchpadSettingsEvdev {
                tap_to_click_enabled: true,
                tap_dragging_enabled: false,
                natural_scroll_enabled: false,
                acceleration_enabled: true,
                scroll_acceleration_enabled: true,
                haptic_feedback_enabled: true,
                sensitivity: 3,
                scroll_sensitivity: 3,
                haptic_click_sensitivity: 3,
            }
        );
        assert_eq!(
            PointingStickSettingsEvdev::default(),
            PointingStickSettingsEvdev {
                acceleration_enabled: true,
                sensitivity: 3,
            }
        );
    }

    #[test]
    fn const_getters_return_defaults_when_nothing_is_stored() {
        let settings = InputDeviceSettingsEvdev::new();
        assert_eq!(
            settings.get_touchpad_settings(),
            &TouchpadSettingsEvdev::default()
        );
        assert_eq!(
            settings.get_mouse_settings(),
            &MouseSettingsEvdev::default()
        );
        assert_eq!(
            settings.get_pointing_stick_settings(),
            &PointingStickSettingsEvdev::default()
        );
        assert_eq!(
            settings.get_touchpad_settings_for_device(7),
            &TouchpadSettingsEvdev::default()
        );
    }

    #[test]
    fn shared_settings_are_used_without_per_device_settings() {
        let mut settings = InputDeviceSettingsEvdev::new();
        settings.get_mouse_settings_for_device_mut(5).sensitivity = 9;
        assert_eq!(settings.get_mouse_settings().sensitivity, 9);
        assert_eq!(settings.get_mouse_settings_for_device(5).sensitivity, 9);
        assert_eq!(settings.get_mouse_settings_for_device(6).sensitivity, 9);
    }

    #[test]
    fn per_device_settings_are_separate() {
        let mut settings = InputDeviceSettingsEvdev::with_features(&FeatureList::default(), true);
        settings
            .get_touchpad_settings_for_device_mut(5)
            .tap_dragging_enabled = true;
        settings
            .get_pointing_stick_settings_for_device_mut(5)
            .sensitivity = 8;
        assert!(
            settings
                .get_touchpad_settings_for_device(5)
                .tap_dragging_enabled
        );
        assert!(
            !settings
                .get_touchpad_settings_for_device(6)
                .tap_dragging_enabled
        );
        assert!(!settings.get_touchpad_settings().tap_dragging_enabled);
        assert_eq!(
            settings
                .get_pointing_stick_settings_for_device(5)
                .sensitivity,
            8
        );
        assert_eq!(
            settings
                .get_pointing_stick_settings_for_device(6)
                .sensitivity,
            3
        );
        assert_eq!(settings.get_pointing_stick_settings().sensitivity, 3);
    }

    #[test]
    fn shared_entry_and_device_entry_are_different_in_per_device_mode() {
        let mut settings = InputDeviceSettingsEvdev::with_features(&FeatureList::default(), true);
        settings.get_mouse_settings_mut().scroll_sensitivity = 11;
        assert_eq!(
            settings.get_mouse_settings_for_device(4).scroll_sensitivity,
            3
        );
        settings
            .get_mouse_settings_for_device_mut(4)
            .reverse_scroll_enabled = true;
        assert_eq!(settings.get_mouse_settings().scroll_sensitivity, 11);
        assert!(!settings.get_mouse_settings().reverse_scroll_enabled);
    }

    #[test]
    fn remove_device_from_settings_drops_only_that_device() {
        let mut settings = InputDeviceSettingsEvdev::with_features(&FeatureList::default(), true);
        settings
            .get_touchpad_settings_for_device_mut(1)
            .haptic_click_sensitivity = 2;
        settings
            .get_touchpad_settings_for_device_mut(2)
            .haptic_click_sensitivity = 4;
        settings.get_mouse_settings_for_device_mut(1).sensitivity = 7;
        settings
            .get_pointing_stick_settings_for_device_mut(1)
            .sensitivity = 6;
        settings.remove_device_from_settings(1);
        assert_eq!(
            settings
                .get_touchpad_settings_for_device(1)
                .haptic_click_sensitivity,
            3
        );
        assert_eq!(settings.get_mouse_settings_for_device(1).sensitivity, 3);
        assert_eq!(
            settings
                .get_pointing_stick_settings_for_device(1)
                .sensitivity,
            3
        );
        assert_eq!(
            settings
                .get_touchpad_settings_for_device(2)
                .haptic_click_sensitivity,
            4
        );
    }

    #[test]
    fn remove_device_id_minus_one_drops_the_shared_entry() {
        // The shared settings use the key -1, so removing it drops them.
        let mut settings = InputDeviceSettingsEvdev::new();
        settings.get_touchpad_settings_mut().sensitivity = 10;
        settings.remove_device_from_settings(-1);
        assert_eq!(settings.get_touchpad_settings().sensitivity, 3);
        settings.get_touchpad_settings_mut().sensitivity = 10;
        settings.remove_device_from_settings(0);
        assert_eq!(settings.get_touchpad_settings().sensitivity, 10);
    }

    #[test]
    fn copies_are_independent() {
        let mut settings = InputDeviceSettingsEvdev::with_features(&FeatureList::default(), true);
        settings.get_touchpad_settings_for_device_mut(3).sensitivity = 5;
        let copy = settings.clone();
        settings.get_touchpad_settings_for_device_mut(3).sensitivity = 6;
        assert_eq!(copy.get_touchpad_settings_for_device(3).sensitivity, 5);
        assert_eq!(settings.get_touchpad_settings_for_device(3).sensitivity, 6);
    }
}
