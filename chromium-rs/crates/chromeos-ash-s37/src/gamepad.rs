// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/gamepad/public/cpp/gamepad.h`.
//!
//! The C++ `Gamepad` is shared memory between the polling threads and the rest
//! of the browser. Here it is a plain `Copy` value with fixed-size arrays. The
//! `static_assert`s become constants and a test.

/// `Gamepad::kIdLengthCap`.
pub const ID_LENGTH_CAP: usize = 128;
/// `Gamepad::kAxesLengthCap`.
pub const AXES_LENGTH_CAP: usize = 16;
/// `Gamepad::kButtonsLengthCap`.
pub const BUTTONS_LENGTH_CAP: usize = 32;
/// `Gamepad::kTouchEventsLengthCap`.
pub const TOUCH_EVENTS_LENGTH_CAP: usize = 8;

// `axes_used` has one bit per axis.
const _: () = assert!(AXES_LENGTH_CAP <= u32::BITS as usize);

/// `GamepadButtonType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GamepadButtonType {
    #[default]
    NonStandard = 0,
    Standard = 1,
    Trackpad = 2,
}

/// `GamepadButton`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GamepadButton {
    /// Whether the button is actually reported by the gamepad at all.
    pub used: bool,
    pub pressed: bool,
    pub touched: bool,
    pub value: f64,
    pub r#type: GamepadButtonType,
}

impl GamepadButton {
    /// Matches XInput's trigger deadzone.
    pub const DEFAULT_BUTTON_PRESSED_THRESHOLD: f32 = 30.0 / 255.0;

    /// `GamepadButton(bool pressed, bool touched, double value)`: the button is used
    /// and its type is non-standard.
    pub fn new(pressed: bool, touched: bool, value: f64) -> Self {
        Self {
            used: true,
            pressed,
            touched,
            value,
            r#type: GamepadButtonType::NonStandard,
        }
    }
}

/// `GamepadHapticActuatorType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GamepadHapticActuatorType {
    #[default]
    Vibration = 0,
    DualRumble = 1,
    TriggerRumble = 2,
}

/// `GamepadHapticEffectType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GamepadHapticEffectType {
    DualRumble = 0,
    TriggerRumble = 1,
}

impl GamepadHapticEffectType {
    /// `kMinValue`.
    pub const MIN_VALUE: Self = Self::DualRumble;
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::TriggerRumble;
}

/// `GamepadHapticsResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GamepadHapticsResult {
    Error = 0,
    Complete = 1,
    Preempted = 2,
    InvalidParameter = 3,
    NotSupported = 4,
}

/// `GamepadTouch`. The C++ struct has no initializer for `surface_width` and
/// `surface_height`; they are zero by default here.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GamepadTouch {
    pub touch_id: u32,
    pub surface_id: u8,
    pub has_surface_dimensions: bool,
    pub x: f32,
    pub y: f32,
    pub surface_width: u32,
    pub surface_height: u32,
}

/// `GamepadHapticActuator`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GamepadHapticActuator {
    pub not_null: bool,
    pub r#type: GamepadHapticActuatorType,
}

impl GamepadHapticActuator {
    /// `kMaxEffectDurationMillis`.
    pub const MAX_EFFECT_DURATION_MILLIS: f64 = 5000.0;
}

/// `GamepadEffectParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GamepadEffectParameters {
    pub duration: f64,
    pub start_delay: f64,
    pub strong_magnitude: f64,
    pub weak_magnitude: f64,
}

/// `GamepadVector`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GamepadVector {
    pub not_null: bool,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// `GamepadQuaternion`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GamepadQuaternion {
    pub not_null: bool,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

/// `GamepadPose`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GamepadPose {
    pub not_null: bool,
    pub has_orientation: bool,
    pub has_position: bool,
    pub orientation: GamepadQuaternion,
    pub position: GamepadVector,
    pub angular_velocity: GamepadVector,
    pub linear_velocity: GamepadVector,
    pub angular_acceleration: GamepadVector,
    pub linear_acceleration: GamepadVector,
}

/// `GamepadMapping`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GamepadMapping {
    #[default]
    None = 0,
    Standard = 1,
    XrStandard = 2,
}

/// `GamepadHand`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GamepadHand {
    #[default]
    None = 0,
    Left = 1,
    Right = 2,
}

/// `device::Gamepad`. Trivially copyable, as the C++ requires for shared memory.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gamepad {
    /// Is there a gamepad connected at this index?
    pub connected: bool,
    /// Device identifier (based on manufacturer, model, etc.), as UTF-16 units.
    pub id: [u16; ID_LENGTH_CAP],
    /// Time value representing the last time the data for this gamepad was
    /// updated. Measured as TimeTicks::Now().since_origin().InMicroseconds().
    pub timestamp: i64,
    /// Number of valid entries in the axes array.
    pub axes_length: u32,
    /// Bitfield indicating which entries of the axes array are actually used. If
    /// the axes index is actually used for this gamepad then the corresponding bit
    /// will be 1.
    pub axes_used: u32,
    /// Normalized values representing axes, in the range [-1..1].
    pub axes: [f64; AXES_LENGTH_CAP],
    /// Number of valid entries in the buttons array.
    pub buttons_length: u32,
    /// Button states.
    pub buttons: [GamepadButton; BUTTONS_LENGTH_CAP],
    /// Number of valid entries in the touch_events array.
    pub touch_events_length: u32,
    /// Touch events states.
    pub supports_touch_events: bool,
    pub touch_events: [GamepadTouch; TOUCH_EVENTS_LENGTH_CAP],
    pub vibration_actuator: GamepadHapticActuator,
    /// Mapping type.
    pub mapping: GamepadMapping,
    pub pose: GamepadPose,
    pub hand: GamepadHand,
    pub display_id: u32,
    pub is_xr: bool,
}

impl Default for Gamepad {
    fn default() -> Self {
        Self {
            connected: false,
            id: [0; ID_LENGTH_CAP],
            timestamp: 0,
            axes_length: 0,
            axes_used: 0,
            axes: [0.0; AXES_LENGTH_CAP],
            buttons_length: 0,
            buttons: [GamepadButton::default(); BUTTONS_LENGTH_CAP],
            touch_events_length: 0,
            supports_touch_events: false,
            touch_events: [GamepadTouch::default(); TOUCH_EVENTS_LENGTH_CAP],
            vibration_actuator: GamepadHapticActuator::default(),
            mapping: GamepadMapping::None,
            pose: GamepadPose::default(),
            hand: GamepadHand::None,
            display_id: 0,
            is_xr: false,
        }
    }
}

impl Gamepad {
    /// `Gamepad::SetID`. If `src` is too long, the id keeps its first
    /// `ID_LENGTH_CAP - 1` units. The id is zero-terminated, and the rest of the
    /// array is zeroed.
    pub fn set_id(&mut self, src: &[u16]) {
        self.id = [0; ID_LENGTH_CAP];
        for (dst, &unit) in self.id.iter_mut().zip(src.iter().take(ID_LENGTH_CAP - 1)) {
            *dst = unit;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_gamepad_is_disconnected_and_empty() {
        let gamepad = Gamepad::default();
        assert!(!gamepad.connected);
        assert_eq!(gamepad.id, [0; ID_LENGTH_CAP]);
        assert_eq!(gamepad.buttons_length, 0);
        assert_eq!(gamepad.mapping, GamepadMapping::None);
        assert_eq!(gamepad.hand, GamepadHand::None);
        assert_eq!(gamepad.buttons[0], GamepadButton::default());
        assert_eq!(gamepad.buttons[0].r#type, GamepadButtonType::NonStandard);
    }

    #[test]
    fn set_id_copies_and_zeroes_the_rest() {
        let mut gamepad = Gamepad {
            id: [7; ID_LENGTH_CAP],
            ..Gamepad::default()
        };
        let src: Vec<u16> = "abc".encode_utf16().collect();
        gamepad.set_id(&src);
        assert_eq!(gamepad.id[0], u16::from(b'a'));
        assert_eq!(gamepad.id[2], u16::from(b'c'));
        assert_eq!(gamepad.id[3], 0);
        assert_eq!(gamepad.id[ID_LENGTH_CAP - 1], 0);
    }

    #[test]
    fn set_id_truncates_to_one_less_than_the_cap() {
        let mut gamepad = Gamepad::default();
        let src = vec![0x4142u16; ID_LENGTH_CAP + 10];
        gamepad.set_id(&src);
        assert_eq!(gamepad.id[ID_LENGTH_CAP - 2], 0x4142);
        assert_eq!(gamepad.id[ID_LENGTH_CAP - 1], 0);
    }

    #[test]
    fn button_constructor_marks_the_button_used() {
        let button = GamepadButton::new(true, false, 0.5);
        assert!(button.used);
        assert!(button.pressed);
        assert!(!button.touched);
        assert_eq!(button.value, 0.5);
        assert_eq!(button.r#type, GamepadButtonType::NonStandard);
    }

    #[test]
    fn pressed_threshold_is_the_xinput_deadzone() {
        assert_eq!(
            GamepadButton::DEFAULT_BUTTON_PRESSED_THRESHOLD,
            30.0_f32 / 255.0_f32
        );
        assert_eq!(
            GamepadHapticEffectType::MIN_VALUE,
            GamepadHapticEffectType::DualRumble
        );
        assert_eq!(
            GamepadHapticEffectType::MAX_VALUE,
            GamepadHapticEffectType::TriggerRumble
        );
        assert_eq!(GamepadHapticActuator::MAX_EFFECT_DURATION_MILLIS, 5000.0);
    }
}
