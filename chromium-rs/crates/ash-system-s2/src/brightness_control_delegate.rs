// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/brightness_control_delegate.h`.

/// Delegate for controlling the brightness.
pub trait BrightnessControlDelegate {
    /// Handles an accelerator-driven request to decrease the screen brightness.
    fn handle_brightness_down(&self);

    /// Handles an accelerator-driven request to increase the screen brightness.
    fn handle_brightness_up(&self);

    /// Requests that the brightness be set to `percent`, in the range
    /// `[0.0, 100.0]`. `gradual` specifies whether the transition to the new
    /// brightness should be animated or instantaneous. `source` indicates what
    /// is causing this brightness change.
    fn set_brightness_percent(&self, percent: f64, gradual: bool, source: BrightnessChangeSource);

    /// Asynchronously calls `callback` with the current brightness, in the
    /// range `[0.0, 100.0]`. In case of error, it is called with `None`.
    fn get_brightness_percent(&self, callback: Box<dyn FnOnce(Option<f64>)>);

    /// Sets whether the ambient light sensor should be used in brightness
    /// calculations.
    fn set_ambient_light_sensor_enabled(
        &self,
        enabled: bool,
        source: AmbientLightSensorEnabledChangeSource,
    );

    /// Asynchronously calls `callback` with `true` if the ambient light sensor
    /// is enabled. In case of error, it is called with `None`.
    fn get_ambient_light_sensor_enabled(&self, callback: Box<dyn FnOnce(Option<bool>)>);

    /// Asynchronously calls `callback` with `true` if the device has at least
    /// one ambient light sensor. In case of error, it is called with `None`.
    fn has_ambient_light_sensor(&self, callback: Box<dyn FnOnce(Option<bool>)>);
}

/// What triggered a brightness change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BrightnessChangeSource {
    Unknown = 0,
    QuickSettings = 1,
    SettingsApp = 2,
    RestoredFromUserPref = 3,
}

impl BrightnessChangeSource {
    /// The largest value, `kMaxValue` in C++.
    pub const MAX_VALUE: Self = Self::RestoredFromUserPref;
}

/// What changed the ambient light sensor state.
///
/// Changing brightness can also disable the ambient light sensor. That change
/// is made by the platform, not by
/// [`BrightnessControlDelegate::set_ambient_light_sensor_enabled`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AmbientLightSensorEnabledChangeSource {
    SettingsApp = 0,
    RestoredFromUserPref = 1,
    SystemReenabled = 2,
}

impl AmbientLightSensorEnabledChangeSource {
    /// The largest value, `kMaxValue` in C++.
    pub const MAX_VALUE: Self = Self::SystemReenabled;
}
