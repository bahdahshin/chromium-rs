// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash::input_method::ImeKeyboardImpl`: an `ImeKeyboard` that passes the
//! hardware calls on to an `InputController`.
//!
//! The C++ keeps a raw pointer to the controller. Here the controller is
//! borrowed for the lifetime `'a`, and it must outlive the keyboard.

use chromium_base::time::TimeDelta;
use ui_display_s1::ime_keyboard::{
    AutoRepeatRate, ImeKeyboard, ImeKeyboardResult, ImeKeyboardState,
};
use ui_display_s1::input_controller::InputController;

/// `ImeKeyboardImpl`.
pub struct ImeKeyboardImpl<'a, C: InputController + ?Sized> {
    state: ImeKeyboardState,
    input_controller: &'a mut C,
    /// The user actions that `record_user_action` was given, in order. The C++
    /// reports them with `base::RecordAction`.
    user_actions: Vec<String>,
}

impl<'a, C: InputController + ?Sized> ImeKeyboardImpl<'a, C> {
    pub fn new(input_controller: &'a mut C) -> Self {
        Self {
            state: ImeKeyboardState::default(),
            input_controller,
            user_actions: Vec::new(),
        }
    }

    /// The user actions recorded so far.
    pub fn user_actions(&self) -> &[String] {
        &self.user_actions
    }

    /// `SetCapsLockEnabled`: informs the keyboard first, then the controller.
    /// The base `ImeKeyboard` behaviour is the trait's default method.
    pub fn set_caps_lock_enabled(&mut self, enable_caps_lock: bool) {
        ImeKeyboard::set_caps_lock_enabled(self, enable_caps_lock);
        self.input_controller
            .set_caps_lock_enabled(enable_caps_lock);
    }
}

impl<C: InputController + ?Sized> ImeKeyboard for ImeKeyboardImpl<'_, C> {
    fn state(&self) -> &ImeKeyboardState {
        &self.state
    }

    fn state_mut(&mut self) -> &mut ImeKeyboardState {
        &mut self.state
    }

    fn record_user_action(&mut self, action: &str) {
        self.user_actions.push(action.to_owned());
    }

    /// The callback runs at once when the layout is already current. It is
    /// otherwise passed to the controller.
    fn set_current_keyboard_layout_by_name(
        &mut self,
        layout_name: &str,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        let result = self.set_current_keyboard_layout_by_name_impl_base(layout_name);
        if result == ImeKeyboardResult::SuccessNoOp {
            callback(true);
            return;
        }
        self.input_controller
            .set_current_layout_by_name(layout_name, callback);
    }

    fn set_auto_repeat_rate(&mut self, rate: AutoRepeatRate) -> bool {
        self.input_controller
            .set_auto_repeat_rate(rate.initial_delay, rate.repeat_interval);
        true
    }

    fn set_auto_repeat_enabled(&mut self, enabled: bool) {
        self.input_controller.set_auto_repeat_enabled(enabled);
    }

    fn get_auto_repeat_enabled(&mut self) -> bool {
        self.input_controller.is_auto_repeat_enabled()
    }

    fn set_slow_keys_enabled(&mut self, enabled: bool) {
        self.input_controller.set_slow_keys_enabled(enabled);
    }

    fn is_slow_keys_enabled(&self) -> bool {
        self.input_controller.is_slow_keys_enabled()
    }

    fn set_slow_keys_delay(&mut self, delay: TimeDelta) {
        self.input_controller.set_slow_keys_delay(delay);
    }

    fn is_caps_lock_enabled(&self) -> bool {
        self.input_controller.is_caps_lock_enabled()
    }
}
