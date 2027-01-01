// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/ime/ash/ime_keyboard.{h,cc}`.
//!
//! The C++ `ImeKeyboard` is a base class with shared state (the caps lock state,
//! the last layout name and the observers) and pure virtual methods. Here the
//! state is [`ImeKeyboardState`], and the trait [`ImeKeyboard`] has the pure
//! virtual methods, and the shared methods as default methods that use the
//! state. An implementation returns its state from `state` and `state_mut`.
//!
//! The observers are `Rc<dyn ImeKeyboardObserver>`, held weakly, as in
//! `base::ObserverList`. Notifications run after the state has changed, as in C++.
//!
//! `base::RecordAction("CapsLock_Toggled")`, which a caps lock change records as
//! a user action, is the trait method [`ImeKeyboard::record_user_action`]. The
//! Rust base crate has no user-action recorder, so each implementation supplies
//! it. The fake records the actions in a list.

use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_base::time::TimeDelta;

/// `input_method::AutoRepeatRate`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AutoRepeatRate {
    /// Delay before the first repeat.
    pub initial_delay: TimeDelta,
    /// Interval between repeats.
    pub repeat_interval: TimeDelta,
}

/// `ImeKeyboard::Observer`.
pub trait ImeKeyboardObserver {
    /// Called when the caps lock state has changed.
    fn on_caps_lock_changed(&self, enabled: bool);
    /// Called when the layout state is changing.
    fn on_layout_changing(&self, layout_name: &str);
}

/// `ImeKeyboard::Result`: the outcome of `set_current_keyboard_layout_by_name_impl_base`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImeKeyboardResult {
    /// The layout was already the current one.
    SuccessNoOp,
    /// The layout is now the current one.
    SuccessNewlySet,
}

/// The state that `ImeKeyboard` keeps for all its implementations.
#[derive(Default)]
pub struct ImeKeyboardState {
    caps_lock_is_enabled: bool,
    last_layout: String,
    observers: ObserverList<dyn ImeKeyboardObserver>,
}

/// The layouts with an ISO Level 5 shift.
const ISO_LEVEL5_SHIFT_LAYOUTS: [&str; 2] = ["ca(multix)", "de(neo)"];

/// The layouts with an AltGr key.
const ALT_GR_LAYOUTS: [&str; 40] = [
    "be",
    "bg",
    "bg(phonetic)",
    "br",
    "ca",
    "ca(eng)",
    "ca(multix)",
    "ch",
    "ch(fr)",
    "cz",
    "de",
    "de(neo)",
    "dk",
    "ee",
    "es",
    "es(cat)",
    "fi",
    "fr",
    "fr(oss)",
    "gb(dvorak)",
    "gb(extd)",
    "gr",
    "hr",
    "il",
    "it",
    "latam",
    "lt",
    "no",
    "pl",
    "pt",
    "ro",
    "se",
    "si",
    "sk",
    "th(kedmanee)",
    "tr",
    "ua",
    "us(altgr-intl)",
    "us(intl)",
    "us(noop-altgr)",
];

/// `ash::input_method::ImeKeyboard`.
pub trait ImeKeyboard {
    /// The shared state of the keyboard.
    fn state(&self) -> &ImeKeyboardState;
    /// The shared state, for changes.
    fn state_mut(&mut self) -> &mut ImeKeyboardState;

    /// `AddObserver`. Adding an observer again has no effect.
    fn add_observer(&self, observer: &Rc<dyn ImeKeyboardObserver>) {
        self.state().observers.add(observer);
    }

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn ImeKeyboardObserver>) {
        self.state().observers.remove(observer);
    }

    /// `base::RecordAction(base::UserMetricsAction(action))`: records a user action.
    /// The caps lock change records `CapsLock_Toggled`.
    fn record_user_action(&mut self, action: &str);

    /// Sets the current keyboard layout to `layout_name`. It does not change the
    /// modifier mapping. The callback gets `true` on success and `false` on
    /// failure. It may run at once, before this returns.
    fn set_current_keyboard_layout_by_name(
        &mut self,
        layout_name: &str,
        callback: Box<dyn FnOnce(bool)>,
    );

    /// `GetCurrentKeyboardLayoutName`.
    fn get_current_keyboard_layout_name(&self) -> &str {
        &self.state().last_layout
    }

    /// `SetCapsLockEnabled`. Observers are told only when the state changes.
    fn set_caps_lock_enabled(&mut self, enable_caps_lock: bool) {
        let old_state = self.state().caps_lock_is_enabled;
        self.state_mut().caps_lock_is_enabled = enable_caps_lock;
        if old_state != enable_caps_lock {
            self.record_user_action("CapsLock_Toggled");
            self.state()
                .observers
                .notify(|observer| observer.on_caps_lock_changed(enable_caps_lock));
        }
    }

    /// `IsCapsLockEnabled`.
    fn is_caps_lock_enabled(&self) -> bool {
        self.state().caps_lock_is_enabled
    }

    /// `IsISOLevel5ShiftAvailable`: whether the current layout has an ISO Level 5
    /// shift.
    fn is_iso_level5_shift_available(&self) -> bool {
        ISO_LEVEL5_SHIFT_LAYOUTS.contains(&self.state().last_layout.as_str())
    }

    /// `IsAltGrAvailable`: whether the current layout has an AltGr key.
    fn is_alt_gr_available(&self) -> bool {
        ALT_GR_LAYOUTS.contains(&self.state().last_layout.as_str())
    }

    /// Turns the auto-repeat of the keyboard on or off.
    fn set_auto_repeat_enabled(&mut self, enabled: bool);

    /// Whether auto-repeat is enabled.
    fn get_auto_repeat_enabled(&mut self) -> bool;

    /// Sets the auto-repeat rate. Returns true on success.
    fn set_auto_repeat_rate(&mut self, rate: AutoRepeatRate) -> bool;

    /// Enables or disables Slow Keys.
    fn set_slow_keys_enabled(&mut self, enabled: bool);

    /// Whether Slow Keys is enabled.
    fn is_slow_keys_enabled(&self) -> bool;

    /// Sets the delay of Slow Keys.
    fn set_slow_keys_delay(&mut self, delay: TimeDelta);

    /// `SetCurrentKeyboardLayoutByNameImplBase`: does the part of a layout change
    /// that the implementations share. If the layout is the current one, nothing
    /// happens. Otherwise the observers are told first, and then the name is
    /// stored.
    fn set_current_keyboard_layout_by_name_impl_base(
        &mut self,
        layout_name: &str,
    ) -> ImeKeyboardResult {
        // Only notify on keyboard layout change.
        if self.state().last_layout == layout_name {
            return ImeKeyboardResult::SuccessNoOp;
        }
        self.state()
            .observers
            .notify(|observer| observer.on_layout_changing(layout_name));
        self.state_mut().last_layout = layout_name.to_owned();
        ImeKeyboardResult::SuccessNewlySet
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_ime_keyboard::FakeImeKeyboard;
    use std::cell::Cell;

    /// The observer of the C++ fixture, which records the notifications.
    #[derive(Default)]
    struct TestObserver {
        caps_changed: Cell<bool>,
        layout_changed: Cell<bool>,
    }

    impl ImeKeyboardObserver for TestObserver {
        fn on_caps_lock_changed(&self, _enabled: bool) {
            self.caps_changed.set(true);
        }

        fn on_layout_changing(&self, _layout_name: &str) {
            self.layout_changed.set(true);
        }
    }

    /// `ImeKeyboardTest::SetUp`: a fake keyboard with the observer added.
    fn fixture() -> (FakeImeKeyboard, Rc<TestObserver>) {
        let keyboard = FakeImeKeyboard::new();
        let observer = Rc::new(TestObserver::default());
        let dyn_observer: Rc<dyn ImeKeyboardObserver> = observer.clone();
        keyboard.add_observer(&dyn_observer);
        (keyboard, observer)
    }

    /// `VerifyCapsLockChanged`: checks the flag, then clears it.
    fn verify_caps_lock_changed(observer: &TestObserver, changed: bool) {
        assert_eq!(changed, observer.caps_changed.get());
        observer.caps_changed.set(false);
    }

    /// `VerifyLayoutChanged`: checks the flag, then clears it.
    fn verify_layout_changed(observer: &TestObserver, changed: bool) {
        assert_eq!(changed, observer.layout_changed.get());
        observer.layout_changed.set(false);
    }

    #[test]
    fn test_observer() {
        let (mut keyboard, observer) = fixture();
        keyboard.set_caps_lock_enabled(true);
        verify_caps_lock_changed(&observer, true);
        keyboard.set_current_keyboard_layout_by_name("foo", Box::new(|_| {}));
        verify_layout_changed(&observer, true);
    }

    #[test]
    fn is_iso_level5_shift_available() {
        let (mut keyboard, _observer) = fixture();
        keyboard.set_current_keyboard_layout_by_name("us", Box::new(|_| {}));
        assert!(!keyboard.is_iso_level5_shift_available());
        keyboard.set_current_keyboard_layout_by_name("ca(multix)", Box::new(|_| {}));
        assert!(keyboard.is_iso_level5_shift_available());
    }

    #[test]
    fn is_alt_gr_available() {
        let (mut keyboard, _observer) = fixture();
        keyboard.set_current_keyboard_layout_by_name("us", Box::new(|_| {}));
        assert!(!keyboard.is_alt_gr_available());
        keyboard.set_current_keyboard_layout_by_name("fr", Box::new(|_| {}));
        assert!(keyboard.is_alt_gr_available());
        keyboard.set_current_keyboard_layout_by_name("th", Box::new(|_| {}));
        assert!(!keyboard.is_alt_gr_available());
        keyboard.set_current_keyboard_layout_by_name("th(kedmanee)", Box::new(|_| {}));
        assert!(keyboard.is_alt_gr_available());
    }

    #[test]
    fn the_callback_reports_success_and_the_count_grows() {
        let (mut keyboard, observer) = fixture();
        let result = Rc::new(Cell::new(None));
        let sink = result.clone();
        keyboard.set_current_keyboard_layout_by_name(
            "us",
            Box::new(move |success| sink.set(Some(success))),
        );
        assert_eq!(result.get(), Some(true));
        assert_eq!(keyboard.set_current_keyboard_layout_by_name_count, 1);
        assert_eq!(keyboard.get_current_keyboard_layout_name(), "us");
        verify_layout_changed(&observer, true);
        // The same layout again: no notification, but the call is counted.
        keyboard.set_current_keyboard_layout_by_name("us", Box::new(|_| {}));
        assert_eq!(keyboard.set_current_keyboard_layout_by_name_count, 2);
        verify_layout_changed(&observer, false);
    }

    #[test]
    fn caps_lock_is_notified_only_on_change() {
        let (mut keyboard, observer) = fixture();
        assert!(!keyboard.is_caps_lock_enabled());
        keyboard.set_caps_lock_enabled(false);
        verify_caps_lock_changed(&observer, false);
        keyboard.set_caps_lock_enabled(true);
        assert!(keyboard.is_caps_lock_enabled());
        verify_caps_lock_changed(&observer, true);
        keyboard.set_caps_lock_enabled(true);
        verify_caps_lock_changed(&observer, false);
    }

    #[test]
    fn a_removed_observer_is_not_notified() {
        let (mut keyboard, observer) = fixture();
        let dyn_observer: Rc<dyn ImeKeyboardObserver> = observer.clone();
        keyboard.remove_observer(&dyn_observer);
        keyboard.set_caps_lock_enabled(true);
        keyboard.set_current_keyboard_layout_by_name("us", Box::new(|_| {}));
        verify_caps_lock_changed(&observer, false);
        verify_layout_changed(&observer, false);
    }

    #[test]
    fn a_caps_lock_change_records_the_user_action_only_on_change() {
        let mut keyboard = FakeImeKeyboard::new();
        keyboard.set_caps_lock_enabled(true);
        keyboard.set_caps_lock_enabled(true);
        keyboard.set_caps_lock_enabled(false);
        assert_eq!(
            keyboard.recorded_user_actions,
            ["CapsLock_Toggled", "CapsLock_Toggled"]
        );
    }

    #[test]
    fn auto_repeat_and_slow_keys_are_recorded_by_the_fake() {
        let mut keyboard = FakeImeKeyboard::new();
        keyboard.set_auto_repeat_enabled(true);
        assert!(keyboard.get_auto_repeat_enabled());
        let rate = AutoRepeatRate::default();
        assert!(keyboard.set_auto_repeat_rate(rate));
        assert_eq!(keyboard.last_auto_repeat_rate, rate);
        keyboard.set_slow_keys_enabled(true);
        assert!(keyboard.is_slow_keys_enabled());
        keyboard.set_slow_keys_delay(TimeDelta::default());
        assert_eq!(keyboard.slow_keys_delay, TimeDelta::default());
    }
}
