// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/browser/features/password_manager_features_util`.

use crate::sync_service::{DisableReason, SyncService, SyncUserSettingsView, TransportState};
use components_sync_s1::base::user_selectable_type::UserSelectableType;

/// `password_manager::features_util::PasswordAccountStorageUserState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasswordAccountStorageUserState {
    /// Signed-out user (so account storage is disabled).
    SignedOutUser,
    /// Signed-in non-syncing user, with account storage disabled.
    SignedInUser,
    /// Signed-in non-syncing user, with account storage enabled.
    SignedInAccountStoreUser,
    /// Syncing user.
    SyncUser,
}

/// `password_manager::features_util::PasswordAccountStorageUsageLevel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasswordAccountStorageUsageLevel {
    /// The user is not using the account-scoped password storage. Either they're
    /// not signed in, or account storage was disabled.
    NotUsingAccountStorage = 0,
    /// The user is signed in (but not syncing) and has account storage enabled.
    UsingAccountStorage = 1,
    /// The user has enabled Sync.
    Syncing = 2,
}

/// `kPasswordChangeSuggestedPasswordsAdoption`, a histogram name.
pub const PASSWORD_CHANGE_SUGGESTED_PASSWORDS_ADOPTION: &str =
    "Has user ever adopted suggested passwords";
/// `kPasswordChangeBreachedPasswordsCount`, a histogram name.
pub const PASSWORD_CHANGE_BREACHED_PASSWORDS_COUNT: &str = "Number of breached passwords";
/// `kPasswordChangeSavedPasswordsCount`, a histogram name.
pub const PASSWORD_CHANGE_SAVED_PASSWORDS_COUNT: &str = "Number of saved passwords";
/// `kPasswordChangeRuntime`, a histogram name.
pub const PASSWORD_CHANGE_RUNTIME: &str = "Password change feature runtime, in milliseconds";
/// `kPasswordChangeBlockingChallengeDetected`, a histogram name.
pub const PASSWORD_CHANGE_BLOCKING_CHALLENGE_DETECTED: &str =
    "Was there a blocking challenge (e.g. OTP) in the flow";

/// `features_util::IsAccountStorageActive`.
pub fn is_account_storage_active<S: SyncService + ?Sized>(sync_service: Option<&S>) -> bool {
    let Some(sync_service) = sync_service else {
        return false;
    };
    if sync_service.is_local_sync_enabled() {
        return false;
    }
    // Linux is not Android, so the Sync-feature check applies.
    if sync_service.is_sync_feature_enabled() {
        return false;
    }
    match sync_service.get_transport_state() {
        // Disable in case of an auth error, because then the account store can't
        // upload data. Signing out in this state might not clear the store, and
        // the leftover data might end up in another account that signs in later.
        TransportState::Disabled | TransportState::Paused => return false,
        TransportState::StartDeferred
        | TransportState::Initializing
        | TransportState::PendingDesiredConfiguration
        | TransportState::Configuring
        | TransportState::Active => {}
    }
    // Disable in case of encryption errors. The presence of encryption errors can
    // only be checked once the sync engine is initialized.
    let settings = sync_service.get_user_settings();
    if sync_service.is_engine_initialized()
        && (settings.is_passphrase_required() || settings.is_trusted_vault_key_required())
    {
        return false;
    }
    settings
        .get_selected_types()
        .contains(&UserSelectableType::Passwords)
}

/// `features_util::ComputePasswordAccountStorageUserState`.
pub fn compute_password_account_storage_user_state<S: SyncService + ?Sized>(
    sync_service: Option<&S>,
) -> PasswordAccountStorageUserState {
    // The SyncService can be null in incognito, or due to a commandline flag. In
    // those cases, simply consider the user as signed out.
    let Some(sync_service) = sync_service else {
        return PasswordAccountStorageUserState::SignedOutUser;
    };
    if sync_service.is_sync_feature_enabled() {
        return PasswordAccountStorageUserState::SyncUser;
    }
    if sync_service.has_disable_reason(DisableReason::NotSignedIn) {
        return PasswordAccountStorageUserState::SignedOutUser;
    }
    if is_account_storage_active(Some(sync_service)) {
        return PasswordAccountStorageUserState::SignedInAccountStoreUser;
    }
    PasswordAccountStorageUserState::SignedInUser
}

/// `features_util::ComputePasswordAccountStorageUsageLevel`.
pub fn compute_password_account_storage_usage_level<S: SyncService + ?Sized>(
    sync_service: Option<&S>,
) -> PasswordAccountStorageUsageLevel {
    use PasswordAccountStorageUsageLevel as UsageLevel;
    use PasswordAccountStorageUserState as UserState;
    match compute_password_account_storage_user_state(sync_service) {
        UserState::SignedOutUser | UserState::SignedInUser => UsageLevel::NotUsingAccountStorage,
        UserState::SignedInAccountStoreUser => UsageLevel::UsingAccountStorage,
        UserState::SyncUser => UsageLevel::Syncing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::FakeSyncService;
    use components_signin_s1::consent_level::ConsentLevel;
    use components_signin_s5::account_info::CoreAccountInfo;

    fn signed_in_info() -> CoreAccountInfo {
        CoreAccountInfo {
            email: "test@email.com".to_string(),
            ..CoreAccountInfo::default()
        }
    }

    #[test]
    fn is_account_storage_active_signed_out() {
        let mut sync_service = FakeSyncService::default();
        sync_service.set_signed_out();
        assert!(!is_account_storage_active(Some(&sync_service)));
    }

    #[test]
    fn is_account_storage_active_signed_in_with_local_sync_enabled() {
        let mut sync_service = FakeSyncService::default();
        sync_service.set_signed_in(ConsentLevel::Signin, signed_in_info());
        sync_service.local_sync_enabled = true;
        assert!(!is_account_storage_active(Some(&sync_service)));
    }

    #[test]
    fn is_account_storage_active_signed_in_with_auth_error() {
        let mut sync_service = FakeSyncService::default();
        sync_service.set_signed_in(ConsentLevel::Signin, signed_in_info());
        sync_service.set_persistent_auth_error();
        assert!(!is_account_storage_active(Some(&sync_service)));
    }

    #[test]
    fn is_account_storage_active_signed_in_with_passphrase_error() {
        let mut sync_service = FakeSyncService::default();
        sync_service.set_signed_in(ConsentLevel::Signin, signed_in_info());
        sync_service.settings.passphrase_required = true;
        assert!(!is_account_storage_active(Some(&sync_service)));
    }

    #[test]
    fn is_account_storage_active_signed_in_with_trusted_vault_error() {
        let mut sync_service = FakeSyncService::default();
        sync_service.set_signed_in(ConsentLevel::Signin, signed_in_info());
        sync_service.settings.trusted_vault_key_required = true;
        assert!(!is_account_storage_active(Some(&sync_service)));
    }

    #[test]
    fn is_account_storage_active_signed_in_with_passwords_data_type_disabled() {
        let mut sync_service = FakeSyncService::default();
        sync_service.set_signed_in(ConsentLevel::Signin, signed_in_info());
        sync_service.set_selected_type(UserSelectableType::Passwords, false);
        assert!(!is_account_storage_active(Some(&sync_service)));
    }

    #[test]
    fn is_account_storage_active_signed_in_healthy() {
        let mut sync_service = FakeSyncService::default();
        sync_service.set_signed_in(ConsentLevel::Signin, signed_in_info());
        assert!(is_account_storage_active(Some(&sync_service)));
    }

    #[test]
    fn is_account_storage_active_syncing() {
        // `BUILDFLAG(IS_ANDROID)` is false on Linux.
        let mut sync_service = FakeSyncService::default();
        sync_service.set_signed_in(ConsentLevel::Sync, signed_in_info());
        assert!(!is_account_storage_active(Some(&sync_service)));
    }

    #[test]
    fn user_state_and_usage_level_follow_the_sync_state() {
        let none: Option<&FakeSyncService> = None;
        assert_eq!(
            compute_password_account_storage_user_state(none),
            PasswordAccountStorageUserState::SignedOutUser
        );
        let mut sync_service = FakeSyncService::default();
        sync_service.set_signed_out();
        assert_eq!(
            compute_password_account_storage_usage_level(Some(&sync_service)),
            PasswordAccountStorageUsageLevel::NotUsingAccountStorage
        );
        sync_service.set_signed_in(ConsentLevel::Signin, signed_in_info());
        assert_eq!(
            compute_password_account_storage_user_state(Some(&sync_service)),
            PasswordAccountStorageUserState::SignedInAccountStoreUser
        );
        assert_eq!(
            compute_password_account_storage_usage_level(Some(&sync_service)),
            PasswordAccountStorageUsageLevel::UsingAccountStorage
        );
        sync_service.set_selected_type(UserSelectableType::Passwords, false);
        assert_eq!(
            compute_password_account_storage_user_state(Some(&sync_service)),
            PasswordAccountStorageUserState::SignedInUser
        );
        sync_service.set_signed_in(ConsentLevel::Sync, signed_in_info());
        assert_eq!(
            compute_password_account_storage_usage_level(Some(&sync_service)),
            PasswordAccountStorageUsageLevel::Syncing
        );
    }
}
