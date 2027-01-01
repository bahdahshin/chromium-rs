// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `proto_fetcher_metrics.rs`, from
//! `proto_fetcher_metrics_unittest.cc`.

use crate::proto_fetcher_metrics::*;
use chromium_base::time::{Clock, TestClock, TimeDelta};
use components_dbus_s2::proto_fetcher_status::{ProtoFetcherStatus, State};
use components_performance_manager_s1::fetcher_config::{FetcherConfig, Method, ServicePath};
use google_apis_gaia_s1::google_service_auth_error::{
    GoogleServiceAuthError, InvalidGaiaCredentialsReason,
};
use net_base_s2::net_error_list::{ERR_FAILED, ERR_IO_PENDING};
use net_base_s2::request_priority::DEFAULT_PRIORITY;
use net_base_s3::backoff_entry::Policy;
use net_http_s1::http_status_code::HttpStatusCode;
use std::rc::Rc;

const RETRY_COUNT_HISTOGRAM: &str = "FamilyLinkUser.RetryTestMetrics.RetryCount";

/// `net::BackoffEntry::Policy{}`: every field is zero.
fn zero_policy() -> Policy {
    Policy {
        num_errors_to_ignore: 0,
        initial_delay_ms: 0,
        multiply_factor: 0.0,
        jitter_factor: 0.0,
        maximum_backoff_ms: 0,
        entry_lifetime_ms: 0,
        always_use_initial_delay: false,
    }
}

/// A `FetcherConfig` with the given histogram basename and back-off policy.
/// The other fields have the values of the default struct.
fn fetcher_config(
    histogram_basename: Option<&'static str>,
    backoff_policy: Option<Policy>,
) -> FetcherConfig {
    FetcherConfig {
        service_path: ServicePath::Static(""),
        method: Method::Undefined,
        histogram_basename,
        traffic_annotation: None,
        backoff_policy,
        access_token_config: None,
        request_priority: DEFAULT_PRIORITY,
    }
}

/// `kFetcherTestConfig`.
fn fetcher_test_config() -> FetcherConfig {
    fetcher_config(Some("FamilyLinkUser.TestMetrics"), None)
}

/// `kRetryingFetcherTestConfig`.
fn retrying_fetcher_test_config() -> FetcherConfig {
    fetcher_config(Some("FamilyLinkUser.RetryTestMetrics"), Some(zero_policy()))
}

/// The metrics of a config, as the fixture of the C++ test makes them: the
/// cumulative class when the config has a retry policy, sliced to its base.
fn metrics_for(config: &FetcherConfig, clock: &TestClock) -> ProtoFetcherMetrics {
    let clock: Rc<dyn Clock> = Rc::new(clock.clone());
    if config.backoff_policy.is_some() {
        CumulativeProtoFetcherMetrics::from_config_with_clock(config, clock)
            .expect("retrying config has metrics")
            .into_base()
    } else {
        ProtoFetcherMetrics::from_config_with_clock(config, clock).expect("config has metrics")
    }
}

fn is_retrying(config: &FetcherConfig) -> bool {
    config.backoff_policy.is_some()
}

fn basename(config: &FetcherConfig) -> &'static str {
    config.histogram_basename.expect("config has a basename")
}

fn status_histogram_name(config: &FetcherConfig) -> String {
    let suffix = if is_retrying(config) {
        ".OverallStatus"
    } else {
        ".Status"
    };
    format!("{}{}", basename(config), suffix)
}

fn latency_histogram_name(config: &FetcherConfig) -> String {
    let suffix = if is_retrying(config) {
        ".OverallLatency"
    } else {
        ".Latency"
    };
    format!("{}{}", basename(config), suffix)
}

fn status_latency_histogram_name(config: &FetcherConfig, status: &str) -> String {
    format!("{}.{}.Latency", basename(config), status)
}

fn auth_error_histogram_name(config: &FetcherConfig) -> String {
    format!("{}.AuthError", basename(config))
}

fn http_status_or_net_error_histogram_name(config: &FetcherConfig) -> String {
    format!("{}.HttpStatusOrNetError", basename(config))
}

// ProtoFetcherMetricsConfigTest.

#[test]
fn proto_fetcher_metrics_config_test_empty_fetcher_config() {
    let empty_config = fetcher_config(None, None);
    assert!(ProtoFetcherMetrics::from_config(&empty_config).is_none());
}

// CumulativeProtoFetcherMetricsConfigTest.

#[test]
fn cumulative_proto_fetcher_metrics_config_test_empty_fetcher_config() {
    let empty_config = fetcher_config(None, None);
    assert!(CumulativeProtoFetcherMetrics::from_config(&empty_config).is_none());
}

#[test]
fn cumulative_proto_fetcher_metrics_config_test_backoff_policy_empty() {
    assert!(CumulativeProtoFetcherMetrics::from_config(&fetcher_test_config()).is_none());
}

// ProtoFetcherMetricsTest, with the two parameters of the C++ suite:
// ProtoFetcher (the first) and RetryingFetcher (the second).

fn check_record_status(config: FetcherConfig) {
    let clock = TestClock::default();
    let metrics = metrics_for(&config, &clock);
    let h = histograms();
    let name = status_histogram_name(&config);

    metrics.record_metrics(&ProtoFetcherStatus::ok());
    assert_eq!(1, h.count(&name, State::Ok as i64));

    metrics.record_metrics(&ProtoFetcherStatus::invalid_response());
    assert_eq!(1, h.count(&name, State::InvalidResponse as i64));

    assert_eq!(2, h.total(&name));
}

fn check_record_latency(config: FetcherConfig) {
    let clock = TestClock::default();
    let metrics = metrics_for(&config, &clock);
    let h = histograms();
    let name = latency_histogram_name(&config);

    clock.advance(TimeDelta::from_millis(30));
    metrics.record_metrics(&ProtoFetcherStatus::ok());
    assert_eq!(1, h.count(&name, 30));

    clock.advance(TimeDelta::from_millis(30));
    metrics.record_metrics(&ProtoFetcherStatus::ok());
    assert_eq!(1, h.count(&name, 60));
}

fn check_record_auth_error(config: FetcherConfig) {
    // Retrying fetcher does not support auth error metrics.
    let expected_bucket_count = if is_retrying(&config) { 0 } else { 1 };
    let clock = TestClock::default();
    let metrics = metrics_for(&config, &clock);
    let h = histograms();
    let name = auth_error_histogram_name(&config);

    let invalid_gaia_error = GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
        InvalidGaiaCredentialsReason::Unknown,
    );
    metrics.record_metrics(&ProtoFetcherStatus::from_google_service_auth_error(
        invalid_gaia_error.clone(),
    ));
    assert_eq!(
        expected_bucket_count,
        h.count(&name, invalid_gaia_error.state() as i64)
    );

    let connection_failed_error = GoogleServiceAuthError::from_connection_error(ERR_FAILED);
    metrics.record_metrics(&ProtoFetcherStatus::from_google_service_auth_error(
        connection_failed_error.clone(),
    ));
    assert_eq!(
        expected_bucket_count,
        h.count(&name, connection_failed_error.state() as i64)
    );
}

fn check_record_http_status_or_net_error(config: FetcherConfig) {
    // Retrying fetcher does not support HTTP status or net error metrics.
    let expected_bucket_count = if is_retrying(&config) { 0 } else { 1 };
    let clock = TestClock::default();
    let metrics = metrics_for(&config, &clock);
    let h = histograms();
    let name = http_status_or_net_error_histogram_name(&config);

    metrics.record_metrics(&ProtoFetcherStatus::from_http_status_or_net_error(
        ERR_IO_PENDING,
    ));
    assert_eq!(
        expected_bucket_count,
        h.count(&name, i64::from(ERR_IO_PENDING))
    );

    let bad_request = HttpStatusCode::HTTP_BAD_REQUEST.0;
    metrics.record_metrics(&ProtoFetcherStatus::from_http_status_or_net_error(
        bad_request,
    ));
    assert_eq!(
        expected_bucket_count,
        h.count(&name, i64::from(bad_request))
    );
}

fn check_record_status_latency(config: FetcherConfig) {
    let ok_status = ProtoFetcherStatus::ok();
    // Retrying fetcher does not support Status Latency metrics.
    let expected_bucket_count = if is_retrying(&config) { 0 } else { 1 };
    let clock = TestClock::default();
    let metrics = metrics_for(&config, &clock);
    let h = histograms();

    clock.advance(TimeDelta::from_millis(30));
    metrics.record_metrics(&ok_status);
    assert_eq!(
        expected_bucket_count,
        h.count(&status_latency_histogram_name(&config, "NoError"), 30)
    );

    clock.advance(TimeDelta::from_millis(30));
    metrics.record_metrics(&ok_status);
    assert_eq!(
        expected_bucket_count,
        h.count(&status_latency_histogram_name(&config, "NoError"), 60)
    );

    // The timer is not attached to the status, expect time to increase.
    clock.advance(TimeDelta::from_millis(30));
    metrics.record_metrics(&ProtoFetcherStatus::invalid_response());
    assert_eq!(
        expected_bucket_count,
        h.count(&status_latency_histogram_name(&config, "ParseError"), 90)
    );
}

#[test]
fn proto_fetcher_metrics_test_record_status_proto_fetcher() {
    check_record_status(fetcher_test_config());
}

#[test]
fn proto_fetcher_metrics_test_record_status_retrying_fetcher() {
    check_record_status(retrying_fetcher_test_config());
}

#[test]
fn proto_fetcher_metrics_test_record_latency_proto_fetcher() {
    check_record_latency(fetcher_test_config());
}

#[test]
fn proto_fetcher_metrics_test_record_latency_retrying_fetcher() {
    check_record_latency(retrying_fetcher_test_config());
}

#[test]
fn proto_fetcher_metrics_test_record_auth_error_proto_fetcher() {
    check_record_auth_error(fetcher_test_config());
}

#[test]
fn proto_fetcher_metrics_test_record_auth_error_retrying_fetcher() {
    check_record_auth_error(retrying_fetcher_test_config());
}

#[test]
fn proto_fetcher_metrics_test_record_http_status_or_net_error_proto_fetcher() {
    check_record_http_status_or_net_error(fetcher_test_config());
}

#[test]
fn proto_fetcher_metrics_test_record_http_status_or_net_error_retrying_fetcher() {
    check_record_http_status_or_net_error(retrying_fetcher_test_config());
}

#[test]
fn proto_fetcher_metrics_test_record_status_latency_proto_fetcher() {
    check_record_status_latency(fetcher_test_config());
}

#[test]
fn proto_fetcher_metrics_test_record_status_latency_retrying_fetcher() {
    check_record_status_latency(retrying_fetcher_test_config());
}

// CumulativeProtoFetcherMetricsTest.

#[test]
fn cumulative_proto_fetcher_metrics_test_record_retry_count() {
    let clock = TestClock::default();
    let metrics = CumulativeProtoFetcherMetrics::from_config_with_clock(
        &retrying_fetcher_test_config(),
        Rc::new(clock.clone()),
    )
    .expect("retrying config has metrics");
    let h = histograms();

    metrics.record_metrics(&ProtoFetcherStatus::ok());
    // Retry is tracked separately from general metrics.
    assert_eq!(0, h.total(RETRY_COUNT_HISTOGRAM));

    metrics.record_retry_count(0);
    assert_eq!(1, h.count(RETRY_COUNT_HISTOGRAM, 0));

    metrics.record_retry_count(1);
    assert_eq!(1, h.count(RETRY_COUNT_HISTOGRAM, 1));

    // Maximum count is 100.
    metrics.record_retry_count(101);
    assert_eq!(1, h.count(RETRY_COUNT_HISTOGRAM, 100));

    assert_eq!(3, h.total(RETRY_COUNT_HISTOGRAM));
}
