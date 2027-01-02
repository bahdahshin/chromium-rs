// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/gamepad/gamepad_standard_mappings.h` and
//! `device/gamepad/gamepad_standard_mappings.cc`.
//!
//! `GetGamepadStandardMappingFunction` is declared in the header and defined in
//! `gamepad_standard_mappings_linux.cc`, which is not in this slice. It is not
//! ported here. The mapping functions and helpers of the header are.

use crate::gamepad::{Gamepad, GamepadButton, GamepadButtonType, GamepadMapping};

/// `GamepadBusType`: the transport a gamepad is connected through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GamepadBusType {
    #[default]
    Unknown,
    Usb,
    Bluetooth,
}

/// `GamepadDriver`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GamepadDriver {
    #[default]
    Unknown,
    Xpad,
}

/// `GamepadStandardMappingFunction`: maps `original` into `mapped`.
pub type GamepadStandardMappingFunction = fn(&Gamepad, &mut Gamepad);

// This defines our canonical mapping order for gamepad-like devices. If these
// items cannot all be satisfied, it is a case-by-case judgement as to whether
// it is better to leave the device unmapped, or to partially map it. In
// general, err towards leaving it *unmapped* so that content can handle
// appropriately.
// `CanonicalButtonIndex`. These are indices into `Gamepad::buttons`.
pub const BUTTON_INDEX_PRIMARY: usize = 0;
pub const BUTTON_INDEX_SECONDARY: usize = 1;
pub const BUTTON_INDEX_TERTIARY: usize = 2;
pub const BUTTON_INDEX_QUATERNARY: usize = 3;
pub const BUTTON_INDEX_LEFT_SHOULDER: usize = 4;
pub const BUTTON_INDEX_RIGHT_SHOULDER: usize = 5;
pub const BUTTON_INDEX_LEFT_TRIGGER: usize = 6;
pub const BUTTON_INDEX_RIGHT_TRIGGER: usize = 7;
pub const BUTTON_INDEX_BACK_SELECT: usize = 8;
pub const BUTTON_INDEX_START: usize = 9;
pub const BUTTON_INDEX_LEFT_THUMBSTICK: usize = 10;
pub const BUTTON_INDEX_RIGHT_THUMBSTICK: usize = 11;
pub const BUTTON_INDEX_DPAD_UP: usize = 12;
pub const BUTTON_INDEX_DPAD_DOWN: usize = 13;
pub const BUTTON_INDEX_DPAD_LEFT: usize = 14;
pub const BUTTON_INDEX_DPAD_RIGHT: usize = 15;
pub const BUTTON_INDEX_META: usize = 16;
pub const BUTTON_INDEX_COUNT: usize = 17;

// `XboxSeriesXButtons`. The Xbox Series X has an extra share button.
pub const XBOX_SERIES_X_BUTTON_SHARE: usize = BUTTON_INDEX_COUNT;
pub const XBOX_SERIES_X_BUTTON_COUNT: usize = BUTTON_INDEX_COUNT + 1;

// `CanonicalAxisIndex`.
pub const AXIS_INDEX_LEFT_STICK_X: usize = 0;
pub const AXIS_INDEX_LEFT_STICK_Y: usize = 1;
pub const AXIS_INDEX_RIGHT_STICK_X: usize = 2;
pub const AXIS_INDEX_RIGHT_STICK_Y: usize = 3;
pub const AXIS_INDEX_COUNT: usize = 4;

// `SwitchProButtons`. The Switch Pro controller has a Capture button that has no
// equivalent in the Standard Gamepad.
pub const SWITCH_PRO_BUTTON_CAPTURE: usize = BUTTON_INDEX_COUNT;
pub const SWITCH_PRO_BUTTON_COUNT: usize = BUTTON_INDEX_COUNT + 1;

// `DualSenseButtons`. The DualSense controller has a Touchpad button that has
// no equivalent in the Standard Gamepad.
pub const DUAL_SENSE_BUTTON_TOUCHPAD: usize = BUTTON_INDEX_COUNT;
pub const DUAL_SENSE_BUTTON_COUNT: usize = BUTTON_INDEX_COUNT + 1;

// `Dualshock4Buttons`. The DualShock 4 controller has a Touchpad button that has
// no equivalent in the Standard Gamepad.
pub const DUALSHOCK_BUTTON_TOUCHPAD: usize = BUTTON_INDEX_COUNT;
pub const DUALSHOCK_BUTTON_COUNT: usize = BUTTON_INDEX_COUNT + 1;

/// Inputs within this distance of zero are not counted as pressed.
const BUTTON_AXIS_DEADZONE: f32 = 0.01;

/// Makes a button from a value in [0, 1]. The button is pressed above the
/// XInput deadzone, and touched above zero.
fn value_to_button(value: f32) -> GamepadButton {
    let pressed = value > GamepadButton::DEFAULT_BUTTON_PRESSED_THRESHOLD;
    let touched = value > 0.0;
    GamepadButton::new(pressed, touched, f64::from(value))
}

/// `AxisToButton`: an axis in [-1, 1] as a button, with -1 at 0 and 1 at 1.
pub fn axis_to_button(input: f32) -> GamepadButton {
    let value = (input + 1.0) / 2.0;
    value_to_button(value)
}

/// `AxisNegativeAsButton`: the negative part of an axis as a button.
pub fn axis_negative_as_button(input: f32) -> GamepadButton {
    let value = if input < -BUTTON_AXIS_DEADZONE {
        -input
    } else {
        0.0
    };
    value_to_button(value)
}

/// `AxisPositiveAsButton`: the positive part of an axis as a button.
pub fn axis_positive_as_button(input: f32) -> GamepadButton {
    let value = if input > BUTTON_AXIS_DEADZONE {
        input
    } else {
        0.0
    };
    value_to_button(value)
}

/// `ButtonFromButtonAndAxis`: the pressed and touched state of `button`, with a
/// value from `axis` in [-1, 1].
pub fn button_from_button_and_axis(button: GamepadButton, axis: f32) -> GamepadButton {
    let value = (axis + 1.0) / 2.0;
    GamepadButton::new(button.pressed, button.touched, f64::from(value))
}

/// `NullButton`: a button that the gamepad does not have.
pub fn null_button() -> GamepadButton {
    GamepadButton::default()
}

/// `DpadFromAxis`: sets the four D-pad buttons from one axis. The axis is -1 for
/// up and increases clockwise to 1, which is up and left. It is larger than 1
/// when nothing is pressed. At start up it can be 0 for no data.
pub fn dpad_from_axis(mapped: &mut Gamepad, dir: f32) {
    let mut up = false;
    let mut right = false;
    let mut down = false;
    let mut left = false;

    if dir != 0.0 {
        up = (-1.0..-0.7).contains(&dir) || (0.95..=1.0).contains(&dir);
        right = (-0.75..-0.1).contains(&dir);
        down = (-0.2..0.45).contains(&dir);
        left = (0.4..=1.0).contains(&dir);
    }

    mapped.buttons[BUTTON_INDEX_DPAD_UP] = GamepadButton::new(up, up, if up { 1.0 } else { 0.0 });
    mapped.buttons[BUTTON_INDEX_DPAD_RIGHT] =
        GamepadButton::new(right, right, if right { 1.0 } else { 0.0 });
    mapped.buttons[BUTTON_INDEX_DPAD_DOWN] =
        GamepadButton::new(down, down, if down { 1.0 } else { 0.0 });
    mapped.buttons[BUTTON_INDEX_DPAD_LEFT] =
        GamepadButton::new(left, left, if left { 1.0 } else { 0.0 });
}

/// `SetStandardGamepadButtonTypes`: on a standard gamepad, the used buttons of
/// the canonical layout get the standard type. Slots that are filled with
/// `NullButton()` stay non-standard, and so do the extended buttons.
pub fn set_standard_gamepad_button_types(gamepad: &mut Gamepad) {
    if gamepad.mapping != GamepadMapping::Standard {
        return;
    }

    let length = (gamepad.buttons_length as usize).min(BUTTON_INDEX_COUNT);
    for button in gamepad.buttons.iter_mut().take(length) {
        button.r#type = if button.used {
            GamepadButtonType::Standard
        } else {
            GamepadButtonType::NonStandard
        };
    }
}

/// `RenormalizeAndClampAxis`: maps `value` from [min, max] to [-1, 1], and clamps.
pub fn renormalize_and_clamp_axis(value: f32, min: f32, max: f32) -> f32 {
    let value = (2.0 * (value - min) / (max - min)) - 1.0;
    value.clamp(-1.0, 1.0)
}

/// `MapperSwitchPro`: the Switch Pro controller, with its Capture button.
pub fn mapper_switch_pro(input: &Gamepad, mapped: &mut Gamepad) {
    *mapped = *input;
    mapped.buttons_length = SWITCH_PRO_BUTTON_COUNT as u32;
    mapped.axes_length = AXIS_INDEX_COUNT as u32;
}

/// `MapperSwitchJoyCon`: one Joy-Con, with two axes.
pub fn mapper_switch_joy_con(input: &Gamepad, mapped: &mut Gamepad) {
    *mapped = *input;
    mapped.buttons_length = BUTTON_INDEX_COUNT as u32;
    mapped.axes_length = 2;
}

/// `MapperSwitchComposite`: two Joy-Cons combined into one virtual gamepad. Some
/// buttons have no equivalent in the Standard Gamepad, and are exposed as extra
/// buttons after the standard ones:
/// * Capture button (Joy-Con L):  BUTTON_INDEX_COUNT
/// * SL (Joy-Con L):              BUTTON_INDEX_COUNT + 1
/// * SR (Joy-Con L):              BUTTON_INDEX_COUNT + 2
/// * SL (Joy-Con R):              BUTTON_INDEX_COUNT + 3
/// * SR (Joy-Con R):              BUTTON_INDEX_COUNT + 4
pub fn mapper_switch_composite(input: &Gamepad, mapped: &mut Gamepad) {
    const SWITCH_COMPOSITE_EXTRA_BUTTON_COUNT: usize = 5;
    *mapped = *input;
    mapped.buttons_length = (BUTTON_INDEX_COUNT + SWITCH_COMPOSITE_EXTRA_BUTTON_COUNT) as u32;
    mapped.axes_length = AXIS_INDEX_COUNT as u32;
}

/// `Mapper2Axes8Keys`: "DragonRise" firmware, which exposes 8 buttons and 2 axes
/// for the D-pad.
pub fn mapper_2axes_8keys(input: &Gamepad, mapped: &mut Gamepad) {
    *mapped = *input;
    mapped.buttons[BUTTON_INDEX_PRIMARY] = input.buttons[2];
    mapped.buttons[BUTTON_INDEX_SECONDARY] = input.buttons[1];
    mapped.buttons[BUTTON_INDEX_TERTIARY] = input.buttons[3];
    mapped.buttons[BUTTON_INDEX_QUATERNARY] = input.buttons[0];
    mapped.buttons[BUTTON_INDEX_DPAD_UP] = axis_negative_as_button(input.axes[1] as f32);
    mapped.buttons[BUTTON_INDEX_DPAD_DOWN] = axis_positive_as_button(input.axes[1] as f32);
    mapped.buttons[BUTTON_INDEX_DPAD_LEFT] = axis_negative_as_button(input.axes[0] as f32);
    mapped.buttons[BUTTON_INDEX_DPAD_RIGHT] = axis_positive_as_button(input.axes[0] as f32);

    // Missing buttons
    mapped.buttons[BUTTON_INDEX_LEFT_TRIGGER] = null_button();
    mapped.buttons[BUTTON_INDEX_RIGHT_TRIGGER] = null_button();
    mapped.buttons[BUTTON_INDEX_LEFT_THUMBSTICK] = null_button();
    mapped.buttons[BUTTON_INDEX_RIGHT_THUMBSTICK] = null_button();
    mapped.buttons[BUTTON_INDEX_META] = null_button();

    mapped.buttons_length = (BUTTON_INDEX_COUNT - 1) as u32;
    mapped.axes_length = 0;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The part of `GamepadPadStateProvider::MapAndSanitizeGamepadData` that the
    /// tests need, with `sanitize` false and no mapping function. The C++ class
    /// is in `gamepad_pad_state_provider.cc`, which is not in this slice. The
    /// call of `SetStandardGamepadButtonTypes` is the function of this slice.
    fn map_gamepad_data(input: &Gamepad) -> Gamepad {
        if !input.connected {
            return Gamepad::default();
        }
        let mut pad = *input;
        set_standard_gamepad_button_types(&mut pad);
        pad.connected = true;
        pad
    }

    /// `GamepadStandardMappingsTest.StandardButtonTypesSkipNullButtons`.
    #[test]
    fn standard_button_types_skip_null_buttons() {
        let mut gamepad = Gamepad {
            connected: true,
            mapping: GamepadMapping::Standard,
            buttons_length: BUTTON_INDEX_COUNT as u32,
            ..Gamepad::default()
        };

        gamepad.buttons[BUTTON_INDEX_PRIMARY] = GamepadButton::new(false, false, 0.0);
        gamepad.buttons[BUTTON_INDEX_SECONDARY] = GamepadButton::default();

        let mapped = map_gamepad_data(&gamepad);
        assert_eq!(
            mapped.buttons[BUTTON_INDEX_PRIMARY].r#type,
            GamepadButtonType::Standard
        );
        assert_eq!(
            mapped.buttons[BUTTON_INDEX_SECONDARY].r#type,
            GamepadButtonType::NonStandard
        );
    }

    /// `GamepadStandardMappingsTest.StandardButtonTypesSkipExtendedButtons`.
    #[test]
    fn standard_button_types_skip_extended_buttons() {
        let mut gamepad = Gamepad {
            connected: true,
            mapping: GamepadMapping::Standard,
            buttons_length: (BUTTON_INDEX_COUNT + 1) as u32,
            ..Gamepad::default()
        };

        for button in gamepad.buttons.iter_mut().take(BUTTON_INDEX_COUNT + 1) {
            *button = GamepadButton::new(false, false, 0.0);
        }

        let mapped = map_gamepad_data(&gamepad);
        assert_eq!(
            mapped.buttons[BUTTON_INDEX_COUNT - 1].r#type,
            GamepadButtonType::Standard
        );
        assert_eq!(
            mapped.buttons[BUTTON_INDEX_COUNT].r#type,
            GamepadButtonType::NonStandard
        );
    }

    #[test]
    fn button_types_need_the_standard_mapping() {
        let mut gamepad = Gamepad {
            buttons_length: BUTTON_INDEX_COUNT as u32,
            ..Gamepad::default()
        };
        gamepad.buttons[0] = GamepadButton::new(true, true, 1.0);
        set_standard_gamepad_button_types(&mut gamepad);
        assert_eq!(gamepad.buttons[0].r#type, GamepadButtonType::NonStandard);
        gamepad.mapping = GamepadMapping::Standard;
        set_standard_gamepad_button_types(&mut gamepad);
        assert_eq!(gamepad.buttons[0].r#type, GamepadButtonType::Standard);
    }

    #[test]
    fn axis_to_button_maps_minus_one_to_zero_and_one_to_one() {
        let rest = axis_to_button(-1.0);
        assert!(!rest.pressed);
        assert!(!rest.touched);
        assert_eq!(rest.value, 0.0);
        assert!(rest.used);

        let full = axis_to_button(1.0);
        assert!(full.pressed);
        assert!(full.touched);
        assert_eq!(full.value, 1.0);

        let middle = axis_to_button(0.0);
        assert_eq!(middle.value, 0.5);
    }

    #[test]
    fn axis_as_button_respects_the_deadzone() {
        assert_eq!(axis_negative_as_button(-0.005).value, 0.0);
        assert!(!axis_negative_as_button(-0.005).touched);
        assert_eq!(axis_negative_as_button(-0.5).value, f64::from(0.5_f32));
        assert!(axis_negative_as_button(-0.5).pressed);
        assert_eq!(axis_negative_as_button(0.5).value, 0.0);

        assert_eq!(axis_positive_as_button(0.005).value, 0.0);
        assert_eq!(axis_positive_as_button(0.5).value, f64::from(0.5_f32));
        assert_eq!(axis_positive_as_button(-0.5).value, 0.0);

        // Above the deadzone but below the pressed threshold: touched, not pressed.
        let light = axis_positive_as_button(0.02);
        assert!(light.touched);
        assert!(!light.pressed);
    }

    #[test]
    fn button_from_button_and_axis_keeps_the_state_of_the_button() {
        let button = GamepadButton::new(true, false, 0.0);
        let mapped = button_from_button_and_axis(button, 1.0);
        assert!(mapped.used);
        assert!(mapped.pressed);
        assert!(!mapped.touched);
        assert_eq!(mapped.value, 1.0);
        assert_eq!(null_button(), GamepadButton::default());
    }

    #[test]
    fn dpad_from_axis_at_rest_and_in_each_direction() {
        let mut mapped = Gamepad::default();
        dpad_from_axis(&mut mapped, 0.0);
        assert!(!mapped.buttons[BUTTON_INDEX_DPAD_UP].pressed);
        assert!(mapped.buttons[BUTTON_INDEX_DPAD_UP].used);

        dpad_from_axis(&mut mapped, -1.0);
        assert!(mapped.buttons[BUTTON_INDEX_DPAD_UP].pressed);
        assert!(!mapped.buttons[BUTTON_INDEX_DPAD_LEFT].pressed);
        assert_eq!(mapped.buttons[BUTTON_INDEX_DPAD_UP].value, 1.0);

        dpad_from_axis(&mut mapped, 0.5);
        assert!(mapped.buttons[BUTTON_INDEX_DPAD_LEFT].pressed);
        assert!(!mapped.buttons[BUTTON_INDEX_DPAD_UP].pressed);

        dpad_from_axis(&mut mapped, 0.2);
        assert!(mapped.buttons[BUTTON_INDEX_DPAD_DOWN].pressed);
        assert!(!mapped.buttons[BUTTON_INDEX_DPAD_LEFT].pressed);

        dpad_from_axis(&mut mapped, -0.5);
        assert!(mapped.buttons[BUTTON_INDEX_DPAD_RIGHT].pressed);
        assert!(!mapped.buttons[BUTTON_INDEX_DPAD_DOWN].pressed);

        // Nothing is pressed when the axis is larger than one.
        dpad_from_axis(&mut mapped, 1.5);
        assert!(!mapped.buttons[BUTTON_INDEX_DPAD_LEFT].pressed);
        assert!(!mapped.buttons[BUTTON_INDEX_DPAD_UP].pressed);
    }

    #[test]
    fn renormalize_and_clamp_axis_maps_and_clamps() {
        assert_eq!(renormalize_and_clamp_axis(0.5, 0.0, 1.0), 0.0);
        assert_eq!(renormalize_and_clamp_axis(0.0, 0.0, 1.0), -1.0);
        assert_eq!(renormalize_and_clamp_axis(1.0, 0.0, 1.0), 1.0);
        assert_eq!(renormalize_and_clamp_axis(2.0, 0.0, 1.0), 1.0);
        assert_eq!(renormalize_and_clamp_axis(-2.0, 0.0, 1.0), -1.0);
    }

    #[test]
    fn mapper_switch_pro_sets_its_lengths() {
        let input = Gamepad {
            connected: true,
            buttons_length: 3,
            axes_length: 1,
            ..Gamepad::default()
        };
        let mut mapped = Gamepad::default();
        mapper_switch_pro(&input, &mut mapped);
        assert_eq!(mapped.buttons_length, SWITCH_PRO_BUTTON_COUNT as u32);
        assert_eq!(mapped.axes_length, AXIS_INDEX_COUNT as u32);
        assert!(mapped.connected);
    }

    #[test]
    fn mapper_switch_joy_con_has_two_axes() {
        let input = Gamepad::default();
        let mut mapped = Gamepad::default();
        mapper_switch_joy_con(&input, &mut mapped);
        assert_eq!(mapped.buttons_length, BUTTON_INDEX_COUNT as u32);
        assert_eq!(mapped.axes_length, 2);
    }

    #[test]
    fn mapper_switch_composite_has_the_five_extra_buttons() {
        let input = Gamepad::default();
        let mut mapped = Gamepad::default();
        mapper_switch_composite(&input, &mut mapped);
        assert_eq!(mapped.buttons_length, 22);
        assert_eq!(mapped.axes_length, AXIS_INDEX_COUNT as u32);
    }

    #[test]
    fn mapper_2axes_8keys_maps_the_buttons_and_the_dpad() {
        let mut input = Gamepad {
            connected: true,
            buttons_length: 8,
            axes_length: 2,
            ..Gamepad::default()
        };
        input.buttons[0] = GamepadButton::new(true, true, 1.0);
        input.buttons[2] = GamepadButton::new(false, true, 0.25);
        input.axes[0] = 0.5;
        input.axes[1] = -0.5;

        let mut mapped = Gamepad::default();
        mapper_2axes_8keys(&input, &mut mapped);

        assert_eq!(mapped.buttons[BUTTON_INDEX_PRIMARY], input.buttons[2]);
        assert_eq!(mapped.buttons[BUTTON_INDEX_QUATERNARY], input.buttons[0]);
        assert!(mapped.buttons[BUTTON_INDEX_DPAD_UP].pressed);
        assert!(!mapped.buttons[BUTTON_INDEX_DPAD_DOWN].touched);
        assert!(mapped.buttons[BUTTON_INDEX_DPAD_RIGHT].pressed);
        assert!(!mapped.buttons[BUTTON_INDEX_LEFT_TRIGGER].used);
        assert!(!mapped.buttons[BUTTON_INDEX_META].used);
        assert_eq!(mapped.buttons_length, (BUTTON_INDEX_COUNT - 1) as u32);
        assert_eq!(mapped.axes_length, 0);
    }
}
