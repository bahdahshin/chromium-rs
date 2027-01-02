// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net/base/url_search_params.h` and `.cc`: the query parameters of a URL,
//! unescaped, in the order of the URL, with sorting and deletion by name.

use std::collections::BTreeSet;

use net_base_s1::url_util::{unescape_percent_encoded_url, QueryIterator};
use url_s2::gurl::GURL;

/// `UrlSearchParams`: a list of `(key, value)` pairs of the query of a URL.
///
/// Keys and values are percent-decoded, and `+` is a space. The decoding is
/// UTF-8, so the pairs are `String`s.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlSearchParams {
    /// The pairs of the query, in the order of the URL.
    params: Vec<(String, String)>,
}

impl UrlSearchParams {
    /// Parses the query of `url`. A URL without a query gives no pairs.
    pub fn new(url: &GURL) -> Self {
        let mut params = Vec::new();
        let mut iterator = QueryIterator::new(url);
        while !iterator.is_at_end() {
            // The query of a valid GURL is ASCII: non-ASCII bytes are escaped
            // when the URL is canonicalized, so the lossy conversion is exact.
            let key = String::from_utf8_lossy(iterator.get_key()).into_owned();
            let value = String::from_utf8_lossy(iterator.get_value()).into_owned();
            params.push((
                unescape_percent_encoded_url(&key),
                unescape_percent_encoded_url(&value),
            ));
            iterator.advance();
        }
        Self { params }
    }

    /// Stable sort of the pairs by key. Pairs with the same key keep their
    /// order from the URL.
    pub fn sort(&mut self) {
        // The keys are unescaped, so comparing the UTF-8 bytes is the same as
        // the C++ string comparison.
        self.params.sort_by(|a, b| a.0.cmp(&b.0));
    }

    /// Deletes all pairs whose key is in `names`.
    pub fn delete_all_with_names(&mut self, names: &BTreeSet<String>) {
        self.params.retain(|(key, _)| !names.contains(key));
    }

    /// Deletes all pairs whose key is not in `names`.
    pub fn delete_all_except_with_names(&mut self, names: &BTreeSet<String>) {
        self.params.retain(|(key, _)| names.contains(key));
    }

    /// The pairs, in their current order.
    pub fn params(&self) -> &[(String, String)] {
        &self.params
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    fn pairs(params: &UrlSearchParams) -> Vec<(&str, &str)> {
        params
            .params()
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect()
    }

    fn names(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parse_all_search_params() {
        let search_params = UrlSearchParams::new(&gurl("https://a.test/index.html?a=1&b=2&c=3"));
        assert_eq!(pairs(&search_params), [("a", "1"), ("b", "2"), ("c", "3")]);
    }

    #[test]
    fn parse_search_param_unescape_value() {
        let search_params = UrlSearchParams::new(&gurl(r"https://a.test/index.html?a=a%20b%20c"));
        assert_eq!(search_params.params().len(), 1);
        assert_eq!(search_params.params()[0].1, "a b c");
    }

    #[test]
    fn delete_one_search_params() {
        let mut search_params =
            UrlSearchParams::new(&gurl("https://a.test/index.html?a=1&b=2&c=3"));
        search_params.delete_all_with_names(&names(&["b"]));
        assert_eq!(pairs(&search_params), [("a", "1"), ("c", "3")]);
    }

    #[test]
    fn delete_all_except_one_search_params() {
        let mut search_params =
            UrlSearchParams::new(&gurl("https://a.test/index.html?a=1&b=2&c=3"));
        search_params.delete_all_except_with_names(&names(&["b"]));
        assert_eq!(pairs(&search_params), [("b", "2")]);
    }

    #[test]
    fn sort_search_params() {
        let mut search_params =
            UrlSearchParams::new(&gurl("https://a.test/index.html?c=3&b=2&a=1&c=2&a=5"));
        search_params.sort();
        assert_eq!(
            pairs(&search_params),
            [("a", "1"), ("a", "5"), ("b", "2"), ("c", "3"), ("c", "2")]
        );
    }

    #[test]
    fn sort_search_params_percent_encoded() {
        let mut search_params =
            UrlSearchParams::new(&gurl("https://a.test/index.html?c=3&b=2&a=1&%63=2&a=5"));
        search_params.sort();
        assert_eq!(
            pairs(&search_params),
            [("a", "1"), ("a", "5"), ("b", "2"), ("c", "3"), ("c", "2")]
        );
    }

    #[test]
    fn parse_search_params_space_plus_and_percent_encoded() {
        let search_params = UrlSearchParams::new(&gurl(
            r"https://a.test/index.html?c+1=3&b+%202=2&a=1&%63%201=2&a=5",
        ));
        assert_eq!(
            pairs(&search_params),
            [
                ("c 1", "3"),
                ("b  2", "2"),
                ("a", "1"),
                ("c 1", "2"),
                ("a", "5")
            ]
        );
    }

    #[test]
    fn parse_search_params_double_code_point() {
        let search_params = UrlSearchParams::new(&gurl(r"https://a.test/index.html?%C3%A9=foo"));
        assert_eq!(pairs(&search_params), [("é", "foo")]);
    }

    #[test]
    fn sort_search_params_double_code_point() {
        let mut search_params =
            UrlSearchParams::new(&gurl(r"https://a.test/index.html?%C3%A9=f&a=2&c=4&é=b"));
        search_params.sort();
        assert_eq!(
            pairs(&search_params),
            [("a", "2"), ("c", "4"), ("é", "f"), ("é", "b")]
        );
    }

    #[test]
    fn parse_search_params_triple_code_point() {
        let search_params = UrlSearchParams::new(&gurl(r"https://a.test/index.html?%E3%81%81=foo"));
        assert_eq!(pairs(&search_params), [("ぁ", "foo")]);
    }

    #[test]
    fn parse_search_params_quadruple_code_point() {
        let search_params =
            UrlSearchParams::new(&gurl(r"https://a.test/index.html?%F0%90%A8%80=foo"));
        assert_eq!(pairs(&search_params), [("𐨀", "foo")]);
    }

    // An invalid UTF-8 sequence is replaced with U+FFFD.
    #[test]
    fn parse_search_params_invalid_code_point() {
        let search_params = UrlSearchParams::new(&gurl(r"https://a.test/index.html?%C3=foo"));
        assert_eq!(pairs(&search_params), [("\u{FFFD}", "foo")]);
    }

    #[test]
    fn parse_search_params_special_characters() {
        // Special characters in both keys and values, with their percent
        // encodings.
        let percent_encoding = [
            ("!", "%21"),
            ("\"", "%22"),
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
            ("\\", "%5C"),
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
        for (key, value) in percent_encoding {
            let template_url = format!("https://a.test/index.html?{value}={value}");
            let search_params = UrlSearchParams::new(&gurl(&template_url));
            assert_eq!(pairs(&search_params), [(key, key)]);
        }
    }

    #[test]
    fn parse_search_params_empty_key_or_values() {
        let search_params = UrlSearchParams::new(&gurl("https://a.test/index.html?a&b&c&d&=5&=1"));
        assert_eq!(
            pairs(&search_params),
            [
                ("a", ""),
                ("b", ""),
                ("c", ""),
                ("d", ""),
                ("", "5"),
                ("", "1")
            ]
        );
    }

    #[test]
    fn parse_search_params_invalid_escape_test() {
        let search_params = UrlSearchParams::new(&gurl(r"https://a.test/index.html?a=%3&%3=b"));
        assert_eq!(pairs(&search_params), [("a", "%3"), ("%3", "b")]);
    }
}
