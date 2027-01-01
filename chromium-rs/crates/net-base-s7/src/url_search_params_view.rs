// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/url_search_params_view.{h,cc}`: a view of the query
//! parameters of a URL, which can be sorted, filtered and serialized.

use crate::url_unescape_iterator::{equals_after_url_decoding, make_url_unescape_range};
use net_base_s1::url_util::QueryIterator;
use url_s2::gurl::GURL;

/// One query parameter. The key is stored unescaped, and the value stays
/// escaped until it is read.
#[derive(Debug)]
struct KeyValue<'a> {
    /// The key, unescaped.
    unescaped_key: Vec<u8>,
    /// The value, as it is in the URL.
    escaped_value: &'a [u8],
}

impl PartialEq for KeyValue<'_> {
    /// Checks that the `unescaped_key` and `escaped_value` match after
    /// unescaping.
    fn eq(&self, other: &Self) -> bool {
        self.unescaped_key == other.unescaped_key
            && equals_after_url_decoding(self.escaped_value, other.escaped_value)
    }
}

/// `net::UrlSearchParamsView`. It keeps a reference to the query of `url`, so
/// it must not outlive `url`.
#[derive(Debug, PartialEq)]
pub struct UrlSearchParamsView<'a> {
    /// All key-value pairs of the query, in the order of the URL.
    params: Vec<KeyValue<'a>>,
}

/// `Unescape`: the decoded bytes of `view`.
fn unescape(view: &[u8]) -> Vec<u8> {
    make_url_unescape_range(view).into_iter().collect()
}

/// `EscapeRangeAndAppendToString`: appends `utf8` to `output`, escaping the
/// characters that would change the meaning of a query.
fn escape_range_and_append_to_string(utf8: impl IntoIterator<Item = u8>, output: &mut Vec<u8>) {
    for c in utf8 {
        // `&`, `=` and `#` are special in a query, `%` and `+` are escape
        // metacharacters, and NUL is a common source of coding errors.
        let is_special_in_query = c == b'&' || c == b'=';
        let is_url_escape_metacharacter = c == b'%' || c == b'+';
        let is_start_of_fragment = c == b'#';
        let is_common_source_of_coding_errors = c == 0;
        if is_special_in_query
            || is_url_escape_metacharacter
            || is_start_of_fragment
            || is_common_source_of_coding_errors
        {
            output.push(b'%');
            output.extend_from_slice(format!("{:02X}", c).as_bytes());
        } else {
            output.push(c);
        }
    }
}

impl<'a> UrlSearchParamsView<'a> {
    /// Reads the query parameters of `url`. The keys are unescaped and copied.
    /// The values are not copied, and are unescaped when they are used.
    pub fn new(url: &'a GURL) -> Self {
        let mut params = Vec::new();
        let mut it = QueryIterator::new(url);
        while !it.is_at_end() {
            params.push(KeyValue {
                unescaped_key: unescape(it.get_key()),
                escaped_value: it.get_value(),
            });
            it.advance();
        }
        UrlSearchParamsView { params }
    }

    /// Runs a stable sort by the URL-decoded key. Parameters with the same key
    /// keep their order.
    pub fn sort(&mut self) {
        if self.params.len() <= 1 {
            // No sort needed, so avoid doing any work.
            return;
        }
        // The standard sorts by UTF-16 code unit. This sorts by UTF-8 code
        // unit, which only changes the order in some edge cases. The order is
        // only normalized, so that does not matter.
        self.params
            .sort_by(|a, b| a.unescaped_key.cmp(&b.unescaped_key));
    }

    /// Deletes all parameters whose decoded key is in `names`.
    pub fn delete_all_with_names(&mut self, names: &[&[u8]]) {
        self.params
            .retain(|key_value| !names.contains(&key_value.unescaped_key.as_slice()));
    }

    /// Deletes all parameters whose decoded key is not in `names`.
    pub fn delete_all_except_with_names(&mut self, names: &[&[u8]]) {
        self.params
            .retain(|key_value| names.contains(&key_value.unescaped_key.as_slice()));
    }

    /// Returns the query without the `?`, serialized as UTF-8. Only a few
    /// characters are %-escaped. Top-bit-set characters are not escaped, so
    /// the result is not directly valid in a URL, though GURL can parse and
    /// canonicalize it. `a.serialize_as_utf8() == b.serialize_as_utf8()` if and
    /// only if `a == b`.
    pub fn serialize_as_utf8(&self) -> Vec<u8> {
        let mut output = Vec::with_capacity(self.estimate_serialized_output_size());
        let mut first = true;
        for key_value in &self.params {
            if first {
                first = false;
            } else {
                output.push(b'&');
            }
            escape_range_and_append_to_string(key_value.unescaped_key.iter().copied(), &mut output);
            output.push(b'=');
            escape_range_and_append_to_string(
                make_url_unescape_range(key_value.escaped_value),
                &mut output,
            );
        }
        output
    }

    /// Returns each parameter as a decoded name and value pair. Not efficient:
    /// only for tests.
    pub fn get_decoded_params_for_testing(&self) -> Vec<(Vec<u8>, Vec<u8>)> {
        self.params
            .iter()
            .map(|key_value| {
                (
                    key_value.unescaped_key.clone(),
                    unescape(key_value.escaped_value),
                )
            })
            .collect()
    }

    /// Estimates the size of the output of `serialize_as_utf8`. Exact
    /// measurement would cost too much, and allocating the maximum would waste
    /// memory.
    fn estimate_serialized_output_size(&self) -> usize {
        if self.params.is_empty() {
            return 0;
        }
        let number_of_equals_signs = self.params.len();
        let number_of_ampersands = number_of_equals_signs - 1;
        let mut estimate = number_of_equals_signs + number_of_ampersands;
        for key_value in &self.params {
            estimate += key_value.unescaped_key.len() + key_value.escaped_value.len();
        }
        estimate
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    fn pairs(items: &[(&str, &str)]) -> Vec<(Vec<u8>, Vec<u8>)> {
        items
            .iter()
            .map(|(key, value)| (key.as_bytes().to_vec(), value.as_bytes().to_vec()))
            .collect()
    }

    /// `MakeUrlWithQuery`: the trailing "#" keeps trailing spaces in the
    /// query. It is not part of the query.
    fn make_url_with_query(query: &str) -> GURL {
        gurl(&format!("http://a.test/?{}#", query))
    }

    #[test]
    fn parse_all_search_params() {
        let url = gurl("https://a.test/index.html?a=1&b=2&c=3");
        let search_params = UrlSearchParamsView::new(&url);
        assert_eq!(
            search_params.get_decoded_params_for_testing(),
            pairs(&[("a", "1"), ("b", "2"), ("c", "3")])
        );
    }

    #[test]
    fn parse_search_param_unescape_value() {
        let url = gurl("https://a.test/index.html?a=a%20b%20c");
        let search_params = UrlSearchParamsView::new(&url);
        let params = search_params.get_decoded_params_for_testing();
        assert_eq!(params.len(), 1);
        assert_eq!(params[0].1, b"a b c");
    }

    #[test]
    fn delete_one_search_params() {
        let url = gurl("https://a.test/index.html?a=1&b=2&c=3");
        let mut search_params = UrlSearchParamsView::new(&url);
        search_params.delete_all_with_names(&[b"b"]);
        assert_eq!(
            search_params.get_decoded_params_for_testing(),
            pairs(&[("a", "1"), ("c", "3")])
        );
    }

    #[test]
    fn delete_all_except_one_search_params() {
        let url = gurl("https://a.test/index.html?a=1&b=2&c=3");
        let mut search_params = UrlSearchParamsView::new(&url);
        search_params.delete_all_except_with_names(&[b"b"]);
        assert_eq!(
            search_params.get_decoded_params_for_testing(),
            pairs(&[("b", "2")])
        );
    }

    #[test]
    fn sort_search_params() {
        let url = gurl("https://a.test/index.html?c=3&b=2&a=1&c=2&a=5");
        let mut search_params = UrlSearchParamsView::new(&url);
        search_params.sort();
        assert_eq!(
            search_params.get_decoded_params_for_testing(),
            pairs(&[("a", "1"), ("a", "5"), ("b", "2"), ("c", "3"), ("c", "2")])
        );
    }

    #[test]
    fn sort_search_params_percent_encoded() {
        let url = gurl("https://a.test/index.html?c=3&b=2&a=1&%63=2&a=5");
        let mut search_params = UrlSearchParamsView::new(&url);
        search_params.sort();
        assert_eq!(
            search_params.get_decoded_params_for_testing(),
            pairs(&[("a", "1"), ("a", "5"), ("b", "2"), ("c", "3"), ("c", "2")])
        );
    }

    #[test]
    fn parse_search_params_space_plus_and_percent_encoded() {
        let url = gurl("https://a.test/index.html?c+1=3&b+%202=2&a=1&%63%201=2&a=5");
        let search_params = UrlSearchParamsView::new(&url);
        assert_eq!(
            search_params.get_decoded_params_for_testing(),
            pairs(&[
                ("c 1", "3"),
                ("b  2", "2"),
                ("a", "1"),
                ("c 1", "2"),
                ("a", "5")
            ])
        );
    }

    #[test]
    fn parse_search_params_double_code_point() {
        let url = gurl("https://a.test/index.html?%C3%A9=foo");
        let search_params = UrlSearchParamsView::new(&url);
        assert_eq!(
            search_params.get_decoded_params_for_testing(),
            pairs(&[("é", "foo")])
        );
    }

    #[test]
    fn sort_search_params_double_code_point() {
        let url = gurl("https://a.test/index.html?%C3%A9=f&a=2&c=4&é=b");
        let mut search_params = UrlSearchParamsView::new(&url);
        search_params.sort();
        assert_eq!(
            search_params.get_decoded_params_for_testing(),
            pairs(&[("a", "2"), ("c", "4"), ("é", "f"), ("é", "b")])
        );
    }

    #[test]
    fn parse_search_params_triple_code_point() {
        let url = gurl("https://a.test/index.html?%E3%81%81=foo");
        let search_params = UrlSearchParamsView::new(&url);
        assert_eq!(
            search_params.get_decoded_params_for_testing(),
            pairs(&[("ぁ", "foo")])
        );
    }

    #[test]
    fn parse_search_params_quadruple_code_point() {
        let url = gurl("https://a.test/index.html?%F0%90%A8%80=foo");
        let search_params = UrlSearchParamsView::new(&url);
        assert_eq!(
            search_params.get_decoded_params_for_testing(),
            pairs(&[("𐨀", "foo")])
        );
    }

    #[test]
    fn parse_search_params_invalid_code_point() {
        let url = gurl("https://a.test/index.html?%C3=foo");
        let search_params = UrlSearchParamsView::new(&url);
        assert_eq!(
            search_params.get_decoded_params_for_testing(),
            pairs(&[("\u{FFFD}", "foo")])
        );
    }

    #[test]
    fn parse_search_params_special_characters() {
        // Special characters in both keys and values, with their escapes.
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
        for (key, encoded) in percent_encoding {
            let url = gurl(&format!(
                "https://a.test/index.html?{}={}",
                encoded, encoded
            ));
            let search_params = UrlSearchParamsView::new(&url);
            assert_eq!(
                search_params.get_decoded_params_for_testing(),
                pairs(&[(key, key)])
            );
        }
    }

    #[test]
    fn parse_search_params_empty_key_or_values() {
        let url = gurl("https://a.test/index.html?a&b&c&d&=5&=1");
        let search_params = UrlSearchParamsView::new(&url);
        assert_eq!(
            search_params.get_decoded_params_for_testing(),
            pairs(&[
                ("a", ""),
                ("b", ""),
                ("c", ""),
                ("d", ""),
                ("", "5"),
                ("", "1")
            ])
        );
    }

    #[test]
    fn parse_search_params_invalid_escape_test() {
        let url = gurl("https://a.test/index.html?a=%3&%3=b");
        let search_params = UrlSearchParamsView::new(&url);
        assert_eq!(
            search_params.get_decoded_params_for_testing(),
            pairs(&[("a", "%3"), ("%3", "b")])
        );
    }

    #[test]
    fn equals() {
        let cases = [
            ("a", "a="),
            ("a=+", "a=%20"),
            ("=&", "="),
            ("%61=%62", "a=b"),
            ("%c0=%c1", "%c1=%c0"),
            ("%61=1&a=2", "a=1&%61=2"),
            ("a=5&b=%6", "a=5&b=%6"),
        ];
        for (query_a, query_b) in cases {
            let url_a = make_url_with_query(query_a);
            let url_b = make_url_with_query(query_b);
            let search_params_a = UrlSearchParamsView::new(&url_a);
            let search_params_b = UrlSearchParamsView::new(&url_b);
            assert_eq!(
                search_params_a, search_params_b,
                "a={}, b={}",
                query_a, query_b
            );
        }
    }

    #[test]
    fn not_equals() {
        let cases = [
            ("a=1&a=2", "a=2&a=1"),
            ("a=%c2%a2", "a=%c2%a3"),
            ("a", "b"),
            ("%c2%a2", "%c2%a3"),
            ("=&=", "="),
            ("A=0", "a=0"),
            ("%cO=1", "%co=1"),
            ("%c0=", "=%c0"),
        ];
        for (query_a, query_b) in cases {
            let url_a = make_url_with_query(query_a);
            let url_b = make_url_with_query(query_b);
            let search_params_a = UrlSearchParamsView::new(&url_a);
            let search_params_b = UrlSearchParamsView::new(&url_b);
            assert_ne!(
                search_params_a, search_params_b,
                "a={}, b={}",
                query_a, query_b
            );
        }
    }

    #[test]
    fn serialize_as_utf8_with_no_query() {
        let no_query = gurl("http://a.test/");
        let params = UrlSearchParamsView::new(&no_query);
        assert_eq!(params.serialize_as_utf8(), b"");
    }

    #[test]
    fn serialize_as_utf8_cases() {
        let cases: [(&str, &[u8]); 16] = [
            ("", b""),
            ("a", b"a="),
            ("&", b"="),
            ("&b", b"=&b="),
            ("&&", b"=&="),
            ("a==b", b"a=%3Db"),
            ("%3d=b", b"%3D=b"),
            // '&' is escaped in keys and values.
            ("%26&=%26", b"%26=&=%26"),
            // ' ' is not escaped.
            ("+=+", b" = "),
            // %20 is ' '.
            ("%20=+%20+", b" =   "),
            // Invalid escape is made valid.
            ("%=%", b"%25=%25"),
            // '#' is escaped.
            ("%23=%23", b"%23=%23"),
            // '\0' is escaped. The query holds raw NUL bytes, as in the C++ test.
            ("\0=\0", b"%00=%00"),
            // Valid UTF-8 is not escaped.
            ("%c2%a5", b"\xc2\xa5="),
            ("=%c2%a5", b"=\xc2\xa5"),
            // Invalid UTF-8.
            ("%c2=%a5", b"\xef\xbf\xbd=\xef\xbf\xbd"),
        ];
        for (query, expected) in cases {
            let url = make_url_with_query(query);
            let params = UrlSearchParamsView::new(&url);
            let serialized = params.serialize_as_utf8();
            assert_eq!(serialized, expected, "query=\"{}\"", query);
            // Loop the result through GURL again to check it is unchanged. This
            // shows that serialize_as_utf8 is injective for these objects.
            let serialized_text =
                std::str::from_utf8(&serialized).expect("every expected output is UTF-8");
            let url_from_serialized = make_url_with_query(serialized_text);
            let recreated_params = UrlSearchParamsView::new(&url_from_serialized);
            assert_eq!(recreated_params.serialize_as_utf8(), serialized);
        }
    }
}
