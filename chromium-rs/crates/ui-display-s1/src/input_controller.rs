// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/ozone/public/input_controller.h`, which is an interface.
//!
//! The C++ `InputController` is a class with pure virtual methods, so it is a
//! trait. Its types that other headers define are taken as associated types:
//! - `DomCode` is `ui::DomCode` (`dom/dom_code.h`), which no crate has as a
//!   port. The caller chooses it.
//! - `GesturePropertiesReceiver` is the `mojo::PendingReceiver` of
//!   `ui/ozone/public/mojom/gesture_properties_service.mojom`, which
//!   `chromium-mojom` does not generate. The caller chooses it.
//!
//! `StylusState` and the haptic effect enums are ported in their own modules.
//! `base::flat_map` is a `BTreeMap`. The C++ out-parameters of
//! `GetAutoRepeatRate` are returned as a pair.

use std::collections::BTreeMap;
use std::path::PathBuf;

use chromium_base::time::TimeDelta;

use crate::haptic_touchpad_effects::{HapticTouchpadEffect, HapticTouchpadEffectStrength};
use crate::stylus_state::StylusState;

/// `InputController::GetTouchDeviceStatusReply`.
pub type GetTouchDeviceStatusReply = Box<dyn FnOnce(String)>;
/// `InputController::GetTouchEventLogReply`.
pub type GetTouchEventLogReply = Box<dyn FnOnce(Vec<PathBuf>)>;
/// `InputController::GetStylusSwitchStateReply`.
pub type GetStylusSwitchStateReply = Box<dyn FnOnce(StylusState)>;
/// `InputController::DescribeForLogReply`.
pub type DescribeForLogReply = Box<dyn FnOnce(String)>;

/// `ui::ScopedDisableInputDevices`: the input devices are disabled while this
/// value exists. Dropping it enables them again, when no other one exists.
pub trait ScopedDisableInputDevices {}

/// `ui::InputController`: the platform interface for controlling input devices.
pub trait InputController {
    /// `ui::DomCode`, the key codes of the keyboard filter.
    type DomCode;
    /// The `mojo::PendingReceiver` of `GesturePropertiesService`.
    type GesturePropertiesReceiver;

    /// Functions for checking devices existence.
    fn has_mouse(&self) -> bool;
    fn has_pointing_stick(&self) -> bool;
    fn has_touchpad(&self) -> bool;
    fn has_haptic_touchpad(&self) -> bool;

    /// Keyboard settings.
    fn is_caps_lock_enabled(&self) -> bool;
    fn set_caps_lock_enabled(&mut self, enabled: bool);
    fn set_num_lock_enabled(&mut self, enabled: bool);
    fn is_auto_repeat_enabled(&self) -> bool;
    fn set_auto_repeat_enabled(&mut self, enabled: bool);
    fn set_auto_repeat_rate(&mut self, delay: TimeDelta, interval: TimeDelta);
    /// `GetAutoRepeatRate(&delay, &interval)`: returns `(delay, interval)`.
    fn get_auto_repeat_rate(&self) -> (TimeDelta, TimeDelta);
    fn set_slow_keys_enabled(&mut self, enabled: bool);
    fn is_slow_keys_enabled(&self) -> bool;
    fn set_slow_keys_delay(&mut self, delay: TimeDelta);
    /// The callback gets `true` when the layout is set, and `false` otherwise.
    fn set_current_layout_by_name(&mut self, layout_name: &str, callback: Box<dyn FnOnce(bool)>);
    fn set_keyboard_key_bits_mapping(&mut self, key_bits_mapping: BTreeMap<i32, Vec<u64>>);
    fn get_keyboard_key_bits(&self, id: i32) -> Vec<u64>;

    /// Touchpad settings. `None` as the device ID applies the setting to every
    /// touchpad.
    fn set_three_finger_click(&mut self, enabled: bool);
    fn set_touchpad_sensitivity(&mut self, device_id: Option<i32>, value: i32);
    fn set_touchpad_scroll_sensitivity(&mut self, device_id: Option<i32>, value: i32);
    fn set_tap_to_click(&mut self, device_id: Option<i32>, enabled: bool);
    fn set_tap_dragging(&mut self, device_id: Option<i32>, enabled: bool);
    fn set_natural_scroll(&mut self, device_id: Option<i32>, enabled: bool);
    fn set_touchpad_acceleration(&mut self, device_id: Option<i32>, enabled: bool);
    fn set_touchpad_scroll_acceleration(&mut self, device_id: Option<i32>, enabled: bool);
    fn set_touchpad_haptic_feedback(&mut self, device_id: Option<i32>, enabled: bool);
    fn set_touchpad_haptic_click_sensitivity(&mut self, device_id: Option<i32>, value: i32);

    /// Mouse settings. `None` as the device ID applies the setting to every mouse.
    fn set_mouse_sensitivity(&mut self, device_id: Option<i32>, value: i32);
    fn set_mouse_scroll_sensitivity(&mut self, device_id: Option<i32>, value: i32);
    /// `right` sets the right button as the primary one. `false` is the default.
    fn set_primary_button_right(&mut self, device_id: Option<i32>, right: bool);
    fn set_mouse_reverse_scroll(&mut self, device_id: Option<i32>, enabled: bool);
    fn set_mouse_acceleration(&mut self, device_id: Option<i32>, enabled: bool);
    fn set_mouse_scroll_acceleration(&mut self, device_id: Option<i32>, enabled: bool);
    fn suspend_mouse_acceleration(&mut self);
    fn end_mouse_acceleration_suspension(&mut self);

    /// Pointing stick settings. `None` as the device ID applies the setting to
    /// every pointing stick.
    fn set_pointing_stick_sensitivity(&mut self, device_id: Option<i32>, value: i32);
    /// `right` sets the right button as the primary one. `false` is the default.
    fn set_pointing_stick_primary_button_right(&mut self, device_id: Option<i32>, right: bool);
    fn set_pointing_stick_acceleration(&mut self, device_id: Option<i32>, enabled: bool);

    /// Gamepad settings.
    fn set_gamepad_key_bits_mapping(&mut self, key_bits_mapping: BTreeMap<i32, Vec<u64>>);
    fn get_gamepad_key_bits(&self, id: i32) -> Vec<u64>;

    /// Touch log collection.
    fn get_touch_device_status(&mut self, reply: GetTouchDeviceStatusReply);
    fn get_touch_event_log(&mut self, out_dir: PathBuf, reply: GetTouchEventLogReply);

    /// Touchscreen log settings.
    fn set_touch_event_logging_enabled(&mut self, enabled: bool);

    /// Describes the internal state for the system log.
    fn describe_for_log(&self, reply: DescribeForLogReply);

    /// Temporarily enables or disables tap-to-click, for example while typing.
    fn set_tap_to_click_paused(&mut self, state: bool);
    fn set_internal_touchpad_enabled(&mut self, enabled: bool);
    fn is_internal_touchpad_enabled(&self) -> bool;
    fn set_touchscreens_enabled(&mut self, enabled: bool);

    /// Finds out whether the stylus is in its garage. Platforms where the stylus
    /// cannot be garaged may reply at once.
    fn get_stylus_switch_state(&mut self, reply: GetStylusSwitchStateReply);

    /// Vibration of the gamepad `id`. `amplitude` is 0 for none and 255 for the
    /// maximum. `duration_millis` is in milliseconds.
    fn play_vibration_effect(&mut self, id: i32, amplitude: u8, duration_millis: u16);
    fn stop_vibration(&mut self, id: i32);

    /// Haptic feedback for haptic-capable touchpads.
    fn play_haptic_touchpad_effect(
        &mut self,
        effect: HapticTouchpadEffect,
        strength: HapticTouchpadEffectStrength,
    );
    fn set_haptic_touchpad_effect_for_next_button_release(
        &mut self,
        effect: HapticTouchpadEffect,
        strength: HapticTouchpadEffectStrength,
    );

    /// When `enable_filter` is true, every key of the internal keyboard except
    /// `allowed_keys` is disabled.
    fn set_internal_keyboard_filter(
        &mut self,
        enable_filter: bool,
        allowed_keys: Vec<Self::DomCode>,
    );

    fn get_gesture_properties_service(&mut self, receiver: Self::GesturePropertiesReceiver);

    fn are_any_keys_pressed(&self) -> bool;

    /// Blocks all modifiers from being emitted by the devices with these IDs.
    fn block_modifiers_on_devices(&mut self, device_ids: Vec<i32>);

    /// Disables all input devices until the returned value is dropped. When it
    /// is called more than once, the devices stay disabled until all the values
    /// are dropped.
    #[must_use]
    fn disable_input_devices(&mut self) -> Box<dyn ScopedDisableInputDevices>;

    fn are_input_devices_enabled(&self) -> bool;

    /// Disables the imposter check. When a keyboard is connected, it is checked
    /// for being an imposter, which makes the device use a virtual keyboard until
    /// a physical key is pressed on the physical keyboard.
    fn disable_keyboard_imposter_check(&mut self);
}
