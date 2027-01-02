// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/keyboard_brightness_control_delegate.h`.

/// What triggered a keyboard brightness change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyboardBrightnessChangeSource {
    QuickSettings = 0,
    SettingsApp = 1,
    RestoredFromUserPref = 2,
}

impl KeyboardBrightnessChangeSource {
    /// The largest value, `kMaxValue` in C++.
    pub const MAX_VALUE: Self = Self::RestoredFromUserPref;
}

/// What changed the keyboard ambient light sensor state.
///
/// Changing keyboard brightness can also disable the sensor. That change is
/// made by the platform, not by
/// [`KeyboardBrightnessControlDelegate::handle_set_keyboard_ambient_light_sensor_enabled`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyboardAmbientLightSensorEnabledChangeSource {
    SettingsApp = 0,
    RestoredFromUserPref = 1,
    SystemReenabled = 2,
}

impl KeyboardAmbientLightSensorEnabledChangeSource {
    /// The largest value, `kMaxValue` in C++.
    pub const MAX_VALUE: Self = Self::SystemReenabled;
}

/// Delegate for controlling the keyboard brightness.
pub trait KeyboardBrightnessControlDelegate {
    /// Handles an accelerator-driven request to decrease the keyboard brightness.
    fn handle_keyboard_brightness_down(&self);

    /// Handles an accelerator-driven request to increase the keyboard brightness.
    fn handle_keyboard_brightness_up(&self);

    /// Requests that the keyboard backlight be turned on or off.
    fn handle_toggle_keyboard_backlight(&self);

    /// Requests that the keyboard brightness be set to `percent`, in the range
    /// `[0.0, 100.0]`. `gradual` specifies whether the transition to the new
    /// brightness should be animated or instantaneous.
    fn handle_set_keyboard_brightness(
        &self,
        percent: f64,
        gradual: bool,
        source: KeyboardBrightnessChangeSource,
    );

    /// Asynchronously calls `callback` with the current brightness, in the
    /// range `[0.0, 100.0]`. In case of error, it is called with `None`.
    fn handle_get_keyboard_brightness(&self, callback: Box<dyn FnOnce(Option<f64>)>);

    /// Sets whether the ambient light sensor should be used in keyboard
    /// brightness calculations.
    fn handle_set_keyboard_ambient_light_sensor_enabled(
        &self,
        enabled: bool,
        source: KeyboardAmbientLightSensorEnabledChangeSource,
    );

    /// Asynchronously calls `callback` with the keyboard ambient light sensor
    /// enabled status. In case of error, it is called with `None`.
    fn handle_get_keyboard_ambient_light_sensor_enabled(
        &self,
        callback: Box<dyn FnOnce(Option<bool>)>,
    );
}
