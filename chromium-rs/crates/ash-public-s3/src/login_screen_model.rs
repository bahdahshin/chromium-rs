// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/login_screen_model.h` and `.cc`.

use chromeos_ash_s2::auth_factor::{AuthFactorsSet, PinLockAvailability};
use chromium_base::time::TimeDelta;
use components_user_manager_s1::account_id::AccountId;

/// The current authentication stage. It is used for more verbose logging.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthenticationStage {
    Idle,
    DoAuthenticate,
    UserCallback,
}

/// Gives Chrome access to the login UI of ash. The types that the login UI
/// shares with Chrome are associated types, which Chrome chooses.
pub trait LoginScreenModel {
    /// The users who are shown on the login UI.
    type LoginUserInfo;
    /// The avatar of a user.
    type UserAvatar;
    /// The data that customizes the lock screen when auth is disabled.
    type AuthDisabledData;
    /// A locale of a public session.
    type LocaleItem;
    /// A keyboard layout of a public session.
    type InputMethodItem;
    /// The state of the fingerprint of a user.
    type FingerprintState;
    /// The state of Smart Lock of a user.
    type SmartLockState;
    /// The state of the OOBE dialog.
    type OobeDialogState;

    /// Sets the users who are displayed on the login UI. The list is filtered
    /// and does not hold every user of the device.
    fn set_user_list(&self, users: &[Self::LoginUserInfo]);

    /// Updates the auth factors (password, PIN and challenge-response
    /// authentication) that are available for the user.
    fn set_auth_factors_for_user(
        &self,
        user: &AccountId,
        auth_factors: AuthFactorsSet,
        pin_available_at: PinLockAvailability,
    );

    /// Tells whether the PIN is enabled for the user, and when it is
    /// available.
    fn set_pin_enabled_for_user(
        &self,
        user: &AccountId,
        enabled: bool,
        available_at: PinLockAvailability,
    );

    /// Updates whether challenge-response authentication against a security
    /// token is enabled for the user.
    fn set_challenge_response_auth_enabled_for_user(&self, user: &AccountId, enabled: bool);

    /// Shows a warning banner on the login screen. An empty `message` hides
    /// the banner.
    fn update_warning_message(&self, message: &str);

    /// Updates the fingerprint state of the account.
    fn set_fingerprint_state(&self, account_id: &AccountId, state: Self::FingerprintState);

    /// Called after a fingerprint authentication attempt. If `successful` is
    /// true, the device is unlocked. Otherwise an error message is shown.
    fn notify_fingerprint_auth_result(&self, account_id: &AccountId, successful: bool);

    /// Resets the fingerprint elements to their state before a scan, after an
    /// aborted unlock.
    fn reset_fingerprint_ui_state(&self, account_id: &AccountId);

    /// Updates the Smart Lock state of the account.
    fn set_smart_lock_state(&self, account_id: &AccountId, state: Self::SmartLockState);

    /// Called after a Smart Lock authentication attempt. If `successful` is
    /// true, the device is unlocked. Otherwise an error message is shown.
    fn notify_smart_lock_auth_result(&self, account_id: &AccountId, successful: bool);

    /// Enables auth for the user. Auth is enabled by default. While auth is
    /// disabled, the user cannot unlock the device.
    fn enable_auth_for_user(&self, account_id: &AccountId);

    /// Disables auth for the user, with the data that customizes the lock
    /// screen UI.
    fn disable_auth_for_user(
        &self,
        account_id: &AccountId,
        auth_disabled_data: &Self::AuthDisabledData,
    );

    /// Called when the authentication stage changes.
    fn authentication_stage_change(&self, auth_state: AuthenticationStage);

    fn set_tpm_locked_state(&self, user: &AccountId, is_locked: bool, time_left: TimeDelta);

    /// Enables or disables tap-to-unlock for the user.
    fn set_tap_to_unlock_enabled_for_user(&self, account_id: &AccountId, enabled: bool);

    /// Forces the online sign-in of the user.
    fn force_online_sign_in_for_user(&self, account_id: &AccountId);

    /// Called when the avatar of the account changes.
    fn set_avatar_for_user(&self, account_id: &AccountId, avatar: &Self::UserAvatar);

    /// Called when new system information is available.
    /// `show` says whether the information is shown. `enforced` says whether
    /// some user operations (such as pressing alt-v) can change that.
    /// `local_build_stamp` is empty unless the build sets
    /// `enable_local_build_stamp`.
    #[allow(clippy::too_many_arguments)]
    fn set_system_info(
        &self,
        show: bool,
        enforced: bool,
        os_version_label_text: &str,
        enterprise_info_text: &str,
        bluetooth_name: &str,
        local_build_stamp: &str,
        adb_sideloading_enabled: bool,
    );

    /// Sets the display name of the public session of the account.
    fn set_public_session_display_name(&self, account_id: &AccountId, display_name: &str);

    /// Sets the locales of the public session of the account. `show_advanced_view`
    /// is true when the advanced, expanded user view is shown.
    fn set_public_session_locales(
        &self,
        account_id: &AccountId,
        locales: &[Self::LocaleItem],
        default_locale: &str,
        show_advanced_view: bool,
    );

    /// Sets the keyboard layouts of the public session of the account, for
    /// the locale `locale`.
    fn set_public_session_keyboard_layouts(
        &self,
        account_id: &AccountId,
        locale: &str,
        keyboard_layouts: &[Self::InputMethodItem],
    );

    /// Sets whether the full management disclosure is shown on the login
    /// screen of a public or managed session.
    fn set_public_session_show_full_management_disclosure(
        &self,
        show_full_management_disclosure: bool,
    );

    /// Called when the dialog that hosts OOBE changes state. The dialog
    /// supports the parts of login that are written in JS and HTML, such as
    /// add user or powerwash.
    fn notify_oobe_dialog_state(&self, state: Self::OobeDialogState);

    fn notify_focus_pod(&self, account_id: &AccountId);
}
