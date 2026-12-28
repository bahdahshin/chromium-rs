// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/synthetic_response_util.h` and `.cc`.
//!
//! The C++ reads the feature flags, records histograms and writes crash dumps
//! through global state. Here these are passed in, as [`SyntheticResponseEnv`],
//! so that tests do not share them.

use chromium_base::strings::trim_ascii_whitespace;
use std::collections::BTreeMap;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_mojom::bindings::{DataPipeError, DataPipeProducer};
use components_crash_s1::crash_key::{CrashKeyString, ScopedCrashKeyString};
use net_http_s1::http_response_headers::HttpResponseHeaders;
use services_network_s6::features::{
    SERVICE_WORKER_SYNTHETIC_RESPONSE_IGNORED_HEADERS,
    SERVICE_WORKER_SYNTHETIC_RESPONSE_REPORT_INCONSISTENT_HEADER,
};

/// `MojoResult`. The values are those of `mojo/public/c/system/types.h`.
pub type MojoResult = i32;

/// `MOJO_RESULT_OK`.
pub const MOJO_RESULT_OK: MojoResult = 0;
/// `MOJO_RESULT_FAILED_PRECONDITION`.
pub const MOJO_RESULT_FAILED_PRECONDITION: MojoResult = 9;
/// `MOJO_RESULT_OUT_OF_RANGE`.
pub const MOJO_RESULT_OUT_OF_RANGE: MojoResult = 11;
/// `MOJO_RESULT_SHOULD_WAIT`.
pub const MOJO_RESULT_SHOULD_WAIT: MojoResult = 17;

/// The C++ histogram of `CheckHeaderConsistencyForSyntheticResponseImpl`.
const HISTOGRAM_IS_HEADER_CONSISTENT: &str = "Network.SyntheticResponse.IsHeaderConsistent";

/// The C++ histogram of `WriteSyntheticResponseFallbackBody`.
const HISTOGRAM_WRITE_FALLBACK_BODY_RESULT: &str =
    "ServiceWorker.SyntheticResponse.WriteFallbackBodyResult";

/// The body written by `WriteSyntheticResponseFallbackBody`.
const FALLBACK_BODY: &[u8] = b"<meta http-equiv=\"refresh\" content=\"0;\" />";

static REQUEST_URL_CRASH_KEY: CrashKeyString<1024> =
    CrashKeyString::new("SyntheticResponse-RequestURL");
static NO_HEADER_CRASH_KEY: CrashKeyString<256> = CrashKeyString::new("SyntheticResponse-NoHeader");
static WRONG_HEADER_CRASH_KEY: CrashKeyString<256> =
    CrashKeyString::new("SyntheticResponse-WrongHeader");
static INCOMING_VALUE_CRASH_KEY: CrashKeyString<256> =
    CrashKeyString::new("SyntheticResponse-IncomingValue");
static STORED_VALUE_CRASH_KEY: CrashKeyString<256> =
    CrashKeyString::new("SyntheticResponse-StoredValue");
static NOT_EXPECTED_HEADER_CRASH_KEY: CrashKeyString<256> =
    CrashKeyString::new("SyntheticResponse-NotExpectedHeader");
static NOT_EXPECTED_VALUE_CRASH_KEY: CrashKeyString<256> =
    CrashKeyString::new("SyntheticResponse-NotExpectedValue");

/// What the functions here read and write outside their arguments.
pub struct SyntheticResponseEnv<'a> {
    /// The feature flags, read for the ignored headers and for the report.
    pub features: &'a FeatureList,
    /// Receives the histogram samples.
    pub histograms: &'a Histograms,
    /// `base::debug::DumpWithoutCrashing()`. Called once for each difference.
    pub dump_without_crashing: &'a dyn Fn(),
}

/// The header lines of a response, grouped by name. Names are lower case, and
/// the values of a name are sorted and without duplicates.
type SignificantHeaders = BTreeMap<Vec<u8>, Vec<Vec<u8>>>;

/// `GetIgnoredHeadersForSyntheticResponse()`: the feature parameter, split at
/// commas, with the spaces around each name removed and empty names dropped.
fn get_ignored_headers_for_synthetic_response(features: &FeatureList) -> Vec<String> {
    SERVICE_WORKER_SYNTHETIC_RESPONSE_IGNORED_HEADERS
        .get_string(features)
        .split(',')
        .map(trim_ascii_whitespace)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `MaybeReportHeaderInconsistency()`.
fn maybe_report_header_inconsistency(
    env: &SyntheticResponseEnv<'_>,
    expected_headers: &SignificantHeaders,
    actual_headers: &SignificantHeaders,
    request_url: &[u8],
) {
    if !SERVICE_WORKER_SYNTHETIC_RESPONSE_REPORT_INCONSISTENT_HEADER.get(env.features) {
        return;
    }
    let _url = ScopedCrashKeyString::new(&REQUEST_URL_CRASH_KEY, request_url);
    for (name, expected_values) in expected_headers {
        match actual_headers.get(name) {
            None => {
                // The header does not exist.
                let _name = ScopedCrashKeyString::new(&NO_HEADER_CRASH_KEY, name);
                (env.dump_without_crashing)();
            }
            Some(actual_values) if actual_values != expected_values => {
                // The header value is wrong.
                let _name = ScopedCrashKeyString::new(&WRONG_HEADER_CRASH_KEY, name);
                let _incoming = ScopedCrashKeyString::new(
                    &INCOMING_VALUE_CRASH_KEY,
                    &actual_values.join(&b","[..]),
                );
                let _stored = ScopedCrashKeyString::new(
                    &STORED_VALUE_CRASH_KEY,
                    &expected_values.join(&b","[..]),
                );
                (env.dump_without_crashing)();
            }
            Some(_) => {}
        }
    }
    for (name, actual_values) in actual_headers {
        if !expected_headers.contains_key(name) {
            // An unexpected header exists.
            let _name = ScopedCrashKeyString::new(&NOT_EXPECTED_HEADER_CRASH_KEY, name);
            let _value = ScopedCrashKeyString::new(
                &NOT_EXPECTED_VALUE_CRASH_KEY,
                &actual_values.join(&b","[..]),
            );
            (env.dump_without_crashing)();
        }
    }
}

/// `CollectSignificantHeaders`, the lambda of the C++ function.
fn collect_significant_headers(
    headers: &HttpResponseHeaders,
    ignored_headers: &[&str],
) -> SignificantHeaders {
    let mut collected = SignificantHeaders::new();
    let mut iter = 0;
    while let Some((name, value)) = headers.enumerate_header_lines(&mut iter) {
        let is_ignored = ignored_headers
            .iter()
            .any(|ignored| name.eq_ignore_ascii_case(ignored.as_bytes()));
        if !is_ignored {
            // Names are normalized to lower case for case-insensitive keys.
            collected
                .entry(name.to_ascii_lowercase())
                .or_default()
                .push(value);
        }
    }
    for values in collected.values_mut() {
        // Sort and remove the duplicate values of a name.
        values.sort();
        values.dedup();
    }
    collected
}

/// `CheckHeaderConsistencyForSyntheticResponseImpl()`.
fn check_header_consistency_impl(
    env: &SyntheticResponseEnv<'_>,
    actual_headers: &HttpResponseHeaders,
    expected_headers: &HttpResponseHeaders,
    ignored_headers: &[&str],
    request_url: &[u8],
) -> bool {
    let significant_actual_headers = collect_significant_headers(actual_headers, ignored_headers);
    let significant_expected_headers =
        collect_significant_headers(expected_headers, ignored_headers);
    let result = significant_actual_headers == significant_expected_headers;
    env.histograms
        .record(HISTOGRAM_IS_HEADER_CONSISTENT, i64::from(result));
    if !result {
        maybe_report_header_inconsistency(
            env,
            &significant_expected_headers,
            &significant_actual_headers,
            request_url,
        );
    }
    result
}

/// `CheckHeaderConsistencyForSyntheticResponse()`. The ignored headers are the
/// feature parameter.
pub fn check_header_consistency_for_synthetic_response(
    env: &SyntheticResponseEnv<'_>,
    actual_headers: &HttpResponseHeaders,
    expected_headers: &HttpResponseHeaders,
    request_url: &[u8],
) -> bool {
    let ignored = get_ignored_headers_for_synthetic_response(env.features);
    let ignored: Vec<&str> = ignored.iter().map(String::as_str).collect();
    check_header_consistency_impl(env, actual_headers, expected_headers, &ignored, request_url)
}

/// `CheckHeaderConsistencyForSyntheticResponseForTesting()`: the ignored headers
/// are given, and the request URL is empty.
pub fn check_header_consistency_for_synthetic_response_for_testing(
    env: &SyntheticResponseEnv<'_>,
    actual_headers: &HttpResponseHeaders,
    expected_headers: &HttpResponseHeaders,
    ignored_headers: &[&str],
) -> bool {
    check_header_consistency_impl(env, actual_headers, expected_headers, ignored_headers, b"")
}

/// `network::WriteSyntheticResponseFallbackResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WriteSyntheticResponseFallbackResult {
    pub result: MojoResult,
    pub bytes_written: usize,
}

/// `WriteSyntheticResponseFallbackBody()`. The C++ CHECK that the handle is
/// valid is not needed here, since a producer always exists.
pub fn write_synthetic_response_fallback_body(
    histograms: &Histograms,
    response_body_stream: &DataPipeProducer,
) -> WriteSyntheticResponseFallbackResult {
    // `MOJO_WRITE_DATA_FLAG_ALL_OR_NONE`.
    let (result, bytes_written) = match response_body_stream.write_all_or_none(FALLBACK_BODY) {
        Ok(true) => (MOJO_RESULT_OK, FALLBACK_BODY.len()),
        Ok(false) => (MOJO_RESULT_OUT_OF_RANGE, 0),
        Err(DataPipeError::ShouldWait) => (MOJO_RESULT_SHOULD_WAIT, 0),
        Err(DataPipeError::Closed) => (MOJO_RESULT_FAILED_PRECONDITION, 0),
    };
    // `MojoResultToMetricsEnum`: the codes OK to SHOULD_WAIT are kept, and
    // the others map to `kUnknown`, which is 2 in the metrics enum.
    let metric = if (MOJO_RESULT_OK..=MOJO_RESULT_SHOULD_WAIT).contains(&result) {
        i64::from(result)
    } else {
        2
    };
    histograms.record(HISTOGRAM_WRITE_FALLBACK_BODY_RESULT, metric);
    WriteSyntheticResponseFallbackResult {
        result,
        bytes_written,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::Time;
    use chromium_mojom::bindings::data_pipe;
    use http_util::assemble_raw_headers;
    use net_http_s1::http_response_headers::ResponseHeadersDeps;
    use net_http_s1::http_status_code::HttpStatusCode;

    /// The dependencies that these tests do not use: no date and no MIME type
    /// is parsed.
    struct TestDeps;

    impl ResponseHeadersDeps for TestDeps {
        fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
            None
        }
        fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
            None
        }
        fn parse_content_type(
            &self,
            _value: &[u8],
            _mime_type: &mut Vec<u8>,
            _charset: &mut Vec<u8>,
            _had_charset: &mut bool,
        ) {
        }
        fn cache_control_immutable_enabled(&self) -> bool {
            false
        }
        fn record_enumeration(
            &self,
            _histogram: &str,
            _sample: HttpStatusCode,
            _boundary: HttpStatusCode,
        ) {
        }
    }

    /// `CreateHeaders()` of the C++ test.
    fn create_headers(raw_headers: &str) -> HttpResponseHeaders {
        HttpResponseHeaders::new(&TestDeps, &assemble_raw_headers(raw_headers.as_bytes()))
    }

    #[test]
    fn check_header_consistency_for_synthetic_response_test() {
        let features = FeatureList::default();
        let histograms = Histograms::default();
        let dumps = std::cell::Cell::new(0);
        let dump = || dumps.set(dumps.get() + 1);
        let env = SyntheticResponseEnv {
            features: &features,
            histograms: &histograms,
            dump_without_crashing: &dump,
        };
        let ignored_headers = ["x-ignored"];
        let test_cases = [
            // Same headers.
            (
                "HTTP/1.1 200 OK\nContent-Type: text/html\n",
                "HTTP/1.1 200 OK\nContent-Type: text/html\n",
                true,
            ),
            // Different headers.
            (
                "HTTP/1.1 200 OK\nContent-Type: text/html\n",
                "HTTP/1.1 200 OK\nContent-Type: text/plain\n",
                false,
            ),
            // Case insensitive.
            (
                "HTTP/1.1 200 OK\nContent-Type: text/html\n",
                "HTTP/1.1 200 OK\ncontent-type: text/html\n",
                true,
            ),
            // Ignored headers.
            (
                "HTTP/1.1 200 OK\nContent-Type: text/html\nx-ignored: foo\n",
                "HTTP/1.1 200 OK\nContent-Type: text/html\nx-ignored: bar\n",
                true,
            ),
            // Duplicate values.
            (
                "HTTP/1.1 200 OK\nSet-Cookie: a=b\nSet-Cookie: c=d\n",
                "HTTP/1.1 200 OK\nSet-Cookie: c=d\nSet-Cookie: a=b\n",
                true,
            ),
            // Missing header.
            (
                "HTTP/1.1 200 OK\nContent-Type: text/html\n",
                "HTTP/1.1 200 OK\n",
                false,
            ),
        ];
        for (headers1, headers2, expected_result) in test_cases {
            let actual = create_headers(headers1);
            let expected = create_headers(headers2);
            assert_eq!(
                expected_result,
                check_header_consistency_for_synthetic_response_for_testing(
                    &env,
                    &actual,
                    &expected,
                    &ignored_headers,
                ),
                "headers1: {headers1}\nheaders2: {headers2}"
            );
        }
        // The histogram gets one sample for each call: 1 for a match, 0 otherwise.
        assert_eq!(
            histograms.samples(HISTOGRAM_IS_HEADER_CONSISTENT),
            vec![1, 0, 1, 1, 1, 0]
        );
        // The report is off by default, so no dump is made.
        assert_eq!(dumps.get(), 0);
    }

    #[test]
    fn write_synthetic_response_fallback_body_test() {
        let histograms = Histograms::default();
        let (producer, consumer) = data_pipe(64 * 1024);
        let written = write_synthetic_response_fallback_body(&histograms, &producer);
        assert_eq!(written.result, MOJO_RESULT_OK);
        assert_eq!(written.bytes_written, FALLBACK_BODY.len());
        let read = consumer
            .read(written.bytes_written)
            .expect("data was written");
        assert_eq!(read, FALLBACK_BODY);
        assert_eq!(
            histograms.samples(HISTOGRAM_WRITE_FALLBACK_BODY_RESULT),
            vec![0]
        );
    }

    #[test]
    fn write_synthetic_response_fallback_body_writes_all_or_nothing() {
        let histograms = Histograms::default();
        let (producer, consumer) = data_pipe(FALLBACK_BODY.len() - 1);
        let written = write_synthetic_response_fallback_body(&histograms, &producer);
        assert_eq!(written.result, MOJO_RESULT_OUT_OF_RANGE);
        assert_eq!(written.bytes_written, 0);
        assert_eq!(consumer.read(100), Err(DataPipeError::ShouldWait));

        drop(consumer);
        let written = write_synthetic_response_fallback_body(&histograms, &producer);
        assert_eq!(written.result, MOJO_RESULT_FAILED_PRECONDITION);
        assert_eq!(written.bytes_written, 0);
        assert_eq!(
            histograms.samples(HISTOGRAM_WRITE_FALLBACK_BODY_RESULT),
            vec![11, 9]
        );
    }
}
