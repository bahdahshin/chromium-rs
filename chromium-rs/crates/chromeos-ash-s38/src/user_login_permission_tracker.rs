// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/components/settings/user_login_permission_tracker.h` and `.cc`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s36::cros_settings::CrosSettings;
use components_user_manager_s1::user_type::UserType;

thread_local! {
    /// `g_user_login_permission_tracker`. Weak, so that the tracker that is
    /// dropped is no longer found.
    static INSTANCE: RefCell<Option<Weak<UserLoginPermissionTracker>>> = const { RefCell::new(None) };
}

/// Checks whether the user is allowed to login on device.
pub struct UserLoginPermissionTracker {
    /// Active demo user created in demo session. Should be allowlisted.
    demo_user: RefCell<String>,
    /// Interface to the CrOS settings store.
    cros_settings: Rc<CrosSettings>,
}

impl UserLoginPermissionTracker {
    /// Creates the tracker and makes it the one that [`Self::get`] returns.
    ///
    /// A second tracker is created by tests that use `ScopedCrosSettingsTestHelper`.
    /// `is_test` must be true for that case, as `CHECK_IS_TEST()` in the C++
    /// requires, and it panics otherwise. The first tracker stays the one that
    /// [`Self::get`] returns.
    pub fn new(cros_settings: Rc<CrosSettings>, is_test: bool) -> Rc<Self> {
        let tracker = Rc::new(Self {
            demo_user: RefCell::new(String::new()),
            cros_settings,
        });
        let has_instance = INSTANCE.with(|instance| {
            instance
                .borrow()
                .as_ref()
                .is_some_and(|existing| existing.upgrade().is_some())
        });
        if has_instance {
            // Test may create a duplicate instance when in
            // `ScopedCrosSettingsTestHelper`.
            assert!(
                is_test,
                "UserLoginPermissionTracker created twice outside a test"
            );
        } else {
            INSTANCE.with(|instance| *instance.borrow_mut() = Some(Rc::downgrade(&tracker)));
        }
        tracker
    }

    /// Returns the tracker that was created first and is still alive.
    pub fn get() -> Option<Rc<Self>> {
        INSTANCE.with(|instance| instance.borrow().as_ref().and_then(Weak::upgrade))
    }

    /// Whether `username` may log in. `wildcard_match` is set by the CrOS
    /// settings check. The demo user is always allowed.
    pub fn is_user_allowlisted(
        &self,
        username: &str,
        wildcard_match: Option<&mut bool>,
        user_type: Option<UserType>,
    ) -> bool {
        if username == self.demo_user.borrow().as_str() {
            return true;
        }
        self.cros_settings
            .is_user_allowlisted(username, wildcard_match, user_type)
    }

    /// Sets the active demo user for demo mode. Should only used by demo mode.
    pub fn set_demo_user(&self, demo_user: &str) {
        *self.demo_user.borrow_mut() = demo_user.to_owned();
    }
}

impl Drop for UserLoginPermissionTracker {
    fn drop(&mut self) {
        INSTANCE.with(|instance| {
            let mut slot = instance.borrow_mut();
            let is_this = slot
                .as_ref()
                .is_some_and(|existing| std::ptr::eq(existing.as_ptr(), self));
            if is_this {
                *slot = None;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::command_line::CommandLine;

    fn make_settings() -> Rc<CrosSettings> {
        Rc::new(CrosSettings::new(CommandLine::default()))
    }

    #[test]
    fn get_returns_the_tracker_until_it_is_dropped() {
        assert!(UserLoginPermissionTracker::get().is_none());
        let tracker = UserLoginPermissionTracker::new(make_settings(), false);
        let found = UserLoginPermissionTracker::get().expect("tracker is registered");
        assert!(Rc::ptr_eq(&tracker, &found));
        drop(found);
        drop(tracker);
        assert!(UserLoginPermissionTracker::get().is_none());
    }

    #[test]
    fn demo_user_is_allowlisted() {
        let tracker = UserLoginPermissionTracker::new(make_settings(), false);
        tracker.set_demo_user("demo@test");
        let mut wildcard = false;
        assert!(tracker.is_user_allowlisted("demo@test", Some(&mut wildcard), None));
        assert!(!wildcard);
    }

    #[test]
    fn second_tracker_outside_a_test_panics() {
        let _first = UserLoginPermissionTracker::new(make_settings(), false);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _second = UserLoginPermissionTracker::new(make_settings(), false);
        }));
        assert!(result.is_err());
    }
}
