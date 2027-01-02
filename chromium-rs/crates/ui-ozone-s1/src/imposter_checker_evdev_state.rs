// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/ozone/evdev/imposter_checker_evdev_state.h` and `.cc`: the
//! process-wide switch for the keyboard imposter check.
//!
//! The C++ singleton is a global pointer to the one live object. Here the
//! state is a static behind a `Mutex`, and `new()` is the constructor that
//! registers the instance; dropping it unregisters it, as the C++ destructor
//! does.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// The keyboard check flag of the live instance, or `None` if there is no
/// instance. The C++ default of the flag is enabled.
static INSTANCE: Mutex<Option<bool>> = Mutex::new(None);

fn lock_instance() -> MutexGuard<'static, Option<bool>> {
    INSTANCE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The owner of the one `ImposterCheckerEvdevState`. Create it with `new`,
/// and drop it to remove the instance.
#[derive(Debug)]
pub struct ImposterCheckerEvdevState {
    _private: (),
}

/// A handle to the live instance, as `Get()` returns in C++.
#[derive(Clone, Copy, Debug)]
pub struct ImposterCheckerEvdevStateRef {
    _private: (),
}

impl ImposterCheckerEvdevState {
    /// `ImposterCheckerEvdevState()`: registers the instance.
    ///
    /// # Panics
    ///
    /// Panics if an instance already exists (the C++ `CHECK(!g_instance)`).
    pub fn new() -> Self {
        let mut instance = lock_instance();
        assert!(
            instance.is_none(),
            "ImposterCheckerEvdevState already exists"
        );
        *instance = Some(true);
        ImposterCheckerEvdevState { _private: () }
    }
}

impl Default for ImposterCheckerEvdevState {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ImposterCheckerEvdevState {
    /// `~ImposterCheckerEvdevState()`: unregisters the instance.
    fn drop(&mut self) {
        *lock_instance() = None;
    }
}

impl ImposterCheckerEvdevState {
    /// `Get()`: a handle to the live instance.
    ///
    /// # Panics
    ///
    /// Panics if there is no instance (the C++ `CHECK_DEREF`).
    pub fn get() -> ImposterCheckerEvdevStateRef {
        assert!(
            lock_instance().is_some(),
            "ImposterCheckerEvdevState::Get called without an instance"
        );
        ImposterCheckerEvdevStateRef { _private: () }
    }

    /// `HasInstance()`: true if an instance exists.
    pub fn has_instance() -> bool {
        lock_instance().is_some()
    }
}

impl ImposterCheckerEvdevStateRef {
    /// `IsKeyboardCheckEnabled()`.
    ///
    /// # Panics
    ///
    /// Panics if the instance was dropped after this handle was made.
    pub fn is_keyboard_check_enabled(&self) -> bool {
        lock_instance().unwrap_or_else(|| panic!("ImposterCheckerEvdevState was dropped"))
    }

    /// `SetKeyboardCheckEnabled(bool enabled)`.
    ///
    /// # Panics
    ///
    /// Panics if the instance was dropped after this handle was made.
    pub fn set_keyboard_check_enabled(&self, enabled: bool) {
        let mut instance = lock_instance();
        assert!(instance.is_some(), "ImposterCheckerEvdevState was dropped");
        *instance = Some(enabled);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The state is process-wide, so the test that uses it is the only one.
    #[test]
    fn instance_lifecycle_and_flag() {
        assert!(!ImposterCheckerEvdevState::has_instance());
        {
            let _state = ImposterCheckerEvdevState::new();
            assert!(ImposterCheckerEvdevState::has_instance());
            let handle = ImposterCheckerEvdevState::get();
            assert!(handle.is_keyboard_check_enabled());
            handle.set_keyboard_check_enabled(false);
            assert!(!handle.is_keyboard_check_enabled());
        }
        assert!(!ImposterCheckerEvdevState::has_instance());
    }
}
