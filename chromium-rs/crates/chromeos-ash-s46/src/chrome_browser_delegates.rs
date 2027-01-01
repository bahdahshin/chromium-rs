// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/auth_factor_config/chrome_browser_delegates.h`:
//! the delegates that the auth factor config service needs from the browser.
//!
//! These are the interfaces only. The browser implements them.

use chromeos_ash_s16::user_context::UserContext;
use components_prefs_s2::pref_service::PrefService;
use components_user_manager_s1::account_id::AccountId;
use components_user_manager_s1::user::User;

/// `ash::auth::QuickUnlockStorageDelegate`.
pub trait QuickUnlockStorageDelegate {
    /// Returns the user context for `user` and `token`, or `None` where the C++
    /// returns a null pointer.
    fn get_user_context(&self, user: Option<&User>, token: &str) -> Option<&UserContext>;

    /// Stores the user context for `user`.
    fn set_user_context(&mut self, user: Option<&User>, user_context: Box<UserContext>);

    /// The preferences of `user`, or `None` where the C++ returns a null pointer.
    fn get_pref_service(&self, user: &User) -> Option<&PrefService>;
}

/// `ash::auth::PinBackendDelegate`. Each call replies through its callback, with
/// whether the operation succeeded.
pub trait PinBackendDelegate {
    /// Sets the PIN of the account.
    fn set(
        &self,
        account_id: &AccountId,
        auth_token: &str,
        pin: &str,
        did_set: Box<dyn FnOnce(bool)>,
    );

    /// Updates the PIN that cryptohome holds for the account.
    fn update_cryptohome_pin(
        &self,
        account_id: &AccountId,
        auth_token: &str,
        pin: &str,
        did_update: Box<dyn FnOnce(bool)>,
    );

    /// Removes the PIN of the account.
    fn remove(&self, account_id: &AccountId, auth_token: &str, did_remove: Box<dyn FnOnce(bool)>);
}
