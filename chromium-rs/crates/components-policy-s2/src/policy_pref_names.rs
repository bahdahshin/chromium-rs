// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/policy/core/common/policy_pref_names.h`, for Linux.
//!
//! The names that are only declared on Windows, macOS, Android, iOS or
//! ChromeOS are not here. The C++ header declares them under `#if` blocks.

/// `policy::IncognitoModeAvailability`. The values are persisted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IncognitoModeAvailability {
    /// Incognito mode enabled. Users may open pages in both Incognito mode and
    /// normal mode (usually the default behaviour).
    Enabled = 0,
    /// Incognito mode disabled. Users may not open pages in Incognito mode.
    Disabled = 1,
    /// Incognito mode forced. Users may open pages *ONLY* in Incognito mode.
    Forced = 2,
    /// `kNumTypes`: the number of values.
    NumTypes = 3,
}

/// `policy::DownloadRestriction`. The values are persisted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DownloadRestriction {
    None = 0,
    DangerousFiles = 1,
    PotentiallyDangerousFiles = 2,
    AllFiles = 3,
    /// MALICIOUS_FILES has a stricter definition of harmful file than
    /// DANGEROUS_FILES and does not block based on file extension.
    MaliciousFiles = 4,
}

/// `policy::policy_prefs`: the names of the preferences that hold policies.
pub mod policy_prefs {
    pub const FEEDBACK_SURVEYS_ENABLED: &str = "policy.feedback_surveys_enabled";
    pub const LAST_POLICY_STATISTICS_UPDATE: &str = "policy.last_statistics_update";
    pub const SAFE_SITES_FILTER_BEHAVIOR: &str = "policy.safe_sites_filter_behavior";
    pub const SYSTEM_FEATURES_DISABLE_LIST: &str = "policy.system_features_disable_list";
    pub const SYSTEM_FEATURES_DISABLE_MODE: &str = "policy.system_features_disable_mode";
    pub const USER_POLICY_REFRESH_RATE: &str = "policy.user_refresh_rate";
    pub const CLOUD_MANAGEMENT_ENROLLMENT_MANDATORY: &str =
        "policy.cloud_management_enrollment_mandatory";
    pub const DLP_CLIPBOARD_CHECK_SIZE_LIMIT: &str = "policy.dlp_clipboard_check_size_limit";
    pub const DLP_REPORTING_ENABLED: &str = "policy.dlp_reporting_enabled";
    pub const DLP_RULES_LIST: &str = "policy.dlp_rules_list";
    pub const NATIVE_WINDOW_OCCLUSION_ENABLED: &str = "policy.native_window_occlusion_enabled";
    pub const INTENSIVE_WAKE_UP_THROTTLING_ENABLED: &str =
        "policy.intensive_wake_up_throttling_enabled";
    pub const FORCE_GOOGLE_SAFE_SEARCH: &str = "settings.force_google_safesearch";
    pub const FORCE_YOUTUBE_RESTRICT: &str = "settings.force_youtube_restrict";
    pub const HIDE_WEB_STORE_ICON: &str = "hide_web_store_icon";
    pub const INCOGNITO_MODE_AVAILABILITY: &str = "incognito.mode_availability";
    pub const POLICY_TEST_PAGE_ENABLED: &str = "policy_test_page_enabled";
    pub const HAS_DISMISSED_POLICY_PAGE_PROMOTION_BANNER: &str =
        "has_dismissed_policy_page_promotion_banner";
    pub const HAS_DISMISSED_MANAGEMENT_PAGE_PROMOTION_BANNER: &str =
        "has_dismissed_management_page_promotion_banner";
    pub const ALLOW_BACK_FORWARD_CACHE_FOR_CACHE_CONTROL_NO_STORE_PAGE_ENABLED: &str =
        "policy.allow_back_forward_cache_for_cache_control_no_store_page_enabled";
    pub const LOCAL_TEST_POLICIES_FOR_NEXT_STARTUP: &str = "local_test_policies_for_next_startup";
    pub const CSS_CUSTOM_STATE_DEPRECATED_SYNTAX_ENABLED: &str =
        "policy.css_custom_state_deprecated_syntax_enabled";
    pub const RESTRICT_BACKGROUND_FETCH_FROM_SERVICE_WORKER_ENABLED: &str =
        "policy.restrict_background_fetch_from_service_worker_enabled";
    pub const SELECT_PARSER_RELAXATION_ENABLED: &str = "policy.select_parser_relaxation_enabled";
    pub const FORCE_PERMISSION_POLICY_UNLOAD_DEFAULT_ENABLED: &str =
        "policy.force_permission_policy_unload_default_enabled";
    pub const DOWNLOAD_RESTRICTIONS: &str = "download_restrictions";
    pub const BUILT_IN_AI_APIS_ENABLED: &str = "policy.built_in_ai_apis_enabled";
    pub const LOCAL_NETWORK_ACCESS_PERMISSIONS_POLICY_DEFAULT_ENABLED: &str =
        "policy.local_network_access_permissions_policy_default_enabled";
    pub const BACK_FORWARD_CACHE_FOR_WEB_SOCKETS_ALLOWED: &str =
        "policy.back_forward_cache_for_web_sockets_allowed";
    pub const DISABLE_SCREENSHOTS: &str = "disable_screenshots";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_values_are_persisted_numbers() {
        assert_eq!(IncognitoModeAvailability::Enabled as i32, 0);
        assert_eq!(IncognitoModeAvailability::NumTypes as i32, 3);
        assert_eq!(DownloadRestriction::None as i32, 0);
        assert_eq!(DownloadRestriction::MaliciousFiles as i32, 4);
    }
}
