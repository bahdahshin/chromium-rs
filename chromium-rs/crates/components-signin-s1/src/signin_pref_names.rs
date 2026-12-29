// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! `components/signin/public/base/signin_pref_names.h` and `.cc`.
//!
//! Names of the preferences. The Android, iOS and Apple names are not ported.

pub const ACCOUNT_ID_MIGRATION_STATE: &str = "account_id_migration_state";
pub const ACCOUNT_INFO: &str = "account_info";
pub const ACCOUNT_PREVIEW_PREFERENCE: &str = "signin.account_preview_preference";
pub const ACCOUNT_PREVIEW_SWITCHING_PREFERENCE: &str =
    "signin.account_preview_switching_preference";
pub const ACCOUNT_PREVIEW_DATA_LAST_UPDATE_PREF: &str = "signin.account_preview_data_last_update";
pub const ACCOUNT_PREVIEW_DATA_LAST429_TIME_PREF: &str =
    "signin.account_preview_data_last_429_time";
pub const ACCOUNT_PREVIEW_DATA_LAST_FETCH_ACCOUNTS: &str =
    "signin.account_preview_data_last_fetch_accounts";
pub const ACCOUNT_PREVIEW_SELECTION_HEURISTIC_SCORES_LAST_RECORDED_PREF: &str =
    "signin.account_preview.selection_heuristic_scores_last_recorded";
pub const ACCOUNT_PREVIEW_SWITCHING_HEURISTIC_LAST_RECORDED_PREF: &str =
    "signin.account_preview.switching_heuristic_last_recorded";
pub const ACCOUNT_PREVIEW_DAILY_STATE_LAST_RECORDED_PREF: &str =
    "signin.account_preview.daily_state_last_recorded";
pub const ACCOUNT_PREVIEW_NON_PERIODIC_FETCH_COUNT_PREF: &str =
    "signin.account_preview_non_periodic_fetch_count";
pub const GAIA_COOKIE_HASH: &str = "gaia_cookie.hash";
pub const GAIA_COOKIE_CHANGED_TIME: &str = "gaia_cookie.changed_time";
pub const GAIA_COOKIE_PERIODIC_REPORT_TIME: &str = "gaia_cookie.periodic_report_time_2";
pub const GOOGLE_SERVICES_ACCOUNT_ID: &str = "google.services.account_id";
pub const GOOGLE_SERVICES_CONSENTED_TO_SYNC: &str = "google.services.consented_to_sync";
pub const GOOGLE_SERVICES_LAST_SYNCING_GAIA_ID: &str = "google.services.last_gaia_id";
pub const GOOGLE_SERVICES_LAST_SYNCING_USERNAME: &str = "google.services.last_username";
pub const GOOGLE_SERVICES_LAST_SIGNED_IN_USERNAME: &str = "google.services.last_signed_in_username";
pub const GOOGLE_SERVICES_SIGNIN_SCOPED_DEVICE_ID: &str = "google.services.signin_scoped_device_id";
pub const GOOGLE_SERVICES_SYNCING_GAIA_ID_MIGRATED_TO_SIGNED_IN: &str =
    "google.services.syncing_gaia_id_migrated_to_signed_in";
pub const GOOGLE_SERVICES_SYNCING_USERNAME_MIGRATED_TO_SIGNED_IN: &str =
    "google.services.syncing_username_migrated_to_signed_in";
pub const GOOGLE_SERVICES_SYNCING_USER_MIGRATION_TYPE: &str =
    "google.services.syncing_user_migration_type";
pub const GOOGLE_SERVICES_USERNAME_PATTERN: &str = "google.services.username_pattern";
pub const GOOGLE_WEB_ACCOUNT_ALIGNMENT_LAST_RECORDED_TIME: &str =
    "signin.google_web_account_alignment.last_recorded_time";
pub const GOOGLE_WEB_UNPARAMETERIZED_ACTIVE_DAYS_BITMASK: &str =
    "signin.google_web_account_alignment.unparameterized_active_days_bitmask";
pub const GOOGLE_WEB_UNPARAMETERIZED_LAST_ACTIVE_DAY: &str =
    "signin.google_web_account_alignment.unparameterized_last_active_day";
pub const SIGNED_IN_WITH_CREDENTIAL_PROVIDER: &str = "signin.with_credential_provider";
pub const SIGNIN_ALLOWED: &str = "signin.allowed";
pub const GAIA_COOKIE_LAST_LIST_ACCOUNTS_BINARY_DATA: &str =
    "gaia_cookie.last_list_accounts_binary_data";
pub const HISTORY_SYNC_LAST_DECLINED_TIMESTAMP: &str =
    "signin.history_sync.last_declined_timestamp";
pub const HISTORY_SYNC_SUCCESSIVE_DECLINE_COUNT: &str =
    "signin.history_sync.successive_decline_count";
pub const SIGNIN_ALLOWED_ON_NEXT_STARTUP: &str = "signin.allowed_on_next_startup";
pub const ADDRESS_SIGN_IN_PROMO_SHOWN_COUNT_PER_PROFILE: &str =
    "signin.AddressSignInPromoShownCount";
pub const BOOKMARK_SIGN_IN_PROMO_SHOWN_COUNT_PER_PROFILE: &str =
    "signin.BookmarkSignInPromoShownCount";
pub const PASSWORD_SIGN_IN_PROMO_SHOWN_COUNT_PER_PROFILE: &str =
    "signin.PasswordSignInPromoShownCount";
pub const PROFILE_SEPARATION_SETTINGS: &str = "profile_separation.settings";
pub const PROFILE_SEPARATION_DATA_MIGRATION_SETTINGS: &str =
    "profile_separation.data_migration_settings";
pub const PROFILE_SEPARATION_DOMAIN_EXCEPTION_LIST: &str =
    "profile_separation.domain_exception_list";
pub const USER_CLOUD_SIGNIN_POLICY_RESPONSE_FROM_POLICY_TEST_PAGE: &str =
    "signin.user_cloud_signin_policy_response_from_policy_test_page";
pub const EXPLICIT_BROWSER_SIGNIN: &str = "signin.signin_with_explicit_browser_signin_on";
pub const BOUND_SESSION_CREDENTIALS_ENABLED: &str = "signin.bound_session_credentials_enabled";
pub const PRIMARY_ACCOUNT_SET_AFTER_SIGNIN_MIGRATION: &str =
    "signin.primary_account_set_after_signin_migration";
pub const ACCOUNT_PREVIEW_BEST_CROSS_DEVICE_ACCOUNT: &str =
    "signin.account_preview_best_cross_device_account";
pub const SIGNIN_ALLOWED_ON_NEXT_STARTUP_CACHE: &str = "signin.allowed_on_next_startup_cache";
