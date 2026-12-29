// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/browser/password_sync_util`.

use crate::features::password_manager_features_util;
use crate::sync_service::{IdentityManager, SyncService, SyncUserSettingsView};
use components_password_manager_s4::browser::password_form::PasswordForm;
use components_prefs_s2::pref_service::PrefService;
use components_safe_browsing_s3::safe_browsing_prefs::{
    matches_password_protection_change_password_url, matches_password_protection_login_url,
};
use components_signin_s1::consent_level::ConsentLevel;
use components_sync_base_2::DataType;
use components_sync_s1::base::user_selectable_type::UserSelectableType;
use google_apis_gaia_s1::gaia_auth_util::are_emails_same;
use google_apis_gaia_s1::gaia_urls::{GaiaUrlEnvironment, GaiaUrls};
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

/// `kGoogleChangePasswordSignonRealm`.
const GOOGLE_CHANGE_PASSWORD_SIGNON_REALM: &str = "https://myaccount.google.com/";

/// `password_manager::sync_util::SyncState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncState {
    NotActive,
    ActiveWithNormalEncryption,
    ActiveWithCustomPassphrase,
}

/// `sync_util::GetAccountEmailIfSyncFeatureEnabledIncludingPasswords`.
pub fn get_account_email_if_sync_feature_enabled_including_passwords<S: SyncService + ?Sized>(
    sync_service: Option<&S>,
) -> String {
    // Return early if sync-the-feature isn't turned on or if the user explicitly
    // disabled password sync.
    let Some(sync_service) = sync_service else {
        return String::new();
    };
    if !is_sync_feature_enabled_including_passwords(Some(sync_service)) {
        return String::new();
    }
    sync_service.get_account_info().email
}

/// `sync_util::IsSyncAccountEmail`.
pub fn is_sync_account_email<I: IdentityManager>(
    username: &str,
    identity_manager: Option<&I>,
    consent_level: ConsentLevel,
) -> bool {
    // `identity_manager` can be null if user is not signed in.
    let Some(identity_manager) = identity_manager else {
        return false;
    };
    let sync_email = identity_manager
        .get_primary_account_info(consent_level)
        .email;
    if sync_email.is_empty() || username.is_empty() {
        return false;
    }
    if !username.contains('@') {
        return false;
    }
    are_emails_same(username, &sync_email)
}

/// `sync_util::IsGaiaCredentialPage`. The Gaia origin comes from `gaia_urls`
/// and `env`, which replace the C++ `GaiaUrls::GetInstance()`.
pub fn is_gaia_credential_page<E: GaiaUrlEnvironment>(
    signon_realm: &str,
    gaia_urls: &GaiaUrls,
    env: &E,
) -> bool {
    let signon_realm_url: GURL = gurl(signon_realm);
    let gaia_signon_realm_url: GURL = gaia_urls.gaia_url(env);
    signon_realm_url == gaia_signon_realm_url
        || signon_realm_url == gurl(GOOGLE_CHANGE_PASSWORD_SIGNON_REALM)
}

/// `sync_util::ShouldSaveEnterprisePasswordHash`.
pub fn should_save_enterprise_password_hash(form: &PasswordForm, prefs: &PrefService) -> bool {
    // The C++ reads `IS_CHROMEOS` itself. This port is for Linux, not ChromeOS.
    matches_password_protection_login_url(&form.url, prefs, false)
        || matches_password_protection_change_password_url(&form.url, prefs)
}

/// `sync_util::HasChosenToSyncPasswords`.
pub fn has_chosen_to_sync_passwords<S: SyncService + ?Sized>(sync_service: Option<&S>) -> bool {
    let Some(sync_service) = sync_service else {
        return false;
    };
    sync_service.get_disable_reasons().is_empty()
        && sync_service
            .get_user_settings()
            .get_selected_types()
            .contains(&UserSelectableType::Passwords)
}

/// `sync_util::IsSyncFeatureEnabledIncludingPasswords`.
pub fn is_sync_feature_enabled_including_passwords<S: SyncService + ?Sized>(
    sync_service: Option<&S>,
) -> bool {
    let Some(sync_service) = sync_service else {
        return false;
    };
    sync_service.is_sync_feature_enabled()
        && sync_service
            .get_user_settings()
            .get_selected_types()
            .contains(&UserSelectableType::Passwords)
}

/// `sync_util::IsSyncFeatureActiveIncludingPasswords`.
pub fn is_sync_feature_active_including_passwords<S: SyncService + ?Sized>(
    sync_service: Option<&S>,
) -> bool {
    is_sync_feature_enabled_including_passwords(sync_service)
        && sync_service.is_some_and(|s| s.get_active_data_types().has(DataType::Passwords))
}

/// `sync_util::GetAccountForSaving`.
pub fn get_account_for_saving<S: SyncService + ?Sized>(sync_service: Option<&S>) -> Option<String> {
    let sync_service = sync_service?;
    if is_sync_feature_enabled_including_passwords(Some(sync_service))
        || password_manager_features_util::is_account_storage_active(Some(sync_service))
    {
        return Some(sync_service.get_account_info().email);
    }
    None
}

/// `sync_util::GetPasswordSyncState`.
pub fn get_password_sync_state<S: SyncService + ?Sized>(sync_service: Option<&S>) -> SyncState {
    let Some(sync_service) = sync_service else {
        return SyncState::NotActive;
    };
    if !sync_service
        .get_active_data_types()
        .has(DataType::Passwords)
    {
        return SyncState::NotActive;
    }
    if sync_service
        .get_user_settings()
        .is_using_explicit_passphrase()
    {
        SyncState::ActiveWithCustomPassphrase
    } else {
        SyncState::ActiveWithNormalEncryption
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{FakeIdentityManager, FakeSyncService};
    use components_signin_s5::account_info::CoreAccountInfo;

    fn info(email: &str) -> CoreAccountInfo {
        CoreAccountInfo {
            email: email.to_string(),
            ..CoreAccountInfo::default()
        }
    }

    #[test]
    fn test_get_account_email_if_sync_feature_enabled_including_passwords() {
        // Syncing passwords, not syncing passwords, and no sync service.
        let mut sync_service = FakeSyncService::default();
        sync_service.set_signed_in(ConsentLevel::Sync, info("a@example.org"));
        sync_service.set_selected_type(UserSelectableType::Passwords, false);
        assert_eq!(
            get_account_email_if_sync_feature_enabled_including_passwords(Some(&sync_service)),
            ""
        );
        sync_service.set_selected_type(UserSelectableType::Passwords, true);
        assert_eq!(
            get_account_email_if_sync_feature_enabled_including_passwords(Some(&sync_service)),
            "a@example.org"
        );
        let none: Option<&FakeSyncService> = None;
        assert_eq!(
            get_account_email_if_sync_feature_enabled_including_passwords(none),
            ""
        );
    }

    #[test]
    fn test_is_sync_account_email() {
        let cases: [(&str, &str, bool); 6] = [
            ("", "", false),
            ("", "user@example.org", false),
            ("sync_user@example.org", "", false),
            ("sync_user@example.org", "sync_user@example.org", true),
            ("sync_user@example.org", "sync_user", false),
            ("sync_user@example.org", "non_sync_user@example.org", false),
        ];
        for (fake_sync_email, input_username, expected) in cases {
            if fake_sync_email.is_empty() {
                let none: Option<&FakeIdentityManager> = None;
                assert_eq!(
                    is_sync_account_email(input_username, none, ConsentLevel::Signin),
                    expected
                );
                continue;
            }
            let mut identity_manager = FakeIdentityManager::default();
            identity_manager.fake_signin_as(fake_sync_email, ConsentLevel::Sync);
            assert_eq!(
                is_sync_account_email(
                    input_username,
                    Some(&identity_manager),
                    ConsentLevel::Signin
                ),
                expected
            );
        }
    }

    #[test]
    fn test_signed_out() {
        let mut sync_service = FakeSyncService::default();
        sync_service.set_signed_out();
        let s = Some(&sync_service);
        assert!(!is_sync_feature_enabled_including_passwords(s));
        assert!(!has_chosen_to_sync_passwords(s));
        assert!(!is_sync_feature_active_including_passwords(s));
        assert_eq!(
            get_account_email_if_sync_feature_enabled_including_passwords(s),
            ""
        );
        assert_eq!(get_password_sync_state(s), SyncState::NotActive);
    }

    #[test]
    fn test_sync_enabled_but_not_for_passwords() {
        let mut sync_service = FakeSyncService::default();
        sync_service.set_signed_in(ConsentLevel::Sync, info(""));
        sync_service.set_selected_types(&[UserSelectableType::History]);
        let s = Some(&sync_service);
        assert!(!is_sync_feature_enabled_including_passwords(s));
        assert!(!has_chosen_to_sync_passwords(s));
        assert!(!is_sync_feature_active_including_passwords(s));
        assert_eq!(get_password_sync_state(s), SyncState::NotActive);
    }

    #[test]
    fn test_sync_enabled() {
        let mut sync_service = FakeSyncService::default();
        sync_service.set_signed_in(ConsentLevel::Sync, info("test@email.com"));
        let s = Some(&sync_service);
        assert!(is_sync_feature_enabled_including_passwords(s));
        assert!(has_chosen_to_sync_passwords(s));
        assert!(is_sync_feature_active_including_passwords(s));
        assert_eq!(
            get_account_email_if_sync_feature_enabled_including_passwords(s),
            "test@email.com"
        );
        assert_eq!(
            get_password_sync_state(s),
            SyncState::ActiveWithNormalEncryption
        );
    }

    #[test]
    fn test_sync_paused() {
        let mut sync_service = FakeSyncService::default();
        sync_service.set_signed_in(ConsentLevel::Sync, info("test@email.com"));
        sync_service.set_persistent_auth_error();
        assert_eq!(
            sync_service.get_transport_state(),
            crate::sync_service::TransportState::Paused
        );
        let s = Some(&sync_service);
        assert!(is_sync_feature_enabled_including_passwords(s));
        assert!(has_chosen_to_sync_passwords(s));
        assert!(!is_sync_feature_active_including_passwords(s));
        assert!(!get_account_email_if_sync_feature_enabled_including_passwords(s).is_empty());
        assert_eq!(get_password_sync_state(s), SyncState::NotActive);
    }

    #[test]
    fn test_sync_enabled_with_custom_passphrase() {
        let mut sync_service = FakeSyncService::default();
        sync_service.set_signed_in(ConsentLevel::Sync, info("test@email.com"));
        sync_service.settings.explicit_passphrase = true;
        let s = Some(&sync_service);
        assert!(is_sync_feature_enabled_including_passwords(s));
        assert!(has_chosen_to_sync_passwords(s));
        assert!(is_sync_feature_active_including_passwords(s));
        assert_eq!(
            get_account_email_if_sync_feature_enabled_including_passwords(s),
            "test@email.com"
        );
        assert_eq!(
            get_password_sync_state(s),
            SyncState::ActiveWithCustomPassphrase
        );
    }

    #[test]
    fn test_signed_in_with_passwords_enabled() {
        let mut sync_service = FakeSyncService::default();
        sync_service.set_signed_in(ConsentLevel::Signin, info("test@email.com"));
        let s = Some(&sync_service);
        assert!(!is_sync_feature_enabled_including_passwords(s));
        assert!(has_chosen_to_sync_passwords(s));
        assert!(!is_sync_feature_active_including_passwords(s));
        assert_eq!(
            get_account_email_if_sync_feature_enabled_including_passwords(s),
            ""
        );
        assert_eq!(
            get_password_sync_state(s),
            SyncState::ActiveWithNormalEncryption
        );
    }

    #[test]
    fn test_signed_in_with_passwords_disabled() {
        let mut sync_service = FakeSyncService::default();
        sync_service.set_signed_in(ConsentLevel::Signin, CoreAccountInfo::default());
        sync_service.set_selected_type(UserSelectableType::Passwords, false);
        let s = Some(&sync_service);
        assert!(!is_sync_feature_enabled_including_passwords(s));
        assert!(!has_chosen_to_sync_passwords(s));
        assert!(!is_sync_feature_active_including_passwords(s));
        assert_eq!(
            get_account_email_if_sync_feature_enabled_including_passwords(s),
            ""
        );
        assert_eq!(get_password_sync_state(s), SyncState::NotActive);
    }

    #[test]
    fn test_signed_in_with_custom_passphrase() {
        let mut sync_service = FakeSyncService::default();
        sync_service.set_signed_in(ConsentLevel::Signin, info("test@email.com"));
        sync_service.settings.explicit_passphrase = true;
        let s = Some(&sync_service);
        assert!(!is_sync_feature_enabled_including_passwords(s));
        assert!(has_chosen_to_sync_passwords(s));
        assert!(!is_sync_feature_active_including_passwords(s));
        assert_eq!(
            get_account_email_if_sync_feature_enabled_including_passwords(s),
            ""
        );
        assert_eq!(
            get_password_sync_state(s),
            SyncState::ActiveWithCustomPassphrase
        );
    }
}
