// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/quick_pair/feature_status_tracker/base_enabled_provider.h` and `.cc`.
//!
//! The C++ class has virtual methods for its subclasses to override. Here
//! `BaseEnabledProvider` is a plain struct that a provider embeds; the
//! provider's own methods take its place.

use std::rc::Rc;

/// `base::RepeatingCallback<void(bool)>`.
pub type EnabledCallback = Rc<dyn Fn(bool)>;

/// `ash::quick_pair::BaseEnabledProvider`.
#[derive(Default)]
pub struct BaseEnabledProvider {
    is_enabled: bool,
    callback: Option<EnabledCallback>,
}

impl BaseEnabledProvider {
    /// `is_enabled()`: whether the feature is enabled. Starts disabled.
    pub fn is_enabled(&self) -> bool {
        self.is_enabled
    }

    /// `SetCallback`: replaces the callback that is called when the state changes.
    pub fn set_callback(&mut self, callback: EnabledCallback) {
        self.callback = Some(callback);
    }

    /// `SetEnabledAndInvokeCallback`: sets the state and, when it changed and a
    /// callback is set, calls the callback with the new state.
    pub fn set_enabled_and_invoke_callback(&mut self, new_value: bool) {
        if self.is_enabled == new_value {
            return;
        }
        self.is_enabled = new_value;
        if let Some(callback) = &self.callback {
            let callback = Rc::clone(callback);
            callback(new_value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    // Ports of base_enabled_provider_unittest.cc. The mock callback records
    // each call.

    fn recording_callback() -> (EnabledCallback, Rc<RefCell<Vec<bool>>>) {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let recorder = Rc::clone(&calls);
        (
            Rc::new(move |value| recorder.borrow_mut().push(value)),
            calls,
        )
    }

    #[test]
    fn is_initially_disabled() {
        let provider = BaseEnabledProvider::default();
        assert!(!provider.is_enabled());
    }

    #[test]
    fn can_set_enabled_without_a_callback() {
        let mut provider = BaseEnabledProvider::default();
        provider.set_enabled_and_invoke_callback(true);
        assert!(provider.is_enabled());
    }

    #[test]
    fn callback_invoked() {
        let mut provider = BaseEnabledProvider::default();
        let (callback, calls) = recording_callback();
        provider.set_callback(callback);
        provider.set_enabled_and_invoke_callback(true);
        assert_eq!(*calls.borrow(), vec![true]);
    }

    #[test]
    fn callback_invoked_multiple_times() {
        let mut provider = BaseEnabledProvider::default();
        let (callback, calls) = recording_callback();
        provider.set_callback(callback);
        provider.set_enabled_and_invoke_callback(true);
        provider.set_enabled_and_invoke_callback(false);
        provider.set_enabled_and_invoke_callback(true);
        assert_eq!(*calls.borrow(), vec![true, false, true]);
    }

    #[test]
    fn callback_not_invoked_for_same_value() {
        let mut provider = BaseEnabledProvider::default();
        let (callback, calls) = recording_callback();
        provider.set_callback(callback);
        provider.set_enabled_and_invoke_callback(false);
        assert!(calls.borrow().is_empty());
    }

    #[test]
    fn replaces_callback() {
        let mut provider = BaseEnabledProvider::default();
        let (callback, calls) = recording_callback();
        provider.set_callback(callback);
        provider.set_enabled_and_invoke_callback(true);
        // `base::DoNothing()`.
        provider.set_callback(Rc::new(|_| {}));
        provider.set_enabled_and_invoke_callback(false);
        assert_eq!(*calls.borrow(), vec![true]);
    }
}
