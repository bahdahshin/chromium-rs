// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/devices/gamepad_device.h` and `.cc`: a gamepad, with its axes.
//!
//! `GamepadDevice` derives from `InputDevice` in C++. Here the base is the
//! field `base`, as the touchscreen and touchpad devices of `ui-ozone-s1` do.

use ui_events_s1::input_device::InputDevice;

/// `GamepadDevice::Axis`: an axis of a gamepad, e.g. an analog thumb stick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Axis {
    /// Gamepad axis index. Corresponds to `raw_code_` of `GamepadEvent`.
    pub code: u16,
    /// See `input_absinfo` for the definition of these fields.
    pub min_value: i32,
    pub max_value: i32,
    pub flat: i32,
    pub fuzz: i32,
    pub resolution: i32,
}

/// `ui::GamepadDevice`.
#[derive(Clone, Debug, PartialEq)]
pub struct GamepadDevice {
    /// The `InputDevice` base class.
    pub base: InputDevice,
    /// Axes the gamepad has, e.g. analog thumb sticks.
    pub axes: Vec<Axis>,
    /// Whether the gamepad device supports rumble type force feedback.
    pub supports_vibration_rumble: bool,
}

impl GamepadDevice {
    /// `GamepadDevice(input_device, axes, supports_rumble)`.
    pub fn new(input_device: InputDevice, axes: Vec<Axis>, supports_rumble: bool) -> Self {
        Self {
            base: input_device,
            axes,
            supports_vibration_rumble: supports_rumble,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_axes_and_the_rumble_flag() {
        let axes = vec![Axis {
            code: 3,
            min_value: -128,
            max_value: 127,
            flat: 0,
            fuzz: 0,
            resolution: 0,
        }];
        let device = GamepadDevice::new(InputDevice::default(), axes.clone(), true);
        assert_eq!(device.axes, axes);
        assert!(device.supports_vibration_rumble);
        assert_eq!(device.clone(), device);
    }
}
