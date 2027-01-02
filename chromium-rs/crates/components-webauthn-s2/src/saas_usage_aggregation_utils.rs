// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/browser/reporting/saas_usage/saas_usage_aggregation_utils.{h,cc}`.
//!
//! The functions aggregate the SaaS usage of the domains that the user visits.
//! The data is kept in the pref `SAAS_USAGE_REPORT`, as a dictionary from the
//! domain to its entry. `base::Time::Now()` is passed in as `now`, so that the
//! caller chooses the clock.

use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};
use chromium_proto::components::enterprise::common::proto::synced::saas_usage_report_event::{
    SaasDomainMetrics, SaasUsageReportEvent,
};
use components_enterprise_s1::common_pref_names::SAAS_USAGE_REPORT;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;
use components_prefs_s2::value_conv::{time_to_value, value_to_time};
use net_cert_s4::ssl_cipher_suite_names::ssl_version_to_string;
use net_http_s4::ssl_connection_status_flags::SSLVersion;

/// The string of an encrypted connection without a known version.
const UNENCRYPTED: &str = "Unencrypted";
/// The string of a version that is not known.
const UNKNOWN: &str = "Unknown";
/// The number of navigations of a domain.
const NAVIGATION_COUNT: &str = "navigation_count";
/// The encryption protocols that a domain was seen with, as a list of strings.
const ENCRYPTION_PROTOCOLS: &str = "encryption_protocols";
/// The time of the first navigation of a domain.
const FIRST_SEEN_TIME: &str = "first_seen_time";
/// The time of the last navigation of a domain.
const LAST_SEEN_TIME: &str = "last_seen_time";

/// Returns the string of an SSL or TLS version for the SaaS usage report, such
/// as "TLS 1.3", "TLS 1.2", "Unknown" or "Unencrypted".
///
/// # Panics
///
/// Panics if a known version has no name. Every version of [`SSLVersion`] has
/// one, so this does not happen.
pub fn get_encryption_protocol_string(ssl_version: Option<SSLVersion>) -> &'static str {
    let Some(version) = ssl_version else {
        return UNENCRYPTED;
    };
    if version == SSLVersion::Unknown {
        return UNKNOWN;
    }
    match ssl_version_to_string(version as i32) {
        Some(protocol) => protocol,
        None => panic!("no name for the SSL version {version:?}"),
    }
}

/// The milliseconds of `time` since the Unix epoch.
fn in_milliseconds_since_unix_epoch(time: Time) -> i64 {
    (time - Time::UNIX_EPOCH).in_millis()
}

/// A new entry of a domain that has no navigation yet, first seen at `now`.
fn new_entry(now: Value) -> Dict {
    let mut entry = Dict::new();
    entry.insert(NAVIGATION_COUNT.to_string(), Value::Int(0));
    entry.insert(ENCRYPTION_PROTOCOLS.to_string(), Value::List(Vec::new()));
    entry.insert(FIRST_SEEN_TIME.to_string(), now.clone());
    entry.insert(LAST_SEEN_TIME.to_string(), now);
    entry
}

/// Records a navigation of `domain` over `encryption_protocol`, at `now`. An
/// empty protocol counts the navigation without adding a protocol.
///
/// An entry whose protocol list is missing or is not a list keeps its stored
/// value, and the protocol is not added to it. The navigation count is still
/// increased.
pub fn record_navigation(
    pref_service: &PrefService,
    domain: &str,
    encryption_protocol: &str,
    now: Time,
) {
    ScopedDictPrefUpdate::new(pref_service, SAAS_USAGE_REPORT).get(|report| {
        let now = time_to_value(now);
        // A value that is not a dictionary is replaced by a new entry.
        let mut entry = match report.remove(domain) {
            Some(Value::Dict(entry)) => entry,
            _ => new_entry(now.clone()),
        };
        // Every navigation moves the end of the period to now.
        entry.insert(LAST_SEEN_TIME.to_string(), now);

        let count = entry
            .get(NAVIGATION_COUNT)
            .and_then(Value::as_int)
            .unwrap_or(0);
        entry.insert(
            NAVIGATION_COUNT.to_string(),
            Value::Int(count.saturating_add(1)),
        );

        if !encryption_protocol.is_empty() {
            if let Some(Value::List(protocols)) = entry.get_mut(ENCRYPTION_PROTOCOLS) {
                let value = Value::String(encryption_protocol.to_string());
                if !protocols.contains(&value) {
                    protocols.push(value);
                }
            }
        }
        report.insert(domain.to_string(), Value::Dict(entry));
    });
}

/// Whether a stored entry has the shape that the report needs. Entries that
/// fail the check are skipped.
fn is_valid_entry(value: &Value) -> bool {
    let Value::Dict(entry) = value else {
        return false;
    };
    if entry
        .get(NAVIGATION_COUNT)
        .and_then(Value::as_int)
        .is_none()
    {
        return false;
    }
    let Some(protocols) = entry.get(ENCRYPTION_PROTOCOLS).and_then(Value::as_list) else {
        return false;
    };
    if protocols.iter().any(|protocol| protocol.as_str().is_none()) {
        return false;
    }
    entry.get(FIRST_SEEN_TIME).and_then(value_to_time).is_some()
        && entry.get(LAST_SEEN_TIME).and_then(value_to_time).is_some()
}

/// Adds one `domain_metrics` to `report` for each valid entry of the pref.
/// Entries that are not valid are skipped.
pub fn populate_saas_usage_domain_metrics(
    pref_service: &PrefService,
    report: &mut SaasUsageReportEvent,
) {
    for (domain, entry) in pref_service.get_dict(SAAS_USAGE_REPORT) {
        if !is_valid_entry(&entry) {
            continue;
        }
        let Value::Dict(dict) = entry else {
            continue;
        };
        let visit_count = dict
            .get(NAVIGATION_COUNT)
            .and_then(Value::as_int)
            .unwrap_or(0);
        let start_time_millis = dict
            .get(FIRST_SEEN_TIME)
            .and_then(value_to_time)
            .map(in_milliseconds_since_unix_epoch)
            .unwrap_or(0);
        let end_time_millis = dict
            .get(LAST_SEEN_TIME)
            .and_then(value_to_time)
            .map(in_milliseconds_since_unix_epoch)
            .unwrap_or(0);
        let encryption_protocols = dict
            .get(ENCRYPTION_PROTOCOLS)
            .and_then(Value::as_list)
            .map(|protocols| {
                protocols
                    .iter()
                    .filter_map(|protocol| protocol.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        report.domain_metrics.push(SaasDomainMetrics {
            domain,
            // The count is stored as an int, and the report field is unsigned.
            visit_count: visit_count as u64,
            encryption_protocols,
            start_time_millis,
            end_time_millis,
            ..Default::default()
        });
    }
}

/// Removes the aggregated data of every domain.
pub fn clear_saas_usage_report(pref_service: &PrefService) {
    pref_service.clear_pref(SAAS_USAGE_REPORT);
}

#[cfg(test)]
mod tests {
    use chromium_base::time::{Clock, TestClock, TimeDelta};
    use chromium_base::value::{Dict, Value};
    use components_prefs_s1::pref_registry::{RegisteredPrefType, NO_REGISTRATION_FLAGS};
    use std::rc::Rc;

    use super::*;

    const NAVIGATION_COUNT_KEY: &str = "navigation_count";
    const ENCRYPTION_PROTOCOLS_KEY: &str = "encryption_protocols";
    const FIRST_SEEN_TIME_KEY: &str = "first_seen_time";
    const LAST_SEEN_TIME_KEY: &str = "last_seen_time";

    fn make_service() -> (Rc<PrefService>, TestClock) {
        let service = crate::test_prefs::make_prefs(|registry| {
            registry.register_preference(
                SAAS_USAGE_REPORT,
                Value::Dict(Dict::new()),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Other,
            );
        });
        (service, TestClock::default())
    }

    fn report_of(service: &PrefService) -> Dict {
        service.get_dict(SAAS_USAGE_REPORT)
    }

    fn entry_of<'a>(report: &'a Dict, domain: &str) -> &'a Dict {
        match report.get(domain) {
            Some(Value::Dict(entry)) => entry,
            _ => panic!("no entry for {domain}"),
        }
    }

    fn navigation_count(entry: &Dict) -> i32 {
        entry
            .get(NAVIGATION_COUNT_KEY)
            .and_then(Value::as_int)
            .unwrap_or(0)
    }

    fn protocols_of(entry: &Dict) -> Vec<String> {
        match entry.get(ENCRYPTION_PROTOCOLS_KEY) {
            Some(Value::List(protocols)) => protocols
                .iter()
                .filter_map(|protocol| protocol.as_str().map(str::to_string))
                .collect(),
            _ => panic!("no protocols"),
        }
    }

    /// A navigation in a test case: the domain and the protocol.
    struct Navigation {
        domain: &'static str,
        protocol: &'static str,
    }

    /// The state of a domain that the test case expects.
    struct ExpectedDomainState {
        navigation_count: i32,
        encryption_protocols: Vec<&'static str>,
    }

    struct TestCase {
        navigations: Vec<Navigation>,
        expected: Vec<(&'static str, ExpectedDomainState)>,
    }

    fn run_case(case: &TestCase) {
        let (service, clock) = make_service();
        for navigation in &case.navigations {
            record_navigation(
                &service,
                navigation.domain,
                navigation.protocol,
                clock.now(),
            );
        }
        let report = report_of(&service);
        assert_eq!(case.expected.len(), report.len());
        for (domain, expected) in &case.expected {
            let entry = entry_of(&report, domain);
            assert_eq!(
                expected.navigation_count,
                navigation_count(entry),
                "{domain}"
            );
            let protocols = protocols_of(entry);
            assert_eq!(
                expected.encryption_protocols.len(),
                protocols.len(),
                "{domain}"
            );
            for protocol in &expected.encryption_protocols {
                assert!(
                    protocols.iter().any(|p| p == protocol),
                    "protocol {protocol} missing for {domain}"
                );
            }
        }
    }

    fn nav(domain: &'static str, protocol: &'static str) -> Navigation {
        Navigation { domain, protocol }
    }

    fn expect(
        domain: &'static str,
        navigation_count: i32,
        encryption_protocols: Vec<&'static str>,
    ) -> (&'static str, ExpectedDomainState) {
        (
            domain,
            ExpectedDomainState {
                navigation_count,
                encryption_protocols,
            },
        )
    }

    #[test]
    fn record_navigation_new_domain() {
        run_case(&TestCase {
            navigations: vec![nav("example.com", "TLS 1.3")],
            expected: vec![expect("example.com", 1, vec!["TLS 1.3"])],
        });
    }

    #[test]
    fn record_navigation_existing_domain() {
        run_case(&TestCase {
            navigations: vec![nav("example.com", "TLS 1.3"), nav("example.com", "TLS 1.3")],
            expected: vec![expect("example.com", 2, vec!["TLS 1.3"])],
        });
    }

    #[test]
    fn record_navigation_new_protocol() {
        run_case(&TestCase {
            navigations: vec![nav("example.com", "TLS 1.2"), nav("example.com", "TLS 1.3")],
            expected: vec![expect("example.com", 2, vec!["TLS 1.2", "TLS 1.3"])],
        });
    }

    #[test]
    fn record_navigation_existing_protocol() {
        run_case(&TestCase {
            navigations: vec![
                nav("example.com", "TLS 1.2"),
                nav("example.com", "TLS 1.3"),
                nav("example.com", "TLS 1.3"),
            ],
            expected: vec![expect("example.com", 3, vec!["TLS 1.2", "TLS 1.3"])],
        });
    }

    #[test]
    fn record_navigation_empty_protocol() {
        run_case(&TestCase {
            navigations: vec![nav("example.com", "")],
            expected: vec![expect("example.com", 1, vec![])],
        });
    }

    #[test]
    fn record_navigation_multiple_domains() {
        run_case(&TestCase {
            navigations: vec![nav("example.com", "TLS 1.3"), nav("google.com", "QUIC")],
            expected: vec![
                expect("example.com", 1, vec!["TLS 1.3"]),
                expect("google.com", 1, vec!["QUIC"]),
            ],
        });
    }

    #[test]
    fn first_and_last_seen_time() {
        let (service, clock) = make_service();
        let domain = "example.com";
        let first_seen_time = clock.now();

        // First navigation: the start and the end time are the same.
        record_navigation(&service, domain, "TLS 1.3", clock.now());
        let report = report_of(&service);
        let entry = entry_of(&report, domain);
        assert_eq!(
            entry.get(FIRST_SEEN_TIME_KEY).and_then(value_to_time),
            Some(first_seen_time)
        );
        assert_eq!(
            entry.get(LAST_SEEN_TIME_KEY).and_then(value_to_time),
            Some(first_seen_time)
        );

        // Advance time and record another navigation. The start time stays, and
        // the end time moves.
        clock.advance(TimeDelta::from_secs(10));
        let last_seen_time = clock.now();
        record_navigation(&service, domain, "TLS 1.3", clock.now());
        let report = report_of(&service);
        let entry = entry_of(&report, domain);
        assert_eq!(
            entry.get(FIRST_SEEN_TIME_KEY).and_then(value_to_time),
            Some(first_seen_time)
        );
        assert_eq!(
            entry.get(LAST_SEEN_TIME_KEY).and_then(value_to_time),
            Some(last_seen_time)
        );
    }

    #[test]
    fn populate_saas_usage_domain_metrics_report() {
        let (service, clock) = make_service();

        // Record some navigations.
        let example_start_time = clock.now();
        record_navigation(&service, "example.com", "TLS 1.3", clock.now());
        clock.advance(TimeDelta::from_secs(5));
        let example_end_time = clock.now();
        record_navigation(&service, "example.com", "TLS 1.2", clock.now());
        clock.advance(TimeDelta::from_secs(10));
        let google_start_time = clock.now();
        record_navigation(&service, "google.com", "QUIC", clock.now());
        clock.advance(TimeDelta::from_secs(13));
        let google_end_time = clock.now();
        record_navigation(&service, "google.com", "QUIC", clock.now());

        // Create the report.
        let mut report = SaasUsageReportEvent::default();
        populate_saas_usage_domain_metrics(&service, &mut report);

        let expected = vec![
            SaasDomainMetrics {
                domain: "example.com".to_string(),
                visit_count: 2,
                encryption_protocols: vec!["TLS 1.3".to_string(), "TLS 1.2".to_string()],
                start_time_millis: in_milliseconds_since_unix_epoch(example_start_time),
                end_time_millis: in_milliseconds_since_unix_epoch(example_end_time),
                ..Default::default()
            },
            SaasDomainMetrics {
                domain: "google.com".to_string(),
                visit_count: 2,
                encryption_protocols: vec!["QUIC".to_string()],
                start_time_millis: in_milliseconds_since_unix_epoch(google_start_time),
                end_time_millis: in_milliseconds_since_unix_epoch(google_end_time),
                ..Default::default()
            },
        ];
        let mut actual = report.domain_metrics.clone();
        actual.sort_by(|a, b| a.domain.cmp(&b.domain));
        // The order of the report does not matter, as with UnorderedElementsAre.
        assert_eq!(actual, expected);
    }

    #[test]
    fn populate_saas_usage_domain_metrics_empty_report() {
        let (service, _clock) = make_service();
        let mut report = SaasUsageReportEvent::default();
        populate_saas_usage_domain_metrics(&service, &mut report);
        assert!(report.domain_metrics.is_empty());
    }

    #[test]
    fn populate_saas_usage_domain_metrics_corrupted_entry_skipped() {
        let (service, _clock) = make_service();
        let mut dict = Dict::new();
        dict.insert("example.com".to_string(), Value::Int(1));
        service.set_dict(SAAS_USAGE_REPORT, dict);

        let mut report = SaasUsageReportEvent::default();
        populate_saas_usage_domain_metrics(&service, &mut report);
        assert!(report.domain_metrics.is_empty());
    }

    #[test]
    fn populate_saas_usage_domain_metrics_corrupted_time_entry_skipped() {
        let (service, _clock) = make_service();
        let mut entry = Dict::new();
        entry.insert(NAVIGATION_COUNT_KEY.to_string(), Value::Int(1));
        entry.insert(
            ENCRYPTION_PROTOCOLS_KEY.to_string(),
            Value::List(Vec::new()),
        );
        entry.insert(
            FIRST_SEEN_TIME_KEY.to_string(),
            Value::String("invalid_time".to_string()),
        );
        entry.insert(
            LAST_SEEN_TIME_KEY.to_string(),
            Value::String("invalid_time".to_string()),
        );
        let mut dict = Dict::new();
        dict.insert("example.com".to_string(), Value::Dict(entry));
        service.set_dict(SAAS_USAGE_REPORT, dict);

        let mut report = SaasUsageReportEvent::default();
        populate_saas_usage_domain_metrics(&service, &mut report);
        assert_eq!(report.domain_metrics.len(), 0);
    }

    #[test]
    fn populate_saas_usage_domain_metrics_corrupted_encryption_protocols_entry_skipped() {
        let (service, clock) = make_service();
        let mut entry = Dict::new();
        entry.insert(NAVIGATION_COUNT_KEY.to_string(), Value::Int(1));
        entry.insert(ENCRYPTION_PROTOCOLS_KEY.to_string(), Value::Int(1));
        entry.insert(FIRST_SEEN_TIME_KEY.to_string(), time_to_value(clock.now()));
        entry.insert(LAST_SEEN_TIME_KEY.to_string(), time_to_value(clock.now()));
        let mut dict = Dict::new();
        dict.insert("example.com".to_string(), Value::Dict(entry));
        service.set_dict(SAAS_USAGE_REPORT, dict);

        let mut report = SaasUsageReportEvent::default();
        populate_saas_usage_domain_metrics(&service, &mut report);
        assert_eq!(report.domain_metrics.len(), 0);
    }

    #[test]
    fn clear_saas_usage_report_removes_everything() {
        let (service, clock) = make_service();
        record_navigation(&service, "example.com", "TLS 1.3", clock.now());
        assert!(!report_of(&service).is_empty());
        clear_saas_usage_report(&service);
        assert!(report_of(&service).is_empty());
    }

    #[test]
    fn encryption_protocol_strings() {
        assert_eq!(get_encryption_protocol_string(None), "Unencrypted");
        assert_eq!(
            get_encryption_protocol_string(Some(SSLVersion::Unknown)),
            "Unknown"
        );
        assert_eq!(
            get_encryption_protocol_string(Some(SSLVersion::Tls13)),
            "TLS 1.3"
        );
        assert_eq!(
            get_encryption_protocol_string(Some(SSLVersion::Tls12)),
            "TLS 1.2"
        );
        assert_eq!(
            get_encryption_protocol_string(Some(SSLVersion::Quic)),
            "QUIC"
        );
    }

    #[test]
    fn time_values_round_trip() {
        let (_service, clock) = make_service();
        let value = time_to_value(clock.now());
        assert_eq!(value_to_time(&value), Some(clock.now()));
    }
}
