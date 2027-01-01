// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Login preference names of `ash/constants/ash_login_pref_names.h`, in the
//! C++ namespace `ash::prefs`.

pub const LAST_LOGIN_INPUT_METHOD: &str = "login.last_input_method";
pub const OOBE_MARKETING_OPT_IN_SCREEN_FINISHED: &str = "OobeMarketingOptInScreenFinished";
pub const OOBE_MARKETING_OPT_IN_CHOICE: &str = "OobeMarketingOptInChoice";
pub const OOBE_ONBOARDING_TIME: &str = "oobe.onboarding_time";
pub const OOBE_PERKS_DISCOVERY_GAMGEE_SHOWN: &str = "OobePerksDiscoveryGamgeeShown";
pub const GAIA_OFFLINE_SIGNIN_TIME_LIMIT_DAYS: &str = "gaia.offline_signin_time_limit";
pub const REVEN_OOBE_CONSOLIDATED_CONSENT_ACCEPTED: &str = "RevenOobeConsolidatedConsentAccepted";
pub const SAML_OFFLINE_SIGNIN_TIME_LIMIT: &str = "saml.offline_signin_time_limit";
pub const GAIA_LOCK_SCREEN_OFFLINE_SIGNIN_TIME_LIMIT_DAYS: &str =
    "gaia.lock_screen_offline_signin_time_limit";
pub const SAML_LOCK_SCREEN_OFFLINE_SIGNIN_TIME_LIMIT_DAYS: &str =
    "saml.lock_screen_offline_signin_time_limit";
pub const SAML_IN_SESSION_PASSWORD_CHANGE_ENABLED: &str = "saml.in_session_password_change_enabled";
pub const SAML_PASSWORD_EXPIRATION_ADVANCE_WARNING_DAYS: &str =
    "saml.password_expiration_advance_warning_days";
pub const LOCK_SCREEN_AUTO_START_ONLINE_REAUTH: &str = "lock_screen_auto_start_online_reauth";
pub const LOCK_SCREEN_REAUTHENTICATION_ENABLED: &str = "lock_screen_reauthentication_enabled";
pub const PIN_UNLOCK_AUTOSUBMIT_ENABLED: &str = "pin_unlock_autosubmit_enabled";
pub const CHOOBE_SELECTED_SCREENS: &str = "oobe.choobe_selected_screens";
pub const CHOOBE_COMPLETED_SCREENS: &str = "oobe.choobe_completed_screens";
pub const OOBE_DRIVE_PINNING_ENABLED_DEFERRED: &str = "oobe.drive_pinning_defer";
pub const OOBE_DISPLAY_SIZE_FACTOR_DEFERRED: &str = "oobe.display_size_factor_defer";
pub const OOBE_CATEGORIES_SELECTED: &str = "oobe.categories_selected";
pub const ENABLE_SYNC_CONSENT: &str = "sync_consent.enabled";
pub const TERMS_OF_SERVICE_URL: &str = "terms_of_service.url";
pub const OOBE_COMPLETE: &str = "OobeComplete";
pub const OOBE_SCREEN_PENDING: &str = "OobeScreenPending";
pub const OOBE_START_TIME: &str = "oobe.oobe_start_time";
pub const OOBE_GUEST_METRICS_ENABLED: &str = "oobe.guest_metrics_enabled";
pub const OOBE_REVEN_UPDATED_TO_FLEX: &str = "OobeRevenUpdatedToFlex";
pub const OOBE_LOCALE_CHANGED_ON_WELCOME_SCREEN: &str = "OobeLocaleChangedOnWelcomeScreen";
pub const OOBE_CRITICAL_UPDATE_COMPLETED: &str = "OobeCriticalUpdateCompleted";
pub const OOBE_IS_CONSUMER_SEGMENT: &str = "IsConsumerSegment";
pub const OOBE_CONSUMER_UPDATE_COMPLETED: &str = "OobeConsumerUpdateCompleted";
pub const OOBE_SCREEN_AFTER_CONSUMER_UPDATE: &str = "OobeScreenAfterConsumerUpdate";
pub const URL_PARAMETER_TO_AUTOFILL_SAML_USERNAME: &str = "saml.UrlParameterToAutofillSAMLUsername";
pub const OOBE_METRICS_CLIENT_ID_AT_OOBE_START: &str = "OobeMetricsClientIdAtOobeStart";
pub const OOBE_METRICS_REPORTED_AS_ENABLED: &str = "OobeMetricsReportedEnabled";
pub const OOBE_STATS_REPORTING_CONTROLLER_REPORTED_RESET: &str =
    "OobeStatsReportingControllerReportedReset";
pub const AUTHENTICATION_FLOW_AUTO_RELOAD_INTERVAL: &str = "AuthenticationFlowAutoReloadInterval";
pub const LAST_ONLINE_SIGN_IN_TIME: &str = "last_online_sign_in_time";
pub const AUTO_ENROLLMENT_CHECK_EXITED: &str = "AutoEnrollmentCheckExited";
pub const DEBUGGING_FEATURES_REQUESTED: &str = "DebuggingFeaturesRequested";
pub const SECURITY_TOKEN_SESSION_BEHAVIOR: &str = "security_token_session_behavior";
pub const SECURITY_TOKEN_SESSION_NOTIFICATION_SECONDS: &str =
    "security_token_session_notification_seconds";
pub const SECURITY_TOKEN_SESSION_NOTIFICATION_SCHEDULED_DOMAIN: &str =
    "security_token_session_notification_scheduled";
pub const EDU_COEXISTENCE_ARC_MIGRATION_COMPLETED: &str =
    "account_manager.edu_coexistence_arc_migration_completed";
pub const EASY_UNLOCK_PAIRING: &str = "easy_unlock.pairing";
pub const DEVICE_ONLINE_PASSWORD_MISMATCH_BEHAVIOR: &str =
    "device_online_password_mismatch_behavior";
