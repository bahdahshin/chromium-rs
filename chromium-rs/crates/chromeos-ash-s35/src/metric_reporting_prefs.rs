// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/metrics_reporting/metric_reporting_prefs.h`
//! and `metric_reporting_prefs.cc`.
//!
//! The preference names, the registration of the profile preferences, and the
//! check of a URL against the allowlist of a policy.

use chromeos_ash_s7::reporting_settings::ReportingSettings;
use chromium_base::time::TimeDelta;
use components_content_settings_s1::content_settings_pattern::ContentSettingsPattern;
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s2::pref_registry_syncable::PrefRegistrySyncable;
use url_s2::gurl::GURL;

/// `reporting::kReportWebsiteActivityAllowlist`.
pub const REPORT_WEBSITE_ACTIVITY_ALLOWLIST: &str = "reporting.report_website_activity_allowlist";
/// `reporting::kReportWebsiteTelemetryAllowlist`.
pub const REPORT_WEBSITE_TELEMETRY_ALLOWLIST: &str = "reporting.report_website_telemetry_allowlist";
/// `reporting::kReportWebsiteTelemetry`.
pub const REPORT_WEBSITE_TELEMETRY: &str = "reporting.report_website_telemetry";
/// `reporting::kReportWebsiteTelemetryCollectionRateMs`.
pub const REPORT_WEBSITE_TELEMETRY_COLLECTION_RATE_MS: &str =
    "reporting.report_website_telemetry_collection_rate_ms";
/// `reporting::kWebsiteUsage`.
pub const WEBSITE_USAGE: &str = "reporting.website_usage";
/// `reporting::kWebsiteTelemetryUsageType`.
pub const WEBSITE_TELEMETRY_USAGE_TYPE: &str = "usage";

/// `reporting::metrics::kDefaultWebsiteTelemetryCollectionRate`, which is 15
/// minutes.
const DEFAULT_WEBSITE_TELEMETRY_COLLECTION_RATE: TimeDelta = TimeDelta::from_minutes(15);

/// `RegisterProfilePrefs`: registers the preferences of website metrics in
/// the profile registry.
pub fn register_profile_prefs(registry: &PrefRegistrySyncable) {
    registry.register_list_pref(REPORT_WEBSITE_ACTIVITY_ALLOWLIST, NO_REGISTRATION_FLAGS);
    registry.register_list_pref(REPORT_WEBSITE_TELEMETRY_ALLOWLIST, NO_REGISTRATION_FLAGS);
    registry.register_list_pref(REPORT_WEBSITE_TELEMETRY, NO_REGISTRATION_FLAGS);
    registry.register_integer_pref(
        REPORT_WEBSITE_TELEMETRY_COLLECTION_RATE_MS,
        DEFAULT_WEBSITE_TELEMETRY_COLLECTION_RATE.in_millis() as i32,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_dictionary_pref(WEBSITE_USAGE, NO_REGISTRATION_FLAGS);
}

/// `IsWebsiteUrlAllowlisted`: whether `url` matches one of the patterns in the
/// list of the policy `policy_setting`.
///
/// Only `http` and `https` URLs can match. When the policy is not set, or is
/// not a list, nothing matches.
pub fn is_website_url_allowlisted(
    url: &GURL,
    reporting_settings: &dyn ReportingSettings,
    policy_setting: &str,
) -> bool {
    if !url.scheme_is_http_or_https() {
        // Unsupported/invalid URL scheme.
        return false;
    }
    let mut allowlisted_urls = None;
    if !reporting_settings.get_list(policy_setting, &mut allowlisted_urls) {
        // Policy likely unset. Disallow website metrics reporting regardless.
        return false;
    }
    let Some(allowlisted_urls) = allowlisted_urls else {
        return false;
    };
    allowlisted_urls.iter().any(|value| {
        // The C++ `GetString()` is a string here. A value that is not a string
        // is read as the empty pattern.
        let spec = value.as_str().unwrap_or("");
        ContentSettingsPattern::from_string(spec).matches(url)
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use chromium_base::observers::{CallbackList, Subscription};
    use chromium_base::value::{List, Value};
    use url_parse_s1::gurl;

    use super::*;

    const TEST_POLICY_NAME: &str = "TestPolicy";

    /// `reporting::test::FakeReportingSettings` with list values. Lists are set
    /// before the fake is used, so `get_list` can return a reference to them.
    #[derive(Default)]
    struct FakeReportingSettings {
        lists: BTreeMap<String, List>,
    }

    impl FakeReportingSettings {
        fn set_list(&mut self, path: &str, list: List) {
            self.lists.insert(path.to_owned(), list);
        }
    }

    impl ReportingSettings for FakeReportingSettings {
        fn add_settings_observer(&self, _path: &str, _callback: Box<dyn Fn()>) -> Subscription {
            CallbackList::<()>::default().add(|_| {})
        }

        fn prepare_trusted_values(&self, _callback: Box<dyn FnOnce()>) -> bool {
            true
        }

        fn get_boolean(&self, _path: &str, _out_value: &mut bool) -> bool {
            false
        }

        fn get_integer(&self, _path: &str, _out_value: &mut i32) -> bool {
            false
        }

        fn get_list<'a>(&'a self, path: &str, out_value: &mut Option<&'a List>) -> bool {
            match self.lists.get(path) {
                Some(list) => {
                    *out_value = Some(list);
                    true
                }
                None => false,
            }
        }

        fn get_reporting_enabled(&self, _path: &str, _out_value: &mut bool) -> bool {
            false
        }
    }

    #[test]
    fn disallow_website_metrics_reporting_for_unsupported_urls() {
        const UNSUPPORTED_URL: &str = "chrome://policy";
        let mut reporting_settings = FakeReportingSettings::default();
        reporting_settings.set_list(TEST_POLICY_NAME, vec![Value::from(UNSUPPORTED_URL)]);

        assert!(!is_website_url_allowlisted(
            &gurl(UNSUPPORTED_URL),
            &reporting_settings,
            TEST_POLICY_NAME
        ));
    }

    #[test]
    fn disallow_website_metrics_reporting_if_policy_unset() {
        const URL: &str = "https://a.example.org";
        let reporting_settings = FakeReportingSettings::default();
        assert!(!is_website_url_allowlisted(
            &gurl(URL),
            &reporting_settings,
            TEST_POLICY_NAME
        ));
    }

    #[test]
    fn allow_website_metrics_reporting_with_wildcard_value() {
        const URL: &str = "https://a.example.org";
        let mut reporting_settings = FakeReportingSettings::default();
        let wildcard = ContentSettingsPattern::wildcard().to_string();
        reporting_settings.set_list(TEST_POLICY_NAME, vec![Value::from(wildcard)]);

        assert!(is_website_url_allowlisted(
            &gurl(URL),
            &reporting_settings,
            TEST_POLICY_NAME
        ));
    }

    #[test]
    fn allow_website_metrics_reporting_with_valid_match() {
        const VALID_URL_PATTERN: &str = "https://[*.]example.org";
        const URL: &str = "https://a.example.org/some/path";
        let mut reporting_settings = FakeReportingSettings::default();
        reporting_settings.set_list(TEST_POLICY_NAME, vec![Value::from(VALID_URL_PATTERN)]);

        assert!(is_website_url_allowlisted(
            &gurl(URL),
            &reporting_settings,
            TEST_POLICY_NAME
        ));
    }

    #[test]
    fn disallow_website_metrics_reporting_if_no_match() {
        const URL: &str = "https://a.example.org";
        const OTHER_URL: &str = "https://www.google.com";
        let mut reporting_settings = FakeReportingSettings::default();
        reporting_settings.set_list(TEST_POLICY_NAME, vec![Value::from(URL)]);

        assert!(!is_website_url_allowlisted(
            &gurl(OTHER_URL),
            &reporting_settings,
            TEST_POLICY_NAME
        ));
    }

    #[test]
    fn allow_website_metrics_reporting_multiple_patterns() {
        const URL: &str = "https://a.example.org/some/path";
        const MATCHING_URL_PATTERN: &str = "https://[*.]example.org";
        const INVALID_URL_PATTERN: &str = "https://:";
        let mut reporting_settings = FakeReportingSettings::default();
        reporting_settings.set_list(
            TEST_POLICY_NAME,
            vec![
                Value::from(INVALID_URL_PATTERN),
                Value::from(MATCHING_URL_PATTERN),
            ],
        );

        assert!(is_website_url_allowlisted(
            &gurl(URL),
            &reporting_settings,
            TEST_POLICY_NAME
        ));
    }

    #[test]
    fn disallow_website_metrics_reporting_multiple_patterns() {
        const URL: &str = "https://a.example.org";
        const URL_PATTERN: &str = "https://www.google.com";
        const INVALID_URL_PATTERN: &str = "https://:";
        let mut reporting_settings = FakeReportingSettings::default();
        reporting_settings.set_list(
            TEST_POLICY_NAME,
            vec![Value::from(INVALID_URL_PATTERN), Value::from(URL_PATTERN)],
        );

        assert!(!is_website_url_allowlisted(
            &gurl(URL),
            &reporting_settings,
            TEST_POLICY_NAME
        ));
    }
}
