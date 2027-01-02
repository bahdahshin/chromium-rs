// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/connectors/core/reporting_constants.h`.
//!
//! The names are the C++ names without the `k` prefix, in SCREAMING_SNAKE_CASE.
//! The header has no `.cc` file.

/// `enterprise_connectors::kExtensionInstallEvent`.
pub const EXTENSION_INSTALL_EVENT: &str = "browserExtensionInstallEvent";
/// `enterprise_connectors::kExtensionTelemetryEvent`.
pub const EXTENSION_TELEMETRY_EVENT: &str = "extensionTelemetryEvent";
/// `enterprise_connectors::kExtensionDOMActivityEvent`.
pub const EXTENSION_DOM_ACTIVITY_EVENT: &str = "extensionDOMActivityEvent";
/// `enterprise_connectors::kBrowserCrashEvent`.
pub const BROWSER_CRASH_EVENT: &str = "browserCrashEvent";
/// `enterprise_connectors::kKeyUrlFilteringInterstitialEvent`.
pub const KEY_URL_FILTERING_INTERSTITIAL_EVENT: &str = "urlFilteringInterstitialEvent";
/// `enterprise_connectors::kKeyPasswordReuseEvent`.
pub const KEY_PASSWORD_REUSE_EVENT: &str = "passwordReuseEvent";
/// `enterprise_connectors::kKeyPasswordChangedEvent`.
pub const KEY_PASSWORD_CHANGED_EVENT: &str = "passwordChangedEvent";
/// `enterprise_connectors::kKeyDangerousDownloadEvent`.
pub const KEY_DANGEROUS_DOWNLOAD_EVENT: &str = "dangerousDownloadEvent";
/// `enterprise_connectors::kKeyInterstitialEvent`.
pub const KEY_INTERSTITIAL_EVENT: &str = "interstitialEvent";
/// `enterprise_connectors::kKeySensitiveDataEvent`.
pub const KEY_SENSITIVE_DATA_EVENT: &str = "sensitiveDataEvent";
/// `enterprise_connectors::kKeyUnscannedFileEvent`.
pub const KEY_UNSCANNED_FILE_EVENT: &str = "unscannedFileEvent";
/// `enterprise_connectors::kKeyLoginEvent`.
pub const KEY_LOGIN_EVENT: &str = "loginEvent";
/// `enterprise_connectors::kKeyPasswordBreachEvent`.
pub const KEY_PASSWORD_BREACH_EVENT: &str = "passwordBreachEvent";
/// `enterprise_connectors::kKeySaasUsageEvent`.
pub const KEY_SAAS_USAGE_EVENT: &str = "saasUsageEvent";
/// `enterprise_connectors::kKeyBrowserLaunchEvent`.
pub const KEY_BROWSER_LAUNCH_EVENT: &str = "browserLaunchEvent";
/// `enterprise_connectors::kKeyPolicyValidationReportEvent`.
pub const KEY_POLICY_VALIDATION_REPORT_EVENT: &str = "policyValidationReportEvent";
/// `enterprise_connectors::kKeyExtensionAppInstallEvent`.
pub const KEY_EXTENSION_APP_INSTALL_EVENT: &str = "extensionAppInstallEvent";
/// `enterprise_connectors::kKeyReportingRecordEvent`.
pub const KEY_REPORTING_RECORD_EVENT: &str = "reportingRecordEvent";
/// `enterprise_connectors::kKeyContentTransferEvent`.
pub const KEY_CONTENT_TRANSFER_EVENT: &str = "contentTransferEvent";
/// `enterprise_connectors::kKeyUrlNavigationEvent`.
pub const KEY_URL_NAVIGATION_EVENT: &str = "urlNavigationEvent";
/// `enterprise_connectors::kKeySuspiciousUrlEvent`.
pub const KEY_SUSPICIOUS_URL_EVENT: &str = "suspiciousUrlEvent";
/// `enterprise_connectors::kKeyBrowserHistogramEvent`.
pub const KEY_BROWSER_HISTOGRAM_EVENT: &str = "browserHistogramEvent";
/// `enterprise_connectors::kEnterpriseWarnedSeenThreatType`.
pub const ENTERPRISE_WARNED_SEEN_THREAT_TYPE: &str = "ENTERPRISE_WARNED_SEEN";
/// `enterprise_connectors::kEnterpriseWarnedBypassTheatType`.
pub const ENTERPRISE_WARNED_BYPASS_THEAT_TYPE: &str = "ENTERPRISE_WARNED_BYPASS";
/// `enterprise_connectors::kEnterpriseBlockedSeenThreatType`.
pub const ENTERPRISE_BLOCKED_SEEN_THREAT_TYPE: &str = "ENTERPRISE_BLOCKED_SEEN";
/// `enterprise_connectors::kUnspecifiedDangerousDownloadThreatType`.
pub const UNSPECIFIED_DANGEROUS_DOWNLOAD_THREAT_TYPE: &str =
    "DANGEROUS_DOWNLOAD_THREAT_TYPE_UNSPECIFIED";
/// `enterprise_connectors::kDangerousDownloadThreatType`.
pub const DANGEROUS_DOWNLOAD_THREAT_TYPE: &str = "DANGEROUS";
/// `enterprise_connectors::kDangerousHostDownloadThreatType`.
pub const DANGEROUS_HOST_DOWNLOAD_THREAT_TYPE: &str = "DANGEROUS_HOST";
/// `enterprise_connectors::kPotentiallyUnwantedDownloadThreatType`.
pub const POTENTIALLY_UNWANTED_DOWNLOAD_THREAT_TYPE: &str = "POTENTIALLY_UNWANTED";
/// `enterprise_connectors::kUnknownDownloadThreatType`.
pub const UNKNOWN_DOWNLOAD_THREAT_TYPE: &str = "UNKNOWN";
/// `enterprise_connectors::kUncommonDownloadThreatType`.
pub const UNCOMMON_DOWNLOAD_THREAT_TYPE: &str = "UNCOMMON";
/// `enterprise_connectors::kDangerousFileTypeDownloadThreatType`.
pub const DANGEROUS_FILE_TYPE_DOWNLOAD_THREAT_TYPE: &str = "DANGEROUS_FILE_TYPE";
/// `enterprise_connectors::kDangerousUrlDownloadThreatType`.
pub const DANGEROUS_URL_DOWNLOAD_THREAT_TYPE: &str = "DANGEROUS_URL";
/// `enterprise_connectors::kDangerousAccountCompromiseDownloadThreatType`.
pub const DANGEROUS_ACCOUNT_COMPROMISE_DOWNLOAD_THREAT_TYPE: &str = "DANGEROUS_ACCOUNT_COMPROMISE";
/// `enterprise_connectors::kFilePasswordProtectedUnscannedReason`.
pub const FILE_PASSWORD_PROTECTED_UNSCANNED_REASON: &str = "FILE_PASSWORD_PROTECTED";
/// `enterprise_connectors::kFileTooLargeUnscannedReason`.
pub const FILE_TOO_LARGE_UNSCANNED_REASON: &str = "FILE_TOO_LARGE";
/// `enterprise_connectors::kDlpScanFailedUnscannedReason`.
pub const DLP_SCAN_FAILED_UNSCANNED_REASON: &str = "DLP_SCAN_FAILED";
/// `enterprise_connectors::kMalwareScanFailedUnscannedReason`.
pub const MALWARE_SCAN_FAILED_UNSCANNED_REASON: &str = "MALWARE_SCAN_FAILED";
/// `enterprise_connectors::kDlpScanUnsupportedFileTypeUnscannedReason`.
pub const DLP_SCAN_UNSUPPORTED_FILE_TYPE_UNSCANNED_REASON: &str = "DLP_SCAN_UNSUPPORTED_FILE_TYPE";
/// `enterprise_connectors::kMalwareScanUnsupportedFileTypeUnscannedReason`.
pub const MALWARE_SCAN_UNSUPPORTED_FILE_TYPE_UNSCANNED_REASON: &str =
    "MALWARE_SCAN_UNSUPPORTED_FILE_TYPE";
/// `enterprise_connectors::kServiceUnavailableUnscannedReason`.
pub const SERVICE_UNAVAILABLE_UNSCANNED_REASON: &str = "SERVICE_UNAVAILABLE";
/// `enterprise_connectors::kTooManyRequestsUnscannedReason`.
pub const TOO_MANY_REQUESTS_UNSCANNED_REASON: &str = "TOO_MANY_REQUESTS";
/// `enterprise_connectors::kTimeoutUnscannedReason`.
pub const TIMEOUT_UNSCANNED_REASON: &str = "TIMEOUT";
/// `enterprise_connectors::kUserCancelledUnscannedReason`.
pub const USER_CANCELLED_UNSCANNED_REASON: &str = "USER_CANCELLED";
/// `enterprise_connectors::kContentTransferMethodUnknown`.
pub const CONTENT_TRANSFER_METHOD_UNKNOWN: &str = "CONTENT_TRANSFER_METHOD_UNKNOWN";
/// `enterprise_connectors::kContentTransferMethodFilePicker`.
pub const CONTENT_TRANSFER_METHOD_FILE_PICKER: &str = "CONTENT_TRANSFER_METHOD_FILE_PICKER";
/// `enterprise_connectors::kContentTransferMethodDragAndDrop`.
pub const CONTENT_TRANSFER_METHOD_DRAG_AND_DROP: &str = "CONTENT_TRANSFER_METHOD_DRAG_AND_DROP";
/// `enterprise_connectors::kContentTransferMethodFilePaste`.
pub const CONTENT_TRANSFER_METHOD_FILE_PASTE: &str = "CONTENT_TRANSFER_METHOD_FILE_PASTE";
/// `enterprise_connectors::kContentTransferMethodClipboardCopy`.
pub const CONTENT_TRANSFER_METHOD_CLIPBOARD_COPY: &str = "CONTENT_TRANSFER_METHOD_CLIPBOARD_COPY";
/// `enterprise_connectors::kAllUploadSizeUmaMetricName`.
pub const ALL_UPLOAD_SIZE_UMA_METRIC_NAME: &str = "Enterprise.ReportingEvent.All.UploadSize";
/// `enterprise_connectors::kPasswordReuseUmaMetricName`.
pub const PASSWORD_REUSE_UMA_METRIC_NAME: &str = "Enterprise.ReportingEvent.PasswordReuse.";
/// `enterprise_connectors::kPasswordChangedUmaMetricName`.
pub const PASSWORD_CHANGED_UMA_METRIC_NAME: &str = "Enterprise.ReportingEvent.PasswordChanged.";
/// `enterprise_connectors::kDangerousDownloadUmaMetricName`.
pub const DANGEROUS_DOWNLOAD_UMA_METRIC_NAME: &str = "Enterprise.ReportingEvent.DangerousDownload.";
/// `enterprise_connectors::kInterstitialUmaMetricName`.
pub const INTERSTITIAL_UMA_METRIC_NAME: &str = "Enterprise.ReportingEvent.Interstitial.";
/// `enterprise_connectors::kSensitiveDataUmaMetricName`.
pub const SENSITIVE_DATA_UMA_METRIC_NAME: &str = "Enterprise.ReportingEvent.SensitiveData.";
/// `enterprise_connectors::kUnscannedFileUmaMetricName`.
pub const UNSCANNED_FILE_UMA_METRIC_NAME: &str = "Enterprise.ReportingEvent.UnscannedFile.";
/// `enterprise_connectors::kLoginUmaMetricName`.
pub const LOGIN_UMA_METRIC_NAME: &str = "Enterprise.ReportingEvent.Login.";
/// `enterprise_connectors::kPasswordBreachUmaMetricName`.
pub const PASSWORD_BREACH_UMA_METRIC_NAME: &str = "Enterprise.ReportingEvent.PasswordBreach.";
/// `enterprise_connectors::kUrlFilteringInterstitialUmaMetricName`.
pub const URL_FILTERING_INTERSTITIAL_UMA_METRIC_NAME: &str =
    "Enterprise.ReportingEvent.UrlFilteringInterstitial.";
/// `enterprise_connectors::kExtensionInstallUmaMetricName`.
pub const EXTENSION_INSTALL_UMA_METRIC_NAME: &str =
    "Enterprise.ReportingEvent.BrowserExtensionInstallEvent.";
/// `enterprise_connectors::kBrowserCrashUmaMetricName`.
pub const BROWSER_CRASH_UMA_METRIC_NAME: &str = "Enterprise.ReportingEvent.BrowserCrash.";
/// `enterprise_connectors::kExtensionTelemetryUmaMetricName`.
pub const EXTENSION_TELEMETRY_UMA_METRIC_NAME: &str =
    "Enterprise.ReportingEvent.ExtensionTelemetry.";
/// `enterprise_connectors::kSaasUsageUmaMetricName`.
pub const SAAS_USAGE_UMA_METRIC_NAME: &str = "Enterprise.ReportingEvent.SaasUsage.";
/// `enterprise_connectors::kBrowserLaunchUmaMetricName`.
pub const BROWSER_LAUNCH_UMA_METRIC_NAME: &str = "Enterprise.ReportingEvent.BrowserLaunch.";
/// `enterprise_connectors::kBrowserHistogramUmaMetricName`.
pub const BROWSER_HISTOGRAM_UMA_METRIC_NAME: &str = "Enterprise.ReportingEvent.BrowserHistogram.";
/// `enterprise_connectors::kUnknownUmaMetricName`.
pub const UNKNOWN_UMA_METRIC_NAME: &str = "Enterprise.ReportingEvent.Unknown.";
/// `enterprise_connectors::kEnterpriseRealTimeUrlCheckMode`.
pub const ENTERPRISE_REAL_TIME_URL_CHECK_MODE: &str =
    "safebrowsing.enterprise_real_time_url_check_mode";
/// `enterprise_connectors::kEnterpriseRealTimeUrlCheckScope`.
pub const ENTERPRISE_REAL_TIME_URL_CHECK_SCOPE: &str =
    "safebrowsing.enterprise_real_time_url_check_scope";

/// `enterprise_connectors::EnterpriseRealTimeUrlCheckMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum EnterpriseRealTimeUrlCheckMode {
    RealTimeCheckDisabled = 0,
    RealTimeCheckForMainframeEnabled = 1,
}

/// `enterprise_connectors::kAllReportingEnabledEvents`.
pub const ALL_REPORTING_ENABLED_EVENTS: [&str; 9] = [
    KEY_PASSWORD_REUSE_EVENT,
    KEY_PASSWORD_CHANGED_EVENT,
    KEY_DANGEROUS_DOWNLOAD_EVENT,
    KEY_INTERSTITIAL_EVENT,
    KEY_SENSITIVE_DATA_EVENT,
    KEY_UNSCANNED_FILE_EVENT,
    KEY_URL_FILTERING_INTERSTITIAL_EVENT,
    EXTENSION_INSTALL_EVENT,
    BROWSER_CRASH_EVENT,
];

/// `enterprise_connectors::kAllReportingOptInEvents`.
pub const ALL_REPORTING_OPT_IN_EVENTS: [&str; 3] = [
    KEY_LOGIN_EVENT,
    KEY_PASSWORD_BREACH_EVENT,
    EXTENSION_TELEMETRY_EVENT,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reporting_enabled_events_are_in_order() {
        assert_eq!(ALL_REPORTING_ENABLED_EVENTS.len(), 9);
        assert_eq!(ALL_REPORTING_ENABLED_EVENTS[0], "passwordReuseEvent");
        assert_eq!(ALL_REPORTING_ENABLED_EVENTS[8], "browserCrashEvent");
        assert_eq!(
            ALL_REPORTING_ENABLED_EVENTS[6],
            "urlFilteringInterstitialEvent"
        );
    }

    #[test]
    fn reporting_opt_in_events_are_in_order() {
        assert_eq!(ALL_REPORTING_OPT_IN_EVENTS.len(), 3);
        assert_eq!(ALL_REPORTING_OPT_IN_EVENTS[0], "loginEvent");
        assert_eq!(ALL_REPORTING_OPT_IN_EVENTS[1], "passwordBreachEvent");
        assert_eq!(ALL_REPORTING_OPT_IN_EVENTS[2], "extensionTelemetryEvent");
    }

    #[test]
    fn threat_and_unscanned_values_match_the_header() {
        assert_eq!(ENTERPRISE_WARNED_SEEN_THREAT_TYPE, "ENTERPRISE_WARNED_SEEN");
        assert_eq!(TIMEOUT_UNSCANNED_REASON, "TIMEOUT");
        assert_eq!(
            CONTENT_TRANSFER_METHOD_CLIPBOARD_COPY,
            "CONTENT_TRANSFER_METHOD_CLIPBOARD_COPY"
        );
        assert_eq!(
            ENTERPRISE_REAL_TIME_URL_CHECK_SCOPE,
            "safebrowsing.enterprise_real_time_url_check_scope"
        );
        assert_eq!(
            EnterpriseRealTimeUrlCheckMode::RealTimeCheckForMainframeEnabled as i32,
            1
        );
    }
}
