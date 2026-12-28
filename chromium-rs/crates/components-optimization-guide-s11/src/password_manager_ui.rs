// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/common/password_manager_ui.{h,cc}`.
//!
//! The C++ `State` is an unscoped enum, and `StateToString` is called with
//! out-of-range values in its test. A Rust enum cannot hold those, so `State`
//! is an `i32` newtype with one associated constant per enumerator.

/// `password_manager::ui::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct State(pub i32);

impl State {
    /// The password manager has nothing to do with the current site.
    pub const INACTIVE_STATE: Self = Self(0);
    /// A password is pending.
    pub const PENDING_PASSWORD_STATE: Self = Self(1);
    /// A password has been saved and we wish to display UI confirming the save
    /// to the user.
    pub const SAVE_CONFIRMATION_STATE: Self = Self(2);
    /// Password was successfully silently updated using Credential Manager.
    pub const UPDATE_CONFIRMATION_STATE: Self = Self(3);
    /// A password has been autofilled, or has just been saved. The icon needs
    /// to be visible, in the management state.
    pub const MANAGE_STATE: Self = Self(4);
    /// The site has asked user to choose a credential.
    pub const CREDENTIAL_REQUEST_STATE: Self = Self(5);
    /// The user was auto signed in to the site. The icon and the auto-signin
    /// toast should be visible.
    pub const AUTO_SIGNIN_STATE: Self = Self(6);
    /// The user submitted a form that we consider to be a change password form.
    /// Chrome needs to ask the user to confirm password updating.
    pub const PENDING_PASSWORD_UPDATE_STATE: Self = Self(7);
    /// The user used a profile credential to log in successfully and should see
    /// a prompt that allows them to move the credential to their account store.
    pub const MOVE_CREDENTIAL_AFTER_LOG_IN_STATE: Self = Self(8);
    /// Last compromised password was updated and the user is safe.
    pub const PASSWORD_UPDATED_SAFE_STATE: Self = Self(9);
    /// A compromised password was updated and the user has more to fix.
    pub const PASSWORD_UPDATED_MORE_TO_FIX: Self = Self(10);
    /// A password was successfully autofilled and user should see a biometric
    /// authentication before filling promo.
    pub const BIOMETRIC_AUTHENTICATION_FOR_FILLING_STATE: Self = Self(11);
    /// The user enabled biometric authentication before filling feature from
    /// the promo dialog and successfully authenticated.
    pub const BIOMETRIC_AUTHENTICATION_CONFIRMATION_STATE: Self = Self(12);
    /// A form that contained generated password and was missing username, was
    /// successfully submitted. Only used when there were no credentials saved
    /// for current domain.
    pub const GENERATED_PASSWORD_CONFIRMATION_STATE: Self = Self(13);
    /// Saved credentials cannot be filled because of a Keychain error.
    pub const KEYCHAIN_ERROR_STATE: Self = Self(14);
    /// For the current sign-in form, one of the stored credentials is shared by
    /// another user. The user is notified about the existence of that
    /// credential using a native bubble. The bubble keeps showing every time the
    /// user visits the sign-in form until the user explicitly interacts with the
    /// notification bubble.
    pub const NOTIFY_RECEIVED_SHARED_CREDENTIALS: Self = Self(15);
    /// Move credential bubble opened from the footer in manage bubble.
    pub const MOVE_CREDENTIAL_FROM_MANAGE_BUBBLE_STATE: Self = Self(16);
    /// Passkey was successfully created and saved.
    pub const PASSKEY_SAVED_CONFIRMATION_STATE: Self = Self(17);
    /// Passkey was successfully deleted.
    pub const PASSKEY_DELETED_CONFIRMATION_STATE: Self = Self(18);
    /// Passkey was successfully updated.
    pub const PASSKEY_UPDATED_CONFIRMATION_STATE: Self = Self(19);
    /// Passkey was successfully deleted because it was not present on an all
    /// accepted credentials report.
    pub const PASSKEY_NOT_ACCEPTED_STATE: Self = Self(20);
    /// A passkey was created automatically to "upgrade" an existing password for
    /// the same website and user.
    pub const PASSKEY_UPGRADE_STATE: Self = Self(21);
    /// Password change flow ended successfully. User can trigger this state
    /// from the password change success toast.
    pub const PASSWORD_CHANGE_STATE: Self = Self(22);
}

/// `password_manager::ui::StateToString`: the name of the state and its number,
/// such as `"MANAGE_STATE (4)"`. Numbers that are not a state give
/// `"UNKNOWN_STATE"`.
pub fn state_to_string(state: State) -> String {
    let state_name = match state {
        State::INACTIVE_STATE => "INACTIVE_STATE",
        State::PENDING_PASSWORD_STATE => "PENDING_PASSWORD_STATE",
        State::SAVE_CONFIRMATION_STATE => "SAVE_CONFIRMATION_STATE",
        State::UPDATE_CONFIRMATION_STATE => "UPDATE_CONFIRMATION_STATE",
        State::MANAGE_STATE => "MANAGE_STATE",
        State::CREDENTIAL_REQUEST_STATE => "CREDENTIAL_REQUEST_STATE",
        State::AUTO_SIGNIN_STATE => "AUTO_SIGNIN_STATE",
        State::PENDING_PASSWORD_UPDATE_STATE => "PENDING_PASSWORD_UPDATE_STATE",
        State::MOVE_CREDENTIAL_AFTER_LOG_IN_STATE => "MOVE_CREDENTIAL_AFTER_LOG_IN_STATE",
        State::PASSWORD_UPDATED_SAFE_STATE => "PASSWORD_UPDATED_SAFE_STATE",
        State::PASSWORD_UPDATED_MORE_TO_FIX => "PASSWORD_UPDATED_MORE_TO_FIX",
        State::BIOMETRIC_AUTHENTICATION_FOR_FILLING_STATE => {
            "BIOMETRIC_AUTHENTICATION_FOR_FILLING_STATE"
        }
        State::BIOMETRIC_AUTHENTICATION_CONFIRMATION_STATE => {
            "BIOMETRIC_AUTHENTICATION_CONFIRMATION_STATE"
        }
        State::GENERATED_PASSWORD_CONFIRMATION_STATE => "GENERATED_PASSWORD_CONFIRMATION_STATE",
        State::KEYCHAIN_ERROR_STATE => "KEYCHAIN_ERROR_STATE",
        State::NOTIFY_RECEIVED_SHARED_CREDENTIALS => "NOTIFY_RECEIVED_SHARED_CREDENTIALS",
        State::MOVE_CREDENTIAL_FROM_MANAGE_BUBBLE_STATE => {
            "MOVE_CREDENTIAL_FROM_MANAGE_BUBBLE_STATE"
        }
        State::PASSKEY_SAVED_CONFIRMATION_STATE => "PASSKEY_SAVED_CONFIRMATION_STATE",
        State::PASSKEY_DELETED_CONFIRMATION_STATE => "PASSKEY_DELETED_CONFIRMATION_STATE",
        State::PASSKEY_UPDATED_CONFIRMATION_STATE => "PASSKEY_UPDATED_CONFIRMATION_STATE",
        State::PASSKEY_NOT_ACCEPTED_STATE => "PASSKEY_NOT_ACCEPTED_STATE",
        State::PASSKEY_UPGRADE_STATE => "PASSKEY_UPGRADE_STATE",
        State::PASSWORD_CHANGE_STATE => "PASSWORD_CHANGE_STATE",
        _ => "UNKNOWN_STATE",
    };
    format!("{} ({})", state_name, state.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_to_string_names() {
        // Test a few valid states.
        assert_eq!(state_to_string(State::INACTIVE_STATE), "INACTIVE_STATE (0)");
        assert_eq!(
            state_to_string(State::PENDING_PASSWORD_STATE),
            "PENDING_PASSWORD_STATE (1)"
        );

        // Test invalid state (e.g. cast from int).
        assert_eq!(state_to_string(State(-1)), "UNKNOWN_STATE (-1)");
        assert_eq!(state_to_string(State(999)), "UNKNOWN_STATE (999)");
    }
}
