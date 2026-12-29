// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/policy/core/common/features.{h,cc}`, for Linux.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::time::TimeDelta;

pub static POLICY_BLOCKLIST_PROCEED_UNTIL_RESPONSE: Feature = Feature {
    name: "PolicyBlocklistProceedUntilResponse",
    enabled_by_default: true,
};

pub static PROFILE_SEPARATION_DOMAIN_EXCEPTION_LIST_RETROACTIVE: Feature = Feature {
    name: "ProfileSeparationDomainExceptionListRetroactive",
    enabled_by_default: true,
};

pub static ENHANCED_SECURITY_EVENT_FIELDS: Feature = Feature {
    name: "EnhancedSecurityEventFields",
    enabled_by_default: true,
};

pub static WAIT_FOR_NETWORK_NAME_REFRESH_ON_UPLOAD: Feature = Feature {
    name: "WaitForNetworkNameRefreshOnUpload",
    enabled_by_default: true,
};

pub static WAIT_FOR_NETWORK_NAME_REFRESH_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &WAIT_FOR_NETWORK_NAME_REFRESH_ON_UPLOAD,
    name: "WaitForNetworkNameRefreshTimeout",
    default: TimeDelta::from_secs(2),
};

pub static USE_CEC_FLAG_IN_POLICY_DATA: Feature = Feature {
    name: "UseCECFlagInPolicyData",
    enabled_by_default: true,
};

pub static USER_POLICY_CACHE_SIZE_LIMIT: Feature = Feature {
    name: "UserPolicyCacheSizeLimit",
    enabled_by_default: true,
};

pub static USER_POLICY_CACHE_SIZE_LIMIT_MB: FeatureParam<i32> = FeatureParam {
    feature: &USER_POLICY_CACHE_SIZE_LIMIT,
    name: "size_limit_mb",
    default: 20,
};

pub static VALIDATE_REGISTRATION_ON_INITIAL_POLICY_FETCH: Feature = Feature {
    name: "ValidateRegistrationOnInitialPolicyFetch",
    enabled_by_default: true,
};

pub static CUSTOM_POLICY_REGISTRATION_DELAY: Feature = Feature {
    name: "CustomPolicyRegistrationDelay",
    enabled_by_default: false,
};

pub static POLICY_REGISTRATION_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &CUSTOM_POLICY_REGISTRATION_DELAY,
    name: "PolicyRegistrationDelay",
    default: TimeDelta::from_hours(6),
};

pub static SAFE_SITES_CAPTIVE_PORTAL_CHECK: Feature = Feature {
    name: "SafeSitesCaptivePortalCheck",
    enabled_by_default: true,
};

pub static ENABLE_EXTENSION_INSTALL_POLICY_FETCHING: Feature = Feature {
    name: "EnableExtensionInstallPolicyFetching",
    // The C++ default depends on `ENABLE_EXTENSIONS_CORE`, which is set in
    // desktop builds.
    enabled_by_default: true,
};

pub static USE_MANAGEMENT_SERVICE_FOR_SENSITIVE_POLICIES: Feature = Feature {
    name: "UseManagementServiceForSensitivePolicies",
    enabled_by_default: true,
};

pub static BYPASS_URL_BLOCKLIST_WILDCARD_FOR_INTERNAL_CHROME_URLS: Feature = Feature {
    name: "BypassURLBlocklistWildcardForInternalChromeUrls",
    enabled_by_default: true,
};

pub static DOWNGRADE_URL_ALLOWLIST_WILDCARD_TO_NEUTRAL: Feature = Feature {
    name: "DowngradeURLAllowlistWildcardToNeutral",
    enabled_by_default: true,
};

pub static POLICY_PAGE_MOJO_MIGRATION: Feature = Feature {
    name: "PolicyPageMojoMigration",
    enabled_by_default: false,
};

pub static DEVICE_SIGNALS_BACKFILL_DISCLAIMER: Feature = Feature {
    name: "DeviceSignalsBackfillDisclaimer",
    enabled_by_default: true,
};

pub static CLEAR_DEVICE_SIGNALS_PERMISSION_ON_STARTUP: FeatureParam<bool> = FeatureParam {
    feature: &DEVICE_SIGNALS_BACKFILL_DISCLAIMER,
    name: "clear_device_signals_permission_on_startup",
    default: false,
};

pub static URL_BLOCKLIST_OVERRIDES_INCOGNITO_ALLOWLIST: Feature = Feature {
    name: "URLBlocklistOverridesIncognitoAllowlist",
    enabled_by_default: true,
};

pub static EXPORT_PLATFORM_POLICIES_JSON: Feature = Feature {
    name: "ExportPlatformPoliciesJson",
    enabled_by_default: false,
};

pub static MIGRATE_SECURE_CONNECT_API_TO_DM_SERVER: Feature = Feature {
    name: "MigrateSecureConnectApiToDmServer",
    enabled_by_default: false,
};

pub static MIGRATE_SECURE_CONNECT_API_TO_DM_SERVER_FETCH_TIMEOUT: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: &MIGRATE_SECURE_CONNECT_API_TO_DM_SERVER,
        name: "fetch_timeout",
        default: TimeDelta::from_secs(10),
    };

/// `IsMigrateSecureConnectApiToDmServerEnabled()`. C++ reads the global
/// feature list; here the list is passed in.
pub fn is_migrate_secure_connect_api_to_dm_server_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&MIGRATE_SECURE_CONNECT_API_TO_DM_SERVER)
}

pub static POLICY_USER_INFO_FETCHER_USE_OMIT_BUG_WORKAROUND: Feature = Feature {
    name: "PolicyUserInfoFetcherUseOmitBugWorkaround",
    enabled_by_default: false,
};

pub static CBCM_REQUIRE_ERROR_DETAIL_FOR_UNENROLLMENT: Feature = Feature {
    name: "CbcmRequireErrorDetailForUnenrollment",
    enabled_by_default: false,
};

pub static REMOTE_COMMANDS_RETRY_ON_POLICY_KEY_CHANGE: Feature = Feature {
    name: "RemoteCommandsRetryOnPolicyKeyChange",
    enabled_by_default: true,
};

pub static CENTRALIZE_CLOUD_POLICY_REFRESHES: Feature = Feature {
    name: "CentralizeCloudPolicyRefreshes",
    // Disabled on ChromeOS only.
    enabled_by_default: true,
};

pub static QUEUE_CONTENDING_DM_SERVER_REQUESTS: Feature = Feature {
    name: "QueueContendingDMServerRequests",
    enabled_by_default: false,
};

pub static DM_SERVER_REQUEST_QUEUE_SLOT_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &QUEUE_CONTENDING_DM_SERVER_REQUESTS,
    name: "slot_timeout",
    default: TimeDelta::from_secs(15),
};

pub static REPORTING_ACCEPT_EXPECTED_MIME_TYPE_FROM_PROXY: Feature = Feature {
    name: "ReportingAcceptExpectedMimeTypeFromProxy",
    enabled_by_default: true,
};
