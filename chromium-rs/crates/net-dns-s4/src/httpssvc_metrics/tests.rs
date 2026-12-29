// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/httpssvc_metrics_unittest.cc`. Each test runs for both
//! values of `secure`, as the C++ `TestWithParam<bool>` does.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

use super::{HttpssvcDnsRcode, HttpssvcMetrics};

/// The metric name prefix for the given `secure` value.
fn build_metric_name_prefix(secure: bool) -> String {
    format!(
        "Net.DNS.HTTPSSVC.RecordHttps.{}ExpectNoerror.",
        if secure { "Secure." } else { "Insecure." }
    )
}

/// Checks that `name` holds exactly `sample` once, or nothing when `sample` is
/// `None`. Samples are in the unit that the metric uses.
fn expect_sample(histograms: &Histograms, name: &str, sample: Option<i64>) {
    match sample {
        Some(sample) => assert_eq!(vec![sample], histograms.samples(name), "{name}"),
        None => assert_eq!(0, histograms.total(name), "{name}"),
    }
}

fn expect_time_sample(histograms: &Histograms, name: &str, sample: Option<TimeDelta>) {
    expect_sample(histograms, name, sample.map(TimeDelta::in_millis));
}

fn verify_address_resolve_time_metric(
    histograms: &Histograms,
    secure: bool,
    expect_noerror_time: Option<TimeDelta>,
) {
    let name = format!("{}ResolveTimeAddress", build_metric_name_prefix(secure));
    expect_time_sample(histograms, &name, expect_noerror_time);
}

#[derive(Default)]
struct HttpsExpectations {
    rcode: Option<HttpssvcDnsRcode>,
    parsable: Option<bool>,
    record_with_error: Option<bool>,
    resolve_time_https: Option<TimeDelta>,
    resolve_time_ratio: Option<i64>,
}

fn verify_https_metrics_for_expect_noerror(
    histograms: &Histograms,
    secure: bool,
    expected: &HttpsExpectations,
) {
    let prefix = build_metric_name_prefix(secure);
    expect_sample(
        histograms,
        &format!("{prefix}DnsRcode"),
        expected.rcode.map(HttpssvcDnsRcode::value),
    );
    expect_sample(
        histograms,
        &format!("{prefix}Parsable"),
        expected.parsable.map(i64::from),
    );
    expect_sample(
        histograms,
        &format!("{prefix}RecordWithError"),
        expected.record_with_error.map(i64::from),
    );
    expect_time_sample(
        histograms,
        &format!("{prefix}ResolveTimeExperimental"),
        expected.resolve_time_https,
    );
    expect_sample(
        histograms,
        &format!("{prefix}ResolveTimeRatio"),
        expected.resolve_time_ratio,
    );
}

// Only record metrics for a non-HTTPS query.
#[test]
fn address_and_experimental_missing() {
    for secure in [false, true] {
        let histograms = Histograms::default();
        let resolve_time = TimeDelta::from_millis(10);
        let mut metrics = HttpssvcMetrics::new(secure, histograms.clone());
        metrics.save_for_address_query(resolve_time, HttpssvcDnsRcode::NoError);
        drop(metrics); // Record the metrics.

        verify_address_resolve_time_metric(&histograms, secure, None);
        verify_https_metrics_for_expect_noerror(&histograms, secure, &HttpsExpectations::default());
    }
}

#[test]
fn address_and_https_parsable() {
    for secure in [false, true] {
        let histograms = Histograms::default();
        let resolve_time = TimeDelta::from_millis(10);
        let resolve_time_https = TimeDelta::from_millis(15);
        let mut metrics = HttpssvcMetrics::new(secure, histograms.clone());
        metrics.save_for_https(HttpssvcDnsRcode::NoError, &[true], resolve_time_https);
        metrics.save_for_address_query(resolve_time, HttpssvcDnsRcode::NoError);
        drop(metrics);

        verify_address_resolve_time_metric(&histograms, secure, Some(resolve_time));
        verify_https_metrics_for_expect_noerror(
            &histograms,
            secure,
            &HttpsExpectations {
                rcode: Some(HttpssvcDnsRcode::NoError),
                parsable: Some(true),
                record_with_error: None,
                resolve_time_https: Some(resolve_time_https),
                resolve_time_ratio: Some(15),
            },
        );
    }
}

// This test simulates an HTTPS response that includes no HTTPS records, but does
// have an error value for the RCODE.
#[test]
fn address_and_https_missing_with_rcode() {
    for secure in [false, true] {
        let histograms = Histograms::default();
        let resolve_time = TimeDelta::from_millis(10);
        let resolve_time_https = TimeDelta::from_millis(15);
        let mut metrics = HttpssvcMetrics::new(secure, histograms.clone());
        metrics.save_for_https(HttpssvcDnsRcode::NxDomain, &[], resolve_time_https);
        metrics.save_for_address_query(resolve_time, HttpssvcDnsRcode::NoError);
        drop(metrics);

        verify_address_resolve_time_metric(&histograms, secure, Some(resolve_time));
        verify_https_metrics_for_expect_noerror(
            &histograms,
            secure,
            &HttpsExpectations {
                rcode: Some(HttpssvcDnsRcode::NxDomain),
                parsable: None,
                record_with_error: None,
                resolve_time_https: Some(resolve_time_https),
                resolve_time_ratio: Some(15),
            },
        );
    }
}

// This test simulates an HTTPS response that includes a parsable HTTPS record,
// but also has an error RCODE.
#[test]
fn address_and_https_parsable_with_rcode() {
    for secure in [false, true] {
        let histograms = Histograms::default();
        let resolve_time = TimeDelta::from_millis(10);
        let resolve_time_https = TimeDelta::from_millis(15);
        let mut metrics = HttpssvcMetrics::new(secure, histograms.clone());
        metrics.save_for_https(HttpssvcDnsRcode::NxDomain, &[true], resolve_time_https);
        metrics.save_for_address_query(resolve_time, HttpssvcDnsRcode::NoError);
        drop(metrics);

        verify_address_resolve_time_metric(&histograms, secure, Some(resolve_time));
        // "parsable" metric is omitted because the RCODE is not NOERROR.
        verify_https_metrics_for_expect_noerror(
            &histograms,
            secure,
            &HttpsExpectations {
                rcode: Some(HttpssvcDnsRcode::NxDomain),
                parsable: None,
                record_with_error: Some(true),
                resolve_time_https: Some(resolve_time_https),
                resolve_time_ratio: Some(15),
            },
        );
    }
}

// This test simulates an HTTPS response that includes a mangled HTTPS record
// *and* has an error RCODE.
#[test]
fn address_and_https_mangled_with_rcode() {
    for secure in [false, true] {
        let histograms = Histograms::default();
        let resolve_time = TimeDelta::from_millis(10);
        let resolve_time_https = TimeDelta::from_millis(15);
        let mut metrics = HttpssvcMetrics::new(secure, histograms.clone());
        metrics.save_for_https(HttpssvcDnsRcode::NxDomain, &[false], resolve_time_https);
        metrics.save_for_address_query(resolve_time, HttpssvcDnsRcode::NoError);
        drop(metrics);

        verify_address_resolve_time_metric(&histograms, secure, Some(resolve_time));
        // "parsable" metric is omitted because the RCODE is not NOERROR.
        verify_https_metrics_for_expect_noerror(
            &histograms,
            secure,
            &HttpsExpectations {
                rcode: Some(HttpssvcDnsRcode::NxDomain),
                parsable: None,
                record_with_error: Some(true),
                resolve_time_https: Some(resolve_time_https),
                resolve_time_ratio: Some(15),
            },
        );
    }
}

// This test simulates successful address queries and an HTTPS query that timed
// out.
#[test]
fn address_and_https_timed_out() {
    for secure in [false, true] {
        let histograms = Histograms::default();
        let resolve_time = TimeDelta::from_millis(10);
        let resolve_time_https = TimeDelta::from_millis(15);
        let mut metrics = HttpssvcMetrics::new(secure, histograms.clone());
        metrics.save_for_https(HttpssvcDnsRcode::TimedOut, &[], resolve_time_https);
        metrics.save_for_address_query(resolve_time, HttpssvcDnsRcode::NoError);
        drop(metrics);

        verify_address_resolve_time_metric(&histograms, secure, Some(resolve_time));
        // "parsable" metric is omitted because the RCODE is not NOERROR.
        verify_https_metrics_for_expect_noerror(
            &histograms,
            secure,
            &HttpsExpectations {
                rcode: Some(HttpssvcDnsRcode::TimedOut),
                parsable: None,
                record_with_error: None,
                resolve_time_https: Some(resolve_time_https),
                resolve_time_ratio: Some(15),
            },
        );
    }
}
