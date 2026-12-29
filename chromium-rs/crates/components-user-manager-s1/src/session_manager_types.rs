// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/session_manager/session_manager_types.h`: the session state,
//! the session id, the limit of user sessions and the unlock types.

/// The state of the session. The discriminants are those of the C++ enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SessionState {
    /// Default value, when the session state has not been initialized yet.
    #[default]
    Unknown = 0,
    /// Running the out of box UI.
    Oobe,
    /// Running the login UI of the primary user, including the post login
    /// steps.
    LoginPrimary,
    /// A transient state between the login states and `Active`, while the
    /// login screen is still visible.
    LoggedInNotActive,
    /// A user has logged in and the login UI is hidden.
    Active,
    /// The session screen is locked.
    Locked,
    /// Same as `LoginPrimary`, for multi-profile sign in.
    LoginSecondary,
    /// The device is being repaired and the RMA app is active.
    Rma,
}

/// A type for a session id.
pub type SessionId = i32;

/// Limits the number of logged in users to 5. See b/64593342.
pub const MAXIMUM_NUMBER_OF_USER_SESSIONS: i32 = 5;

/// The type of unlock method used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnlockType {
    Password,
    Pin,
    Fingerprint,
    ChallengeResponse,
    EasyUnlock,
    Unknown,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_state_discriminants_follow_the_cpp_order() {
        assert_eq!(SessionState::Unknown as i32, 0);
        assert_eq!(SessionState::Oobe as i32, 1);
        assert_eq!(SessionState::LoginPrimary as i32, 2);
        assert_eq!(SessionState::LoggedInNotActive as i32, 3);
        assert_eq!(SessionState::Active as i32, 4);
        assert_eq!(SessionState::Locked as i32, 5);
        assert_eq!(SessionState::LoginSecondary as i32, 6);
        assert_eq!(SessionState::Rma as i32, 7);
    }

    #[test]
    fn default_state_is_unknown() {
        assert_eq!(SessionState::default(), SessionState::Unknown);
    }

    #[test]
    fn maximum_number_of_user_sessions_is_five() {
        assert_eq!(MAXIMUM_NUMBER_OF_USER_SESSIONS, 5);
    }
}
