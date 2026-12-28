// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/headers_matcher.{h,cc}`.
//!
//! `MatchHttpRequestHeaders` compares two sets of request headers, ignoring
//! their order and the case of the names, and lists the headers that differ.
//!
//! Differences from the C++:
//! - Header names and values are `Vec<u8>`, as the C++ `std::string` holds
//!   bytes. Comparisons are byte by byte, as `std::string` comparisons are.
//! - The C++ `base::FunctionRef` with a default argument becomes a `&dyn Fn`
//!   argument. Callers that ignore nothing pass `&|_| false`.
//! - `EqualsForTesting` is `equals_for_testing`. The copy and move operations
//!   of the C++ struct are the derived `Clone`.

use net_http_s1::http_request_headers::{HeaderKeyValuePair, HttpRequestHeaders};

/// `network::MismatchedHttpRequestHeader`: a header that differs between two
/// sets of headers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MismatchedHttpRequestHeader {
    /// The lower-cased header name.
    pub lowered_key: Vec<u8>,
    /// The value in `expected`. `None` when `expected` does not have the header.
    pub expected_value: Option<Vec<u8>>,
    /// The value in `actual`. `None` when `actual` does not have the header.
    pub actual_value: Option<Vec<u8>>,
}

impl MismatchedHttpRequestHeader {
    /// The C++ constructor.
    pub fn new(
        lowered_key: Vec<u8>,
        expected_value: Option<Vec<u8>>,
        actual_value: Option<Vec<u8>>,
    ) -> Self {
        Self {
            lowered_key,
            expected_value,
            actual_value,
        }
    }

    /// `EqualsForTesting`: all three fields are equal.
    pub fn equals_for_testing(&self, other: &Self) -> bool {
        self.lowered_key == other.lowered_key
            && self.expected_value == other.expected_value
            && self.actual_value == other.actual_value
    }
}

/// `network::MatchHttpRequestHeadersValueOption`: how header values are compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchHttpRequestHeadersValueOption {
    /// Header values should be exactly the same.
    Equals,
    /// Header values are compared ignoring the case of ASCII letters, as
    /// `base::EqualsCaseInsensitiveASCII` does.
    EqualsCaseInsensitiveAscii,
}

/// `GetNormalizedHeaders`: the headers with lower-cased names, sorted by name.
///
/// The headers are sorted by name. The C++ uses `std::sort`, which does not
/// keep equal elements in order. A header list has no duplicate names, so this
/// does not change the result.
fn get_normalized_headers(headers: &HttpRequestHeaders) -> Vec<HeaderKeyValuePair> {
    let mut normalized: Vec<HeaderKeyValuePair> = headers
        .get_header_vector()
        .iter()
        .map(|header| HeaderKeyValuePair {
            key: header.key.to_ascii_lowercase(),
            value: header.value.clone(),
        })
        .collect();
    normalized.sort_by(|a, b| a.key.cmp(&b.key));
    normalized
}

/// `AreValuesMatching`.
fn are_values_matching(
    expected_value: &[u8],
    actual_value: &[u8],
    value_match_option: MatchHttpRequestHeadersValueOption,
) -> bool {
    match value_match_option {
        MatchHttpRequestHeadersValueOption::Equals => expected_value == actual_value,
        MatchHttpRequestHeadersValueOption::EqualsCaseInsensitiveAscii => {
            expected_value.eq_ignore_ascii_case(actual_value)
        }
    }
}

/// `MatchHttpRequestHeaders`. Compares `expected` and `actual`, and returns the
/// headers that do not match. `should_ignore` is called with each lower-cased
/// header name that has a mismatch, and when it returns true, the mismatch is
/// left out. If no mismatch is found, this returns an empty vector.
pub fn match_http_request_headers(
    expected: &HttpRequestHeaders,
    actual: &HttpRequestHeaders,
    value_match_option: MatchHttpRequestHeadersValueOption,
    should_ignore: &dyn Fn(&[u8]) -> bool,
) -> Vec<MismatchedHttpRequestHeader> {
    let expected_headers = get_normalized_headers(expected);
    let actual_headers = get_normalized_headers(actual);
    let mut mismatched_headers = Vec::new();

    let mut add_mismatch_if_not_ignored =
        |lowered_key: Vec<u8>, expected_value: Option<Vec<u8>>, actual_value: Option<Vec<u8>>| {
            if !should_ignore(&lowered_key) {
                mismatched_headers.push(MismatchedHttpRequestHeader::new(
                    lowered_key,
                    expected_value,
                    actual_value,
                ));
            }
        };

    let mut expected_it = expected_headers.iter().peekable();
    let mut actual_it = actual_headers.iter().peekable();
    while let (Some(expected_header), Some(actual_header)) = (expected_it.peek(), actual_it.peek())
    {
        let expected_key = &expected_header.key;
        let expected_value = &expected_header.value;
        let actual_key = &actual_header.key;
        let actual_value = &actual_header.value;
        if expected_key == actual_key {
            if !are_values_matching(expected_value, actual_value, value_match_option) {
                add_mismatch_if_not_ignored(
                    expected_key.clone(),
                    Some(expected_value.clone()),
                    Some(actual_value.clone()),
                );
            }
            actual_it.next();
            expected_it.next();
        } else if actual_key < expected_key {
            add_mismatch_if_not_ignored(actual_key.clone(), None, Some(actual_value.clone()));
            actual_it.next();
        } else {
            add_mismatch_if_not_ignored(expected_key.clone(), Some(expected_value.clone()), None);
            expected_it.next();
        }
    }
    for actual_header in actual_it {
        add_mismatch_if_not_ignored(
            actual_header.key.clone(),
            None,
            Some(actual_header.value.clone()),
        );
    }
    for expected_header in expected_it {
        add_mismatch_if_not_ignored(
            expected_header.key.clone(),
            Some(expected_header.value.clone()),
            None,
        );
    }
    mismatched_headers
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;

    /// `ShouldIgnoreHelper`: ignores the keys of a set, and counts how often each
    /// key is asked about.
    struct ShouldIgnoreHelper {
        lowered_keys_to_ignore: BTreeSet<Vec<u8>>,
        call_counts: RefCell<BTreeMap<Vec<u8>, i32>>,
    }

    impl ShouldIgnoreHelper {
        fn new(keys: &[&str]) -> Self {
            Self {
                lowered_keys_to_ignore: keys.iter().map(|k| k.as_bytes().to_vec()).collect(),
                call_counts: RefCell::new(BTreeMap::new()),
            }
        }

        fn ask(&self, lowered_key: &[u8]) -> bool {
            *self
                .call_counts
                .borrow_mut()
                .entry(lowered_key.to_vec())
                .or_insert(0) += 1;
            self.lowered_keys_to_ignore.contains(lowered_key)
        }

        /// `VerifyCallCounts`: no key is asked about more than once.
        fn verify_call_counts(&self) {
            for (key, count) in self.call_counts.borrow().iter() {
                assert!(
                    *count <= 1,
                    "Key '{}' was queried {} times.",
                    String::from_utf8_lossy(key),
                    count
                );
            }
        }
    }

    fn headers(pairs: &[(&str, &str)]) -> HttpRequestHeaders {
        let mut headers = HttpRequestHeaders::new();
        for (key, value) in pairs {
            headers.set_header(key.as_bytes(), value.as_bytes());
        }
        headers
    }

    fn mismatch(
        key: &str,
        expected: Option<&str>,
        actual: Option<&str>,
    ) -> MismatchedHttpRequestHeader {
        MismatchedHttpRequestHeader::new(
            key.as_bytes().to_vec(),
            expected.map(|v| v.as_bytes().to_vec()),
            actual.map(|v| v.as_bytes().to_vec()),
        )
    }

    fn never_ignore(_: &[u8]) -> bool {
        false
    }

    #[test]
    fn order_insensitive() {
        let headers1 = headers(&[
            ("name1", "value1"),
            ("name2", "value2"),
            ("name3", "value3"),
        ]);
        let headers2 = headers(&[
            ("name2", "value2"),
            ("name3", "value3"),
            ("name1", "value1"),
        ]);
        assert!(match_http_request_headers(
            &headers1,
            &headers2,
            MatchHttpRequestHeadersValueOption::Equals,
            &never_ignore
        )
        .is_empty());
        assert!(match_http_request_headers(
            &headers1,
            &headers2,
            MatchHttpRequestHeadersValueOption::EqualsCaseInsensitiveAscii,
            &never_ignore
        )
        .is_empty());
    }

    #[test]
    fn key_case_insensitive() {
        let headers1 = headers(&[("NAME1", "value1"), ("name2", "value2")]);
        let headers2 = headers(&[("name1", "value1"), ("name2", "value2")]);
        assert!(match_http_request_headers(
            &headers1,
            &headers2,
            MatchHttpRequestHeadersValueOption::Equals,
            &never_ignore
        )
        .is_empty());
        assert!(match_http_request_headers(
            &headers1,
            &headers2,
            MatchHttpRequestHeadersValueOption::EqualsCaseInsensitiveAscii,
            &never_ignore
        )
        .is_empty());
    }

    #[test]
    fn value_case_difference() {
        let headers1 = headers(&[("name1", "value1"), ("name2", "value2")]);
        let headers2 = headers(&[("name1", "value1"), ("name2", "VALUE2")]);
        {
            // Ignores no keys, just to verify `verify_call_counts`.
            let should_ignore = ShouldIgnoreHelper::new(&[]);
            assert!(!match_http_request_headers(
                &headers1,
                &headers2,
                MatchHttpRequestHeadersValueOption::Equals,
                &|key| should_ignore.ask(key)
            )
            .is_empty());
            should_ignore.verify_call_counts();
        }
        {
            let should_ignore = ShouldIgnoreHelper::new(&[]);
            assert!(match_http_request_headers(
                &headers1,
                &headers2,
                MatchHttpRequestHeadersValueOption::EqualsCaseInsensitiveAscii,
                &|key| should_ignore.ask(key)
            )
            .is_empty());
            should_ignore.verify_call_counts();
        }
    }

    #[test]
    fn mismatched_http_request_header1() {
        let headers1 = headers(&[
            ("name1", "value1"),
            ("name2", "value2"),
            ("name3", "value3"),
            ("name5", "value3"),
        ]);
        let headers2 = headers(&[
            ("name1", "value1"),
            ("name3", "value2"),
            ("name4", "value4"),
            ("name5", "value3"),
        ]);
        {
            let mismatches = match_http_request_headers(
                &headers1,
                &headers2,
                MatchHttpRequestHeadersValueOption::Equals,
                &never_ignore,
            );
            assert_eq!(3, mismatches.len());
            assert!(mismatches[0].equals_for_testing(&mismatch("name2", Some("value2"), None)));
            assert!(mismatches[1].equals_for_testing(&mismatch(
                "name3",
                Some("value3"),
                Some("value2")
            )));
            assert!(mismatches[2].equals_for_testing(&mismatch("name4", None, Some("value4"))));
        }
        {
            let should_ignore = ShouldIgnoreHelper::new(&["name1", "name4"]);
            let mismatches = match_http_request_headers(
                &headers1,
                &headers2,
                MatchHttpRequestHeadersValueOption::Equals,
                &|key| should_ignore.ask(key),
            );
            assert_eq!(2, mismatches.len());
            should_ignore.verify_call_counts();
            assert!(mismatches[0].equals_for_testing(&mismatch("name2", Some("value2"), None)));
            assert!(mismatches[1].equals_for_testing(&mismatch(
                "name3",
                Some("value3"),
                Some("value2")
            )));
        }
    }

    #[test]
    fn mismatched_http_request_header2() {
        let headers1 = headers(&[
            ("name5", "value1"),
            ("name6", "value2"),
            ("name7", "value3"),
        ]);
        let headers2 = headers(&[("name2", "value1")]);
        {
            let mismatches = match_http_request_headers(
                &headers1,
                &headers2,
                MatchHttpRequestHeadersValueOption::Equals,
                &never_ignore,
            );
            assert_eq!(4, mismatches.len());
            assert!(mismatches[0].equals_for_testing(&mismatch("name2", None, Some("value1"))));
            assert!(mismatches[1].equals_for_testing(&mismatch("name5", Some("value1"), None)));
            assert!(mismatches[2].equals_for_testing(&mismatch("name6", Some("value2"), None)));
            assert!(mismatches[3].equals_for_testing(&mismatch("name7", Some("value3"), None)));
        }
        {
            let should_ignore = ShouldIgnoreHelper::new(&["name2", "name6"]);
            let mismatches = match_http_request_headers(
                &headers1,
                &headers2,
                MatchHttpRequestHeadersValueOption::Equals,
                &|key| should_ignore.ask(key),
            );
            assert_eq!(2, mismatches.len());
            should_ignore.verify_call_counts();
            assert!(mismatches[0].equals_for_testing(&mismatch("name5", Some("value1"), None)));
            assert!(mismatches[1].equals_for_testing(&mismatch("name7", Some("value3"), None)));
        }
    }

    #[test]
    fn mismatched_http_request_header3() {
        let headers1 = headers(&[("name5", "value1"), ("name6", "value2")]);
        let headers2 = headers(&[
            ("name2", "value1"),
            ("name6", "value2"),
            ("name7", "value3"),
            ("name8", "value3"),
        ]);
        let mismatches = match_http_request_headers(
            &headers1,
            &headers2,
            MatchHttpRequestHeadersValueOption::Equals,
            &never_ignore,
        );
        assert_eq!(4, mismatches.len());
        assert!(mismatches[0].equals_for_testing(&mismatch("name2", None, Some("value1"))));
        assert!(mismatches[1].equals_for_testing(&mismatch("name5", Some("value1"), None)));
        assert!(mismatches[2].equals_for_testing(&mismatch("name7", None, Some("value3"))));
        assert!(mismatches[3].equals_for_testing(&mismatch("name8", None, Some("value3"))));
    }

    #[test]
    fn mismatched_http_request_header_only_in_actual() {
        let headers1 = HttpRequestHeaders::new();
        let headers2 = headers(&[
            ("name1", "value1"),
            ("name2", "value2"),
            ("name3", "value3"),
        ]);
        {
            let mismatches = match_http_request_headers(
                &headers1,
                &headers2,
                MatchHttpRequestHeadersValueOption::Equals,
                &never_ignore,
            );
            assert_eq!(3, mismatches.len());
            assert!(mismatches[0].equals_for_testing(&mismatch("name1", None, Some("value1"))));
            assert!(mismatches[1].equals_for_testing(&mismatch("name2", None, Some("value2"))));
            assert!(mismatches[2].equals_for_testing(&mismatch("name3", None, Some("value3"))));
        }
        {
            let should_ignore = ShouldIgnoreHelper::new(&["name1", "name3"]);
            let mismatches = match_http_request_headers(
                &headers1,
                &headers2,
                MatchHttpRequestHeadersValueOption::Equals,
                &|key| should_ignore.ask(key),
            );
            assert_eq!(1, mismatches.len());
            should_ignore.verify_call_counts();
            assert!(mismatches[0].equals_for_testing(&mismatch("name2", None, Some("value2"))));
        }
    }

    #[test]
    fn mismatched_http_request_header_only_in_expected() {
        let headers1 = headers(&[
            ("name1", "value1"),
            ("name2", "value2"),
            ("name3", "value3"),
        ]);
        let headers2 = HttpRequestHeaders::new();
        {
            let mismatches = match_http_request_headers(
                &headers1,
                &headers2,
                MatchHttpRequestHeadersValueOption::Equals,
                &never_ignore,
            );
            assert_eq!(3, mismatches.len());
            assert!(mismatches[0].equals_for_testing(&mismatch("name1", Some("value1"), None)));
            assert!(mismatches[1].equals_for_testing(&mismatch("name2", Some("value2"), None)));
            assert!(mismatches[2].equals_for_testing(&mismatch("name3", Some("value3"), None)));
        }
        {
            let should_ignore = ShouldIgnoreHelper::new(&["name2"]);
            let mismatches = match_http_request_headers(
                &headers1,
                &headers2,
                MatchHttpRequestHeadersValueOption::Equals,
                &|key| should_ignore.ask(key),
            );
            assert_eq!(2, mismatches.len());
            should_ignore.verify_call_counts();
            assert!(mismatches[0].equals_for_testing(&mismatch("name1", Some("value1"), None)));
            assert!(mismatches[1].equals_for_testing(&mismatch("name3", Some("value3"), None)));
        }
    }
}
