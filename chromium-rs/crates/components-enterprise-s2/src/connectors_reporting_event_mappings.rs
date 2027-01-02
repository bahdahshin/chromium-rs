// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/enterprise/connectors/core/reporting_event_mappings.{h,cc}`.
//!
//! The C++ `EventCase` is the case of the `oneof` of
//! `chrome::cros::reporting::proto::Event`. That proto is not in
//! `chromium-proto` under this name, so the cases are a local enum with the
//! C++ names. Its `NotSet` case is the one that has no field.

use components_enterprise_s1::reporting_constants::*;

/// `EventCase`: the case of the event `oneof`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EventCase {
    /// The proto field is not set.
    NotSet,
    PasswordReuseEvent,
    PasswordChangedEvent,
    DangerousDownloadEvent,
    InterstitialEvent,
    SensitiveDataEvent,
    UnscannedFileEvent,
    LoginEvent,
    PasswordBreachEvent,
    UrlFilteringInterstitialEvent,
    BrowserExtensionInstallEvent,
    BrowserCrashEvent,
    ExtensionTelemetryEvent,
    SaasUsageReportEvent,
    BrowserLaunchEvent,
    BrowserHistogramEvent,
    PolicyValidationReportEvent,
    ExtensionAppInstallEvent,
    ReportingRecordEvent,
    ContentTransferEvent,
    UrlNavigationEvent,
    SuspiciousUrlEvent,
}

/// `GetPayloadSizeUmaMetricName`: the histogram name of the upload size of an
/// event. An event without a mapping uses the unknown name.
pub fn get_payload_size_uma_metric_name(event_case: EventCase) -> String {
    let metric_name = match event_case {
        EventCase::PasswordReuseEvent => PASSWORD_REUSE_UMA_METRIC_NAME,
        EventCase::PasswordChangedEvent => PASSWORD_CHANGED_UMA_METRIC_NAME,
        EventCase::DangerousDownloadEvent => DANGEROUS_DOWNLOAD_UMA_METRIC_NAME,
        EventCase::InterstitialEvent => INTERSTITIAL_UMA_METRIC_NAME,
        EventCase::SensitiveDataEvent => SENSITIVE_DATA_UMA_METRIC_NAME,
        EventCase::UnscannedFileEvent => UNSCANNED_FILE_UMA_METRIC_NAME,
        EventCase::LoginEvent => LOGIN_UMA_METRIC_NAME,
        EventCase::PasswordBreachEvent => PASSWORD_BREACH_UMA_METRIC_NAME,
        EventCase::UrlFilteringInterstitialEvent => URL_FILTERING_INTERSTITIAL_UMA_METRIC_NAME,
        EventCase::BrowserExtensionInstallEvent => EXTENSION_INSTALL_UMA_METRIC_NAME,
        EventCase::BrowserCrashEvent => BROWSER_CRASH_UMA_METRIC_NAME,
        EventCase::ExtensionTelemetryEvent => EXTENSION_TELEMETRY_UMA_METRIC_NAME,
        EventCase::SaasUsageReportEvent => SAAS_USAGE_UMA_METRIC_NAME,
        EventCase::BrowserLaunchEvent => BROWSER_LAUNCH_UMA_METRIC_NAME,
        EventCase::BrowserHistogramEvent => BROWSER_HISTOGRAM_UMA_METRIC_NAME,
        _ => UNKNOWN_UMA_METRIC_NAME,
    };
    format!("{metric_name}UploadSize")
}

/// `GetEventName`: the name of the event, or `"UNKNOWN"` for an event without one.
pub fn get_event_name(event_case: EventCase) -> &'static str {
    match event_case {
        EventCase::PasswordReuseEvent => KEY_PASSWORD_REUSE_EVENT,
        EventCase::PasswordChangedEvent => KEY_PASSWORD_CHANGED_EVENT,
        EventCase::DangerousDownloadEvent => KEY_DANGEROUS_DOWNLOAD_EVENT,
        EventCase::InterstitialEvent => KEY_INTERSTITIAL_EVENT,
        EventCase::SensitiveDataEvent => KEY_SENSITIVE_DATA_EVENT,
        EventCase::UnscannedFileEvent => KEY_UNSCANNED_FILE_EVENT,
        EventCase::LoginEvent => KEY_LOGIN_EVENT,
        EventCase::PasswordBreachEvent => KEY_PASSWORD_BREACH_EVENT,
        EventCase::UrlFilteringInterstitialEvent => KEY_URL_FILTERING_INTERSTITIAL_EVENT,
        EventCase::BrowserExtensionInstallEvent => EXTENSION_INSTALL_EVENT,
        EventCase::BrowserCrashEvent => BROWSER_CRASH_EVENT,
        EventCase::ExtensionTelemetryEvent => EXTENSION_TELEMETRY_EVENT,
        EventCase::SaasUsageReportEvent => KEY_SAAS_USAGE_EVENT,
        EventCase::BrowserLaunchEvent => KEY_BROWSER_LAUNCH_EVENT,
        EventCase::BrowserHistogramEvent => KEY_BROWSER_HISTOGRAM_EVENT,
        EventCase::PolicyValidationReportEvent => KEY_POLICY_VALIDATION_REPORT_EVENT,
        EventCase::ExtensionAppInstallEvent => KEY_EXTENSION_APP_INSTALL_EVENT,
        EventCase::ReportingRecordEvent => KEY_REPORTING_RECORD_EVENT,
        EventCase::ContentTransferEvent => KEY_CONTENT_TRANSFER_EVENT,
        EventCase::UrlNavigationEvent => KEY_URL_NAVIGATION_EVENT,
        EventCase::SuspiciousUrlEvent => KEY_SUSPICIOUS_URL_EVENT,
        _ => "UNKNOWN",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_size_names() {
        assert_eq!(
            "Enterprise.ReportingEvent.PasswordReuse.UploadSize",
            get_payload_size_uma_metric_name(EventCase::PasswordReuseEvent)
        );
        assert_eq!(
            "Enterprise.ReportingEvent.Unknown.UploadSize",
            get_payload_size_uma_metric_name(EventCase::NotSet)
        );
        assert_eq!(
            "Enterprise.ReportingEvent.Unknown.UploadSize",
            get_payload_size_uma_metric_name(EventCase::SuspiciousUrlEvent)
        );
    }

    #[test]
    fn event_names() {
        assert_eq!(
            "passwordReuseEvent",
            get_event_name(EventCase::PasswordReuseEvent)
        );
        assert_eq!(
            "browserExtensionInstallEvent",
            get_event_name(EventCase::BrowserExtensionInstallEvent)
        );
        assert_eq!(
            "suspiciousUrlEvent",
            get_event_name(EventCase::SuspiciousUrlEvent)
        );
        assert_eq!("UNKNOWN", get_event_name(EventCase::NotSet));
    }
}
