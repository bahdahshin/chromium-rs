// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash::SessionControllerClient`: the requests that the ash session makes to
//! the browser, such as locking the screen or switching the user.
//!
//! The C++ class is an interface. The methods take `&self`, so that an
//! implementation keeps its state behind `RefCell` or similar.

use std::path::PathBuf;

use ash_public_s5::session_types::CycleUserDirection;
use components_prefs_s2::pref_service::PrefService;
use components_user_manager_s1::account_id::AccountId;

/// `ash::SessionControllerClient`.
pub trait SessionControllerClient {
    /// `RequestLockScreen()`: requests to lock the screen.
    fn request_lock_screen(&self);

    /// `RequestSignOut()`: requests to sign out all users, ending the current
    /// session.
    fn request_sign_out(&self);

    /// `RequestRestartForUpdate()`: requests to restart the system for an OS
    /// update.
    fn request_restart_for_update(&self);

    /// `AttemptRestartChrome()`: attempts to restart the browser.
    fn attempt_restart_chrome(&self);

    /// `SwitchActiveUser(account_id)`: switches to the active user with that
    /// account, if the user has already signed in.
    fn switch_active_user(&self, account_id: &AccountId);

    /// `CycleActiveUser(direction)`: switches the active user to the next or
    /// the previous user.
    fn cycle_active_user(&self, direction: CycleUserDirection);

    /// `ShowMultiProfileLogin()`: shows the multi-profile login UI, to add
    /// another user to this session.
    fn show_multi_profile_login(&self);

    /// `GetSigninScreenPrefService()`: the pref service of the sign-in screen,
    /// if it is available.
    fn get_signin_screen_pref_service(&self) -> Option<&PrefService>;

    /// `GetUserPrefService(account_id)`: the pref service of the user, if it is
    /// available.
    fn get_user_pref_service(&self, account_id: &AccountId) -> Option<&PrefService>;

    /// `GetProfilePath(account_id)`: the profile path of the account, or an
    /// empty path if there is none.
    fn get_profile_path(&self, account_id: &AccountId) -> PathBuf;

    /// `IsEligibleForSeaPen(account_id)`: returns
    /// `(IsVcBackgroundSupported, IsVcBackgroundAllowedByEnterprise)`.
    fn is_eligible_for_sea_pen(&self, account_id: &AccountId) -> (bool, bool);

    /// `GetExistingUsersCount()`: the number of users that have logged in on
    /// the device before. `None` when the count cannot be queried, for
    /// example while the user manager is not initialized.
    fn get_existing_users_count(&self) -> Option<i32>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A client that records the requests it gets.
    #[derive(Default)]
    struct RecordingClient {
        requests: RefCell<Vec<String>>,
    }

    impl SessionControllerClient for RecordingClient {
        fn request_lock_screen(&self) {
            self.requests.borrow_mut().push("lock".to_owned());
        }

        fn request_sign_out(&self) {
            self.requests.borrow_mut().push("sign_out".to_owned());
        }

        fn request_restart_for_update(&self) {
            self.requests
                .borrow_mut()
                .push("restart_for_update".to_owned());
        }

        fn attempt_restart_chrome(&self) {
            self.requests.borrow_mut().push("restart_chrome".to_owned());
        }

        fn switch_active_user(&self, _account_id: &AccountId) {
            self.requests.borrow_mut().push("switch_user".to_owned());
        }

        fn cycle_active_user(&self, direction: CycleUserDirection) {
            self.requests
                .borrow_mut()
                .push(format!("cycle_{direction:?}"));
        }

        fn show_multi_profile_login(&self) {
            self.requests.borrow_mut().push("multi_profile".to_owned());
        }

        fn get_signin_screen_pref_service(&self) -> Option<&PrefService> {
            None
        }

        fn get_user_pref_service(&self, _account_id: &AccountId) -> Option<&PrefService> {
            None
        }

        fn get_profile_path(&self, _account_id: &AccountId) -> PathBuf {
            PathBuf::new()
        }

        fn is_eligible_for_sea_pen(&self, _account_id: &AccountId) -> (bool, bool) {
            (false, false)
        }

        fn get_existing_users_count(&self) -> Option<i32> {
            None
        }
    }

    #[test]
    fn requests_reach_the_client_in_order() {
        let recording = RecordingClient::default();
        let client: &dyn SessionControllerClient = &recording;
        client.request_lock_screen();
        client.request_sign_out();
        client.cycle_active_user(CycleUserDirection::Next);
        assert_eq!(client.get_existing_users_count(), None);
        assert_eq!(
            client.get_profile_path(&AccountId::default()),
            PathBuf::new()
        );
        assert_eq!(
            *recording.requests.borrow(),
            vec![
                "lock".to_owned(),
                "sign_out".to_owned(),
                format!("cycle_{:?}", CycleUserDirection::Next),
            ]
        );
    }
}
