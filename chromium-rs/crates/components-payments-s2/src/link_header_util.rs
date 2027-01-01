// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/link_header_util/link_header_util.{h,cc}`.
//!
//! Headers are bytes, as in the C++ `std::string`. A value of the split header
//! is a range `(begin, end)` of byte offsets into the header, which is the
//! Rust form of the C++ `StringIteratorPair`.

use std::collections::HashMap;

use http_util::{is_parm_name, trim_lws, trim_lws_range, NameValuePairsIterator, Quotes, Values};

/// The parameters of one link: lower-cased name to value. `None` for a
/// parameter without a value. Only the first occurrence of a name is kept.
pub type LinkParams = HashMap<Vec<u8>, Option<Vec<u8>>>;

/// Tokenizes the values of a `Link:` header, with the behaviour of
/// `net::HttpUtil::ValuesIterator` plus quoted strings that end with `>`.
///
/// Only `,` separates values. `""` and `<>` are quotes. Whitespace is removed
/// from each value, and empty values are skipped.
struct ValueTokenizer<'a> {
    header: &'a [u8],
    token_begin: usize,
    token_end: usize,
}

impl<'a> ValueTokenizer<'a> {
    fn new(header: &'a [u8]) -> Self {
        Self {
            header,
            token_begin: 0,
            token_end: 0,
        }
    }

    /// `GetNext`: moves to the next non-empty value. Returns false at the end.
    fn get_next(&mut self) -> bool {
        while self.get_next_internal() {
            let (begin, end) = trim_lws_range(self.header, self.token_begin, self.token_end);
            self.token_begin = begin;
            self.token_end = end;
            // Only return non-empty values.
            if self.token_begin != self.token_end {
                return true;
            }
        }
        false
    }

    /// `GetNextInternal`: sets the token to the (possibly empty) next value.
    /// Returns false if the end of the header was reached first.
    fn get_next_internal(&mut self) -> bool {
        // First time this is called token_end points to the first byte of the
        // input. Every other time it points to the delimiter at the end of the
        // last returned token, which could be the end of the header.
        let end = self.header.len();
        if self.token_end == end {
            return false;
        }

        // Skip past the delimiter.
        if self.header.get(self.token_end) == Some(&b',') {
            self.token_end += 1;
        }

        // The next token starts here, and its end is searched for.
        self.token_begin = self.token_end;

        // Set to true while inside a quoted string.
        let mut in_quote = false;
        // Set to true inside a quoted string after an escape character. A
        // closing quote is ignored then.
        let mut in_escape = false;
        // The character that closes the quoted string.
        let mut quote_close_char = b'\0';
        // Set to true when the closing quote can be escaped with '\'.
        let mut quote_allows_escape = false;

        while self.token_end != end {
            let Some(&c) = self.header.get(self.token_end) else {
                break;
            };
            if in_quote {
                if in_escape {
                    in_escape = false;
                } else if quote_allows_escape && c == b'\\' {
                    in_escape = true;
                } else if c == quote_close_char {
                    in_quote = false;
                }
            } else {
                if c == b',' {
                    break;
                }
                if c == b'"' || c == b'<' {
                    in_quote = true;
                    quote_close_char = if c == b'<' { b'>' } else { c };
                    quote_allows_escape = c != b'<';
                }
            }
            self.token_end += 1;
        }
        true
    }
}

/// `ExtractURL`: the part between `<` and the first `>`. Returns the URL and the
/// part of the header after the `>`.
fn extract_url(header: &[u8]) -> Option<(Vec<u8>, &[u8])> {
    // Extract the URL part (everything between '<' and first '>' character).
    if header.first() != Some(&b'<') {
        return None;
    }
    let url_begin = 1;
    // Fail if there is no '>'.
    let url_end = header.iter().position(|&c| c == b'>')?;

    // Skip the '>' at the end of the URL.
    let params_string = header.get(url_end + 1..).unwrap_or(&[]);

    // Trim whitespace around the URL, and copy it.
    let url = trim_lws(header.get(url_begin..url_end).unwrap_or(&[])).to_vec();
    Some((url, params_string))
}

/// Splits a `Link:` header into its values. Returns the `(begin, end)` byte
/// offsets of each value in `header`.
pub fn split_link_header(header: &[u8]) -> Vec<(usize, usize)> {
    let mut values = Vec::new();
    let mut tokenizer = ValueTokenizer::new(header);
    while tokenizer.get_next() {
        values.push((tokenizer.token_begin, tokenizer.token_end));
    }
    values
}

/// Parses one link of a link header: its URL and its parameters.
///
/// A link is of the form `<some-url>; param1=value1; param2=value2`. Returns
/// `None` if parsing failed. On success, the URL is returned, and the
/// parameters are added to `params` with lower-cased names. On failure
/// `params` may have been changed too.
///
/// The parser is more lenient than the RFC: it does not reject invalid
/// characters in the URL, and it does not check which parameters must be
/// quoted.
pub fn parse_link_header_value(header: &[u8], params: &mut LinkParams) -> Option<Vec<u8>> {
    // Can't parse an empty string.
    if header.is_empty() {
        return None;
    }

    // Extract the URL part.
    let (url, params_string) = extract_url(header)?;

    // Trim any remaining whitespace, and make sure there is a ';' separating
    // parameters from the URL.
    let params_string = trim_lws(params_string);
    if params_string.first().is_some_and(|&first| first != b';') {
        return None;
    }

    // Parse all the parameters.
    let mut params_iterator = NameValuePairsIterator::with_options(
        params_string,
        b';',
        Values::NotRequired,
        Quotes::Strict,
    );
    while params_iterator.get_next() {
        if !is_parm_name(params_iterator.name()) {
            return None;
        }
        let name = params_iterator.name().to_ascii_lowercase();
        // The first occurrence of a name wins.
        if !params_iterator.value_is_quoted() && params_iterator.value().is_empty() {
            params.entry(name).or_insert(None);
        } else {
            params
                .entry(name)
                .or_insert_with(|| Some(params_iterator.value().to_vec()));
        }
    }

    if !params_iterator.valid() {
        return None;
    }
    Some(url)
}

/// [`parse_link_header_value`] for the value at `range` of `header`.
pub fn parse_link_header_value_in_range(
    header: &[u8],
    range: (usize, usize),
    params: &mut LinkParams,
) -> Option<Vec<u8>> {
    let value = header.get(range.0..range.1)?;
    parse_link_header_value(value, params)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split_for_testing(header: &[u8]) -> Vec<Vec<u8>> {
        split_link_header(header)
            .into_iter()
            .map(|(begin, end)| header[begin..end].to_vec())
            .collect()
    }

    fn bytes(values: &[&str]) -> Vec<Vec<u8>> {
        values
            .iter()
            .map(|value| value.as_bytes().to_vec())
            .collect()
    }

    #[test]
    fn split_empty() {
        assert!(split_for_testing(b"").is_empty());
    }

    #[test]
    fn split_simple() {
        assert_eq!(split_for_testing(b"hello"), bytes(&["hello"]));
        assert_eq!(split_for_testing(b"foo, bar"), bytes(&["foo", "bar"]));
        assert_eq!(split_for_testing(b" 1\t,\t2,3"), bytes(&["1", "2", "3"]));
    }

    #[test]
    fn split_skips_empty() {
        assert_eq!(
            split_for_testing(b", foo, , \t, bar"),
            bytes(&["foo", "bar"])
        );
    }

    #[test]
    fn split_quotes() {
        assert_eq!(
            split_for_testing(b"\"foo,bar\", 'bar,foo', <hel,lo>"),
            bytes(&["\"foo,bar\"", "'bar", "foo'", "<hel,lo>"])
        );
    }

    #[test]
    fn split_escaped_quotes() {
        assert_eq!(
            split_for_testing(b"\"f\\\"oo,bar\", 'b\\'ar,foo', <hel\\>,lo>"),
            bytes(&["\"f\\\"oo,bar\"", "'b\\'ar", "foo'", "<hel\\>", "lo>"])
        );
    }

    /// One row of the C++ `simple_parse_tests` table.
    struct SimpleParseTestData {
        link: &'static str,
        valid: bool,
        url: &'static str,
        rel: &'static str,
        as_: &'static str,
    }

    const fn valid(
        link: &'static str,
        url: &'static str,
        rel: &'static str,
    ) -> SimpleParseTestData {
        SimpleParseTestData {
            link,
            valid: true,
            url,
            rel,
            as_: "",
        }
    }

    const fn invalid(link: &'static str) -> SimpleParseTestData {
        SimpleParseTestData {
            link,
            valid: false,
            url: "",
            rel: "",
            as_: "",
        }
    }

    const fn valid_as(
        link: &'static str,
        url: &'static str,
        rel: &'static str,
        as_: &'static str,
    ) -> SimpleParseTestData {
        SimpleParseTestData {
            link,
            valid: true,
            url,
            rel,
            as_,
        }
    }

    const SIMPLE_PARSE_TESTS: &[SimpleParseTestData] = &[
        valid(
            "</images/cat.jpg>; rel=prefetch",
            "/images/cat.jpg",
            "prefetch",
        ),
        valid(
            "</images/cat.jpg>;rel=prefetch",
            "/images/cat.jpg",
            "prefetch",
        ),
        valid(
            "</images/cat.jpg>   ;rel=prefetch",
            "/images/cat.jpg",
            "prefetch",
        ),
        valid(
            "</images/cat.jpg>   ;   rel=prefetch",
            "/images/cat.jpg",
            "prefetch",
        ),
        valid(
            "< /images/cat.jpg>   ;   rel=prefetch",
            "/images/cat.jpg",
            "prefetch",
        ),
        valid(
            "</images/cat.jpg >   ;   rel=prefetch",
            "/images/cat.jpg",
            "prefetch",
        ),
        valid(
            "</images/cat.jpg wutwut>   ;   rel=prefetch",
            "/images/cat.jpg wutwut",
            "prefetch",
        ),
        valid(
            "</images/cat.jpg wutwut  \t >   ;   rel=prefetch",
            "/images/cat.jpg wutwut",
            "prefetch",
        ),
        valid(
            "</images/cat.jpg>; rel=prefetch   ",
            "/images/cat.jpg",
            "prefetch",
        ),
        valid(
            "</images/cat.jpg>; Rel=prefetch   ",
            "/images/cat.jpg",
            "prefetch",
        ),
        valid(
            "</images/cat.jpg>; Rel=PReFetCh   ",
            "/images/cat.jpg",
            "PReFetCh",
        ),
        valid(
            "</images/cat.jpg>; rel=prefetch; rel=somethingelse",
            "/images/cat.jpg",
            "prefetch",
        ),
        valid(
            "</images/cat.jpg>\t\t ; \trel=prefetch \t  ",
            "/images/cat.jpg",
            "prefetch",
        ),
        valid(
            "</images/cat.jpg>; rel= prefetch",
            "/images/cat.jpg",
            "prefetch",
        ),
        valid(
            "<../images/cat.jpg?dog>; rel= prefetch",
            "../images/cat.jpg?dog",
            "prefetch",
        ),
        valid(
            "</images/cat.jpg>; rel =prefetch",
            "/images/cat.jpg",
            "prefetch",
        ),
        invalid("</images/cat.jpg>; rel pel=prefetch"),
        valid("< /images/cat.jpg>", "/images/cat.jpg", ""),
        valid(
            "</images/cat.jpg>; wut=sup; rel =prefetch",
            "/images/cat.jpg",
            "prefetch",
        ),
        valid(
            "</images/cat.jpg>; wut=sup ; rel =prefetch",
            "/images/cat.jpg",
            "prefetch",
        ),
        valid(
            "</images/cat.jpg>; wut=sup ; rel =prefetch  \t  ;",
            "/images/cat.jpg",
            "prefetch",
        ),
        invalid("</images/cat.jpg> wut=sup ; rel =prefetch  \t  ;"),
        invalid("<   /images/cat.jpg"),
        valid(
            "<   http://wut.com/  sdfsdf ?sd>; rel=dns-prefetch",
            "http://wut.com/  sdfsdf ?sd",
            "dns-prefetch",
        ),
        valid(
            "<   http://wut.com/%20%20%3dsdfsdf?sd>; rel=dns-prefetch",
            "http://wut.com/%20%20%3dsdfsdf?sd",
            "dns-prefetch",
        ),
        valid(
            "<   http://wut.com/dfsdf?sdf=ghj&wer=rty>; rel=prefetch",
            "http://wut.com/dfsdf?sdf=ghj&wer=rty",
            "prefetch",
        ),
        valid(
            "<   http://wut.com/dfsdf?sdf=ghj&wer=rty>;;;;; rel=prefetch",
            "http://wut.com/dfsdf?sdf=ghj&wer=rty",
            "prefetch",
        ),
        valid_as(
            "<   http://wut.com/%20%20%3dsdfsdf?sd>; rel=preload;as=image",
            "http://wut.com/%20%20%3dsdfsdf?sd",
            "preload",
            "image",
        ),
        valid_as(
            "<   http://wut.com/%20%20%3dsdfsdf?sd>; rel=preload;as=whatever",
            "http://wut.com/%20%20%3dsdfsdf?sd",
            "preload",
            "whatever",
        ),
        valid(
            "</images/cat.jpg>; rel=prefetch;",
            "/images/cat.jpg",
            "prefetch",
        ),
        valid(
            "</images/cat.jpg>; rel=prefetch    ;",
            "/images/cat.jpg",
            "prefetch",
        ),
        valid(
            "</images/ca,t.jpg>; rel=prefetch    ;",
            "/images/ca,t.jpg",
            "prefetch",
        ),
        valid(
            "<simple.css>; rel=stylesheet; title=\"title with a DQUOTE and backslash\"",
            "simple.css",
            "stylesheet",
        ),
        invalid(
            "<simple.css>; rel=stylesheet; title=\"title with a DQUOTE \\\" and backslash: \\\"",
        ),
        valid(
            "<simple.css>; title=\"title with a DQUOTE \\\" and backslash: \"; rel=stylesheet; ",
            "simple.css",
            "stylesheet",
        ),
        valid(
            "<simple.css>; title='title with a DQUOTE \\' and backslash: '; rel=stylesheet; ",
            "simple.css",
            "stylesheet",
        ),
        valid(
            "<simple.css>; title=\"title with a DQUOTE \\\" and ;backslash,: \"; rel=stylesheet; ",
            "simple.css",
            "stylesheet",
        ),
        valid(
            "<simple.css>; title=\"title with a DQUOTE ' and ;backslash,: \"; rel=stylesheet; ",
            "simple.css",
            "stylesheet",
        ),
        valid(
            "<simple.css>; title=\"\"; rel=stylesheet; ",
            "simple.css",
            "stylesheet",
        ),
        valid(
            "<simple.css>; title=\"\"; rel=\"stylesheet\"; ",
            "simple.css",
            "stylesheet",
        ),
        invalid("<simple.css>; rel=stylesheet; title=\""),
        valid(
            "<simple.css>; rel=stylesheet; title=\"\"",
            "simple.css",
            "stylesheet",
        ),
        invalid("<simple.css>; rel=\"stylesheet\"; title=\""),
        invalid("<simple.css>; rel=\";style,sheet\"; title=\""),
        invalid("<simple.css>; rel=\"bla'sdf\"; title=\""),
        valid("<simple.css>; rel=\"\"; title=\"\"", "simple.css", ""),
        valid("<simple.css>; rel=''; title=\"\"", "simple.css", "''"),
        valid("<simple.css>; rel=''; bla", "simple.css", "''"),
        valid("<simple.css>; rel='prefetch", "simple.css", "'prefetch"),
        invalid("<simple.css>; rel=\"prefetch"),
        invalid("<simple.css>; rel=\""),
        invalid("simple.css; rel=prefetch"),
        valid(
            "<simple.css>; rel=prefetch; rel=foobar",
            "simple.css",
            "prefetch",
        ),
    ];

    #[test]
    fn simple_parse() {
        for test in SIMPLE_PARSE_TESTS {
            let mut params = LinkParams::new();
            let url = parse_link_header_value(test.link.as_bytes(), &mut params);
            assert_eq!(test.valid, url.is_some(), "link={}", test.link);
            if test.valid {
                assert_eq!(
                    Some(test.url.as_bytes().to_vec()),
                    url,
                    "link={}",
                    test.link
                );
                let rel = params
                    .get(b"rel".as_slice())
                    .cloned()
                    .flatten()
                    .unwrap_or_default();
                assert_eq!(test.rel.as_bytes(), rel.as_slice(), "link={}", test.link);
                let as_ = params
                    .get(b"as".as_slice())
                    .cloned()
                    .flatten()
                    .unwrap_or_default();
                assert_eq!(test.as_.as_bytes(), as_.as_slice(), "link={}", test.link);
            }
        }
    }

    #[test]
    fn parse_in_range_uses_the_value_of_the_range() {
        let header = b"</a.css>; rel=preload, </b.css>; rel=prefetch";
        let values = split_link_header(header);
        assert_eq!(values.len(), 2);
        let mut params = LinkParams::new();
        let url = parse_link_header_value_in_range(header, values[1], &mut params);
        assert_eq!(url, Some(b"/b.css".to_vec()));
        assert_eq!(
            params.get(b"rel".as_slice()).cloned().flatten(),
            Some(b"prefetch".to_vec())
        );
    }

    #[test]
    fn repeated_parameter_keeps_first_value() {
        let mut params = LinkParams::new();
        let url = parse_link_header_value(b"<x>; REL=a; rel=b", &mut params);
        assert_eq!(url, Some(b"x".to_vec()));
        assert_eq!(params.len(), 1);
        assert_eq!(
            params.get(b"rel".as_slice()).cloned().flatten(),
            Some(b"a".to_vec())
        );
    }
}
