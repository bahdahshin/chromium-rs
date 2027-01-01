// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/browser/reporting/common_pref_names.{h,cc}`.
//!
//! The names are the C++ names without the `k` prefix. The `#if` blocks are
//! ported for Linux and ChromeOS: `IS_IOS` is false there, and
//! `ENABLE_EXTENSIONS_CORE` is true on desktop builds.

/// `enterprise_reporting::kCloudReportingEnabled`.
pub const CLOUD_REPORTING_ENABLED: &str = "enterprise_reporting.chrome_cloud_reporting";
/// `enterprise_reporting::kCloudProfileReportingEnabled`.
pub const CLOUD_PROFILE_REPORTING_ENABLED: &str =
    "enterprise_reporting.chrome_profile_cloud_reporting";
/// `enterprise_reporting::kLastUploadTimestamp`.
pub const LAST_UPLOAD_TIMESTAMP: &str = "enterprise_reporting.last_upload_timestamp";
/// `enterprise_reporting::kLastUploadSucceededTimestamp`.
pub const LAST_UPLOAD_SUCCEEDED_TIMESTAMP: &str =
    "enterprise_reporting.last_upload_succeeded_timestamp";
/// `enterprise_reporting::kLastSignalsUploadAttemptTimestamp`.
pub const LAST_SIGNALS_UPLOAD_ATTEMPT_TIMESTAMP: &str =
    "enterprise_reporting.last_signals_upload_attempt_timestamp";
/// `enterprise_reporting::kLastSignalsUploadSucceededTimestamp`.
pub const LAST_SIGNALS_UPLOAD_SUCCEEDED_TIMESTAMP: &str =
    "enterprise_reporting.last_signals_upload_succeeded_timestamp";
/// `enterprise_reporting::kLastSignalsUploadSucceededConfig`.
pub const LAST_SIGNALS_UPLOAD_SUCCEEDED_CONFIG: &str =
    "enterprise_reporting.last_signals_upload_succeeded_config";
/// `enterprise_reporting::kCloudReportingUploadFrequency`.
pub const CLOUD_REPORTING_UPLOAD_FREQUENCY: &str = "enterprise_reporting.upload_frequency";
/// `enterprise_reporting::kUserSecuritySignalsReporting`.
pub const USER_SECURITY_SIGNALS_REPORTING: &str =
    "enterprise_reporting.user_security_signals.enabled";
/// `enterprise_reporting::kUserSecurityAuthenticatedReporting`.
pub const USER_SECURITY_AUTHENTICATED_REPORTING: &str =
    "enterprise_reporting.user_security_signals.authenticated";
/// `enterprise_reporting::kPoliciesEverFetchedWithProfileId`.
pub const POLICIES_EVER_FETCHED_WITH_PROFILE_ID: &str =
    "enterprise_reporting.policies_ever_fetched_with_profile_id";
/// `enterprise_reporting::kSaasUsageDomainUrlsForBrowser`.
pub const SAAS_USAGE_DOMAIN_URLS_FOR_BROWSER: &str =
    "enterprise_reporting.saas_usage.domain_urls_for_browser";
/// `enterprise_reporting::kSaasUsageDomainUrlsForProfile`.
pub const SAAS_USAGE_DOMAIN_URLS_FOR_PROFILE: &str =
    "enterprise_reporting.saas_usage.domain_urls_for_profile";
/// `enterprise_reporting::kSaasUsageReport`.
pub const SAAS_USAGE_REPORT: &str = "enterprise_reporting.saas_usage.report";
/// `enterprise_reporting::kSaasUsageReportLastTriggerTime`.
pub const SAAS_USAGE_REPORT_LAST_TRIGGER_TIME: &str =
    "enterprise_reporting.saas_usage.last_trigger_time";
/// `enterprise_reporting::kSecuritySignalsClientCertificatesSelectors`.
pub const SECURITY_SIGNALS_CLIENT_CERTIFICATES_SELECTORS: &str =
    "enterprise_reporting.security_signals_client_certificates_selectors";

/// `enterprise_reporting::kLastUploadVersion` (not on iOS).
pub const LAST_UPLOAD_VERSION: &str = "enterprise_reporting.last_upload_version";
/// `enterprise_reporting::kCloudLegacyTechReportAllowlist` (not on iOS).
pub const CLOUD_LEGACY_TECH_REPORT_ALLOWLIST: &str = "enterprise_reporting.legacy_tech.urls";

/// `enterprise_reporting::kCloudExtensionRequestEnabled` (extensions core).
pub const CLOUD_EXTENSION_REQUEST_ENABLED: &str = "enterprise_reporting.extension_request.enabled";
/// `enterprise_reporting::kCloudExtensionRequestIds` (extensions core).
pub const CLOUD_EXTENSION_REQUEST_IDS: &str = "enterprise_reporting.extension_request.ids";
/// `enterprise_reporting::kCloudExtensionRequestUploadedIds` (extensions core).
pub const CLOUD_EXTENSION_REQUEST_UPLOADED_IDS: &str =
    "enterprise_reporting.extension_request.pending.ids";
/// `enterprise_reporting::kExtensionDOMActivityLoggingEnabled` (extensions core).
pub const EXTENSION_DOM_ACTIVITY_LOGGING_ENABLED: &str =
    "enterprise_reporting.extension_dom_activity_logging_enabled";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pref_names_have_the_cpp_values() {
        assert_eq!(
            CLOUD_REPORTING_ENABLED,
            "enterprise_reporting.chrome_cloud_reporting"
        );
        assert_eq!(
            SAAS_USAGE_REPORT_LAST_TRIGGER_TIME,
            "enterprise_reporting.saas_usage.last_trigger_time"
        );
        assert_eq!(
            CLOUD_EXTENSION_REQUEST_UPLOADED_IDS,
            "enterprise_reporting.extension_request.pending.ids"
        );
        assert_eq!(
            CLOUD_LEGACY_TECH_REPORT_ALLOWLIST,
            "enterprise_reporting.legacy_tech.urls"
        );
    }
}
