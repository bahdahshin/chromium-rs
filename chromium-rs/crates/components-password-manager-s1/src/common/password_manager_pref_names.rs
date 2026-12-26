// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/common/password_manager_pref_names.h`.
//!
//! Only the preference names that exist on Linux and ChromeOS are here. The
//! names that are defined only for Windows, macOS, iOS, Apple or Android are
//! not ported, with one exception: `BIOMETRIC_AUTHENTICATION_BEFORE_FILLING`
//! is defined in C++ for Mac, Windows and Android only. It is kept here under
//! its C++ name, but it is not defined in the Linux or ChromeOS build, and no
//! code in this crate reads it.

pub const AUTOMATED_PASSWORD_CHANGE_ENABLED: &str = "automated_password_change_enabled";
pub const AUTOMATIC_PASSKEY_UPGRADES: &str = "credentials_enable_automatic_passkey_upgrades";
pub const CREDENTIALS_ENABLE_AUTOSIGNIN: &str = "credentials_enable_autosignin";
pub const CREDENTIALS_ENABLE_SERVICE: &str = "credentials_enable_service";
pub const CREDENTIALS_ENABLE_PASSKEYS: &str = "credentials_enable_passkeys";
pub const DELETING_UNDECRYPTABLE_PASSWORDS_ENABLED: &str =
    "password_manager.deleteting_undecryptable_passwords_enabled";
pub const TOTAL_PASSWORDS_AVAILABLE_FOR_ACCOUNT: &str = "total_passwords_available_for_account";
pub const TOTAL_PASSWORDS_AVAILABLE_FOR_PROFILE: &str = "total_passwords_available_for_profile";
pub const PASSWORD_REMOVAL_REASON_FOR_ACCOUNT: &str = "password_removal_reason_for_account";
pub const PASSWORD_REMOVAL_REASON_FOR_PROFILE: &str = "password_removal_reason_for_profile";
pub const LOCAL_PASSWORD_HASH_DATA_LIST: &str = "local.password_hash_data_list";
pub const WAS_AUTO_SIGN_IN_FIRST_RUN_EXPERIENCE_SHOWN: &str =
    "profile.was_auto_sign_in_first_run_experience_shown";
pub const WERE_OLD_GOOGLE_LOGINS_REMOVED: &str = "profile.were_old_google_logins_removed";
pub const OBSOLETE_ACCOUNT_STORAGE_PER_ACCOUNT_SETTINGS: &str =
    "profile.password_account_storage_settings";
pub const ON_DEVICE_ENCRYPTION_STATE_PASSKEY_LAST_REPORTING_TIME: &str =
    "password_manager.on_device_encryption_state_passkey_last_reporting_time";
pub const ON_DEVICE_ENCRYPTION_STATE_PASSKEY_LAST_REPORTED_BUCKET: &str =
    "password_manager.on_device_encryption_state_passkey_last_reported_bucket";
pub const ON_DEVICE_ENCRYPTION_STATE_PASSWORD_LAST_REPORTING_TIME: &str =
    "password_manager.on_device_encryption_state_password_last_reporting_time";
pub const ON_DEVICE_ENCRYPTION_STATE_PASSWORD_LAST_REPORTED_BUCKET: &str =
    "password_manager.on_device_encryption_state_password_last_reported_bucket";
pub const ON_DEVICE_ENCRYPTION_LAST_SIGN_IN_TIME: &str =
    "password_manager.on_device_encryption_last_sign_in_time";
pub const ON_DEVICE_ENCRYPTION_PASSKEY_FIRST_UNLOCK_TIME: &str =
    "password_manager.on_device_encryption_passkey_first_unlock_time";
pub const ON_DEVICE_ENCRYPTION_PASSKEY_TIME_TO_UNLOCK_LAST_REPORTING_TIME: &str =
    "password_manager.on_device_encryption_passkey_time_to_unlock_last_reporting_time";
pub const ON_DEVICE_ENCRYPTION_PASSWORD_FIRST_UNLOCK_TIME: &str =
    "password_manager.on_device_encryption_password_first_unlock_time";
pub const ON_DEVICE_ENCRYPTION_PASSWORD_TIME_TO_UNLOCK_LAST_REPORTING_TIME: &str =
    "password_manager.on_device_encryption_password_time_to_unlock_last_reporting_time";
pub const ON_DEVICE_ENCRYPTION_PASSKEY_LAST_KEY_CHECK_TIME: &str =
    "password_manager.on_device_encryption_passkey_last_key_check_time";
pub const ON_DEVICE_ENCRYPTION_PASSKEY_CACHED_SECURITY_DOMAIN_STATE: &str =
    "password_manager.on_device_encryption_passkey_cached_security_domain_state";
pub const ON_DEVICE_ENCRYPTION_PASSKEY_CACHED_ACCOUNT_GAIA_ID_HASH: &str =
    "password_manager.on_device_encryption_passkey_cached_account_gaia_id_hash";
pub const LAST_TIME_OBSOLETE_HTTP_CREDENTIALS_REMOVED: &str =
    "profile.last_time_obsolete_http_credentials_removed";
pub const LAST_TIME_PASSWORD_CHECK_COMPLETED: &str = "profile.last_time_password_check_completed";
pub const LAST_TIME_PASSWORD_STORE_METRICS_REPORTED: &str =
    "profile.last_time_password_store_metrics_reported";
pub const PASSWORD_HASH_DATA_LIST: &str = "profile.password_hash_data_list";
pub const PASSWORD_LEAK_DETECTION_ENABLED: &str = "profile.password_manager_leak_detection";
pub const PASSWORD_DISMISS_COMPROMISED_ALERT_ENABLED: &str =
    "profile.password_dismiss_compromised_alert";
pub const PASSWORDS_PREF_WITH_NEW_LABEL_USED: &str = "passwords_pref_with_new_label_used";
pub const PROFILE_STORE_DATE_LAST_USED_FOR_FILLING: &str =
    "password_manager.profile_store_date_last_used_for_filling";
pub const ACCOUNT_STORE_DATE_LAST_USED_FOR_FILLING: &str =
    "password_manager.account_store_date_last_used_for_filling";
pub const BIOMETRIC_AUTH_BEFORE_FILLING_PROMO_SHOWN_COUNTER: &str =
    "password_manager.biometric_authentication_filling_promo_counter";
pub const HAS_USER_INTERACTED_WITH_BIOMETRIC_AUTH_PROMO: &str =
    "password_manager.has_user_interacted_with_biometric_authentication_promo";
pub const HAD_BIOMETRICS_AVAILABLE: &str = "password_manager.had_biometrics_available";
pub const BIOMETRIC_AUTHENTICATION_BEFORE_FILLING: &str =
    "password_manager.biometric_authentication_filling";
pub const PASSWORD_MANAGER_PROMO_CARDS_LIST: &str = "password_manager.password_promo_cards_list";
pub const PASSWORD_CHANGE_WITH_PRIVATE_INFERENCE_NOTICE_AGREEMENT: &str =
    "password_manager.password_change_with_private_inference_notice_agreement";
pub const PASSWORD_SHARING_ENABLED: &str = "password_manager.password_sharing_enabled";
pub const RELAUNCH_CHROME_BUBBLE_DISMISSED_COUNTER: &str =
    "password_manager.relaunch_chrome_bubble_dismissed_counter";
pub const CLEARING_UNDECRYPTABLE_PASSWORDS: &str =
    "password_manager.clearing_undecryptable_passwords";
pub const PROFILE_STORE_MIGRATED_TO_OS_CRYPT_ASYNC: &str =
    "password_manager.profile_store_migrated_to_os_crypt_async";
pub const ACCOUNT_STORE_MIGRATED_TO_OS_CRYPT_ASYNC: &str =
    "password_manager.account_store_migrated_to_os_crypt_async";
pub const ACCOUNT_STORE_BACKUP_PASSWORD_CLEANING_LAST_TIMESTAMP: &str =
    "password_manager.account_store_backup_password_cleaning_last_timestamp";
pub const PROFILE_STORE_BACKUP_PASSWORD_CLEANING_LAST_TIMESTAMP: &str =
    "password_manager.profile_store_backup_password_cleaning_last_timestamp";
pub const LAST_NEGATIVE_PASSWORD_CHANGE_TIMESTAMP: &str =
    "password_manager.last_negative_password_change_timestamp";
pub const REMOTE_ACTOR_MANUAL_AUTH_SAVE_TO_GPM_DEFAULT: &str =
    "credentials_agent_manual_entry_save_to_gpm_default";
pub const PASSWORD_MANAGER_BLOCKLIST: &str = "password_manager.password_manager_blocklist";
pub const PIN_AUTHENTICATION_AVAILABLE_ON_CHROME_OS: &str =
    "password_manager.pin_authentication_available_on_chrome_os";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique() {
        assert_ne!(
            TOTAL_PASSWORDS_AVAILABLE_FOR_ACCOUNT,
            TOTAL_PASSWORDS_AVAILABLE_FOR_PROFILE
        );
        assert_eq!(CREDENTIALS_ENABLE_SERVICE, "credentials_enable_service");
    }
}
