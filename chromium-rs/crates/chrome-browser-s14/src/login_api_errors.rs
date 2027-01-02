// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/chromeos/extensions/login_screen/login/errors.{h,cc}`:
//! the error messages of the `chrome.loginScreen` login API.

/// `login_api_errors::kAlreadyActiveSession`.
pub const ALREADY_ACTIVE_SESSION: &str = "There is already an active session";
/// `login_api_errors::kLoginScreenIsNotActive`.
pub const LOGIN_SCREEN_IS_NOT_ACTIVE: &str = "Login screen is not active";
/// `login_api_errors::kAnotherLoginAttemptInProgress`.
pub const ANOTHER_LOGIN_ATTEMPT_IN_PROGRESS: &str = "Another login attempt is in progress";
/// `login_api_errors::kNoManagedGuestSessionAccounts`.
pub const NO_MANAGED_GUEST_SESSION_ACCOUNTS: &str = "No managed guest session accounts";
/// `login_api_errors::kNoLockableSession`.
pub const NO_LOCKABLE_SESSION: &str = "There is no lockable session";
/// `login_api_errors::kSessionIsNotActive`.
pub const SESSION_IS_NOT_ACTIVE: &str = "Session is not active";
/// `login_api_errors::kNoUnlockableSession`.
pub const NO_UNLOCKABLE_SESSION: &str = "There is no unlockable session";
/// `login_api_errors::kSessionIsNotLocked`.
pub const SESSION_IS_NOT_LOCKED: &str = "Session is not locked";
/// `login_api_errors::kAnotherUnlockAttemptInProgress`.
pub const ANOTHER_UNLOCK_ATTEMPT_IN_PROGRESS: &str = "Another unlock attempt is in progress";
/// `login_api_errors::kAuthenticationFailed`.
pub const AUTHENTICATION_FAILED: &str = "Authentication failed";
/// `login_api_errors::kSharedMGSAlreadyLaunched`.
pub const SHARED_MGS_ALREADY_LAUNCHED: &str =
    "Shared Managed Guest Session has already been launched";
/// `login_api_errors::kNoSharedMGSFound`.
pub const NO_SHARED_MGS_FOUND: &str = "No shared Managed Guest Session found";
/// `login_api_errors::kSharedSessionIsNotActive`.
pub const SHARED_SESSION_IS_NOT_ACTIVE: &str = "Shared session is not active";
/// `login_api_errors::kSharedSessionAlreadyLaunched`.
pub const SHARED_SESSION_ALREADY_LAUNCHED: &str =
    "Another shared session has already been launched";
/// `login_api_errors::kCleanupInProgress`.
pub const CLEANUP_IN_PROGRESS: &str = "Cleanup is already in progress";
/// `login_api_errors::kUnlockFailure`.
pub const UNLOCK_FAILURE: &str = "Managed Guest Session unlock failed";
/// `login_api_errors::kDeviceRestrictedManagedGuestSessionNotEnabled`.
pub const DEVICE_RESTRICTED_MANAGED_GUEST_SESSION_NOT_ENABLED: &str =
    "DeviceRestrictedManagedGuestSessionEnabled policy is not enabled for shared kiosk mode";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_match_the_cpp_strings() {
        assert_eq!(ALREADY_ACTIVE_SESSION, "There is already an active session");
        assert_eq!(SESSION_IS_NOT_LOCKED, "Session is not locked");
        assert_eq!(
            DEVICE_RESTRICTED_MANAGED_GUEST_SESSION_NOT_ENABLED,
            "DeviceRestrictedManagedGuestSessionEnabled policy is not enabled for shared kiosk mode"
        );
    }
}
