// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/common/safe_browsing_prefs.{h,cc}`.
//!
//! The C++ code reads the global `base::FeatureList` and the command line of
//! the current process. Here they are arguments: a [`FeatureList`] and an
//! `Option<&CommandLine>` (`None` when the C++ `InitializedForCurrentProcess()`
//! would be false). Functions that call `base::Time::Now()` take a [`Clock`].
//! The domain canonicalizer `net::CanonicalizeHost` takes an [`Idna`].

use crate::registry::SimplePrefRegistry;
use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;
use chromium_base::strings::string_to_int;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::{Dict, List, Value};
use components_prefs_s2::pref_registry_syncable::{SYNCABLE_PREF, SYNCABLE_PRIORITY_PREF};
use components_prefs_s2::pref_service::PrefService;
use components_safe_browsing_s2::features::{
    ESB_AS_A_SYNCED_SETTING, EXTENDED_REPORTING_REMOVE_PREF_DEPENDENCY,
    SAFE_BROWSING_NO_PROTECTION_TEMPORARY,
    SAFE_BROWSING_NO_PROTECTION_TEMPORARY_DURATION_IN_SECONDS,
};
use components_signin_s1::safebrowsing_switches::SAFE_BROWSING_NO_PROTECTION_DURATION_SECONDS;
use third_party_api::icu::Idna;
use url_parse_s1::{gurl, Url};
use url_s1::url_canon::{CanonHostInfo, Replacements};
use url_s2::gurl::GURL;

/// `prefs::` names. The C++ `inline constexpr char` values.
pub mod prefs {
    pub const SAFE_BROWSING_CSD_PING_TIMESTAMPS: &str = "safebrowsing.csd_ping_timestamps";
    pub const SAFE_BROWSING_CSD_INTELLIGENT_SCAN_TIMESTAMPS: &str =
        "safebrowsing.csd_intelligent_scan_timestamps";
    pub const SAFE_BROWSING_DEEP_SCANNING_ENABLED: &str = "safebrowsing.deep_scanning_enabled";
    pub const SAFE_BROWSING_ENABLED: &str = "safebrowsing.enabled";
    pub const SAFE_BROWSING_ENHANCED: &str = "safebrowsing.enhanced";
    pub const SAFE_BROWSING_ESB_PROTEGO_PING_WITH_TOKEN_LAST_LOG_TIME: &str =
        "safebrowsing.esb_protego_ping_with_token_last_log_time";
    pub const SAFE_BROWSING_ESB_PROTEGO_PING_WITHOUT_TOKEN_LAST_LOG_TIME: &str =
        "safebrowsing.esb_protego_ping_without_token_last_log_time";
    pub const SAFE_BROWSING_EXTENDED_REPORTING_OPT_IN_ALLOWED: &str =
        "safebrowsing.extended_reporting_opt_in_allowed";
    pub const SAFE_BROWSING_INCIDENTS_SENT: &str = "safebrowsing.incidents_sent";
    pub const SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP: &str =
        "safebrowsing.no_protection_disabled_timestamp";
    pub const SAFE_BROWSING_NO_PROTECTION_REMINDER_COUNT: &str =
        "safebrowsing.no_protection_reminder_count";
    pub const SAFE_BROWSING_NO_PROTECTION_REMINDER_DISMISSED: &str =
        "safebrowsing.no_protection_reminder_dismissed";
    pub const SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY: &str =
        "safebrowsing.no_protection_disabled_permanently";
    pub const SAFE_BROWSING_NO_PROTECTION_REMINDER_LAST_SHOWN: &str =
        "safebrowsing.no_protection_reminder_last_shown";
    pub const SAFE_BROWSING_PRE_NO_PROTECTION_STATE: &str = "safebrowsing.pre_no_protection_state";
    pub const SAFE_BROWSING_PROCEED_ANYWAY_DISABLED: &str = "safebrowsing.proceed_anyway_disabled";
    pub const SAFE_BROWSING_SAW_INTERSTITIAL_SCOUT_REPORTING: &str =
        "safebrowsing.saw_interstitial_sber2";
    pub const SAFE_BROWSING_SCOUT_REPORTING_ENABLED: &str = "safebrowsing.scout_reporting_enabled";
    pub const SAFE_BROWSING_SCOUT_REPORTING_ENABLED_WHEN_DEPRECATED: &str =
        "safebrowsing.scout_reporting_enabled_when_deprecated";
    pub const SAFE_BROWSING_TRIGGER_EVENT_TIMESTAMPS: &str =
        "safebrowsing.trigger_event_timestamps";
    pub const SAFE_BROWSING_UNHANDLED_GAIA_PASSWORD_REUSES: &str =
        "safebrowsing.unhandled_sync_password_reuses";
    pub const SAFE_BROWSING_NEXT_PASSWORD_CAPTURE_EVENT_LOG_TIME: &str =
        "safebrowsing.next_password_capture_event_log_time";
    pub const SAFE_BROWSING_ALLOWLIST_DOMAINS: &str =
        "safebrowsing.safe_browsing_whitelist_domains";
    pub const PASSWORD_PROTECTION_CHANGE_PASSWORD_URL: &str =
        "safebrowsing.password_protection_change_password_url";
    pub const PASSWORD_PROTECTION_LOGIN_URLS: &str = "safebrowsing.password_protection_login_urls";
    pub const PASSWORD_PROTECTION_WARNING_TRIGGER: &str =
        "safebrowsing.password_protection_warning_trigger";
    pub const ADVANCED_PROTECTION_LAST_REFRESH_IN_US: &str =
        "safebrowsing.advanced_protection_last_refresh";
    pub const ADVANCED_PROTECTION_ALLOWED: &str = "safebrowsing.advanced_protection_allowed";
    pub const SAFE_BROWSING_METRICS_LAST_LOG_TIME: &str = "safebrowsing.metrics_last_log_time";
    pub const SAFE_BROWSING_EVENT_TIMESTAMPS: &str = "safebrowsing.event_timestamps";
    pub const SAFE_BROWSING_HASH_REAL_TIME_OHTTP_EXPIRATION_TIME: &str =
        "safebrowsing.hash_real_time_ohttp_expiration_time";
    pub const SAFE_BROWSING_HASH_REAL_TIME_OHTTP_KEY: &str =
        "safebrowsing.hash_real_time_ohttp_key";
    pub const SAFE_BROWSING_HASH_REAL_TIME_OHTTP_KEY_FETCH_URL: &str =
        "safebrowsing.hash_real_time_ohttp_key_fetch_url";
    pub const SAFE_BROWSING_SURVEYS_ENABLED: &str = "safebrowsing.surveys_enabled";
    pub const ACCOUNT_TAILORED_SECURITY_UPDATE_TIMESTAMP: &str =
        "safebrowsing.aesb_update_time_windows_epoch_micros";
    pub const TAILORED_SECURITY_NEXT_SYNC_FLOW_TIMESTAMP: &str =
        "safebrowsing.aesb_next_sync_flow_timestamp";
    pub const TAILORED_SECURITY_SYNC_FLOW_RETRY_STATE: &str =
        "safebrowsing.aesb_sync_flow_retry_state";
    pub const ACCOUNT_TAILORED_SECURITY_SHOWN_NOTIFICATION: &str =
        "safebrowsing.aesb_shown_notification";
    pub const ENHANCED_PROTECTION_ENABLED_VIA_TAILORED_SECURITY: &str =
        "safebrowsing.esb_enabled_via_tailored_security";
    pub const SAFE_BROWSING_SYNCED_ENHANCED_PROTECTION_RETRY_STATE: &str =
        "safebrowsing.esb_as_a_synced_setting_retry_state";
    pub const SAFE_BROWSING_SYNCED_ENHANCED_PROTECTION_NEXT_RETRY_TIMESTAMP: &str =
        "safebrowsing.esb_as_a_synced_setting_next_retry_timestamp";
    pub const SAFE_BROWSING_SYNCED_ENHANCED_PROTECTION_SET_LOCALLY: &str =
        "safebrowsing.esb_as_a_synced_setting_enhanced_protection_set_locally";
    pub const SAFE_BROWSING_SYNCED_ENHANCED_PROTECTION_UPDATE_TIMESTAMP: &str =
        "safebrowsing.esb_as_a_synced_setting_enhanced_protection_update_epoch_micros";
    pub const EXTENSION_TELEMETRY_LAST_UPLOAD_TIME: &str =
        "safebrowsing.extension_telemetry_last_upload_time";
    pub const EXTENSION_TELEMETRY_CONFIG: &str = "safebrowsing.extension_telemetry_configuration";
    pub const EXTENSION_TELEMETRY_FILE_DATA: &str = "safebrowsing.extension_telemetry_file_data";
    pub const EXTENSION_TELEMETRY_SEARCH_HIJACKING_LAST_CHECK_TIME: &str =
        "safebrowsing.extension_telemetry.search_hijacking_last_check_time";
    pub const EXTENSION_TELEMETRY_SEARCH_HIJACKING_SIGNAL_DATA: &str =
        "safebrowsing.extension_telemetry.search_hijacking_signal_data";
    pub const EXTENSION_TELEMETRY_SEARCH_HIJACKING_OMNIBOX_SEARCH_COUNT: &str =
        "safebrowsing.extension_telemetry.search_hijacking_omnibox_search_count";
    pub const EXTENSION_TELEMETRY_SEARCH_HIJACKING_SERP_LANDING_COUNT: &str =
        "safebrowsing.extension_telemetry.search_hijacking_serp_landing_count";
    pub const HASH_PREFIX_REAL_TIME_CHECKS_ALLOWED_BY_POLICY: &str =
        "safebrowsing.hash_prefix_real_time_checks_allowed_by_policy";
    pub const SECURITY_SETTINGS_BUNDLE: &str = "safebrowsing.bundle";
    pub const SECURITY_SETTINGS_BUNDLE_MIGRATION_TOAST_STATE: &str =
        "safebrowsing.bundled_settings.migration_toast_state";
    pub const JAVASCRIPT_OPTIMIZER_BLOCKED_FOR_UNFAMILIAR_SITES: &str =
        "safebrowsing.javascript_optimizer_blocked_for_unfamiliar_sites";
    pub const MIGRATED_TO_JAVASCRIPT_OPTIMIZER_BLOCKED_FOR_UNFAMILIAR_SITES: &str =
        "safebrowsing.javascript_optimizer_setting_migration_complete";
}

/// `ExtendedReportingLevel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtendedReportingLevel {
    SberLevelOff = 0,
    SberLevelLegacy = 1,
    SberLevelScout = 2,
    SberLevelEnhancedProtection = 3,
}

/// `TailoredSecurityRetryState`. The C++ enum is unscoped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TailoredSecurityRetryState {
    Unset = 0,
    Unknown = 1,
    RetryNeeded = 2,
    NoRetryNeeded = 3,
}

/// `SecuritySettingsBundleToastState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SecuritySettingsBundleToastState {
    None = 0,
    Pending = 1,
    Shown = 2,
}

impl SecuritySettingsBundleToastState {
    /// `kMaxValue`, which equals `kShown`.
    pub const MAX_VALUE: Self = Self::Shown;
}

/// `PasswordProtectionTrigger`. The C++ enum is unscoped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasswordProtectionTrigger {
    PasswordProtectionOff = 0,
    PasswordReuse = 1,
    PhishingReuse = 2,
}

/// `PASSWORD_PROTECTION_TRIGGER_MAX`: one past the last trigger.
pub const PASSWORD_PROTECTION_TRIGGER_MAX: i32 = 3;

/// `SafeBrowsingState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SafeBrowsingState {
    NoSafeBrowsing = 0,
    StandardProtection = 1,
    EnhancedProtection = 2,
}

impl SafeBrowsingState {
    /// `kMaxValue`, which equals `ENHANCED_PROTECTION`.
    pub const MAX_VALUE: Self = Self::EnhancedProtection;
}

/// `SecuritySettingsBundleSetting`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SecuritySettingsBundleSetting {
    Standard = 0,
    Enhanced = 1,
}

impl SecuritySettingsBundleSetting {
    /// `kMaxValue`, which equals `ENHANCED`.
    pub const MAX_VALUE: Self = Self::Enhanced;
}

const STANDARD_SECURITY_BUNDLE_DEFAULT: SafeBrowsingState = SafeBrowsingState::StandardProtection;
const ENHANCED_SECURITY_BUNDLE_DEFAULT: SafeBrowsingState = SafeBrowsingState::EnhancedProtection;

/// `base::Time::InMillisecondsSinceUnixEpoch()`.
#[must_use]
pub fn in_milliseconds_since_unix_epoch(time: Time) -> i64 {
    time.since_origin().in_millis() - Time::UNIX_EPOCH.since_origin().in_millis()
}

/// `GetSimplifiedURL`. Returns the scheme, host, port and path of `url`, with
/// the username, password, query and ref cleared. Returns an empty URL if
/// `url` is not valid or not standard.
fn get_simplified_url(url: &GURL) -> GURL {
    if !url.is_valid() || !url.is_standard() {
        return GURL::default();
    }
    let mut replacements = Replacements::<u8>::default();
    replacements.clear_username();
    replacements.clear_password();
    replacements.clear_query();
    replacements.clear_ref();
    url.replace_components(&Url::default(), &replacements)
}

/// `ClearNoProtectionReminderState`. Clears the reminder prefs if they are
/// registered. A `None` `prefs` does nothing.
pub fn clear_no_protection_reminder_state(prefs: Option<&PrefService>) {
    let Some(prefs) = prefs else {
        return;
    };
    if prefs
        .find_preference(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_DISMISSED)
        .is_some()
    {
        prefs.clear_pref(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_DISMISSED);
    }
    if prefs
        .find_preference(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_COUNT)
        .is_some()
    {
        prefs.clear_pref(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_COUNT);
    }
    if prefs
        .find_preference(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_LAST_SHOWN)
        .is_some()
    {
        prefs.clear_pref(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_LAST_SHOWN);
    }
}

/// `ClearNoProtectionTrackingState`.
pub fn clear_no_protection_tracking_state(prefs: Option<&PrefService>) {
    let Some(prefs) = prefs else {
        return;
    };
    if prefs
        .find_preference(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP)
        .is_some()
    {
        prefs.clear_pref(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP);
    }
    if prefs
        .find_preference(prefs::SAFE_BROWSING_PRE_NO_PROTECTION_STATE)
        .is_some()
    {
        prefs.clear_pref(prefs::SAFE_BROWSING_PRE_NO_PROTECTION_STATE);
    }
    if prefs
        .find_preference(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY)
        .is_some()
    {
        prefs.clear_pref(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY);
    }
    clear_no_protection_reminder_state(Some(prefs));
}

/// `GetSecurityBundleSetting`.
#[must_use]
pub fn get_security_bundle_setting(prefs: &PrefService) -> SecuritySettingsBundleSetting {
    if prefs.get_integer(prefs::SECURITY_SETTINGS_BUNDLE)
        == SecuritySettingsBundleSetting::Enhanced as i32
    {
        SecuritySettingsBundleSetting::Enhanced
    } else {
        SecuritySettingsBundleSetting::Standard
    }
}

/// `SetSecurityBundleSetting`.
pub fn set_security_bundle_setting(prefs: &PrefService, bundle: SecuritySettingsBundleSetting) {
    prefs.set_integer(prefs::SECURITY_SETTINGS_BUNDLE, bundle as i32);
}

/// `GetSafeBrowsingState`.
#[must_use]
pub fn get_safe_browsing_state(prefs: &PrefService) -> SafeBrowsingState {
    if is_enhanced_protection_enabled(prefs) {
        SafeBrowsingState::EnhancedProtection
    } else if prefs.get_boolean(prefs::SAFE_BROWSING_ENABLED) {
        SafeBrowsingState::StandardProtection
    } else {
        SafeBrowsingState::NoSafeBrowsing
    }
}

/// `GetDefaultSafeBrowsingState`.
#[must_use]
pub fn get_default_safe_browsing_state(
    bundle_setting: SecuritySettingsBundleSetting,
) -> SafeBrowsingState {
    match bundle_setting {
        SecuritySettingsBundleSetting::Standard => STANDARD_SECURITY_BUNDLE_DEFAULT,
        SecuritySettingsBundleSetting::Enhanced => ENHANCED_SECURITY_BUNDLE_DEFAULT,
    }
}

/// `EnableSafeBrowsingSettingSetLocallyPref`. Sets the locally-set flag and
/// clears the update timestamp, when `kEsbAsASyncedSetting` is enabled.
pub fn enable_safe_browsing_setting_set_locally_pref(prefs: &PrefService, features: &FeatureList) {
    // Explicitly set the kSafeBrowsingSyncedEnhancedProtectionSetLocally to true
    // after the user manually sets the safe browsing state using the settings UI.
    if features.is_enabled(&ESB_AS_A_SYNCED_SETTING) {
        prefs.set_boolean(
            prefs::SAFE_BROWSING_SYNCED_ENHANCED_PROTECTION_SET_LOCALLY,
            true,
        );
        // Update the pref value whenever the Safe Browsing setting is changed.
        prefs.set_time(
            prefs::SAFE_BROWSING_SYNCED_ENHANCED_PROTECTION_UPDATE_TIMESTAMP,
            Time::default(),
        );
    }
}

/// `SetSafeBrowsingState`. `clock` stands for `base::Time::Now()`.
pub fn set_safe_browsing_state(
    prefs: &PrefService,
    features: &FeatureList,
    clock: &dyn Clock,
    state: SafeBrowsingState,
    is_esb_enabled_by_account_integration: bool,
    is_temporary_opt_out: bool,
) {
    let previous_state = get_safe_browsing_state(prefs);
    let tailored_security_pref_registered = prefs
        .find_preference(prefs::ENHANCED_PROTECTION_ENABLED_VIA_TAILORED_SECURITY)
        .is_some();
    if state == SafeBrowsingState::EnhancedProtection {
        if tailored_security_pref_registered {
            // Store whether enhanced protection is being set by tailored security
            // or not, before updating the protection level.
            prefs.set_boolean(
                prefs::ENHANCED_PROTECTION_ENABLED_VIA_TAILORED_SECURITY,
                is_esb_enabled_by_account_integration,
            );
        }
        set_enhanced_protection_pref(prefs, true);
        set_standard_protection_pref(prefs, true);
        clear_no_protection_tracking_state(Some(prefs));
    } else if state == SafeBrowsingState::StandardProtection {
        if tailored_security_pref_registered {
            // Reset values since enhanced protection is disabled.
            prefs.set_boolean(
                prefs::ENHANCED_PROTECTION_ENABLED_VIA_TAILORED_SECURITY,
                false,
            );
        }
        set_enhanced_protection_pref(prefs, false);
        set_standard_protection_pref(prefs, true);
        clear_no_protection_tracking_state(Some(prefs));
    } else {
        // This bit is only set when enhanced protection is enabled, so we reset it
        // when enhanced protection is disabled.
        if tailored_security_pref_registered {
            prefs.set_boolean(
                prefs::ENHANCED_PROTECTION_ENABLED_VIA_TAILORED_SECURITY,
                false,
            );
        }
        set_enhanced_protection_pref(prefs, false);
        set_standard_protection_pref(prefs, false);
        let has_temporary_prefs = prefs
            .find_preference(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP)
            .is_some()
            && prefs
                .find_preference(prefs::SAFE_BROWSING_PRE_NO_PROTECTION_STATE)
                .is_some();
        if has_temporary_prefs
            && !is_safe_browsing_policy_managed(prefs)
            && !is_safe_browsing_extension_controlled(prefs)
        {
            let has_permanent_pref = prefs
                .find_preference(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY)
                .is_some();
            let is_explicitly_permanent = has_permanent_pref
                && prefs.get_boolean(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY);
            let is_explicitly_not_permanent = has_permanent_pref
                && prefs.has_pref_path(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY)
                && !prefs.get_boolean(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY);
            let should_opt_out_temporarily = (is_temporary_opt_out || is_explicitly_not_permanent)
                && !is_explicitly_permanent
                && features.is_enabled(&SAFE_BROWSING_NO_PROTECTION_TEMPORARY);
            if should_opt_out_temporarily {
                if previous_state != SafeBrowsingState::NoSafeBrowsing
                    && prefs
                        .get_time(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP)
                        .is_null()
                {
                    prefs.set_time(
                        prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP,
                        clock.now(),
                    );
                    prefs.set_integer(
                        prefs::SAFE_BROWSING_PRE_NO_PROTECTION_STATE,
                        previous_state as i32,
                    );
                }
            } else if !is_temporary_opt_out || is_explicitly_permanent {
                if has_permanent_pref {
                    prefs.set_boolean(
                        prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY,
                        true,
                    );
                }
                clear_no_protection_reminder_state(Some(prefs));
                prefs.clear_pref(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP);
                prefs.clear_pref(prefs::SAFE_BROWSING_PRE_NO_PROTECTION_STATE);
            }
        }
    }
}

/// `IsSafeBrowsingEnabled`.
#[must_use]
pub fn is_safe_browsing_enabled(prefs: &PrefService) -> bool {
    prefs.get_boolean(prefs::SAFE_BROWSING_ENABLED)
}

/// `IsEnhancedProtectionEnabled`. SafeBrowsingEnabled is checked too, because
/// some devices are not on a version that has the SafeBrowsingEnhanced pref.
#[must_use]
pub fn is_enhanced_protection_enabled(prefs: &PrefService) -> bool {
    prefs.get_boolean(prefs::SAFE_BROWSING_ENHANCED) && is_safe_browsing_enabled(prefs)
}

/// `GetExtendedReportingLevel`.
#[must_use]
pub fn get_extended_reporting_level(
    prefs: &PrefService,
    features: &FeatureList,
) -> ExtendedReportingLevel {
    if is_extended_reporting_deprecated(features) {
        // If it is enabled and the currently the deprecation flag is on,
        // it means this is an ESB user.
        return if is_enhanced_protection_enabled(prefs) {
            ExtendedReportingLevel::SberLevelEnhancedProtection
        } else {
            ExtendedReportingLevel::SberLevelOff
        };
    }
    if is_extended_reporting_enabled(prefs, features) {
        ExtendedReportingLevel::SberLevelScout
    } else {
        ExtendedReportingLevel::SberLevelOff
    }
}

/// `IsExtendedReportingOptInAllowed`.
#[must_use]
pub fn is_extended_reporting_opt_in_allowed(prefs: &PrefService, features: &FeatureList) -> bool {
    if is_extended_reporting_deprecated(features) {
        return false;
    }
    prefs.get_boolean(prefs::SAFE_BROWSING_EXTENDED_REPORTING_OPT_IN_ALLOWED)
}

/// `IsExtendedReportingEnabled`.
#[must_use]
pub fn is_extended_reporting_enabled(prefs: &PrefService, features: &FeatureList) -> bool {
    if is_extended_reporting_deprecated(features) {
        return is_enhanced_protection_enabled(prefs);
    }
    (is_safe_browsing_enabled(prefs)
        && prefs.get_boolean(prefs::SAFE_BROWSING_SCOUT_REPORTING_ENABLED))
        || is_enhanced_protection_enabled(prefs)
}

/// `IsExtendedReportingPolicyManaged`.
#[must_use]
pub fn is_extended_reporting_policy_managed(prefs: &PrefService, features: &FeatureList) -> bool {
    if is_extended_reporting_deprecated(features) {
        return false;
    }
    prefs.is_managed_preference(prefs::SAFE_BROWSING_SCOUT_REPORTING_ENABLED)
}

/// `IsSafeBrowsingPolicyManaged`.
#[must_use]
pub fn is_safe_browsing_policy_managed(prefs: &PrefService) -> bool {
    prefs.is_managed_preference(prefs::SAFE_BROWSING_ENABLED)
        || prefs.is_managed_preference(prefs::SAFE_BROWSING_ENHANCED)
}

/// `IsSafeBrowsingExtensionControlled`. Checks only kSafeBrowsingEnabled,
/// since no extension API controls kSafeBrowsingEnhanced.
///
/// A preference that is not registered gives `false`.
#[must_use]
pub fn is_safe_browsing_extension_controlled(prefs: &PrefService) -> bool {
    prefs
        .find_preference(prefs::SAFE_BROWSING_ENABLED)
        .is_some_and(|pref| pref.is_extension_controlled())
}

/// `AreHashPrefixRealTimeLookupsAllowedByPolicy`.
#[must_use]
pub fn are_hash_prefix_real_time_lookups_allowed_by_policy(prefs: &PrefService) -> bool {
    prefs.get_boolean(prefs::HASH_PREFIX_REAL_TIME_CHECKS_ALLOWED_BY_POLICY)
}

/// `AreDeepScansAllowedByPolicy`.
#[must_use]
pub fn are_deep_scans_allowed_by_policy(prefs: &PrefService) -> bool {
    prefs.get_boolean(prefs::SAFE_BROWSING_DEEP_SCANNING_ENABLED)
}

/// `IsSafeBrowsingSurveysEnabled`.
#[must_use]
pub fn is_safe_browsing_surveys_enabled(prefs: &PrefService) -> bool {
    prefs.get_boolean(prefs::SAFE_BROWSING_SURVEYS_ENABLED)
}

/// `IsSafeBrowsingProceedAnywayDisabled`.
#[must_use]
pub fn is_safe_browsing_proceed_anyway_disabled(prefs: &PrefService) -> bool {
    prefs.get_boolean(prefs::SAFE_BROWSING_PROCEED_ANYWAY_DISABLED)
}

/// `RegisterProfilePrefs`. The syncable flags are the `PrefRegistrySyncable`
/// flags of the C++ code, which `PrefRegistrySimple` accepts too. `registry`
/// is any [`SimplePrefRegistry`], such as a `PrefRegistrySimple`.
pub fn register_profile_prefs<R: SimplePrefRegistry + ?Sized>(
    registry: &R,
    features: &FeatureList,
) {
    registry.register_boolean_pref(
        prefs::JAVASCRIPT_OPTIMIZER_BLOCKED_FOR_UNFAMILIAR_SITES,
        false,
        0,
    );
    registry.register_boolean_pref(
        prefs::MIGRATED_TO_JAVASCRIPT_OPTIMIZER_BLOCKED_FOR_UNFAMILIAR_SITES,
        false,
        0,
    );
    // The bundle level is not yet set from the user's safe browsing status.
    registry.register_integer_pref(
        prefs::SECURITY_SETTINGS_BUNDLE,
        SecuritySettingsBundleSetting::Standard as i32,
        0,
    );
    registry.register_integer_pref(
        prefs::SECURITY_SETTINGS_BUNDLE_MIGRATION_TOAST_STATE,
        SecuritySettingsBundleToastState::None as i32,
        0,
    );
    registry.register_list_pref(prefs::SAFE_BROWSING_CSD_PING_TIMESTAMPS, 0);
    registry.register_list_pref(prefs::SAFE_BROWSING_CSD_INTELLIGENT_SCAN_TIMESTAMPS, 0);
    registry.register_boolean_pref(prefs::SAFE_BROWSING_SCOUT_REPORTING_ENABLED, false, 0);
    registry.register_boolean_pref(
        prefs::SAFE_BROWSING_SAW_INTERSTITIAL_SCOUT_REPORTING,
        false,
        0,
    );
    registry.register_boolean_pref(
        prefs::SAFE_BROWSING_EXTENDED_REPORTING_OPT_IN_ALLOWED,
        true,
        0,
    );
    registry.register_time_pref(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITH_TOKEN_LAST_LOG_TIME,
        Time::default(),
        0,
    );
    registry.register_time_pref(
        prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITHOUT_TOKEN_LAST_LOG_TIME,
        Time::default(),
        0,
    );
    registry.register_boolean_pref(prefs::SAFE_BROWSING_ENABLED, true, SYNCABLE_PREF);
    if features.is_enabled(&ESB_AS_A_SYNCED_SETTING) {
        registry.register_boolean_pref(prefs::SAFE_BROWSING_ENHANCED, false, SYNCABLE_PREF);
    } else {
        registry.register_boolean_pref(prefs::SAFE_BROWSING_ENHANCED, false, 0);
    }
    registry.register_boolean_pref(prefs::SAFE_BROWSING_PROCEED_ANYWAY_DISABLED, false, 0);
    registry.register_time_pref(
        prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP,
        Time::default(),
        SYNCABLE_PREF,
    );
    registry.register_integer_pref(
        prefs::SAFE_BROWSING_PRE_NO_PROTECTION_STATE,
        SafeBrowsingState::StandardProtection as i32,
        SYNCABLE_PREF,
    );
    registry.register_boolean_pref(
        prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY,
        false,
        SYNCABLE_PREF,
    );
    registry.register_integer_pref(
        prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_COUNT,
        0,
        SYNCABLE_PREF,
    );
    registry.register_time_pref(
        prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_LAST_SHOWN,
        Time::default(),
        SYNCABLE_PREF,
    );
    registry.register_boolean_pref(
        prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_DISMISSED,
        false,
        SYNCABLE_PREF,
    );
    registry.register_integer_pref(
        prefs::SAFE_BROWSING_SYNCED_ENHANCED_PROTECTION_RETRY_STATE,
        TailoredSecurityRetryState::Unset as i32,
        0,
    );
    registry.register_time_pref(
        prefs::SAFE_BROWSING_SYNCED_ENHANCED_PROTECTION_NEXT_RETRY_TIMESTAMP,
        Time::default(),
        0,
    );
    registry.register_dictionary_pref(prefs::SAFE_BROWSING_INCIDENTS_SENT, 0);
    registry.register_dictionary_pref(prefs::SAFE_BROWSING_UNHANDLED_GAIA_PASSWORD_REUSES, 0);
    registry.register_int64_pref(
        prefs::SAFE_BROWSING_NEXT_PASSWORD_CAPTURE_EVENT_LOG_TIME,
        0,
        0,
    );
    registry.register_list_pref(prefs::SAFE_BROWSING_ALLOWLIST_DOMAINS, 0);
    registry.register_string_pref(prefs::PASSWORD_PROTECTION_CHANGE_PASSWORD_URL, "", 0);
    registry.register_list_pref(prefs::PASSWORD_PROTECTION_LOGIN_URLS, 0);
    registry.register_integer_pref(
        prefs::PASSWORD_PROTECTION_WARNING_TRIGGER,
        PasswordProtectionTrigger::PasswordProtectionOff as i32,
        0,
    );
    registry.register_int64_pref(prefs::ADVANCED_PROTECTION_LAST_REFRESH_IN_US, 0, 0);
    registry.register_boolean_pref(prefs::ADVANCED_PROTECTION_ALLOWED, true, 0);
    registry.register_int64_pref(prefs::SAFE_BROWSING_METRICS_LAST_LOG_TIME, 0, 0);
    registry.register_dictionary_pref(prefs::SAFE_BROWSING_EVENT_TIMESTAMPS, 0);
    registry.register_time_pref(
        prefs::SAFE_BROWSING_HASH_REAL_TIME_OHTTP_EXPIRATION_TIME,
        Time::default(),
        0,
    );
    registry.register_string_pref(prefs::SAFE_BROWSING_HASH_REAL_TIME_OHTTP_KEY, "", 0);
    registry.register_string_pref(
        prefs::SAFE_BROWSING_HASH_REAL_TIME_OHTTP_KEY_FETCH_URL,
        "",
        0,
    );
    registry.register_time_pref(
        prefs::ACCOUNT_TAILORED_SECURITY_UPDATE_TIMESTAMP,
        Time::default(),
        SYNCABLE_PRIORITY_PREF,
    );
    registry.register_boolean_pref(
        prefs::ACCOUNT_TAILORED_SECURITY_SHOWN_NOTIFICATION,
        false,
        0,
    );
    registry.register_boolean_pref(
        prefs::ENHANCED_PROTECTION_ENABLED_VIA_TAILORED_SECURITY,
        false,
        0,
    );
    registry.register_boolean_pref(
        prefs::SAFE_BROWSING_SYNCED_ENHANCED_PROTECTION_SET_LOCALLY,
        false,
        0,
    );
    registry.register_time_pref(
        prefs::SAFE_BROWSING_SYNCED_ENHANCED_PROTECTION_UPDATE_TIMESTAMP,
        Time::default(),
        0,
    );
    registry.register_time_pref(
        prefs::TAILORED_SECURITY_NEXT_SYNC_FLOW_TIMESTAMP,
        Time::default(),
        0,
    );
    registry.register_integer_pref(
        prefs::TAILORED_SECURITY_SYNC_FLOW_RETRY_STATE,
        TailoredSecurityRetryState::Unset as i32,
        0,
    );
    registry.register_time_pref(
        prefs::EXTENSION_TELEMETRY_LAST_UPLOAD_TIME,
        Time::default(),
        0,
    );
    registry.register_dictionary_pref(prefs::EXTENSION_TELEMETRY_CONFIG, 0);
    registry.register_dictionary_pref(prefs::EXTENSION_TELEMETRY_FILE_DATA, 0);
    registry.register_time_pref(
        prefs::EXTENSION_TELEMETRY_SEARCH_HIJACKING_LAST_CHECK_TIME,
        Time::default(),
        0,
    );
    registry.register_dictionary_pref(prefs::EXTENSION_TELEMETRY_SEARCH_HIJACKING_SIGNAL_DATA, 0);
    registry.register_integer_pref(
        prefs::EXTENSION_TELEMETRY_SEARCH_HIJACKING_OMNIBOX_SEARCH_COUNT,
        0,
        0,
    );
    registry.register_integer_pref(
        prefs::EXTENSION_TELEMETRY_SEARCH_HIJACKING_SERP_LANDING_COUNT,
        0,
        0,
    );
    registry.register_boolean_pref(
        prefs::HASH_PREFIX_REAL_TIME_CHECKS_ALLOWED_BY_POLICY,
        true,
        0,
    );
    registry.register_boolean_pref(prefs::SAFE_BROWSING_SURVEYS_ENABLED, true, 0);
    registry.register_boolean_pref(prefs::SAFE_BROWSING_DEEP_SCANNING_ENABLED, true, 0);
    registry.register_boolean_pref(
        prefs::SAFE_BROWSING_SCOUT_REPORTING_ENABLED_WHEN_DEPRECATED,
        false,
        0,
    );
}

/// `GetExtensionTelemetryConfig`. The C++ returns a reference. The Rust
/// preference store returns a copy.
#[must_use]
pub fn get_extension_telemetry_config(prefs: &PrefService) -> Dict {
    prefs.get_dict(prefs::EXTENSION_TELEMETRY_CONFIG)
}

/// `GetExtensionTelemetryFileData`. Returns a copy, as above.
#[must_use]
pub fn get_extension_telemetry_file_data(prefs: &PrefService) -> Dict {
    prefs.get_dict(prefs::EXTENSION_TELEMETRY_FILE_DATA)
}

/// `SetExtensionTelemetryConfig`.
pub fn set_extension_telemetry_config(prefs: &PrefService, config: &Dict) {
    prefs.set_dict(prefs::EXTENSION_TELEMETRY_CONFIG, config.clone());
}

/// `GetLastUploadTimeForExtensionTelemetry`.
#[must_use]
pub fn get_last_upload_time_for_extension_telemetry(prefs: &PrefService) -> Time {
    prefs.get_time(prefs::EXTENSION_TELEMETRY_LAST_UPLOAD_TIME)
}

/// `SetLastUploadTimeForExtensionTelemetry`.
pub fn set_last_upload_time_for_extension_telemetry(prefs: &PrefService, time: Time) {
    prefs.set_time(prefs::EXTENSION_TELEMETRY_LAST_UPLOAD_TIME, time);
}

/// `RegisterLocalStatePrefs`.
pub fn register_local_state_prefs<R: SimplePrefRegistry + ?Sized>(registry: &R) {
    registry.register_dictionary_pref(prefs::SAFE_BROWSING_TRIGGER_EVENT_TIMESTAMPS, 0);
}

/// `SetExtendedReportingPrefForTests`.
pub fn set_extended_reporting_pref_for_tests(prefs: &PrefService, value: bool) {
    prefs.set_boolean(prefs::SAFE_BROWSING_SCOUT_REPORTING_ENABLED, value);
}

/// `SetEnhancedProtectionPrefForTests`. SafeBrowsingEnabled must be on for
/// the enhanced protection pref to be on.
pub fn set_enhanced_protection_pref_for_tests(prefs: &PrefService, value: bool) {
    prefs.set_boolean(prefs::SAFE_BROWSING_ENABLED, value);
    prefs.set_boolean(prefs::SAFE_BROWSING_ENHANCED, value);
}

/// `SetEnhancedProtectionPref`.
pub fn set_enhanced_protection_pref(prefs: &PrefService, value: bool) {
    prefs.set_boolean(prefs::SAFE_BROWSING_ENHANCED, value);
}

/// `SetStandardProtectionPref`.
pub fn set_standard_protection_pref(prefs: &PrefService, value: bool) {
    prefs.set_boolean(prefs::SAFE_BROWSING_ENABLED, value);
}

/// `UpdatePrefsBeforeSecurityInterstitial`. Remembers that this user saw an
/// interstitial.
pub fn update_prefs_before_security_interstitial(prefs: &PrefService) {
    prefs.set_boolean(prefs::SAFE_BROWSING_SAW_INTERSTITIAL_SCOUT_REPORTING, true);
}

/// `GetNoProtectionReversionDuration`. The command line `None` stands for a
/// process whose command line is not initialized.
#[must_use]
pub fn get_no_protection_reversion_duration(
    command_line: Option<&CommandLine>,
    features: &FeatureList,
) -> TimeDelta {
    if let Some(command_line) = command_line {
        if command_line.has_switch(SAFE_BROWSING_NO_PROTECTION_DURATION_SECONDS) {
            let custom_seconds_str =
                command_line.switch_value(SAFE_BROWSING_NO_PROTECTION_DURATION_SECONDS);
            if let Some(custom_seconds) = string_to_int::<i32>(custom_seconds_str) {
                if custom_seconds > 0 {
                    return TimeDelta::from_secs(i64::from(custom_seconds));
                }
            }
        }
    }
    if features.is_enabled(&SAFE_BROWSING_NO_PROTECTION_TEMPORARY) {
        let param_seconds = SAFE_BROWSING_NO_PROTECTION_TEMPORARY_DURATION_IN_SECONDS.get(features);
        if param_seconds > 0 {
            return TimeDelta::from_secs(i64::from(param_seconds));
        }
    }
    TimeDelta::from_hours(24)
}

/// `GetSafeBrowsingPreferencesList`. Returns the pairs of name and value that
/// the settings page shows, as a list of strings.
#[must_use]
pub fn get_safe_browsing_preferences_list(prefs: &PrefService, features: &FeatureList) -> List {
    let mut preferences_list: List = Vec::new();
    let safe_browsing_preferences = [
        prefs::SAFE_BROWSING_ENABLED,
        prefs::SAFE_BROWSING_EXTENDED_REPORTING_OPT_IN_ALLOWED,
        prefs::SAFE_BROWSING_SCOUT_REPORTING_ENABLED,
        prefs::SAFE_BROWSING_ENHANCED,
    ];
    // Add the status of the preferences if they are Enabled or Disabled for the
    // user.
    for preference in safe_browsing_preferences {
        preferences_list.push(Value::from(preference));
        let enabled = prefs.get_boolean(preference);
        preferences_list.push(Value::from(if enabled { "Enabled" } else { "Disabled" }));
    }
    if get_safe_browsing_state(prefs) == SafeBrowsingState::NoSafeBrowsing
        && prefs
            .find_preference(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP)
            .is_some()
        && features.is_enabled(&SAFE_BROWSING_NO_PROTECTION_TEMPORARY)
    {
        let disabled_time = prefs.get_time(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP);
        if !disabled_time.is_null() {
            preferences_list.push(Value::from(
                prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP,
            ));
            preferences_list.push(Value::from(
                in_milliseconds_since_unix_epoch(disabled_time).to_string(),
            ));
        }
    }
    preferences_list
}

/// `GetSafeBrowsingPoliciesList`.
#[must_use]
pub fn get_safe_browsing_policies_list(
    prefs: &PrefService,
    idna: &dyn Idna,
    chromeos: bool,
) -> List {
    let mut preferences_list: List = Vec::new();
    let allowlist_domains = prefs.get_list(prefs::SAFE_BROWSING_ALLOWLIST_DOMAINS);
    let domain_list = canonicalize_domain_list(&allowlist_domains, idna);
    let mut domains = String::new();
    for domain in &domain_list {
        domains = domains + " " + domain;
    }
    preferences_list.push(Value::from(domains));
    preferences_list.push(Value::from(prefs::SAFE_BROWSING_ALLOWLIST_DOMAINS));
    preferences_list.push(Value::from(
        prefs.get_string(prefs::PASSWORD_PROTECTION_CHANGE_PASSWORD_URL),
    ));
    preferences_list.push(Value::from(prefs::PASSWORD_PROTECTION_CHANGE_PASSWORD_URL));
    preferences_list.push(Value::from(
        prefs
            .get_integer(prefs::PASSWORD_PROTECTION_WARNING_TRIGGER)
            .to_string(),
    ));
    preferences_list.push(Value::from(prefs::PASSWORD_PROTECTION_WARNING_TRIGGER));
    let login_urls_list = get_password_protection_login_urls_pref(prefs, chromeos);
    let mut login_urls = String::new();
    for login_url in &login_urls_list {
        login_urls = login_urls + " " + &String::from_utf8_lossy(login_url.spec());
    }
    preferences_list.push(Value::from(login_urls));
    preferences_list.push(Value::from(prefs::PASSWORD_PROTECTION_LOGIN_URLS));
    preferences_list.push(Value::from(
        prefs.get_boolean(prefs::HASH_PREFIX_REAL_TIME_CHECKS_ALLOWED_BY_POLICY),
    ));
    preferences_list.push(Value::from(
        prefs::HASH_PREFIX_REAL_TIME_CHECKS_ALLOWED_BY_POLICY,
    ));
    preferences_list.push(Value::from(
        prefs.get_boolean(prefs::SAFE_BROWSING_SURVEYS_ENABLED),
    ));
    preferences_list.push(Value::from(prefs::SAFE_BROWSING_SURVEYS_ENABLED));
    preferences_list
}

/// `GetSafeBrowsingAllowlistDomainsPref`. The C++ writes to an out parameter,
/// which is the return value here.
#[must_use]
pub fn get_safe_browsing_allowlist_domains_pref(
    prefs: &PrefService,
    idna: &dyn Idna,
) -> Vec<String> {
    let pref_value = prefs.get_list(prefs::SAFE_BROWSING_ALLOWLIST_DOMAINS);
    canonicalize_domain_list(&pref_value, idna)
}

/// `CanonicalizeDomainList`. Keeps each entry that canonicalizes to a
/// non-empty host, in order.
#[must_use]
pub fn canonicalize_domain_list(raw_domain_list: &List, idna: &dyn Idna) -> Vec<String> {
    let mut out_canonicalized_domain_list = Vec::new();
    for value in raw_domain_list {
        // Verify if it is valid domain string.
        let mut host_info = CanonHostInfo::default();
        let raw = value.as_str().unwrap_or("");
        let canonical_host = net_base_s1::url_util::canonicalize_host(idna, raw, &mut host_info);
        if !canonical_host.is_empty() {
            out_canonicalized_domain_list.push(canonical_host);
        }
    }
    out_canonicalized_domain_list
}

/// `IsURLAllowlistedByPolicy`.
#[must_use]
pub fn is_url_allowlisted_by_policy(url: &GURL, pref: &PrefService) -> bool {
    if !pref.has_pref_path(prefs::SAFE_BROWSING_ALLOWLIST_DOMAINS) {
        return false;
    }
    let allowlist = pref.get_list(prefs::SAFE_BROWSING_ALLOWLIST_DOMAINS);
    allowlist
        .iter()
        .any(|value| url.domain_is(value.as_str().unwrap_or("").as_bytes()))
}

/// `GetURLAllowlistByPolicy`.
#[must_use]
pub fn get_url_allowlist_by_policy(pref_service: &PrefService) -> Vec<String> {
    let allowlist = pref_service.get_list(prefs::SAFE_BROWSING_ALLOWLIST_DOMAINS);
    allowlist
        .iter()
        .map(|value| value.as_str().unwrap_or("").to_owned())
        .collect()
}

/// `MatchesEnterpriseAllowlist`.
#[must_use]
pub fn matches_enterprise_allowlist(pref: &PrefService, url_chain: &[GURL]) -> bool {
    url_chain
        .iter()
        .any(|url| is_url_allowlisted_by_policy(url, pref))
}

/// `GetPasswordProtectionLoginURLsPref`. Returns the valid http, https and
/// chrome login URLs. On ChromeOS, `chrome://os-settings` comes first.
#[must_use]
pub fn get_password_protection_login_urls_pref(prefs: &PrefService, chromeos: bool) -> Vec<GURL> {
    let pref_value = prefs.get_list(prefs::PASSWORD_PROTECTION_LOGIN_URLS);
    let mut out_login_url_list = Vec::new();
    if chromeos {
        // Include known authn URL by default.
        out_login_url_list.push(gurl("chrome://os-settings"));
    }
    for value in &pref_value {
        let login_url = gurl(value.as_str().unwrap_or(""));
        // Skip invalid or none-http/https/chrome login URLs.
        if login_url.is_valid()
            && (login_url.scheme_is_http_or_https() || login_url.scheme_is(b"chrome"))
        {
            out_login_url_list.push(login_url);
        }
    }
    out_login_url_list
}

/// `MatchesPasswordProtectionLoginURL`.
#[must_use]
pub fn matches_password_protection_login_url(
    url: &GURL,
    prefs: &PrefService,
    chromeos: bool,
) -> bool {
    if !url.is_valid() {
        return false;
    }
    let login_urls = get_password_protection_login_urls_pref(prefs, chromeos);
    matches_url_list(url, &login_urls)
}

/// `MatchesURLList`. Compares the simplified URLs, and also the target with a
/// trailing slash added to each listed URL.
#[must_use]
pub fn matches_url_list(target_url: &GURL, url_list: &[GURL]) -> bool {
    if url_list.is_empty() || !target_url.is_valid() {
        return false;
    }
    let simple_target_url = get_simplified_url(target_url);
    for url in url_list {
        let simple_url = get_simplified_url(url);
        if simple_url == simple_target_url {
            return true;
        }
        // Append trailing slash in case the policy specifies a URL with a path
        // that does not append a slash. Simplified URLs will not match if the
        // sole difference is a missing trailing slash.
        let mut with_slash = simple_url.spec().to_vec();
        with_slash.push(b'/');
        if with_slash == simple_target_url.spec() {
            return true;
        }
    }
    false
}

/// `GetPasswordProtectionChangePasswordURLPref`. Returns an empty URL unless
/// the pref holds a valid http or https URL.
#[must_use]
pub fn get_password_protection_change_password_url_pref(prefs: &PrefService) -> GURL {
    if !prefs.has_pref_path(prefs::PASSWORD_PROTECTION_CHANGE_PASSWORD_URL) {
        return GURL::default();
    }
    let change_password_url_from_pref =
        gurl(&prefs.get_string(prefs::PASSWORD_PROTECTION_CHANGE_PASSWORD_URL));
    // Skip invalid or non-http/https URL.
    if change_password_url_from_pref.is_valid()
        && change_password_url_from_pref.scheme_is_http_or_https()
    {
        return change_password_url_from_pref;
    }
    GURL::default()
}

/// `MatchesPasswordProtectionChangePasswordURL`.
#[must_use]
pub fn matches_password_protection_change_password_url(url: &GURL, prefs: &PrefService) -> bool {
    if !url.is_valid() {
        return false;
    }
    let change_password_url = get_password_protection_change_password_url_pref(prefs);
    if change_password_url.is_empty() {
        return false;
    }
    get_simplified_url(&change_password_url) == get_simplified_url(url)
}

/// `IsExtendedReportingDeprecated`.
#[must_use]
pub fn is_extended_reporting_deprecated(features: &FeatureList) -> bool {
    features.is_enabled(&EXTENDED_REPORTING_REMOVE_PREF_DEPENDENCY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::SimplePrefRegistry;
    use crate::test_support::{make_service_with_stores, Stores};
    use chromium_base::command_line::CommandLine;
    use chromium_base::feature::Feature;
    use chromium_base::time::TestClock;
    use components_prefs_s1::pref_registry::PrefRegistry;
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_registry_syncable::SYNCABLE_PREF;
    use components_safe_browsing_s2::features::{
        EXTENDED_REPORTING_REMOVE_PREF_DEPENDENCY, SAFE_BROWSING_NO_PROTECTION_TEMPORARY,
    };
    use components_signin_s1::safebrowsing_switches::SAFE_BROWSING_NO_PROTECTION_DURATION_SECONDS;
    use std::rc::Rc;
    use url_s2::gurl::GURL;

    /// The fixture's `SetUp`: the prefs that the tests in the fixture use.
    fn fixture_registry(registry: &PrefRegistry) {
        registry.register_boolean_pref(prefs::SAFE_BROWSING_ENABLED, true, 0);
        registry.register_boolean_pref(prefs::SAFE_BROWSING_ENHANCED, false, 0);
        registry.register_boolean_pref(prefs::SAFE_BROWSING_SCOUT_REPORTING_ENABLED, false, 0);
        registry.register_boolean_pref(
            prefs::SAFE_BROWSING_SAW_INTERSTITIAL_SCOUT_REPORTING,
            false,
            0,
        );
        registry.register_string_pref(prefs::PASSWORD_PROTECTION_CHANGE_PASSWORD_URL, "", 0);
        registry.register_list_pref(prefs::PASSWORD_PROTECTION_LOGIN_URLS, 0);
        registry.register_boolean_pref(
            prefs::SAFE_BROWSING_EXTENDED_REPORTING_OPT_IN_ALLOWED,
            true,
            0,
        );
        registry.register_list_pref(prefs::SAFE_BROWSING_ALLOWLIST_DOMAINS, 0);
        registry.register_boolean_pref(
            prefs::HASH_PREFIX_REAL_TIME_CHECKS_ALLOWED_BY_POLICY,
            true,
            0,
        );
        registry.register_boolean_pref(
            prefs::ENHANCED_PROTECTION_ENABLED_VIA_TAILORED_SECURITY,
            false,
            0,
        );
    }

    /// The fixture's `prefs_`.
    fn fixture() -> (Rc<PrefService>, Stores) {
        make_service_with_stores(fixture_registry)
    }

    /// `RegisterProfilePrefs` on a fresh service, as `TestingPrefServiceSimple`.
    fn profile_prefs(features: &FeatureList) -> (Rc<PrefService>, Stores) {
        make_service_with_stores(|registry| register_profile_prefs(registry, features))
    }

    fn reset_prefs(prefs: &PrefService, scout_reporting: bool) {
        prefs.set_boolean(
            prefs::SAFE_BROWSING_SCOUT_REPORTING_ENABLED,
            scout_reporting,
        );
    }

    fn features_with(overrides: &[(&Feature, bool)]) -> FeatureList {
        let mut features = FeatureList::default();
        for (feature, enabled) in overrides {
            features.set_enabled(feature, *enabled);
        }
        features
    }

    fn gurl(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    fn list_of(values: &[&str]) -> List {
        values.iter().map(|v| Value::from(*v)).collect()
    }

    fn is_pref_syncable(prefs: &PrefService, name: &str) -> bool {
        prefs
            .find_preference(name)
            .is_some_and(|pref| pref.registration_flags() & SYNCABLE_PREF != 0)
    }

    fn time_is_null(prefs: &PrefService, name: &str) -> bool {
        prefs.get_time(name).is_null()
    }

    // The tests below follow the order of safe_browsing_prefs_unittest.cc.

    #[test]
    fn tailored_security_next_sync_flow_timestamp_is_initialized() {
        let (prefs, _) =
            make_service_with_stores(|r| register_profile_prefs(r, &FeatureList::default()));
        assert!(time_is_null(
            &prefs,
            prefs::TAILORED_SECURITY_NEXT_SYNC_FLOW_TIMESTAMP
        ));
    }

    #[test]
    fn tailored_security_sync_flow_retry_state_is_initialized() {
        let (prefs, _) =
            make_service_with_stores(|r| register_profile_prefs(r, &FeatureList::default()));
        assert_eq!(
            prefs.get_integer(prefs::TAILORED_SECURITY_SYNC_FLOW_RETRY_STATE),
            TailoredSecurityRetryState::Unset as i32
        );
    }

    #[test]
    fn get_safe_browsing_extended_reporting_level() {
        let (prefs, _) = fixture();
        let features = features_with(&[(&EXTENDED_REPORTING_REMOVE_PREF_DEPENDENCY, false)]);
        // By default, extended reporting is off.
        assert_eq!(
            get_extended_reporting_level(&prefs, &features),
            ExtendedReportingLevel::SberLevelOff
        );
        // The value of the Scout pref affects the reporting level directly.
        reset_prefs(&prefs, true);
        assert_eq!(
            get_extended_reporting_level(&prefs, &features),
            ExtendedReportingLevel::SberLevelScout
        );
        // Scout pref off, so reporting is off.
        reset_prefs(&prefs, false);
        assert_eq!(
            get_extended_reporting_level(&prefs, &features),
            ExtendedReportingLevel::SberLevelOff
        );
    }

    #[test]
    fn get_safe_browsing_extended_reporting_level_when_sber_deprecated() {
        let (prefs, _) = fixture();
        // When enhanced protection is on and SBER deprecation flag is on, the
        // reporting level is ENHANCED_PROTECTION.
        prefs.set_boolean(prefs::SAFE_BROWSING_ENHANCED, true);
        let features = features_with(&[(&EXTENDED_REPORTING_REMOVE_PREF_DEPENDENCY, true)]);
        assert_eq!(
            get_extended_reporting_level(&prefs, &features),
            ExtendedReportingLevel::SberLevelEnhancedProtection
        );
    }

    #[test]
    fn verify_matches_password_protection_login_url() {
        // The ChromeOS part of the C++ test, `chrome://os-settings` matches by
        // default, is checked with `chromeos` set.
        for chromeos in [false, true] {
            let (prefs, _) = fixture();
            let url = gurl("https://mydomain.com/login.html#ref?username=alice");
            let chrome_url = gurl("chrome://os-settings");
            assert!(!prefs.has_pref_path(prefs::PASSWORD_PROTECTION_LOGIN_URLS));
            assert!(!matches_password_protection_login_url(
                &url, &prefs, chromeos
            ));
            assert_eq!(
                matches_password_protection_login_url(&chrome_url, &prefs, chromeos),
                chromeos
            );

            prefs.set_list(
                prefs::PASSWORD_PROTECTION_LOGIN_URLS,
                list_of(&["https://otherdomain.com/login.html"]),
            );
            assert!(prefs.has_pref_path(prefs::PASSWORD_PROTECTION_LOGIN_URLS));
            assert!(!matches_password_protection_login_url(
                &url, &prefs, chromeos
            ));

            prefs.set_list(
                prefs::PASSWORD_PROTECTION_LOGIN_URLS,
                list_of(&["https://mydomain.com/login.html"]),
            );
            assert!(prefs.has_pref_path(prefs::PASSWORD_PROTECTION_LOGIN_URLS));
            assert!(matches_password_protection_login_url(
                &url, &prefs, chromeos
            ));

            prefs.set_list(
                prefs::PASSWORD_PROTECTION_LOGIN_URLS,
                list_of(&["chrome://os-settings"]),
            );
            assert!(prefs.has_pref_path(prefs::PASSWORD_PROTECTION_LOGIN_URLS));
            assert!(matches_password_protection_login_url(
                &chrome_url,
                &prefs,
                chromeos
            ));

            prefs.set_list(
                prefs::PASSWORD_PROTECTION_LOGIN_URLS,
                list_of(&["https://mylogin.com/login"]),
            );
            let target_url = gurl("https://mylogin.com/login/");
            assert!(matches_password_protection_login_url(
                &target_url,
                &prefs,
                chromeos
            ));
        }
    }

    #[test]
    fn verify_matches_password_protection_change_password_url() {
        let (prefs, _) = fixture();
        let url = gurl("https://mydomain.com/change_password.html#ref?username=alice");
        assert!(!prefs.has_pref_path(prefs::PASSWORD_PROTECTION_CHANGE_PASSWORD_URL));
        assert!(!matches_password_protection_change_password_url(
            &url, &prefs
        ));

        prefs.set_string(
            prefs::PASSWORD_PROTECTION_CHANGE_PASSWORD_URL,
            "https://otherdomain.com/change_password.html",
        );
        assert!(prefs.has_pref_path(prefs::PASSWORD_PROTECTION_CHANGE_PASSWORD_URL));
        assert!(!matches_password_protection_change_password_url(
            &url, &prefs
        ));

        prefs.set_string(
            prefs::PASSWORD_PROTECTION_CHANGE_PASSWORD_URL,
            "https://mydomain.com/change_password.html",
        );
        assert!(prefs.has_pref_path(prefs::PASSWORD_PROTECTION_CHANGE_PASSWORD_URL));
        assert!(matches_password_protection_change_password_url(
            &url, &prefs
        ));
    }

    #[test]
    fn enhanced_protection() {
        let (prefs, _) = fixture();
        // Confirm default state.
        assert!(!is_enhanced_protection_enabled(&prefs));
        set_enhanced_protection_pref_for_tests(&prefs, true);
        assert!(is_enhanced_protection_enabled(&prefs));
        prefs.set_boolean(prefs::SAFE_BROWSING_ENABLED, false);
        assert!(!is_enhanced_protection_enabled(&prefs));
    }

    #[test]
    fn initializes_esb_protego_ping_with_token_last_log_time() {
        let (prefs, _) = profile_prefs(&FeatureList::default());
        assert!(time_is_null(
            &prefs,
            prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITH_TOKEN_LAST_LOG_TIME
        ));
    }

    #[test]
    fn initializes_esb_protego_ping_without_token_last_log_time() {
        let (prefs, _) = profile_prefs(&FeatureList::default());
        assert!(time_is_null(
            &prefs,
            prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITHOUT_TOKEN_LAST_LOG_TIME
        ));
    }

    #[test]
    fn is_extended_reporting_policy_managed_test() {
        let (prefs, stores) = fixture();
        let features = features_with(&[(&EXTENDED_REPORTING_REMOVE_PREF_DEPENDENCY, false)]);
        assert!(!is_extended_reporting_enabled(&prefs, &features));
        assert!(is_extended_reporting_opt_in_allowed(&prefs, &features));
        assert!(!is_extended_reporting_policy_managed(&prefs, &features));

        // Setting SBEROptInAllowed to false disallows opt-in but doesn't change
        // whether SBER is managed.
        prefs.set_boolean(
            prefs::SAFE_BROWSING_EXTENDED_REPORTING_OPT_IN_ALLOWED,
            false,
        );
        assert!(!is_extended_reporting_opt_in_allowed(&prefs, &features));
        assert!(!is_extended_reporting_policy_managed(&prefs, &features));

        // Setting the value back to true reverts back to the default.
        prefs.set_boolean(prefs::SAFE_BROWSING_EXTENDED_REPORTING_OPT_IN_ALLOWED, true);
        assert!(is_extended_reporting_opt_in_allowed(&prefs, &features));
        assert!(!is_extended_reporting_policy_managed(&prefs, &features));

        // Make the SBER pref managed and enable it.
        stores.managed.set_value(
            prefs::SAFE_BROWSING_SCOUT_REPORTING_ENABLED,
            Value::Bool(true),
            0,
        );
        assert!(prefs.is_managed_preference(prefs::SAFE_BROWSING_SCOUT_REPORTING_ENABLED));
        // The value of the pref comes from the policy.
        assert!(is_extended_reporting_enabled(&prefs, &features));
        // SBER being managed doesn't change the SBEROptInAllowed pref.
        assert!(is_extended_reporting_opt_in_allowed(&prefs, &features));
    }

    #[test]
    fn is_safe_browsing_policy_managed_for_esb() {
        let (prefs, stores) = fixture();
        // This test checks that manipulating ESB and the management state of
        // ESB behaves as expected.
        assert!(!is_safe_browsing_policy_managed(&prefs));

        // Make the ESB pref managed and ensure that the pref gets the expected
        // value.
        stores
            .managed
            .set_value(prefs::SAFE_BROWSING_ENHANCED, Value::Bool(true), 0);
        assert!(prefs.is_managed_preference(prefs::SAFE_BROWSING_ENHANCED));
        assert!(is_safe_browsing_policy_managed(&prefs));

        // Remove the managed pref.
        stores
            .managed
            .remove_value(prefs::SAFE_BROWSING_ENHANCED, 0);
        assert!(!is_safe_browsing_policy_managed(&prefs));
    }

    #[test]
    fn verify_is_url_allowlisted_by_policy() {
        let (prefs, _) = fixture();
        let target_url = gurl("https://www.foo.com");
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_ALLOWLIST_DOMAINS));
        prefs.set_list(
            prefs::SAFE_BROWSING_ALLOWLIST_DOMAINS,
            list_of(&["foo.com"]),
        );
        // The C++ also creates a StringListPrefMember on the pref. That observer
        // does not change what this check returns, so it is not set up here.
        assert!(is_url_allowlisted_by_policy(&target_url, &prefs));

        let not_allowlisted_url = gurl("https://www.bar.com");
        assert!(!is_url_allowlisted_by_policy(&not_allowlisted_url, &prefs));
    }

    #[test]
    fn verify_hash_prefix_real_time_checks_allowed_by_policy() {
        let (prefs, _) = fixture();
        assert!(are_hash_prefix_real_time_lookups_allowed_by_policy(&prefs));
        prefs.set_boolean(prefs::HASH_PREFIX_REAL_TIME_CHECKS_ALLOWED_BY_POLICY, false);
        assert!(!are_hash_prefix_real_time_lookups_allowed_by_policy(&prefs));
    }

    #[test]
    fn initializes_extension_telemetry_last_upload_time() {
        let (prefs, _) = profile_prefs(&FeatureList::default());
        assert!(time_is_null(
            &prefs,
            prefs::EXTENSION_TELEMETRY_LAST_UPLOAD_TIME
        ));
    }

    #[derive(Clone, Copy)]
    struct SetStateParams {
        initial_tailored_security_enabled: bool,
        initial_enhanced_protection_enabled: bool,
        initial_standard_protection_enabled: bool,
        state_to_set: SafeBrowsingState,
        is_esb_enabled_by_account_integration: bool,
        expected_tailored_security_enabled: bool,
        expected_enhanced_protection_enabled: bool,
        expected_standard_protection_enabled: bool,
    }

    #[test]
    fn set_safe_browsing_state_table() {
        use SafeBrowsingState as S;
        let cases = [
            // Enabling ESB with account integration.
            SetStateParams {
                initial_tailored_security_enabled: false,
                initial_enhanced_protection_enabled: false,
                initial_standard_protection_enabled: false,
                state_to_set: S::EnhancedProtection,
                is_esb_enabled_by_account_integration: true,
                expected_tailored_security_enabled: true,
                expected_enhanced_protection_enabled: true,
                expected_standard_protection_enabled: true,
            },
            // Enabling ESB without account integration.
            SetStateParams {
                initial_tailored_security_enabled: true,
                initial_enhanced_protection_enabled: false,
                initial_standard_protection_enabled: false,
                state_to_set: S::EnhancedProtection,
                is_esb_enabled_by_account_integration: false,
                expected_tailored_security_enabled: false,
                expected_enhanced_protection_enabled: true,
                expected_standard_protection_enabled: true,
            },
            // A user with ESB enabled disables Safe Browsing entirely.
            SetStateParams {
                initial_tailored_security_enabled: true,
                initial_enhanced_protection_enabled: true,
                initial_standard_protection_enabled: true,
                state_to_set: S::NoSafeBrowsing,
                is_esb_enabled_by_account_integration: true,
                expected_tailored_security_enabled: false,
                expected_enhanced_protection_enabled: false,
                expected_standard_protection_enabled: false,
            },
        ];
        for params in cases {
            let (prefs, _) = fixture();
            prefs.set_boolean(
                prefs::ENHANCED_PROTECTION_ENABLED_VIA_TAILORED_SECURITY,
                params.initial_tailored_security_enabled,
            );
            prefs.set_boolean(
                prefs::SAFE_BROWSING_ENHANCED,
                params.initial_enhanced_protection_enabled,
            );
            prefs.set_boolean(
                prefs::SAFE_BROWSING_ENABLED,
                params.initial_standard_protection_enabled,
            );
            set_safe_browsing_state(
                &prefs,
                &FeatureList::default(),
                &TestClock::default(),
                params.state_to_set,
                params.is_esb_enabled_by_account_integration,
                false,
            );
            assert_eq!(
                prefs.get_boolean(prefs::ENHANCED_PROTECTION_ENABLED_VIA_TAILORED_SECURITY),
                params.expected_tailored_security_enabled
            );
            assert_eq!(
                prefs.get_boolean(prefs::SAFE_BROWSING_ENHANCED),
                params.expected_enhanced_protection_enabled
            );
            assert_eq!(
                prefs.get_boolean(prefs::SAFE_BROWSING_ENABLED),
                params.expected_standard_protection_enabled
            );
        }
    }

    #[test]
    fn no_protection_prefs_initialized() {
        let (prefs, _) = profile_prefs(&FeatureList::default());
        assert!(time_is_null(
            &prefs,
            prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP
        ));
        assert_eq!(
            prefs.get_integer(prefs::SAFE_BROWSING_PRE_NO_PROTECTION_STATE),
            SafeBrowsingState::StandardProtection as i32
        );
        assert_eq!(
            prefs.get_integer(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_COUNT),
            0
        );
        assert!(time_is_null(
            &prefs,
            prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_LAST_SHOWN
        ));
        assert!(!prefs.get_boolean(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_DISMISSED));
        assert!(!prefs.get_boolean(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY));

        // Verify all 6 No Protection prefs are registered as syncable.
        for name in [
            prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP,
            prefs::SAFE_BROWSING_PRE_NO_PROTECTION_STATE,
            prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY,
            prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_DISMISSED,
            prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_LAST_SHOWN,
            prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_COUNT,
        ] {
            assert!(is_pref_syncable(&prefs, name), "{name}");
        }
    }

    /// Sets the 6 tracking and reminder prefs, as the C++ test does.
    fn set_tracking_and_reminder_prefs(prefs: &PrefService, pre_state: SafeBrowsingState) {
        prefs.set_time(
            prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP,
            TestClock::default().now(),
        );
        prefs.set_integer(
            prefs::SAFE_BROWSING_PRE_NO_PROTECTION_STATE,
            pre_state as i32,
        );
        prefs.set_boolean(
            prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY,
            true,
        );
        prefs.set_boolean(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_DISMISSED, true);
        prefs.set_integer(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_COUNT, 3);
        prefs.set_time(
            prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_LAST_SHOWN,
            TestClock::default().now(),
        );
    }

    #[test]
    fn clear_no_protection_tracking_state_test() {
        // Calling it on empty or unregistered prefs does not crash.
        let (empty_prefs, _) = make_service_with_stores(|_| {});
        clear_no_protection_tracking_state(Some(&empty_prefs));
        clear_no_protection_tracking_state(None);

        // On registered prefs it clears all 6 tracking prefs.
        let (prefs, _) = profile_prefs(&FeatureList::default());
        set_tracking_and_reminder_prefs(&prefs, SafeBrowsingState::EnhancedProtection);
        clear_no_protection_tracking_state(Some(&prefs));
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP));
        assert!(time_is_null(
            &prefs,
            prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP
        ));
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_PRE_NO_PROTECTION_STATE));
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY));
        assert!(!prefs.get_boolean(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY));
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_DISMISSED));
        assert!(!prefs.get_boolean(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_DISMISSED));
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_COUNT));
        assert_eq!(
            prefs.get_integer(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_COUNT),
            0
        );
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_LAST_SHOWN));
        assert!(time_is_null(
            &prefs,
            prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_LAST_SHOWN
        ));
    }

    #[test]
    fn clear_no_protection_reminder_state_test() {
        let (empty_prefs, _) = make_service_with_stores(|_| {});
        clear_no_protection_reminder_state(Some(&empty_prefs));
        clear_no_protection_reminder_state(None);

        // Clears the reminder prefs and keeps the tracking state.
        let (prefs, _) = profile_prefs(&FeatureList::default());
        set_tracking_and_reminder_prefs(&prefs, SafeBrowsingState::StandardProtection);
        clear_no_protection_reminder_state(Some(&prefs));
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_DISMISSED));
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_COUNT));
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_LAST_SHOWN));
        // Tracking state is preserved.
        assert!(prefs.has_pref_path(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP));
        assert!(prefs.has_pref_path(prefs::SAFE_BROWSING_PRE_NO_PROTECTION_STATE));
        assert!(prefs.has_pref_path(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY));
    }

    fn temporary_features() -> FeatureList {
        features_with(&[(&SAFE_BROWSING_NO_PROTECTION_TEMPORARY, true)])
    }

    fn set_state(prefs: &PrefService, features: &FeatureList, state: SafeBrowsingState) {
        set_safe_browsing_state(prefs, features, &TestClock::default(), state, false, false);
    }

    fn set_state_opt_out(
        prefs: &PrefService,
        features: &FeatureList,
        state: SafeBrowsingState,
        is_temporary_opt_out: bool,
    ) {
        set_safe_browsing_state(
            prefs,
            features,
            &TestClock::default(),
            state,
            false,
            is_temporary_opt_out,
        );
    }

    #[test]
    fn temporary_no_protection_state_tracking() {
        use SafeBrowsingState as S;
        let features = temporary_features();
        let (prefs, _) = profile_prefs(&features);
        // 1. Establish enhanced protection.
        set_state(&prefs, &features, S::EnhancedProtection);
        assert_eq!(get_safe_browsing_state(&prefs), S::EnhancedProtection);

        // 2. Transition to NO_SAFE_BROWSING.
        set_state_opt_out(&prefs, &features, S::NoSafeBrowsing, true);
        assert_eq!(get_safe_browsing_state(&prefs), S::NoSafeBrowsing);
        assert!(!time_is_null(
            &prefs,
            prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP
        ));
        assert_eq!(
            prefs.get_integer(prefs::SAFE_BROWSING_PRE_NO_PROTECTION_STATE),
            S::EnhancedProtection as i32
        );

        // 3. The user re-enables Standard Protection, which clears the timestamp,
        // the pre-state and the reminder state.
        prefs.set_boolean(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_DISMISSED, true);
        prefs.set_integer(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_COUNT, 2);
        prefs.set_time(
            prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_LAST_SHOWN,
            TestClock::default().now(),
        );
        set_state(&prefs, &features, S::StandardProtection);
        assert_eq!(get_safe_browsing_state(&prefs), S::StandardProtection);
        assert!(time_is_null(
            &prefs,
            prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP
        ));
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_PRE_NO_PROTECTION_STATE));
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_DISMISSED));
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_COUNT));
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_LAST_SHOWN));
    }

    #[test]
    fn permanent_no_protection_re_save_does_not_set_temporary() {
        use SafeBrowsingState as S;
        let features = temporary_features();
        let (prefs, _) = profile_prefs(&features);
        // The user is already permanently in NO_SAFE_BROWSING with no timestamp.
        set_standard_protection_pref(&prefs, false);
        set_enhanced_protection_pref(&prefs, false);
        assert_eq!(get_safe_browsing_state(&prefs), S::NoSafeBrowsing);
        assert!(time_is_null(
            &prefs,
            prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP
        ));

        // Re-saving NO_SAFE_BROWSING does not set a temporary timestamp or a
        // pre-state.
        set_state(&prefs, &features, S::NoSafeBrowsing);
        assert!(time_is_null(
            &prefs,
            prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP
        ));
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_PRE_NO_PROTECTION_STATE));
    }

    #[test]
    fn managed_policy_does_not_set_temporary() {
        use SafeBrowsingState as S;
        let features = temporary_features();
        let (prefs, stores) = profile_prefs(&features);
        set_state(&prefs, &features, S::StandardProtection);
        stores
            .managed
            .set_value(prefs::SAFE_BROWSING_ENABLED, Value::Bool(false), 0);
        assert!(is_safe_browsing_policy_managed(&prefs));

        set_state(&prefs, &features, S::NoSafeBrowsing);
        assert!(time_is_null(
            &prefs,
            prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP
        ));
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_PRE_NO_PROTECTION_STATE));
        assert!(!prefs.get_boolean(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY));
    }

    #[test]
    fn extension_controlled_does_not_set_temporary() {
        use SafeBrowsingState as S;
        let features = temporary_features();
        let (prefs, stores) = profile_prefs(&features);
        set_state(&prefs, &features, S::StandardProtection);
        stores
            .extension
            .set_value(prefs::SAFE_BROWSING_ENABLED, Value::Bool(false), 0);
        assert!(is_safe_browsing_extension_controlled(&prefs));

        set_state(&prefs, &features, S::NoSafeBrowsing);
        assert!(time_is_null(
            &prefs,
            prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP
        ));
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_PRE_NO_PROTECTION_STATE));
        assert!(!prefs.get_boolean(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY));
    }

    #[test]
    fn web_ui_pre_configured_not_permanent_triggers_temporary_opt_out() {
        use SafeBrowsingState as S;
        let features = temporary_features();
        let (prefs, _) = profile_prefs(&features);
        set_state(&prefs, &features, S::StandardProtection);
        prefs.set_boolean(
            prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY,
            false,
        );
        // Invoking without is_temporary_opt_out (the default is false). Because
        // the WebUI set kSafeBrowsingNoProtectionDisabledPermanently to false,
        // temporary opt-out is triggered.
        set_state(&prefs, &features, S::NoSafeBrowsing);
        assert_eq!(get_safe_browsing_state(&prefs), S::NoSafeBrowsing);
        assert!(!time_is_null(
            &prefs,
            prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP
        ));
        assert_eq!(
            prefs.get_integer(prefs::SAFE_BROWSING_PRE_NO_PROTECTION_STATE),
            S::StandardProtection as i32
        );
        assert!(!prefs.get_boolean(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY));
    }

    #[test]
    fn explicit_permanent_no_protection_opt_out() {
        use SafeBrowsingState as S;
        let features = temporary_features();
        let (prefs, _) = profile_prefs(&features);
        set_state(&prefs, &features, S::EnhancedProtection);
        assert_eq!(get_safe_browsing_state(&prefs), S::EnhancedProtection);

        // Transition to NO_SAFE_BROWSING with is_temporary_opt_out = false.
        set_state_opt_out(&prefs, &features, S::NoSafeBrowsing, false);
        assert_eq!(get_safe_browsing_state(&prefs), S::NoSafeBrowsing);
        assert!(prefs.get_boolean(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY));
        assert!(time_is_null(
            &prefs,
            prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP
        ));
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_PRE_NO_PROTECTION_STATE));
    }

    #[test]
    fn permanent_opt_out_from_temporary_clears_reminder_state() {
        use SafeBrowsingState as S;
        let features = temporary_features();
        let (prefs, _) = profile_prefs(&features);
        // Transition to temporary No Protection first.
        set_state(&prefs, &features, S::StandardProtection);
        set_state_opt_out(&prefs, &features, S::NoSafeBrowsing, true);
        assert!(!time_is_null(
            &prefs,
            prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP
        ));

        // Set reminder state during temporary opt-out.
        prefs.set_boolean(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_DISMISSED, true);
        prefs.set_integer(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_COUNT, 2);
        prefs.set_time(
            prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_LAST_SHOWN,
            TestClock::default().now(),
        );

        // Transition to permanent opt-out.
        set_state_opt_out(&prefs, &features, S::NoSafeBrowsing, false);
        assert_eq!(get_safe_browsing_state(&prefs), S::NoSafeBrowsing);
        assert!(prefs.get_boolean(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY));
        assert!(time_is_null(
            &prefs,
            prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP
        ));
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_PRE_NO_PROTECTION_STATE));
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_DISMISSED));
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_COUNT));
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_NO_PROTECTION_REMINDER_LAST_SHOWN));
    }

    #[test]
    fn get_no_protection_reversion_duration_default() {
        let features = FeatureList::default();
        assert_eq!(
            get_no_protection_reversion_duration(None, &features),
            TimeDelta::from_hours(24)
        );
    }

    #[test]
    fn get_no_protection_reversion_duration_with_switch() {
        let features = FeatureList::default();
        let mut command_line = CommandLine::from_argv(["chrome"]);
        command_line.append_switch(SAFE_BROWSING_NO_PROTECTION_DURATION_SECONDS, "3600");
        assert_eq!(
            get_no_protection_reversion_duration(Some(&command_line), &features),
            TimeDelta::from_hours(1)
        );
        // Invalid or non-positive value defaults back to 24 hours.
        command_line.append_switch(SAFE_BROWSING_NO_PROTECTION_DURATION_SECONDS, "-10");
        assert_eq!(
            get_no_protection_reversion_duration(Some(&command_line), &features),
            TimeDelta::from_hours(24)
        );
        command_line.append_switch(SAFE_BROWSING_NO_PROTECTION_DURATION_SECONDS, "invalid");
        assert_eq!(
            get_no_protection_reversion_duration(Some(&command_line), &features),
            TimeDelta::from_hours(24)
        );
    }

    fn features_with_duration(duration: &str) -> FeatureList {
        let mut features = features_with(&[(&SAFE_BROWSING_NO_PROTECTION_TEMPORARY, true)]);
        features.set_param(
            &SAFE_BROWSING_NO_PROTECTION_TEMPORARY,
            "duration_seconds",
            duration,
        );
        features
    }

    #[test]
    fn get_no_protection_reversion_duration_finch_override() {
        let features = features_with_duration("7200");
        assert_eq!(
            components_safe_browsing_s2::features::SAFE_BROWSING_NO_PROTECTION_TEMPORARY_DURATION_IN_SECONDS
                .get(&features),
            7200
        );
        assert_eq!(
            get_no_protection_reversion_duration(None, &features),
            TimeDelta::from_hours(2)
        );
    }

    #[test]
    fn get_no_protection_reversion_duration_feature_enabled_without_param() {
        let features = features_with(&[(&SAFE_BROWSING_NO_PROTECTION_TEMPORARY, true)]);
        assert_eq!(
            components_safe_browsing_s2::features::SAFE_BROWSING_NO_PROTECTION_TEMPORARY_DURATION_IN_SECONDS
                .get(&features),
            0
        );
        assert_eq!(
            get_no_protection_reversion_duration(None, &features),
            TimeDelta::from_hours(24)
        );
    }

    #[test]
    fn get_no_protection_reversion_duration_finch_override_invalid_falls_back_to_default() {
        let features = features_with_duration("-10");
        assert_eq!(
            components_safe_browsing_s2::features::SAFE_BROWSING_NO_PROTECTION_TEMPORARY_DURATION_IN_SECONDS
                .get(&features),
            -10
        );
        assert_eq!(
            get_no_protection_reversion_duration(None, &features),
            TimeDelta::from_hours(24)
        );
    }

    #[test]
    fn get_no_protection_reversion_duration_switch_overrides_finch() {
        let features = features_with_duration("7200");
        let mut command_line = CommandLine::from_argv(["chrome"]);
        command_line.append_switch(SAFE_BROWSING_NO_PROTECTION_DURATION_SECONDS, "3600");
        // The switch (1 hour) takes precedence over the Finch parameter (2 hours).
        assert_eq!(
            get_no_protection_reversion_duration(Some(&command_line), &features),
            TimeDelta::from_hours(1)
        );
    }

    #[test]
    fn get_safe_browsing_preferences_list_temporary_no_protection() {
        use SafeBrowsingState as S;
        let features = temporary_features();
        let (prefs, _) = profile_prefs(&features);
        set_state(&prefs, &features, S::StandardProtection);
        set_state_opt_out(&prefs, &features, S::NoSafeBrowsing, true);
        let pref_list = get_safe_browsing_preferences_list(&prefs, &features);
        let found_timestamp = pref_list.iter().any(|item| {
            item.as_str() == Some(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP)
        });
        assert!(found_timestamp);
    }

    #[test]
    fn default_set_safe_browsing_state_is_permanent_opt_out() {
        use SafeBrowsingState as S;
        let features = temporary_features();
        let (prefs, _) = profile_prefs(&features);
        set_state(&prefs, &features, S::StandardProtection);
        // The default call is a permanent opt-out (is_temporary_opt_out = false).
        set_state(&prefs, &features, S::NoSafeBrowsing);
        assert_eq!(get_safe_browsing_state(&prefs), S::NoSafeBrowsing);
        assert!(prefs.get_boolean(prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_PERMANENTLY));
        assert!(time_is_null(
            &prefs,
            prefs::SAFE_BROWSING_NO_PROTECTION_DISABLED_TIMESTAMP
        ));
        assert!(!prefs.has_pref_path(prefs::SAFE_BROWSING_PRE_NO_PROTECTION_STATE));
    }
}
