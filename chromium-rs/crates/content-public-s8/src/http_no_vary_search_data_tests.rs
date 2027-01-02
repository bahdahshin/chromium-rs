// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `http_no_vary_search_data`, ported from
//! `net/http/http_no_vary_search_data_unittest.cc`.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::pickle::Pickle;

use chromium_base::time::Time;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use url_parse_s1::gurl;

use crate::http_no_vary_search_data::{HttpNoVarySearchData, ParseErrorEnum};

/// The dependencies of the response-header parser for these tests. The
/// No-Vary-Search header is looked up by name and its value is parsed by the
/// code under test, so the time, content-type and histogram functions are not
/// used here and return nothing.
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

/// `HttpUtil::AssembleRawHeaders` followed by `HttpResponseHeaders`.
fn response_headers(raw: &str) -> HttpResponseHeaders {
    let raw_headers = http_util::assemble_raw_headers(raw.as_bytes());
    HttpResponseHeaders::new(&TestDeps, &raw_headers)
}

fn parse_value(value: &str) -> Result<HttpNoVarySearchData, ParseErrorEnum> {
    HttpNoVarySearchData::parse_from_header_value(
        value.as_bytes(),
        &FeatureList::default(),
        &Histograms::default(),
    )
}

fn parse_headers(raw: &str) -> Result<HttpNoVarySearchData, ParseErrorEnum> {
    HttpNoVarySearchData::parse_from_headers(
        &response_headers(raw),
        &FeatureList::default(),
        &Histograms::default(),
    )
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

/// Sorted, as the C++ flat_set holds them.
fn sorted_strings(values: &[&str]) -> Vec<String> {
    let mut result = strings(values);
    result.sort();
    result
}

fn hash_of(data: &HttpNoVarySearchData) -> u64 {
    let mut hasher = DefaultHasher::new();
    data.hash(&mut hasher);
    hasher.finish()
}

#[test]
fn create_from_no_vary_params_non_empty_vary_on_key_order() {
    let no_vary_search = HttpNoVarySearchData::create_from_no_vary_params(&strings(&["a"]), true);
    assert_eq!(no_vary_search.get_affected_params(), sorted_strings(&["a"]));
    assert!(no_vary_search.vary_on_key_order());
    assert!(no_vary_search.vary_by_default());
}

#[test]
fn create_from_no_vary_params_non_empty_no_vary_on_key_order() {
    let no_vary_search = HttpNoVarySearchData::create_from_no_vary_params(&strings(&["a"]), false);
    assert_eq!(no_vary_search.get_affected_params(), sorted_strings(&["a"]));
    assert!(!no_vary_search.vary_on_key_order());
    assert!(no_vary_search.vary_by_default());
}

#[test]
fn create_from_no_vary_params_empty_no_vary_on_key_order() {
    let no_vary_search = HttpNoVarySearchData::create_from_no_vary_params(&[], false);
    assert!(no_vary_search.get_affected_params().is_empty());
    assert!(!no_vary_search.vary_on_key_order());
    assert!(no_vary_search.vary_by_default());
}

#[test]
fn create_from_vary_params_non_empty_vary_on_key_order() {
    let no_vary_search = HttpNoVarySearchData::create_from_vary_params(&strings(&["a"]), true);
    assert_eq!(no_vary_search.get_affected_params(), sorted_strings(&["a"]));
    assert!(no_vary_search.vary_on_key_order());
    assert!(!no_vary_search.vary_by_default());
}

#[test]
fn create_from_vary_params_non_empty_no_vary_on_key_order() {
    let no_vary_search = HttpNoVarySearchData::create_from_vary_params(&strings(&["a"]), false);
    assert_eq!(no_vary_search.get_affected_params(), sorted_strings(&["a"]));
    assert!(!no_vary_search.vary_on_key_order());
    assert!(!no_vary_search.vary_by_default());
}

#[test]
fn create_from_vary_params_empty_no_vary_on_key_order() {
    let no_vary_search = HttpNoVarySearchData::create_from_vary_params(&[], false);
    assert!(no_vary_search.get_affected_params().is_empty());
    assert!(!no_vary_search.vary_on_key_order());
    assert!(!no_vary_search.vary_by_default());
}

#[test]
fn create_from_vary_params_empty_vary_on_key_order() {
    let no_vary_search = HttpNoVarySearchData::create_from_vary_params(&[], true);
    assert!(no_vary_search.get_affected_params().is_empty());
    assert!(no_vary_search.vary_on_key_order());
    assert!(!no_vary_search.vary_by_default());
}

#[test]
fn parse_from_header_value_success() {
    let no_vary_search = parse_value(r#"key-order, params=("j" "b")"#).expect("parses");
    assert!(!no_vary_search.vary_on_key_order());
    assert!(no_vary_search.vary_by_default());
    assert_eq!(
        no_vary_search.get_affected_params(),
        sorted_strings(&["j", "b"])
    );
}

#[test]
fn parse_from_header_value_failure() {
    let cases: [(&str, &str, ParseErrorEnum); 7] = [
        ("empty", "", ParseErrorEnum::DefaultValue),
        (
            "params-not-bool-or-list",
            "params=1",
            ParseErrorEnum::ParamsNotStringList,
        ),
        (
            "except-not-list",
            "params, except=a",
            ParseErrorEnum::ExceptNotStringList,
        ),
        (
            "except-without-params",
            "except=(\"a\")",
            ParseErrorEnum::ExceptWithoutTrueParams,
        ),
        (
            "key-order-not-bool",
            "key-order=1",
            ParseErrorEnum::NonBooleanKeyOrder,
        ),
        (
            "unknown-dict-key",
            "unknown=a",
            ParseErrorEnum::DefaultValue,
        ),
        (
            "not-a-dictionary",
            "(\"a\", \"b\")",
            ParseErrorEnum::NotDictionary,
        ),
    ];
    for (description, header_value, expected_error) in cases {
        assert_eq!(
            parse_value(header_value),
            Err(expected_error),
            "{description}"
        );
    }
}

/// Parse -> serialize -> parse gives equivalent objects.
#[test]
fn parse_serialize_round_trip() {
    let cases: [&str; 19] = [
        "params",
        "key-order",
        r#"params=("a" "b")"#,
        r#"params, except=("a")"#,
        r#"key-order, params=("a" "b")"#,
        r#"key-order, params, except=("a")"#,
        // Equivalent variants should also round-trip.
        "params=?1",
        "key-order=?1",
        "params, key-order=?0",
        "params, except=()",
        r#"params, except=("a"), key-order"#,
        // Parameter names that are escaped and unescaped.
        r#"params=("a+b")"#,
        r#"params=("a%20b")"#,
        r#"params=("a%22b")"#,
        r#"params=("a%25b")"#,
        r#"params=("a%F0%9F%98%80b")"#,
        r#"params=("a%00b")"#,
        r#"params=("a%0Ab")"#,
        r#"params=("a%0Db")"#,
    ];

    for header_value in cases {
        let data1 = parse_value(header_value).expect("first parse");
        let serialized = data1.serialize_to_string().expect("serializes");
        let data2 = parse_value(&serialized).expect("second parse");
        assert_eq!(data1, data2, "{header_value}");
    }
}

#[test]
fn parse_failure_or_default_value_by_headers() {
    let cases: &[(&str, ParseErrorEnum)] = &[
        // No No-Vary-Search header.
        (
            "HTTP/1.1 200 OK\r\nSet-Cookie: a\r\nSet-Cookie: b\r\n\r\n",
            ParseErrorEnum::Ok,
        ),
        // Not a dictionary.
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: \"a\"\r\n\r\n",
            ParseErrorEnum::NotDictionary,
        ),
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: (a)\r\n\r\n",
            ParseErrorEnum::NotDictionary,
        ),
        // When except is specified, params cannot be a list of strings.
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"b\"),except=(\"a\")\r\n\r\n",
            ParseErrorEnum::ExceptWithoutTrueParams,
        ),
        // An unknown dictionary key behaves as if the key was not specified.
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: unknown-key\r\n\r\n",
            ParseErrorEnum::DefaultValue,
        ),
        // params not a boolean or a list of strings.
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=\"a\"\r\n\r\n",
            ParseErrorEnum::ParamsNotStringList,
        ),
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=a\r\n\r\n",
            ParseErrorEnum::ParamsNotStringList,
        ),
        // params as an empty list behaves as if the header was not specified.
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=()\r\n\r\n",
            ParseErrorEnum::DefaultValue,
        ),
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"a\" b)\r\n\r\n",
            ParseErrorEnum::ParamsNotStringList,
        ),
        // params defaulting to ?0 which is the same as no header.
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"a\")\r\nNo-Vary-Search: params=?0\r\n\r\n",
            ParseErrorEnum::DefaultValue,
        ),
        // except without params.
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: except=()\r\n\r\n",
            ParseErrorEnum::ExceptWithoutTrueParams,
        ),
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: except=()\r\nNo-Vary-Search: except=(\"a\")\r\n\r\n",
            ParseErrorEnum::ExceptWithoutTrueParams,
        ),
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: except=(\"a\" \"b\")\r\n\r\n",
            ParseErrorEnum::ExceptWithoutTrueParams,
        ),
        // except with params set to a list of strings is incorrect.
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"a\")\r\nNo-Vary-Search: except=()\r\n\r\n",
            ParseErrorEnum::ExceptWithoutTrueParams,
        ),
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(),except=()\r\n\r\n",
            ParseErrorEnum::ExceptWithoutTrueParams,
        ),
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: params,except=(),params=()\r\n\r\n",
            ParseErrorEnum::ExceptWithoutTrueParams,
        ),
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: except=(\"a\" \"b\")\r\nNo-Vary-Search: params=(\"a\")\r\n\r\n",
            ParseErrorEnum::ExceptWithoutTrueParams,
        ),
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"a\"),except=(\"b\")\r\nNo-Vary-Search: except=()\r\n\r\n",
            ParseErrorEnum::ExceptWithoutTrueParams,
        ),
        // except with params set to false is incorrect.
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=?0,except=(\"a\")\r\n\r\n",
            ParseErrorEnum::ExceptWithoutTrueParams,
        ),
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: params,except=(\"a\" \"b\")\r\nNo-Vary-Search: params=(\"a\")\r\n\r\n",
            ParseErrorEnum::ExceptWithoutTrueParams,
        ),
        // key-order not a boolean.
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: key-order=\"a\"\r\n\r\n",
            ParseErrorEnum::NonBooleanKeyOrder,
        ),
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: key-order=a\r\n\r\n",
            ParseErrorEnum::NonBooleanKeyOrder,
        ),
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: key-order=()\r\n\r\n",
            ParseErrorEnum::NonBooleanKeyOrder,
        ),
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: key-order=(a)\r\n\r\n",
            ParseErrorEnum::NonBooleanKeyOrder,
        ),
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: key-order=(\"a\")\r\n\r\n",
            ParseErrorEnum::NonBooleanKeyOrder,
        ),
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: key-order=(?1)\r\n\r\n",
            ParseErrorEnum::NonBooleanKeyOrder,
        ),
        // key-order set to false behaves as if the header was not specified.
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: key-order=?0\r\n\r\n",
            ParseErrorEnum::DefaultValue,
        ),
        // params set to false behaves as if the header was not specified.
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=?0\r\n\r\n",
            ParseErrorEnum::DefaultValue,
        ),
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=?0\r\nNo-Vary-Search: except=(\"a\")\r\n\r\n",
            ParseErrorEnum::ExceptWithoutTrueParams,
        ),
        // except set to a list of tokens is incorrect.
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=?1\r\nNo-Vary-Search: except=(a)\r\n\r\n",
            ParseErrorEnum::ExceptNotStringList,
        ),
        // except set to true.
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=?1\r\nNo-Vary-Search: except\r\n\r\n",
            ParseErrorEnum::ExceptNotStringList,
        ),
        // Empty header value.
        (
            "HTTP/1.1 200 OK\r\nNo-Vary-Search:",
            ParseErrorEnum::DefaultValue,
        ),
    ];

    for (raw_headers, expected_error) in cases {
        assert_eq!(
            parse_headers(raw_headers),
            Err(*expected_error),
            "Headers = {raw_headers:?}"
        );
    }
}

/// One case of `HttpNoVarySearchResponseHeadersTest`: the raw headers, the
/// affected params, `vary_on_key_order` and `vary_by_default`.
type SuccessCase = (&'static str, &'static [&'static str], bool, bool);

const RESPONSE_HEADERS_TESTS: &[SuccessCase] = &[
    // params set to a list of strings with one element.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"a\")\r\n\r\n",
        &["a"],
        true,
        true,
    ),
    // params set to a list of strings with one non-ASCII character.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"%C2%A2\")\r\n\r\n",
        &["¢"],
        true,
        true,
    ),
    // params set to a list of strings with one ASCII and one non-ASCII character.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"c%C2%A2\")\r\n\r\n",
        &["c¢"],
        true,
        true,
    ),
    // params set to a list of strings with one space and one non-ASCII character.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"+%C2%A2\")\r\n\r\n",
        &[" ¢"],
        true,
        true,
    ),
    // params set to true.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params\r\n\r\n",
        &[],
        true,
        false,
    ),
    // params set to true.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=?1\r\n\r\n",
        &[],
        true,
        false,
    ),
    // params overridden by a list of strings.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"a\" b)\r\nNo-Vary-Search: params=(\"c\")\r\n\r\n",
        &["c"],
        true,
        true,
    ),
    // Vary on all with one excepted search param.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params\r\nNo-Vary-Search: except=()\r\n\r\n",
        &[],
        true,
        false,
    ),
    // Vary on all with one excepted search param.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params\r\nNo-Vary-Search: except=(\"a\")\r\n\r\n",
        &["a"],
        true,
        false,
    ),
    // Vary on all with one excepted non-ASCII search param.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params\r\nNo-Vary-Search: except=(\"%C2%A2\")\r\n\r\n",
        &["¢"],
        true,
        false,
    ),
    // Vary on all with one excepted search param that includes non-ASCII character.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params\r\nNo-Vary-Search: except=(\"c+%C2%A2\")\r\n\r\n",
        &["c ¢"],
        true,
        false,
    ),
    // Vary on all with one excepted search param. Set params as part of the same header line.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params,except=(\"a\")\r\n\r\n",
        &["a"],
        true,
        false,
    ),
    // Vary on all with one excepted search param. Override except on different header line.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params,except=(\"a\" b)\r\nNo-Vary-Search: except=(\"c\")\r\n\r\n",
        &["c"],
        true,
        false,
    ),
    // Vary on all with more than one excepted search param.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params\r\nNo-Vary-Search: except=(\"a\" \"b\")\r\n\r\n",
        &["a", "b"],
        true,
        false,
    ),
    // Vary on all with more than one excepted search param. params appears after except.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: except=(\"a\" \"b\")\r\nNo-Vary-Search: params\r\n\r\n",
        &["a", "b"],
        true,
        false,
    ),
    // Vary on all with more than one excepted search param. Set params on the same line.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params,except=(\"a\" \"b\")\r\n\r\n",
        &["a", "b"],
        true,
        false,
    ),
    // Don't vary on two search params.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"a\" \"b\")\r\n\r\n",
        &["a", "b"],
        true,
        true,
    ),
    // Don't vary on search params order.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: key-order\r\n\r\n",
        &[],
        false,
        true,
    ),
    // Don't vary on search params order.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: key-order=?1\r\n\r\n",
        &[],
        false,
        true,
    ),
    // Don't vary on search params order and on two specific search params.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"a\" \"b\")\r\nNo-Vary-Search: key-order\r\n\r\n",
        &["a", "b"],
        false,
        true,
    ),
    // Don't vary on search params order and on two specific search params.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"a\" \"b\")\r\nNo-Vary-Search: key-order=?1\r\n\r\n",
        &["a", "b"],
        false,
        true,
    ),
    // Vary on search params order and do not vary on two specific search params.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"a\" \"b\")\r\nNo-Vary-Search: key-order=?0\r\n\r\n",
        &["a", "b"],
        true,
        true,
    ),
    // Vary on all search params except one, and do not vary on search params order.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params\r\nNo-Vary-Search: except=(\"a\")\r\nNo-Vary-Search: key-order\r\n\r\n",
        &["a"],
        false,
        false,
    ),
    // Vary on all search params except one, and do not vary on search params order.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=?1\r\nNo-Vary-Search: except=(\"a\")\r\nNo-Vary-Search: key-order\r\n\r\n",
        &["a"],
        false,
        false,
    ),
    // Vary on all search params except one, and do not vary on search params order.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params\r\nNo-Vary-Search: except=(\"a\")\r\nNo-Vary-Search: key-order=?1\r\n\r\n",
        &["a"],
        false,
        false,
    ),
    // Vary on all search params except one, and vary on search params order.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=?1\r\nNo-Vary-Search: except=(\"a\")\r\nNo-Vary-Search: key-order=?0\r\n\r\n",
        &["a"],
        true,
        false,
    ),
    // Vary on all search params except two, and do not vary on search params order.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params\r\nNo-Vary-Search: except=(\"a\" \"b\")\r\nNo-Vary-Search: key-order\r\n\r\n",
        &["a", "b"],
        false,
        false,
    ),
    // Do not vary on one search params. Override params on a different header line.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"a\")\r\nNo-Vary-Search: params=(\"b\")\r\n\r\n",
        &["b"],
        true,
        true,
    ),
    // Do not vary on any search params. Override params on a different header line.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"a\")\r\nNo-Vary-Search: params\r\n\r\n",
        &[],
        true,
        false,
    ),
    // Do not vary on any search params except one. Override except on a different header line.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params\r\nNo-Vary-Search: except=(\"a\")\r\nNo-Vary-Search: except=(\"b\")\r\n\r\n",
        &["b"],
        true,
        false,
    ),
    // Allow extension via parameters.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params;unknown\r\n\r\n",
        &[],
        true,
        false,
    ),
    // Allow extension via parameters.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"a\");unknown\r\n\r\n",
        &["a"],
        true,
        true,
    ),
    // Allow extension via parameters.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params;unknown,except=(\"a\");unknown\r\n\r\n",
        &["a"],
        true,
        false,
    ),
    // Allow extension via parameters.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: key-order;unknown\r\n\r\n",
        &[],
        false,
        true,
    ),
    // Allow extension via parameters.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"a\";unknown)\r\n\r\n",
        &["a"],
        true,
        true,
    ),
    // Allow extension via parameters.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params\r\nNo-Vary-Search: except=(\"a\";unknown)\r\n\r\n",
        &["a"],
        true,
        false,
    ),
    // Vary on all search params except one. Override except on a different header line.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params,except=(a)\r\nNo-Vary-Search: except=(\"a\")\r\n\r\n",
        &["a"],
        true,
        false,
    ),
    // Continue parsing if an unknown key is in the dictionary.
    (
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params,except=(a)\r\nNo-Vary-Search: unknown-key\r\nNo-Vary-Search: except=(\"a\")\r\n\r\n",
        &["a"],
        true,
        false,
    ),
];

#[test]
fn parsing_success_from_response_headers() {
    for (
        raw_headers,
        expected_affected_params,
        expected_vary_on_key_order,
        expected_vary_by_default,
    ) in RESPONSE_HEADERS_TESTS.iter().copied()
    {
        let no_vary_search_data =
            parse_headers(raw_headers).unwrap_or_else(|error| panic!("{raw_headers:?}: {error:?}"));
        assert_eq!(
            no_vary_search_data.vary_on_key_order(),
            expected_vary_on_key_order,
            "{raw_headers:?}"
        );
        assert_eq!(
            no_vary_search_data.vary_by_default(),
            expected_vary_by_default,
            "{raw_headers:?}"
        );
        assert_eq!(
            no_vary_search_data.get_affected_params(),
            sorted_strings(expected_affected_params),
            "{raw_headers:?}"
        );
    }
}

fn create_from_raw_headers(raw_headers: &str) -> HttpNoVarySearchData {
    parse_headers(raw_headers).expect("parses")
}

#[test]
fn check_url_equality_with_special_characters() {
    // Use special characters in both `keys` and `values`.
    let percent_encoding: [(&str, &str); 31] = [
        ("!", "%21"),
        ("#", "%23"),
        ("$", "%24"),
        ("%", "%25"),
        ("&", "%26"),
        ("'", "%27"),
        ("(", "%28"),
        (")", "%29"),
        ("*", "%2A"),
        ("+", "%2B"),
        (",", "%2C"),
        ("-", "%2D"),
        (".", "%2E"),
        ("/", "%2F"),
        (":", "%3A"),
        (";", "%3B"),
        ("<", "%3C"),
        ("=", "%3D"),
        (">", "%3E"),
        ("?", "%3F"),
        ("@", "%40"),
        ("[", "%5B"),
        ("]", "%5D"),
        ("^", "%5E"),
        ("_", "%5F"),
        ("`", "%60"),
        ("{", "%7B"),
        ("|", "%7C"),
        ("}", "%7D"),
        ("~", "%7E"),
        ("", ""),
    ];
    let no_vary_search_data = parse_value(r#"params=("c")"#).expect("parses");

    for (key, value) in percent_encoding {
        let request_url = format!("https://a.test/index.html?{value}={value}");
        let cached_url = format!("https://a.test/index.html?c=3&{value}={value}");

        assert!(no_vary_search_data.are_equivalent(&gurl(&request_url), &gurl(&cached_url)));

        let header_value = format!(r#"params, except=("{key}")"#);
        let Ok(no_vary_search_data_special_char) = parse_value(&header_value) else {
            panic!("{header_value}");
        };
        assert!(
            no_vary_search_data_special_char
                .are_equivalent(&gurl(&request_url), &gurl(&cached_url)),
            "request_url = {request_url} cached_url = {cached_url} header_value = {header_value}"
        );
    }
}

const PERCENT_ENCODED_NON_ASCII_KEYS: [(&str, &str); 7] = [
    ("¢", "%C2%A2"),
    ("¢ ¢", "%C2%A2+%C2%A2"),
    ("é 気", "%C3%A9+%E6%B0%97"),
    ("é", "%C3%A9"),
    ("気", "%E6%B0%97"),
    ("ぁ", "%E3%81%81"),
    ("𐨀", "%F0%90%A8%80"),
];

#[test]
fn check_url_equality_with_percent_encoded_non_ascii_characters_except() {
    for (key, value) in PERCENT_ENCODED_NON_ASCII_KEYS {
        let request_url = format!("https://a.test/index.html?{key}=c");
        let cached_url = format!("https://a.test/index.html?c=3&{key}=c");
        let header_value = format!("params, except=(\"{value}\")");

        let Ok(no_vary_search_data_special_char) = parse_value(&header_value) else {
            panic!("{header_value}");
        };
        assert!(
            no_vary_search_data_special_char
                .are_equivalent(&gurl(&request_url), &gurl(&cached_url)),
            "request_url = {request_url} cached_url = {cached_url} header_value = {header_value}"
        );
    }
}

#[test]
fn check_url_equality_with_percent_encoded_non_ascii_characters() {
    for (key, value) in PERCENT_ENCODED_NON_ASCII_KEYS {
        let request_url = format!("https://a.test/index.html?a=2&{key}=c");
        let cached_url = format!("https://a.test/index.html?{key}=d&a=2");
        let header_value = format!("params=(\"{value}\")");

        let Ok(no_vary_search_data_special_char) = parse_value(&header_value) else {
            panic!("{header_value}");
        };
        assert!(
            no_vary_search_data_special_char
                .are_equivalent(&gurl(&request_url), &gurl(&cached_url)),
            "request_url = {request_url} cached_url = {cached_url} header_value = {header_value}"
        );
    }
}

/// One case of `HttpNoVarySearchAreEquivalentParameterizedTest`.
type CompareCase = (&'static str, &'static str, &'static str, bool);

const NO_VARY_SEARCH_COMPARE_TESTS: &[CompareCase] = &[
    // Urls for the same page with the same username but different passwords.
    (
        "https://owner:correct@a.test/index.html?a=2&b=3",
        "https://owner:incorrect@a.test/index.html?a=2&b=3",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params\r\n\r\n",
        false,
    ),
    // Urls for the same page with a different username.
    (
        "https://anonymous@a.test/index.html?a=2&b=3",
        "https://owner@a.test/index.html?a=2&b=3",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params\r\n\r\n",
        false,
    ),
    // Urls for the same origin with a different path.
    (
        "https://a.test/index.html?a=2&b=3",
        "https://a.test/home.html?a=2&b=3",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params\r\n\r\n",
        false,
    ),
    // Urls for the same page with a different protocol.
    (
        "http://a.test/index.html?a=2&b=3",
        "https://a.test/index.html?a=2&b=3",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params\r\n\r\n",
        false,
    ),
    // Urls for different pages without the query and reference part are not equivalent.
    (
        "https://a.test/index.html?a=2&b=3",
        "https://b.test/index.html?b=4&c=5",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params\r\n\r\n",
        false,
    ),
    // Cached page requested again with a different order of query parameters with the same values.
    (
        "https://a.test/index.html?a=2&b=3",
        "https://a.test/index.html?b=3&a=2",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: key-order\r\n\r\n",
        true,
    ),
    // Cached page requested again with a different order of query parameters but different values.
    (
        "https://a.test/index.html?a=2&c=5&b=3",
        "https://a.test/index.html?c=4&b=3&a=2",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: key-order\r\n\r\n",
        false,
    ),
    // Cached page requested again with values in a different order for the query parameters with the same name. Key order is ignored.
    (
        "https://a.test/index.html?d=6&a=4&b=5&b=3&c=5&a=3",
        "https://a.test/index.html?b=5&a=3&a=4&d=6&c=5&b=3",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: key-order\r\n\r\n",
        false,
    ),
    // Cached page requested again with values in the same order for the query parameters with the same name. Key order is ignored.
    (
        "https://a.test/index.html?d=6&a=3&b=5&b=3&c=5&a=4",
        "https://a.test/index.html?b=5&a=3&a=4&d=6&c=5&b=3",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: key-order\r\n\r\n",
        true,
    ),
    // Cached page requested again with a different order of query parameters but with one of the query parameters marked to be ignored.
    (
        "https://a.test/index.html?a=2&c=3&b=2",
        "https://a.test/index.html?a=2&b=2&c=5",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"c\")\r\n\r\n",
        true,
    ),
    // Cached page requested again without any query parameters, but the cached URL's query parameter marked to be ignored.
    (
        "https://a.test/index.html",
        "https://a.test/index.html?a=2",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"a\")\r\n\r\n",
        true,
    ),
    // Cached page requested again with different values for the query parameters that are marked to be ignored. Same value for the query parameter that is marked as to vary.
    (
        "https://a.test/index.html?a=1&b=2&c=3",
        "https://a.test/index.html?b=5&a=3&d=6&c=3",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params, except=(\"c\")\r\n\r\n",
        true,
    ),
    // Cached page requested again with different values for the query parameters that are marked to be ignored. Different value for the query parameter that is marked as to vary.
    (
        "https://a.test/index.html?a=1&b=2&c=5",
        "https://a.test/index.html?b=5&a=3&d=6&c=3",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params, except=(\"c\")\r\n\r\n",
        false,
    ),
    // Cached page requested again with different values for the query parameters that are marked to be ignored. Same values for the query parameters that are marked as to vary.
    (
        "https://a.test/index.html?d=6&a=1&b=2&c=5",
        "https://a.test/index.html?b=5&a=3&d=6&c=5",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params, except=(\"c\" \"d\")\r\n\r\n",
        true,
    ),
    // Cached page requested again with different values for the query parameters that are marked to be ignored. Some query parameters to be ignored appear multiple times in the query.
    (
        "https://a.test/index.html?d=6&a=1&a=2&b=2&b=3&c=5",
        "https://a.test/index.html?b=5&a=3&a=4&d=6&c=5",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params, except=(\"c\" \"d\")\r\n\r\n",
        true,
    ),
    // Cached page requested again with query parameters. All query parameters are marked as to be ignored.
    (
        "https://a.test/index.html?a=1&b=2&c=5",
        "https://a.test/index.html",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params\r\n\r\n",
        true,
    ),
    // Cached page requested again with query parameters. All query parameters are marked as to be ignored. Both request url and cached url have query parameters.
    (
        "https://a.test/index.html?a=1&b=2&c=5",
        "https://a.test/index.html?a=5&b=6&c=8&d=1",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params\r\n\r\n",
        true,
    ),
    // Add test for when the keys are percent encoded.
    (
        "https://a.test/index.html?c+1=3&b+%202=2&a=1&%63%201=2&a=5",
        "https://a.test/index.html?a=1&b%20%202=2&%63%201=3&a=5&c+1=2",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: key-order\r\n\r\n",
        true,
    ),
    // Add test for when there are different representations of a character.
    (
        "https://a.test/index.html?%C3%A9=f&a=2&c=4&é=b",
        "https://a.test/index.html?a=2&é=f&c=4&d=7&é=b",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"d\"), key-order\r\n\r\n",
        true,
    ),
    // Add test for when there are triple code point.
    (
        "https://a.test/index.html?%E3%81%81=f&a=2&c=4&%E3%81%81=b",
        "https://a.test/index.html?a=2&%E3%81%81=f&c=4&d=7&%E3%81%81=b",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"d\"), key-order\r\n\r\n",
        true,
    ),
    // Add test for when there are quadruple code point.
    (
        "https://a.test/index.html?%F0%90%A8%80=%F0%90%A8%80&a=2&c=4&%F0%90%A8%80=b",
        "https://a.test/index.html?a=2&%F0%90%A8%80=%F0%90%A8%80&c=4&d=7&%F0%90%A8%80=b",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"d\"), key-order\r\n\r\n",
        true,
    ),
    // Add test for when there are params with empty values / keys.
    (
        "https://a.test/index.html?a&b&c&a=2&d&=5&=1&=3",
        "https://a.test/index.html?c&d&b&a&=5&=1&a=2&=3",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: key-order\r\n\r\n",
        true,
    ),
    // Add test for when there are params with empty values / keys, an empty key pair missing.
    (
        "https://a.test/index.html?a&b&c&a=2&d&=5&=1&=3",
        "https://a.test/index.html?c&d&b&a&=5&a=2&=3",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: key-order\r\n\r\n",
        false,
    ),
    // Add test when there are params with keys / values that are wrongly escaped.
    (
        "https://a.test/index.html?a=%3&%3=b",
        "https://a.test/index.html?a=%3&c=3&%3=b",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"c\")\r\n\r\n",
        true,
    ),
    // Add test when there is a param with key starting with a percent encoded space (+).
    (
        "https://a.test/index.html?+a=3",
        "https://a.test/index.html?+a=2",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"+a\")\r\n\r\n",
        true,
    ),
    // Add test when there is a param with key starting with a percent encoded space (+) and gets compared with same key without the leading space.
    (
        "https://a.test/index.html?+a=3",
        "https://a.test/index.html?a=2",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"+a\")\r\n\r\n",
        false,
    ),
    // Add test for when there are different representations of the character é and we are ignoring that key.
    (
        "https://a.test/index.html?%C3%A9=g&a=2&c=4&é=b",
        "https://a.test/index.html?a=2&é=f&c=4&d=7&é=b",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"d\" \"%C3%A9\")\r\n\r\n",
        true,
    ),
    // Add test for when there are different representations of the character é and we are not ignoring that key.
    (
        "https://a.test/index.html?%C3%A9=f&a=2&c=4&é=b",
        "https://a.test/index.html?a=2&é=f&c=4&d=7&é=b",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params, except=(\"%C3%A9\")\r\n\r\n",
        true,
    ),
    // Add test for when there are different representations of the character é and we are not ignoring that key.
    (
        "https://a.test/index.html?%C3%A9=g&a=2&c=4&é=b",
        "https://a.test/index.html?a=2&é=f&c=4&d=7&é=b",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params, except=(\"%C3%A9\")\r\n\r\n",
        false,
    ),
    // URLs with different fragments are equivalent when the query parameter is ignored.
    (
        "https://a.test/index.html#ref1",
        "https://a.test/index.html?a=2#ref2",
        "HTTP/1.1 200 OK\r\nNo-Vary-Search: params=(\"a\")\r\n\r\n",
        true,
    ),
];

#[test]
fn http_no_vary_search_are_equivalent_parameterized() {
    for (request_url, cached_url, raw_headers, expected_match) in
        NO_VARY_SEARCH_COMPARE_TESTS.iter().copied()
    {
        let no_vary_search_data = create_from_raw_headers(raw_headers);
        assert_eq!(
            no_vary_search_data.are_equivalent(&gurl(request_url), &gurl(cached_url)),
            expected_match,
            "request_url = {request_url} cached_url = {cached_url} headers = {raw_headers:?} match = {expected_match}"
        );
    }
}

#[test]
fn canonicalize_query() {
    let data = HttpNoVarySearchData::create_from_no_vary_params(&strings(&["rd"]), false);
    let input_query = "q=1&rd=e2f2a976&a&a=+&%61=%62&%c0=%c1&%61=1&a=2&a=5&b=%6&a=%c2%a2&%c2%a2";
    // Because `vary_on_key_order` is false, the canonicalized output is sorted by key.
    // The original order of values is preserved.
    let expected_output = "a=&a= &a=b&a=1&a=2&a=5&a=\u{a2}&b=%256&q=1&\u{a2}=&\u{fffd}=\u{fffd}";
    let url = gurl(&format!("https://example.com/?{input_query}"));
    assert_eq!(data.canonicalize_query(&url), expected_output.as_bytes());
}

/// The URL without its query and fragment, as `ReplaceComponents` clears them.
fn base_url_of(url: &str) -> &str {
    let end = url.find(['?', '#']).unwrap_or(url.len());
    url.get(..end).unwrap_or(url)
}

#[test]
fn http_no_vary_search_results_same_as_are_equivalent() {
    for (request_url, cached_url, raw_headers, expected_match) in
        NO_VARY_SEARCH_COMPARE_TESTS.iter().copied()
    {
        if base_url_of(request_url) != base_url_of(cached_url) {
            // Differing base URLs are not interesting for this test.
            continue;
        }
        let no_vary_search_data = create_from_raw_headers(raw_headers);
        let request_query = no_vary_search_data.canonicalize_query(&gurl(request_url));
        let cached_query = no_vary_search_data.canonicalize_query(&gurl(cached_url));
        if expected_match {
            assert_eq!(
                request_query, cached_query,
                "request_url = {request_url} cached_url = {cached_url}"
            );
        } else {
            assert_ne!(
                request_query, cached_query,
                "request_url = {request_url} cached_url = {cached_url}"
            );
        }
    }
}

#[test]
fn parse_histogram_no_unrecognized_keys() {
    let histograms = Histograms::default();
    let result = HttpNoVarySearchData::parse_from_header_value(
        b"params",
        &FeatureList::default(),
        &histograms,
    );
    assert!(result.is_ok());
    assert_eq!(
        histograms.samples("Net.HttpNoVarySearch.HasUnrecognizedKeys"),
        vec![0]
    );
}

#[test]
fn parse_histogram_unrecognized_keys() {
    let histograms = Histograms::default();
    let result = HttpNoVarySearchData::parse_from_header_value(
        b"params, rainbows",
        &FeatureList::default(),
        &histograms,
    );
    assert!(result.is_ok());
    assert_eq!(
        histograms.samples("Net.HttpNoVarySearch.HasUnrecognizedKeys"),
        vec![1]
    );
}

#[test]
fn comparison_operators() {
    let values: [&str; 8] = [
        "params",
        "key-order",
        "params, key-order",
        r#"params=("a")"#,
        r#"params=("b")"#,
        r#"params, except=("a")"#,
        r#"params, except=("b")"#,
        r#"params, except=("a"), key-order"#,
    ];
    let mut data_vector: Vec<HttpNoVarySearchData> = values
        .iter()
        .map(|value| parse_value(value).expect("parses"))
        .collect();
    // We do not care what the order is, only that it is consistent.
    data_vector.sort();

    // Compare everything to itself.
    for data in &data_vector {
        assert_eq!(data, data);
        assert_eq!(data.cmp(data), std::cmp::Ordering::Equal);
    }
    // Compare everything to everything else.
    for i in 0..data_vector.len() - 1 {
        for j in i + 1..data_vector.len() {
            assert_ne!(data_vector[i], data_vector[j]);
            assert_ne!(data_vector[j], data_vector[i]);
            assert!(data_vector[i] < data_vector[j]);
            assert!(data_vector[j] > data_vector[i]);
        }
    }
}

#[test]
fn serialization_round_trip() {
    for (_, _, raw_headers, _) in NO_VARY_SEARCH_COMPARE_TESTS.iter().copied() {
        let no_vary_search_data = create_from_raw_headers(raw_headers);
        let mut pickle = Pickle::new();
        no_vary_search_data.serialize_to_pickle(&mut pickle);

        // This requires that the whole Pickle is consumed.
        let extracted = HttpNoVarySearchData::from_pickle(&pickle);
        assert_eq!(extracted, Some(no_vary_search_data), "{raw_headers:?}");
    }
}

fn make_bad_pickle(
    magic_number: u32,
    affected_params: &[&str],
    vary_on_key_order: bool,
    vary_by_default: bool,
) -> Pickle {
    let mut result = Pickle::new();
    result.write_u32(magic_number);
    result.write_int(i32::try_from(affected_params.len()).expect("small"));
    for param in affected_params {
        result.write_string(param.as_bytes());
    }
    result.write_bool(vary_on_key_order);
    result.write_bool(vary_by_default);
    result
}

#[test]
fn bad_pickle_verify_fails() {
    // (why_bad, magic_number, affected_params, vary_on_key_order, vary_by_default)
    let cases: [(&str, u32, &[&str], bool, bool); 2] = [
        ("BadMagicNumber", 0xfeeddad0, &[], false, false),
        (
            "DefaultBehavior",
            HttpNoVarySearchData::MAGIC_NUMBER,
            &[],
            true,
            true,
        ),
    ];
    for (why_bad, magic_number, affected_params, vary_on_key_order, vary_by_default) in cases {
        let pickle = make_bad_pickle(
            magic_number,
            affected_params,
            vary_on_key_order,
            vary_by_default,
        );
        assert_eq!(
            HttpNoVarySearchData::from_pickle(&pickle),
            None,
            "{why_bad}"
        );
    }
}

#[test]
fn read_empty_pickle() {
    assert_eq!(HttpNoVarySearchData::from_pickle(&Pickle::new()), None);
}

#[test]
fn has_boolean_params_member() {
    assert!(HttpNoVarySearchData::has_boolean_params_member(b"params"));
    assert!(HttpNoVarySearchData::has_boolean_params_member(
        b"params=?1"
    ));
    assert!(HttpNoVarySearchData::has_boolean_params_member(
        b"params=?0"
    ));
    assert!(HttpNoVarySearchData::has_boolean_params_member(
        b"key-order, params"
    ));
    assert!(!HttpNoVarySearchData::has_boolean_params_member(
        b"key-order"
    ));
    assert!(!HttpNoVarySearchData::has_boolean_params_member(
        br#"params=("a")"#
    ));
    assert!(!HttpNoVarySearchData::has_boolean_params_member(
        br#"params="a""#
    ));
    assert!(!HttpNoVarySearchData::has_boolean_params_member(
        b"not a dictionary"
    ));
}

/// The C++ test checks that `AbslHashValue` is consistent with `==`.
#[test]
fn hash_is_consistent_with_equality() {
    let values = [
        // Two identical objects.
        HttpNoVarySearchData::create_from_no_vary_params(&strings(&["a", "b"]), true),
        HttpNoVarySearchData::create_from_no_vary_params(&strings(&["a", "b"]), true),
        // The order of the params does not matter: they are stored in a sorted set.
        HttpNoVarySearchData::create_from_no_vary_params(&strings(&["b", "a"]), true),
        // Different objects.
        HttpNoVarySearchData::create_from_no_vary_params(&strings(&["a"]), true),
        HttpNoVarySearchData::create_from_no_vary_params(&strings(&["a", "b"]), false),
        HttpNoVarySearchData::create_from_vary_params(&strings(&["a", "b"]), true),
        HttpNoVarySearchData::create_from_vary_params(&strings(&["a", "b"]), false),
        HttpNoVarySearchData::create_from_vary_params(&strings(&["c"]), true),
        // An object with only vary_on_key_order set to false.
        HttpNoVarySearchData::create_from_no_vary_params(&[], false),
        // An object that only varies on one param.
        HttpNoVarySearchData::create_from_vary_params(&strings(&["a"]), true),
    ];
    for (i, left) in values.iter().enumerate() {
        for (j, right) in values.iter().enumerate() {
            if left == right {
                assert_eq!(hash_of(left), hash_of(right), "{i} and {j}");
            }
        }
    }
    // The first two are equal, and the third is equal to them.
    assert_eq!(values[0], values[1]);
    assert_eq!(values[0], values[2]);
    assert_eq!(hash_of(&values[0]), hash_of(&values[2]));
    let distinct: std::collections::BTreeSet<&HttpNoVarySearchData> = values.iter().collect();
    assert_eq!(distinct.len(), 8);
    // Objects that are not equal have different hashes, as the C++ check
    // `VerifyTypeImplementsAbslHashCorrectly` expects.
    let hashes: std::collections::BTreeSet<u64> =
        distinct.iter().map(|data| hash_of(data)).collect();
    assert_eq!(hashes.len(), 8);
}

#[test]
fn describe_for_log() {
    // (header_value, debug_output)
    let cases: [(&str, &str); 5] = [
        (
            r#"params=("a")"#,
            r#"HttpNoVarySearchData{vary_on_key_order: true, vary_by_default: true, affected_params: ["a"]}"#,
        ),
        (
            r#"key-order, params=("a" "b")"#,
            r#"HttpNoVarySearchData{vary_on_key_order: false, vary_by_default: true, affected_params: ["a", "b"]}"#,
        ),
        (
            r#"params, except=("a")"#,
            r#"HttpNoVarySearchData{vary_on_key_order: true, vary_by_default: false, affected_params: ["a"]}"#,
        ),
        (
            r#"key-order, params, except=("a" "b")"#,
            r#"HttpNoVarySearchData{vary_on_key_order: false, vary_by_default: false, affected_params: ["a", "b"]}"#,
        ),
        // The order of `affected_params` is the sorted order.
        (
            r#"params=("b" "alice" "a")"#,
            r#"HttpNoVarySearchData{vary_on_key_order: true, vary_by_default: true, affected_params: ["a", "alice", "b"]}"#,
        ),
    ];
    for (header_value, debug_output) in cases {
        let result = parse_value(header_value);
        assert!(result.is_ok(), "{header_value}");
        let Ok(data) = result else { continue };
        assert_eq!(data.to_string(), debug_output, "{header_value}");
    }
}
