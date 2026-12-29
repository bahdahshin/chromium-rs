// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/http_request_headers_update_params.{h,cc}`.
//!
//! The header names are kept as bytes, as `net::HttpRequestHeaders` keeps them.

use net_http_s1::http_request_headers::HttpRequestHeaders;

/// `network::HttpRequestHeadersUpdateParams`. The C++ class is move-only; in
/// Rust it is moved by value, and `Clone` is not derived because the C++ copy
/// constructor is deleted.
#[derive(Debug, Default)]
pub struct HttpRequestHeadersUpdateParams {
    /// The header names to remove from both header sets.
    pub removed_headers: Vec<Vec<u8>>,
    pub modified_headers: HttpRequestHeaders,
    pub modified_cors_exempt_headers: HttpRequestHeaders,
}

impl HttpRequestHeadersUpdateParams {
    /// `Apply`: applies this update to `headers` and `cors_exempt_headers`.
    pub fn apply(
        &self,
        headers: &mut HttpRequestHeaders,
        cors_exempt_headers: &mut HttpRequestHeaders,
    ) {
        for removed_header in &self.removed_headers {
            headers.remove_header(removed_header);
            cors_exempt_headers.remove_header(removed_header);
        }
        headers.merge_from(&self.modified_headers);
        cors_exempt_headers.merge_from(&self.modified_cors_exempt_headers);
    }

    /// `ApplyAndReturnInverse`: applies this update, and returns the update
    /// that reverts it.
    #[must_use]
    pub fn apply_and_return_inverse(
        &self,
        headers: &mut HttpRequestHeaders,
        cors_exempt_headers: &mut HttpRequestHeaders,
    ) -> HttpRequestHeadersUpdateParams {
        let inverse = self.inverse(headers, cors_exempt_headers);
        self.apply(headers, cors_exempt_headers);
        inverse
    }

    /// `MergeFrom`: merges `other` into `self`, member by member. This is not
    /// a composition of the two sets of changes.
    pub fn merge_from(&mut self, other: HttpRequestHeadersUpdateParams) {
        for removed_header in other.removed_headers {
            if !self.removed_headers.contains(&removed_header) {
                self.removed_headers.push(removed_header);
            }
        }
        self.modified_headers.merge_from(&other.modified_headers);
        self.modified_cors_exempt_headers
            .merge_from(&other.modified_cors_exempt_headers);
    }

    /// `MergeFromInChain`: afterwards, `MergeFromInChain(other); Apply()` is
    /// the same as `Apply()` followed by `other.Apply()`.
    ///
    /// The C++ guard for `a.MergeFromInChain(a)` is not needed: Rust does not
    /// allow `other` to alias `self`.
    pub fn merge_from_in_chain(&mut self, other: &HttpRequestHeadersUpdateParams) {
        for removed_header in &other.removed_headers {
            self.remove_header(removed_header);
        }
        self.modified_headers.merge_from(&other.modified_headers);
        self.modified_cors_exempt_headers
            .merge_from(&other.modified_cors_exempt_headers);
    }

    /// `SetHeader`: after `Apply()`, `headers` has `key` set to `value`.
    pub fn set_header(&mut self, key: &[u8], value: &[u8]) {
        self.modified_headers.set_header(key, value);
    }

    /// `SetCorsExemptHeader`: after `Apply()`, `cors_exempt_headers` has
    /// `key` set to `value`.
    pub fn set_cors_exempt_header(&mut self, key: &[u8], value: &[u8]) {
        self.modified_cors_exempt_headers.set_header(key, value);
    }

    /// `RemoveHeader`: after `Apply()`, `key` is removed from both header
    /// sets. The name is recorded in `removed_headers` once, compared without
    /// regard to ASCII case.
    pub fn remove_header(&mut self, key: &[u8]) {
        self.modified_headers.remove_header(key);
        self.modified_cors_exempt_headers.remove_header(key);
        if !self
            .removed_headers
            .iter()
            .any(|header| header.eq_ignore_ascii_case(key))
        {
            self.removed_headers.push(key.to_vec());
        }
    }

    /// `Clear`.
    pub fn clear(&mut self) {
        self.removed_headers.clear();
        self.modified_headers.clear();
        self.modified_cors_exempt_headers.clear();
    }

    /// `Inverse`: the update that restores every header this update touches
    /// to its state in `headers` and `cors_exempt_headers`.
    fn inverse(
        &self,
        headers: &HttpRequestHeaders,
        cors_exempt_headers: &HttpRequestHeaders,
    ) -> HttpRequestHeadersUpdateParams {
        let mut result = HttpRequestHeadersUpdateParams::default();
        for key in &self.removed_headers {
            restore(&mut result, headers, cors_exempt_headers, key);
        }
        for header in self.modified_headers.get_header_vector() {
            restore(&mut result, headers, cors_exempt_headers, &header.key);
        }
        for header in self.modified_cors_exempt_headers.get_header_vector() {
            restore(&mut result, headers, cors_exempt_headers, &header.key);
        }
        result
    }
}

/// The `restore` lambda of `Inverse`: for one key, records in `result` how to
/// put back its value in both header sets.
fn restore(
    result: &mut HttpRequestHeadersUpdateParams,
    headers: &HttpRequestHeaders,
    cors_exempt_headers: &HttpRequestHeaders,
    key: &[u8],
) {
    let old_value = headers.get_header(key);
    let old_cors_exempt_value = cors_exempt_headers.get_header(key);
    if old_value.is_none() || old_cors_exempt_value.is_none() {
        result.remove_header(key);
    }
    if let Some(old_value) = old_value {
        result.set_header(key, &old_value);
    }
    if let Some(old_cors_exempt_value) = old_cors_exempt_value {
        result.set_cors_exempt_header(key, &old_cors_exempt_value);
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    const KEY1: &[u8] = b"Header-1";
    const KEY2: &[u8] = b"Header-2";

    /// `MatchHttpRequestHeaders(expected, actual, kEquals)`: the same names
    /// (case-insensitively) with the same values, in any order.
    fn assert_headers_match(expected: &HttpRequestHeaders, actual: &HttpRequestHeaders) {
        let expected_pairs = expected.get_header_vector();
        let actual_pairs = actual.get_header_vector();
        assert_eq!(
            expected_pairs.len(),
            actual_pairs.len(),
            "expected {expected:?}, got {actual:?}"
        );
        for header in expected_pairs {
            assert_eq!(
                actual.get_header(&header.key),
                Some(header.value.clone()),
                "expected {expected:?}, got {actual:?}"
            );
        }
    }

    fn header_value(headers: &HttpRequestHeaders, key: &[u8]) -> Option<Vec<u8>> {
        headers.get_header(key)
    }

    fn concat(prefix: &str, suffix: &str) -> String {
        format!("{prefix}{suffix}")
    }

    fn clone_update_params(
        params: &HttpRequestHeadersUpdateParams,
    ) -> HttpRequestHeadersUpdateParams {
        HttpRequestHeadersUpdateParams {
            removed_headers: params.removed_headers.clone(),
            modified_headers: params.modified_headers.clone(),
            modified_cors_exempt_headers: params.modified_cors_exempt_headers.clone(),
        }
    }

    fn generate_all_two_key_http_request_headers(value_prefix: &str) -> Vec<HttpRequestHeaders> {
        let mut result = Vec::with_capacity(4);
        for has_k1 in [false, true] {
            for has_k2 in [false, true] {
                let mut headers = HttpRequestHeaders::new();
                if has_k1 {
                    headers.set_header(KEY1, concat(value_prefix, "-1").as_bytes());
                }
                if has_k2 {
                    headers.set_header(KEY2, concat(value_prefix, "-2").as_bytes());
                }
                result.push(headers);
            }
        }
        result
    }

    fn generate_all_two_key_update_params(
        value_prefix: &str,
    ) -> Vec<HttpRequestHeadersUpdateParams> {
        let all_removed: Vec<Vec<Vec<u8>>> = vec![
            vec![],
            vec![KEY1.to_vec()],
            vec![KEY2.to_vec()],
            vec![KEY1.to_vec(), KEY2.to_vec()],
        ];
        let all_modified = generate_all_two_key_http_request_headers(&concat(value_prefix, "-mod"));
        let all_cors = generate_all_two_key_http_request_headers(&concat(value_prefix, "-cors"));
        let mut result = Vec::with_capacity(64);
        for removed in &all_removed {
            for modified in &all_modified {
                for cors in &all_cors {
                    result.push(HttpRequestHeadersUpdateParams {
                        removed_headers: removed.clone(),
                        modified_headers: modified.clone(),
                        modified_cors_exempt_headers: cors.clone(),
                    });
                }
            }
        }
        result
    }

    fn generate_all_one_key_http_request_headers(value_prefix: &str) -> Vec<HttpRequestHeaders> {
        let mut result = Vec::with_capacity(2);
        // Empty update.
        result.push(HttpRequestHeaders::new());
        // Update of key 1.
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(KEY1, concat(value_prefix, "-1").as_bytes());
        result.push(headers);
        result
    }

    fn generate_all_one_key_update_params(
        value_prefix: &str,
    ) -> Vec<HttpRequestHeadersUpdateParams> {
        let all_removed: Vec<Vec<Vec<u8>>> = vec![vec![], vec![KEY1.to_vec()]];
        let all_modified = generate_all_one_key_http_request_headers(&concat(value_prefix, "-mod"));
        let all_cors = generate_all_one_key_http_request_headers(&concat(value_prefix, "-cors"));
        let mut result = Vec::with_capacity(8);
        for removed in &all_removed {
            for modified in &all_modified {
                for cors in &all_cors {
                    result.push(HttpRequestHeadersUpdateParams {
                        removed_headers: removed.clone(),
                        modified_headers: modified.clone(),
                        modified_cors_exempt_headers: cors.clone(),
                    });
                }
            }
        }
        result
    }

    fn headers_with(pairs: &[(&str, &str)]) -> HttpRequestHeaders {
        let mut headers = HttpRequestHeaders::new();
        for (key, value) in pairs {
            headers.set_header(key.as_bytes(), value.as_bytes());
        }
        headers
    }

    fn params_with_removed(removed: &[&str]) -> HttpRequestHeadersUpdateParams {
        HttpRequestHeadersUpdateParams {
            removed_headers: removed.iter().map(|s| s.as_bytes().to_vec()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn clear() {
        let mut params = HttpRequestHeadersUpdateParams {
            removed_headers: vec![b"Header-A".to_vec()],
            ..Default::default()
        };
        params.modified_headers.set_header(b"Header-B", b"value-b");
        params
            .modified_cors_exempt_headers
            .set_header(b"Header-C", b"value-c");
        params.clear();
        assert!(params.removed_headers.is_empty());
        assert!(params.modified_headers.is_empty());
        assert!(params.modified_cors_exempt_headers.is_empty());
    }

    #[test]
    fn apply_empty_params() {
        let mut headers = headers_with(&[("Header-A", "value-a")]);
        let mut cors_exempt_headers = headers_with(&[("Header-B", "value-b")]);
        let original_headers = headers.clone();
        let original_cors = cors_exempt_headers.clone();
        let params = HttpRequestHeadersUpdateParams::default();
        params.apply(&mut headers, &mut cors_exempt_headers);
        assert_eq!(headers.to_bytes(), original_headers.to_bytes());
        assert_eq!(cors_exempt_headers.to_bytes(), original_cors.to_bytes());
    }

    #[test]
    fn apply_removed_headers() {
        let mut headers = headers_with(&[("Header-A", "value-a"), ("Header-B", "value-b")]);
        let mut cors_exempt_headers =
            headers_with(&[("Header-B", "cors-value-b"), ("Header-C", "value-c")]);
        let params = params_with_removed(&["Header-B", "Header-Non-Existent"]);
        params.apply(&mut headers, &mut cors_exempt_headers);
        assert!(headers.has_header(b"Header-A"));
        assert!(!headers.has_header(b"Header-B"));
        assert!(!cors_exempt_headers.has_header(b"Header-B"));
        assert!(cors_exempt_headers.has_header(b"Header-C"));
    }

    #[test]
    fn apply_modified_headers() {
        let mut headers = headers_with(&[("Header-A", "old-a")]);
        let mut cors_exempt_headers = headers_with(&[("Header-B", "old-b")]);
        let mut params = HttpRequestHeadersUpdateParams::default();
        params.modified_headers.set_header(b"Header-A", b"new-a");
        params.modified_headers.set_header(b"Header-C", b"new-c");
        params
            .modified_cors_exempt_headers
            .set_header(b"Header-B", b"new-b");
        params
            .modified_cors_exempt_headers
            .set_header(b"Header-D", b"new-d");
        params.apply(&mut headers, &mut cors_exempt_headers);
        assert_eq!(header_value(&headers, b"Header-A"), Some(b"new-a".to_vec()));
        assert_eq!(header_value(&headers, b"Header-C"), Some(b"new-c".to_vec()));
        assert!(!headers.has_header(b"Header-B"));
        assert!(!headers.has_header(b"Header-D"));
        assert_eq!(
            header_value(&cors_exempt_headers, b"Header-B"),
            Some(b"new-b".to_vec())
        );
        assert_eq!(
            header_value(&cors_exempt_headers, b"Header-D"),
            Some(b"new-d".to_vec())
        );
        assert!(!cors_exempt_headers.has_header(b"Header-A"));
        assert!(!cors_exempt_headers.has_header(b"Header-C"));
    }

    #[test]
    fn is_case_insensitive() {
        let mut headers = headers_with(&[("Header-A", "value-a"), ("Header-B", "value-b")]);
        let mut cors_exempt_headers =
            headers_with(&[("Header-B", "cors-value-b"), ("Header-C", "value-c")]);
        let mut params = params_with_removed(&["header-b"]);
        params.modified_headers.set_header(b"header-a", b"new-a");
        params
            .modified_cors_exempt_headers
            .set_header(b"header-c", b"new-c");
        params.apply(&mut headers, &mut cors_exempt_headers);
        assert_eq!(header_value(&headers, b"Header-A"), Some(b"new-a".to_vec()));
        assert!(!headers.has_header(b"Header-B"));
        assert!(!cors_exempt_headers.has_header(b"Header-B"));
        assert_eq!(
            header_value(&cors_exempt_headers, b"Header-C"),
            Some(b"new-c".to_vec())
        );
    }

    #[test]
    fn apply_removal_before_modification() {
        // If the same header is in removed_headers and modified_headers, the
        // removal happens first, so the modified value persists.
        let mut headers = headers_with(&[("Header-A", "old-a")]);
        let mut cors_exempt_headers = headers_with(&[("Header-B", "old-b")]);
        let mut params = params_with_removed(&["Header-A", "Header-B"]);
        params.modified_headers.set_header(b"Header-A", b"new-a");
        params
            .modified_cors_exempt_headers
            .set_header(b"Header-B", b"new-b");
        params.apply(&mut headers, &mut cors_exempt_headers);
        assert_eq!(header_value(&headers, b"Header-A"), Some(b"new-a".to_vec()));
        assert!(!headers.has_header(b"Header-B"));
        assert_eq!(
            header_value(&cors_exempt_headers, b"Header-B"),
            Some(b"new-b".to_vec())
        );
        assert!(!cors_exempt_headers.has_header(b"Header-A"));
    }

    #[test]
    fn merge_from() {
        let mut a = params_with_removed(&["Removed-A", "Removed-Shared"]);
        a.modified_headers.set_header(b"Set-A", b"val-a");
        a.modified_headers
            .set_header(b"Set-Shared", b"val-shared-a");
        a.modified_cors_exempt_headers
            .set_header(b"Set-Cors-A", b"val-cors-a");
        a.modified_cors_exempt_headers
            .set_header(b"Set-Cors-Shared", b"val-cors-shared-a");
        let mut b = params_with_removed(&["Removed-Shared", "Removed-B"]);
        b.modified_headers.set_header(b"Set-B", b"val-b");
        b.modified_headers
            .set_header(b"Set-Shared", b"val-shared-b");
        b.modified_cors_exempt_headers
            .set_header(b"Set-Cors-B", b"val-cors-b");
        b.modified_cors_exempt_headers
            .set_header(b"Set-Cors-Shared", b"val-cors-shared-b");
        a.merge_from(b);
        assert_eq!(
            a.removed_headers,
            vec![
                b"Removed-A".to_vec(),
                b"Removed-Shared".to_vec(),
                b"Removed-B".to_vec()
            ]
        );
        assert_eq!(
            header_value(&a.modified_headers, b"Set-A"),
            Some(b"val-a".to_vec())
        );
        assert_eq!(
            header_value(&a.modified_headers, b"Set-Shared"),
            Some(b"val-shared-b".to_vec())
        );
        assert_eq!(
            header_value(&a.modified_headers, b"Set-B"),
            Some(b"val-b".to_vec())
        );
        assert_eq!(
            header_value(&a.modified_cors_exempt_headers, b"Set-Cors-A"),
            Some(b"val-cors-a".to_vec())
        );
        assert_eq!(
            header_value(&a.modified_cors_exempt_headers, b"Set-Cors-Shared"),
            Some(b"val-cors-shared-b".to_vec())
        );
        assert_eq!(
            header_value(&a.modified_cors_exempt_headers, b"Set-Cors-B"),
            Some(b"val-cors-b".to_vec())
        );
    }

    #[test]
    fn merge_from_in_chain_equivalence() {
        // `a.MergeFromInChain(b); a.Apply(h, c);` is equivalent to
        // `a.Apply(h, c); b.Apply(h, c);` for all combinations of one key.
        let all_initial_headers = generate_all_one_key_http_request_headers("initial");
        let all_initial_cors = generate_all_one_key_http_request_headers("initial-cors");
        let all_updates_a = generate_all_one_key_update_params("a");
        let all_updates_b = generate_all_one_key_update_params("b");
        for initial_headers in &all_initial_headers {
            for initial_cors in &all_initial_cors {
                for a in &all_updates_a {
                    for b in &all_updates_b {
                        let mut seq_headers = initial_headers.clone();
                        let mut seq_cors = initial_cors.clone();
                        a.apply(&mut seq_headers, &mut seq_cors);
                        b.apply(&mut seq_headers, &mut seq_cors);

                        let mut chained = clone_update_params(a);
                        chained.merge_from_in_chain(b);
                        let mut chain_headers = initial_headers.clone();
                        let mut chain_cors = initial_cors.clone();
                        chained.apply(&mut chain_headers, &mut chain_cors);
                        assert_eq!(chain_headers.to_bytes(), seq_headers.to_bytes());
                        assert_eq!(chain_cors.to_bytes(), seq_cors.to_bytes());
                    }
                }
            }
        }
    }

    #[test]
    fn merge_from_in_chain_is_case_insensitive() {
        let mut a = HttpRequestHeadersUpdateParams::default();
        a.modified_headers.set_header(b"X-A", b"value-1");
        a.modified_cors_exempt_headers
            .set_header(b"X-B", b"value-2");
        a.removed_headers = vec![b"X-C".to_vec()];
        let original_headers = a.modified_headers.to_bytes();
        let original_cors = a.modified_cors_exempt_headers.to_bytes();
        let mut b = HttpRequestHeadersUpdateParams::default();
        b.modified_headers.set_header(b"x-a", b"value-1");
        b.modified_cors_exempt_headers
            .set_header(b"x-b", b"value-2");
        b.removed_headers = vec![b"x-c".to_vec()];
        a.merge_from_in_chain(&b);
        assert_eq!(a.modified_headers.to_bytes(), original_headers);
        assert_eq!(a.modified_cors_exempt_headers.to_bytes(), original_cors);
        assert_eq!(a.removed_headers, vec![b"X-C".to_vec()]);
    }

    #[test]
    fn apply_and_return_inverse_applies_the_update() {
        // `ApplyAndReturnInverse()` does the same as `Apply()`.
        let all_initial_headers = generate_all_two_key_http_request_headers("initial");
        let all_initial_cors = generate_all_two_key_http_request_headers("initial-cors");
        let all_updates = generate_all_two_key_update_params("update");
        for initial_headers in &all_initial_headers {
            for initial_cors in &all_initial_cors {
                for params in &all_updates {
                    let mut headers = initial_headers.clone();
                    let mut cors_exempt = initial_cors.clone();
                    let mut expected_headers = initial_headers.clone();
                    let mut expected_cors_exempt = initial_cors.clone();
                    params.apply(&mut expected_headers, &mut expected_cors_exempt);
                    // The inverse is tested separately.
                    let _inverse = params.apply_and_return_inverse(&mut headers, &mut cors_exempt);
                    assert_headers_match(&expected_headers, &headers);
                    assert_headers_match(&expected_cors_exempt, &cors_exempt);
                }
            }
        }
    }

    #[test]
    fn inverse_leaves_headers_unchanged() {
        // Applying the inverse from `ApplyAndReturnInverse()` restores the headers.
        let all_initial_headers = generate_all_two_key_http_request_headers("initial");
        let all_initial_cors = generate_all_two_key_http_request_headers("initial-cors");
        let all_updates = generate_all_two_key_update_params("update");
        for initial_headers in &all_initial_headers {
            for initial_cors in &all_initial_cors {
                for params in &all_updates {
                    let mut headers = initial_headers.clone();
                    let mut cors_exempt = initial_cors.clone();
                    let inverse = params.apply_and_return_inverse(&mut headers, &mut cors_exempt);
                    inverse.apply(&mut headers, &mut cors_exempt);
                    assert_headers_match(initial_headers, &headers);
                    assert_headers_match(initial_cors, &cors_exempt);
                }
            }
        }
    }

    #[test]
    fn set_header() {
        let mut headers = headers_with(&[("Header-A", "initial-a"), ("Header-B", "initial-b")]);
        let mut cors_exempt_headers = headers_with(&[("Header-A", "initial-cors-a")]);
        let mut params = HttpRequestHeadersUpdateParams::default();
        params.set_header(b"Header-A", b"value-a");
        params.apply(&mut headers, &mut cors_exempt_headers);
        assert_eq!(
            header_value(&headers, b"Header-A"),
            Some(b"value-a".to_vec())
        );
        assert_eq!(
            header_value(&headers, b"Header-B"),
            Some(b"initial-b".to_vec())
        );
        assert_eq!(
            header_value(&cors_exempt_headers, b"Header-A"),
            Some(b"initial-cors-a".to_vec())
        );
    }

    #[test]
    fn set_header_does_not_revert_removal_of_cors_exempt_header() {
        let mut headers = headers_with(&[("Header-A", "initial-a")]);
        let mut cors_exempt_headers = headers_with(&[("Header-A", "initial-cors-a")]);
        let mut params = params_with_removed(&["Header-A"]);
        params.set_header(b"Header-A", b"value-a");
        params.apply(&mut headers, &mut cors_exempt_headers);
        assert_eq!(
            header_value(&headers, b"Header-A"),
            Some(b"value-a".to_vec())
        );
        assert!(!cors_exempt_headers.has_header(b"Header-A"));
    }

    #[test]
    fn set_cors_exempt_header() {
        let mut headers = headers_with(&[("Header-A", "initial-a")]);
        let mut cors_exempt_headers =
            headers_with(&[("Cors-A", "initial-cors-a"), ("Cors-B", "initial-cors-b")]);
        let mut params = HttpRequestHeadersUpdateParams::default();
        params.set_cors_exempt_header(b"Cors-A", b"cors-value-a");
        params.apply(&mut headers, &mut cors_exempt_headers);
        assert_eq!(
            header_value(&headers, b"Header-A"),
            Some(b"initial-a".to_vec())
        );
        assert!(!headers.has_header(b"Cors-A"));
        assert_eq!(
            header_value(&cors_exempt_headers, b"Cors-A"),
            Some(b"cors-value-a".to_vec())
        );
        assert_eq!(
            header_value(&cors_exempt_headers, b"Cors-B"),
            Some(b"initial-cors-b".to_vec())
        );
    }

    #[test]
    fn set_cors_exempt_header_does_not_revert_removal_of_header() {
        let mut headers = headers_with(&[("Header-A", "initial-a")]);
        let mut cors_exempt_headers = headers_with(&[("Header-A", "initial-cors-a")]);
        let mut params = params_with_removed(&["Header-A"]);
        params.set_cors_exempt_header(b"Header-A", b"value-cors-a");
        params.apply(&mut headers, &mut cors_exempt_headers);
        assert_eq!(
            header_value(&cors_exempt_headers, b"Header-A"),
            Some(b"value-cors-a".to_vec())
        );
        assert!(!headers.has_header(b"Header-A"));
    }

    #[test]
    fn remove_header_does_not_add_duplicates_regardless_of_casing() {
        let mut params = params_with_removed(&["Header-A"]);
        // Calling RemoveHeader several times, with other casing, does not
        // duplicate the entry in removed_headers.
        params.remove_header(b"Header-A");
        params.remove_header(b"header-a");
        params.remove_header(b"HEADER-A");
        params.remove_header(b"hEaDeR-A");
        assert_eq!(params.removed_headers, vec![b"Header-A".to_vec()]);
    }

    #[test]
    fn remove_header() {
        let mut headers = headers_with(&[
            ("Delete-Shared-A", "old-a"),
            ("Delete-Header-B", "old-b"),
            ("Keep-Header-C", "old-c"),
        ]);
        let mut cors_exempt_headers = headers_with(&[
            ("Delete-Shared-A", "cors-a"),
            ("Delete-Cors-D", "cors-d"),
            ("Keep-Cors-E", "cors-e"),
        ]);
        let mut params = HttpRequestHeadersUpdateParams::default();
        params.remove_header(b"Delete-Shared-A");
        params.remove_header(b"Delete-Header-B");
        params.remove_header(b"Delete-Cors-D");
        params.apply(&mut headers, &mut cors_exempt_headers);
        assert!(!headers.has_header(b"Delete-Shared-A"));
        assert!(!headers.has_header(b"Delete-Header-B"));
        assert_eq!(
            header_value(&headers, b"Keep-Header-C"),
            Some(b"old-c".to_vec())
        );
        assert!(!cors_exempt_headers.has_header(b"Delete-Shared-A"));
        assert!(!cors_exempt_headers.has_header(b"Delete-Cors-D"));
        assert_eq!(
            header_value(&cors_exempt_headers, b"Keep-Cors-E"),
            Some(b"cors-e".to_vec())
        );
    }

    #[test]
    fn set_header_then_remove_header() {
        let mut headers = headers_with(&[("Header-A", "old-a")]);
        let mut cors_exempt_headers = headers_with(&[("Cors-A", "cors-a")]);
        let mut params = HttpRequestHeadersUpdateParams::default();
        params.set_header(b"Header-A", b"new-a");
        params.set_cors_exempt_header(b"Cors-A", b"new-cors-a");
        params.remove_header(b"Header-A");
        params.remove_header(b"Cors-A");
        params.apply(&mut headers, &mut cors_exempt_headers);
        assert!(!headers.has_header(b"Header-A"));
        assert!(!cors_exempt_headers.has_header(b"Cors-A"));
    }

    #[test]
    fn remove_header_then_set_header() {
        let mut headers = headers_with(&[("Header-A", "old-a"), ("Shared-A", "shared-a")]);
        let mut cors_exempt_headers =
            headers_with(&[("Cors-A", "cors-a"), ("Shared-A", "shared-cors-a")]);
        let mut params = HttpRequestHeadersUpdateParams::default();
        params.remove_header(b"Header-A");
        params.remove_header(b"Cors-A");
        params.remove_header(b"Shared-A");
        params.set_header(b"Header-A", b"new-a");
        params.set_cors_exempt_header(b"Cors-A", b"new-cors-a");
        params.apply(&mut headers, &mut cors_exempt_headers);
        assert_eq!(header_value(&headers, b"Header-A"), Some(b"new-a".to_vec()));
        assert!(!headers.has_header(b"Shared-A"));
        assert_eq!(
            header_value(&cors_exempt_headers, b"Cors-A"),
            Some(b"new-cors-a".to_vec())
        );
        assert!(!cors_exempt_headers.has_header(b"Shared-A"));
    }
}
