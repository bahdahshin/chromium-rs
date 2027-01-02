// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/ime/ash/fake_ime_keyboard.{h,cc}`: an `ImeKeyboard` that
//! records the calls. It is for tests of other code.

use chromium_base::time::TimeDelta;

use crate::ime_keyboard::{AutoRepeatRate, ImeKeyboard, ImeKeyboardState};

/// `input_method::FakeImeKeyboard`.
#[derive(Default)]
pub struct FakeImeKeyboard {
    state: ImeKeyboardState,
    /// The number of calls of `set_current_keyboard_layout_by_name`.
    pub set_current_keyboard_layout_by_name_count: i32,
    /// The rate of the last `set_auto_repeat_rate`.
    pub last_auto_repeat_rate: AutoRepeatRate,
    /// Whether auto-repeat is on.
    pub auto_repeat_is_enabled: bool,
    /// Whether Slow Keys is on.
    pub slow_keys_enabled: bool,
    /// The delay of Slow Keys.
    pub slow_keys_delay: TimeDelta,
    /// The user actions recorded, in order.
    pub recorded_user_actions: Vec<String>,
}

impl FakeImeKeyboard {
    /// `FakeImeKeyboard::FakeImeKeyboard`.
    pub fn new() -> Self {
        Self::default()
    }
}

impl ImeKeyboard for FakeImeKeyboard {
    fn state(&self) -> &ImeKeyboardState {
        &self.state
    }

    fn state_mut(&mut self) -> &mut ImeKeyboardState {
        &mut self.state
    }

    fn set_current_keyboard_layout_by_name(
        &mut self,
        layout_name: &str,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        self.set_current_keyboard_layout_by_name_count += 1;
        self.set_current_keyboard_layout_by_name_impl_base(layout_name);
        callback(true);
    }

    fn record_user_action(&mut self, action: &str) {
        self.recorded_user_actions.push(action.to_owned());
    }

    fn set_auto_repeat_enabled(&mut self, enabled: bool) {
        self.auto_repeat_is_enabled = enabled;
    }

    fn get_auto_repeat_enabled(&mut self) -> bool {
        self.auto_repeat_is_enabled
    }

    fn set_auto_repeat_rate(&mut self, rate: AutoRepeatRate) -> bool {
        self.last_auto_repeat_rate = rate;
        true
    }

    fn set_slow_keys_enabled(&mut self, enabled: bool) {
        self.slow_keys_enabled = enabled;
    }

    fn is_slow_keys_enabled(&self) -> bool {
        self.slow_keys_enabled
    }

    fn set_slow_keys_delay(&mut self, delay: TimeDelta) {
        self.slow_keys_delay = delay;
    }
}
