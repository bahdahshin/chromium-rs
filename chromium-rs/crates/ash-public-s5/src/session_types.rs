// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/session/session_types.h`: the session state and the user
//! sessions.

use components_user_manager_s1::session_manager_types::SessionState;

use crate::session_user_info::UserInfo;

/// `ash::UserIndex`.
pub type UserIndex = i32;

/// `ash::AddUserSessionPolicy`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AddUserSessionPolicy {
    /// Adding a user is allowed.
    #[default]
    Allowed,
    /// Disallowed due to primary user's policy.
    ErrorNotAllowedPrimaryUser,
    /// Disallowed due to no eligible users.
    ErrorNoEligibleUsers,
    /// Disallowed due to reaching maximum supported user.
    ErrorMaximumUsersReached,
    /// Disallowed multi-profile because device is locked to single user.
    ErrorLockedToSingleUser,
}

/// `ash::CycleUserDirection`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CycleUserDirection {
    /// Cycle to the next user.
    Next = 0,
    /// Cycle to the previous user.
    Previous,
}

/// `ash::SessionInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionInfo {
    /// Whether the screen can be locked.
    pub can_lock_screen: bool,
    /// Whether the screen should be locked automatically before suspending.
    pub should_lock_screen_automatically: bool,
    /// Whether the session is in app mode.
    pub is_running_in_app_mode: bool,
    /// Whether the session is a demo session.
    pub is_demo_session: bool,
    /// Sets whether adding a user session to ash is allowed.
    pub add_user_session_policy: AddUserSessionPolicy,
    /// Current state of the ash session.
    pub state: SessionState,
}

/// `ash::UserSession`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserSession {
    /// A user session id, which starts at 1 for the first user session.
    pub session_id: u32,
    /// General user information, like the account id, display name, and avatar.
    pub user_info: UserInfo,
    /// For supervised users only, the email address of the custodian account.
    pub custodian_email: String,
    /// For supervised users only, the email address of the second custodian.
    pub second_custodian_email: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_info_defaults() {
        let info = SessionInfo::default();
        assert!(!info.can_lock_screen);
        assert_eq!(info.add_user_session_policy, AddUserSessionPolicy::Allowed);
        assert_eq!(info.state, SessionState::Unknown);
    }

    #[test]
    fn user_session_defaults_and_equality() {
        let a = UserSession::default();
        assert_eq!(a.session_id, 0);
        assert_eq!(a, UserSession::default());
        let b = UserSession {
            session_id: 1,
            ..Default::default()
        };
        assert_ne!(a, b);
    }

    #[test]
    fn cycle_direction_values() {
        assert_eq!(CycleUserDirection::Next as i32, 0);
        assert_eq!(CycleUserDirection::Previous as i32, 1);
    }
}
