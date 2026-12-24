// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Iterators over HTTP header text. Ported from `HttpUtil::HeadersIterator`,
//! `HttpUtil::ValuesIterator` and `HttpUtil::NameValuePairsIterator`.

use crate::http_util::{is_lws, is_token, strict_unquote, trim_lws, trim_lws_range, unquote};
use crate::tokenizer::Tokenizer;

/// Returns `s[begin..end]`, or an empty slice if the range is out of bounds.
fn sub(s: &[u8], begin: usize, end: usize) -> &[u8] {
    s.get(begin..end).unwrap_or(&[])
}

/// Iterates over the header lines in `headers`, yielding a name and values for
/// each line that has a valid token as its name.
///
/// Use [`HeadersIterator::name`] and [`HeadersIterator::values`] after each
/// successful call to [`HeadersIterator::get_next`]. Line continuations are not
/// joined, so pass the output of `assemble_raw_headers` if they must be.
#[derive(Debug, Clone)]
pub struct HeadersIterator<'a> {
    headers: &'a [u8],
    lines: Tokenizer<'a>,
    name_begin: usize,
    name_end: usize,
    values_begin: usize,
    values_end: usize,
}

impl<'a> HeadersIterator<'a> {
    /// Creates an iterator over `headers`, which are split into lines on any
    /// byte in `line_delimiter`.
    pub fn new(headers: &'a [u8], line_delimiter: &[u8]) -> Self {
        HeadersIterator {
            headers,
            lines: Tokenizer::new(headers, line_delimiter),
            name_begin: 0,
            name_end: 0,
            values_begin: 0,
            values_end: 0,
        }
    }

    /// Advances to the next valid header. Returns false when there are none
    /// left.
    pub fn get_next(&mut self) -> bool {
        while let Some(range) = self.lines.next_range() {
            self.name_begin = range.start;
            self.values_end = range.end;

            let line = sub(self.headers, range.start, range.end);
            // The name ends at the first colon in the line. A line with no
            // colon is malformed.
            let Some(colon_in_line) = line.iter().position(|&c| c == b':') else {
                continue;
            };
            let colon = range.start + colon_in_line;
            self.name_end = colon;

            // Leading LWS means a continuation, which must be joined before
            // this iterator sees it, so skip such lines.
            let first_name_byte = self.headers.get(self.name_begin).copied();
            if self.name_begin == self.name_end || first_name_byte.is_some_and(is_lws) {
                continue;
            }

            let (name_begin, name_end) =
                trim_lws_range(self.headers, self.name_begin, self.name_end);
            self.name_begin = name_begin;
            self.name_end = name_end;
            if self.name_begin >= self.name_end
                || !is_token(sub(self.headers, self.name_begin, self.name_end))
            {
                continue;
            }

            self.values_begin = colon + 1;
            let (values_begin, values_end) =
                trim_lws_range(self.headers, self.values_begin, self.values_end);
            self.values_begin = values_begin;
            self.values_end = values_end;
            return true;
        }
        false
    }

    /// Byte offset of the start of the current name in the headers.
    pub fn name_begin(&self) -> usize {
        self.name_begin
    }

    /// Byte offset just past the end of the current name in the headers.
    pub fn name_end(&self) -> usize {
        self.name_end
    }

    /// The current header name, without surrounding LWS.
    pub fn name(&self) -> &'a [u8] {
        sub(self.headers, self.name_begin, self.name_end)
    }

    /// Byte offset of the start of the current value in the headers.
    pub fn values_begin(&self) -> usize {
        self.values_begin
    }

    /// Byte offset just past the end of the current value in the headers.
    pub fn values_end(&self) -> usize {
        self.values_end
    }

    /// The current header value, without surrounding LWS.
    pub fn values(&self) -> &'a [u8] {
        sub(self.headers, self.values_begin, self.values_end)
    }
}

/// Iterates over the values of a delimited HTTP header list, such as
/// `a, b, c`. LWS is trimmed from each value. Delimiters inside a quoted
/// string are skipped.
#[derive(Debug, Clone)]
pub struct ValuesIterator<'a> {
    values: &'a [u8],
    ignore_empty_values: bool,
    tokenizer: Tokenizer<'a>,
    value_begin: usize,
    value_end: usize,
}

impl<'a> ValuesIterator<'a> {
    /// Creates an iterator over `values`, split on `delimiter`. When
    /// `ignore_empty_values` is false, values that are empty after trimming are
    /// yielded too.
    pub fn new(values: &'a [u8], delimiter: u8, ignore_empty_values: bool) -> Self {
        let mut tokenizer = Tokenizer::new(values, &[delimiter]).with_quote_chars(b"\"");
        if !ignore_empty_values {
            tokenizer = tokenizer.return_empty_tokens();
        }
        ValuesIterator {
            values,
            ignore_empty_values,
            tokenizer,
            value_begin: 0,
            value_end: 0,
        }
    }

    /// Byte offset of the start of the most recent value in `values`.
    pub fn value_begin(&self) -> usize {
        self.value_begin
    }

    /// Byte offset just past the end of the most recent value in `values`.
    pub fn value_end(&self) -> usize {
        self.value_end
    }
}

impl<'a> Iterator for ValuesIterator<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<&'a [u8]> {
        while let Some(range) = self.tokenizer.next_range() {
            let (begin, end) = trim_lws_range(self.values, range.start, range.end);
            self.value_begin = begin;
            self.value_end = end;
            if !self.ignore_empty_values || begin != end {
                return Some(sub(self.values, begin, end));
            }
        }
        None
    }
}

/// Iterates over a delimited list of `name=value` pairs, such as
/// `a=1; b="2"; c`.
///
/// Values may be token or quoted-string. A quoted value is stored unquoted.
/// Only the last pair is kept, so read [`NameValuePairsIterator::name`] and
/// [`NameValuePairsIterator::value`] after each successful
/// [`NameValuePairsIterator::get_next`]. Once `get_next` returns false, the
/// current pair is cleared, and [`NameValuePairsIterator::valid`] says whether
/// that was an error.
#[derive(Debug, Clone)]
pub struct NameValuePairsIterator<'a> {
    props: ValuesIterator<'a>,
    valid: bool,
    name: &'a [u8],
    raw_value: &'a [u8],
    unquoted_value: Vec<u8>,
    value_is_quoted: bool,
    values_optional: bool,
    strict_quotes: bool,
}

/// Whether values may be omitted in a [`NameValuePairsIterator`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Values {
    /// Every name must have an `=`. A bare name is an error.
    Required,
    /// A name may appear with no `=` and no value.
    NotRequired,
}

/// Whether quoting errors make a [`NameValuePairsIterator`] invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quotes {
    /// Mismatched quotes and invalid escapes are not tolerated.
    Strict,
    /// Mismatched quotes are tolerated, and the leading quote is dropped.
    NotStrict,
}

impl<'a> NameValuePairsIterator<'a> {
    /// Creates an iterator with values required and quotes not strict.
    pub fn new(value: &'a [u8], delimiter: u8) -> Self {
        Self::with_options(value, delimiter, Values::Required, Quotes::NotStrict)
    }

    /// Creates an iterator with the given options.
    pub fn with_options(
        value: &'a [u8],
        delimiter: u8,
        optional_values: Values,
        strict_quotes: Quotes,
    ) -> Self {
        NameValuePairsIterator {
            props: ValuesIterator::new(value, delimiter, true),
            valid: true,
            name: &[],
            raw_value: &[],
            unquoted_value: Vec::new(),
            value_is_quoted: false,
            values_optional: optional_values == Values::NotRequired,
            strict_quotes: strict_quotes == Quotes::Strict,
        }
    }

    /// Advances to the next pair. Returns false at the end of the input, or
    /// after a parse error, which also makes [`Self::valid`] return false.
    /// Once this returns false, it should not be called again.
    ///
    /// The C++ version aborts when called after an error. This returns false
    /// instead.
    pub fn get_next(&mut self) -> bool {
        if !self.valid {
            return false;
        }
        if let Some(pair) = self.props.next() {
            self.valid = self.parse_name_value_pair(pair);
            if self.valid {
                return true;
            }
        }

        // Clear everything, since the data is no longer current.
        self.name = &[];
        self.raw_value = &[];
        self.unquoted_value.clear();
        self.value_is_quoted = false;
        false
    }

    /// False if a parse error was found.
    pub fn valid(&self) -> bool {
        self.valid
    }

    /// The name of the current pair.
    pub fn name(&self) -> &'a [u8] {
        self.name
    }

    /// The value of the current pair, unquoted when it was quoted.
    pub fn value(&self) -> &[u8] {
        if self.value_is_quoted {
            self.unquoted_value.as_slice()
        } else {
            self.raw_value
        }
    }

    /// True if the current value was a quoted-string.
    pub fn value_is_quoted(&self) -> bool {
        self.value_is_quoted
    }

    /// The value before any unquoting.
    pub fn raw_value(&self) -> &'a [u8] {
        self.raw_value
    }

    /// Parses one `name[=value]` element. On success, sets `name`, `raw_value`
    /// and `unquoted_value`. On failure the caller clears them.
    fn parse_name_value_pair(&mut self, pair: &'a [u8]) -> bool {
        let equals = pair.iter().position(|&c| c == b'=');
        if equals == Some(0) {
            // No name.
            return false;
        }
        let has_value = equals.is_some();
        if !has_value && !self.values_optional {
            return false;
        }

        let name_end = equals.unwrap_or(pair.len());
        self.name = trim_lws(sub(pair, 0, name_end));
        self.raw_value = &[];
        self.value_is_quoted = false;
        self.unquoted_value.clear();

        let Some(equals) = equals else {
            return true;
        };

        // A quote may not appear before the equals sign.
        if self.name.contains(&b'"') {
            return false;
        }

        // The value is everything after the equals sign, trimmed.
        let value = trim_lws(sub(pair, equals + 1, pair.len()));
        if value.is_empty() {
            return false;
        }
        self.raw_value = value;

        if value.first() == Some(&b'"') {
            self.value_is_quoted = true;

            if self.strict_quotes {
                return match strict_unquote(value) {
                    Some(unquoted) => {
                        self.unquoted_value = unquoted;
                        true
                    }
                    None => false,
                };
            }

            // Mismatched quotes are dropped rather than unquoted. This is less
            // strict than the spec, so that buggy embedded servers still work
            // (crbug.com/39836). Quoted pairs are not unescaped in that case,
            // and an escaped final quote is not detected.
            if value.first() != value.last() || value.len() == 1 {
                self.value_is_quoted = false;
                self.raw_value = sub(value, 1, value.len());
            } else {
                self.unquoted_value = unquote(value);
            }
        }

        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers_iterator() {
        let headers = b"foo: 1\t\r\nbar: hello world\r\nbaz: 3 \r\n";
        let mut it = HeadersIterator::new(headers, b"\r\n");

        assert!(it.get_next());
        assert_eq!(b"foo", it.name());
        assert_eq!(b"1", it.values());
        assert_eq!(0, it.name_begin());
        assert_eq!(3, it.name_end());
        assert_eq!(5, it.values_begin());
        assert_eq!(6, it.values_end());

        assert!(it.get_next());
        assert_eq!(b"bar", it.name());
        assert_eq!(b"hello world", it.values());
        assert_eq!(9, it.name_begin());
        assert_eq!(12, it.name_end());
        assert_eq!(14, it.values_begin());
        assert_eq!(25, it.values_end());

        assert!(it.get_next());
        assert_eq!(b"baz", it.name());
        assert_eq!(b"3", it.values());
        assert_eq!(27, it.name_begin());
        assert_eq!(30, it.name_end());
        assert_eq!(32, it.values_begin());
        assert_eq!(33, it.values_end());

        assert!(!it.get_next());
    }

    #[test]
    fn headers_iterator_malformed_line() {
        let headers = b"foo: 1\n: 2\n3\nbar: 4";
        let mut it = HeadersIterator::new(headers, b"\n");

        assert!(it.get_next());
        assert_eq!(b"foo", it.name());
        assert_eq!(b"1", it.values());
        assert_eq!(0, it.name_begin());
        assert_eq!(3, it.name_end());
        assert_eq!(5, it.values_begin());
        assert_eq!(6, it.values_end());

        assert!(it.get_next());
        assert_eq!(b"bar", it.name());
        assert_eq!(b"4", it.values());
        assert_eq!(13, it.name_begin());
        assert_eq!(16, it.name_end());
        assert_eq!(18, it.values_begin());
        assert_eq!(19, it.values_end());

        assert!(!it.get_next());
    }

    #[test]
    fn headers_iterator_malformed_name() {
        let headers = b"[ignore me] /: 3\r\n";
        let mut it = HeadersIterator::new(headers, b"\r\n");
        assert!(!it.get_next());
    }

    #[test]
    fn headers_iterator_malformed_name_followed_by_valid_line() {
        let headers = b"[ignore me] /: 3\r\nbar: 4\n";
        let mut it = HeadersIterator::new(headers, b"\r\n");

        assert!(it.get_next());
        assert_eq!(b"bar", it.name());
        assert_eq!(b"4", it.values());
        assert_eq!(18, it.name_begin());
        assert_eq!(21, it.name_end());
        assert_eq!(23, it.values_begin());
        assert_eq!(24, it.values_end());

        assert!(!it.get_next());
    }

    #[test]
    fn values_iterator() {
        let values = b" must-revalidate,   no-cache=\"foo, bar\"\t, private ";
        let mut it = ValuesIterator::new(values, b',', true);

        assert_eq!(Some(&b"must-revalidate"[..]), it.next());
        assert_eq!(1, it.value_begin());
        assert_eq!(16, it.value_end());

        assert_eq!(Some(&b"no-cache=\"foo, bar\""[..]), it.next());
        assert_eq!(20, it.value_begin());
        assert_eq!(39, it.value_end());

        assert_eq!(Some(&b"private"[..]), it.next());
        assert_eq!(42, it.value_begin());
        assert_eq!(49, it.value_end());

        assert_eq!(None, it.next());
    }

    #[test]
    fn values_iterator_empty_values() {
        let values = b", foopy , \t ,,,";

        let mut it = ValuesIterator::new(values, b',', true);
        assert_eq!(Some(&b"foopy"[..]), it.next());
        assert_eq!(2, it.value_begin());
        assert_eq!(7, it.value_end());
        assert_eq!(None, it.next());

        let mut it = ValuesIterator::new(values, b',', false);
        assert_eq!(Some(&b""[..]), it.next());
        assert_eq!(0, it.value_begin());
        assert_eq!(0, it.value_end());

        assert_eq!(Some(&b"foopy"[..]), it.next());
        assert_eq!(2, it.value_begin());
        assert_eq!(7, it.value_end());

        for expected in [12, 13, 14, 15] {
            assert_eq!(Some(&b""[..]), it.next());
            assert_eq!(expected, it.value_begin());
            assert_eq!(expected, it.value_end());
        }

        assert_eq!(None, it.next());
    }

    #[test]
    fn values_iterator_blanks() {
        let values = b" \t ";

        let mut it = ValuesIterator::new(values, b',', true);
        assert_eq!(None, it.next());

        let mut it = ValuesIterator::new(values, b',', false);
        assert_eq!(Some(&b""[..]), it.next());
        assert_eq!(3, it.value_begin());
        assert_eq!(3, it.value_end());
        assert_eq!(None, it.next());
    }

    fn check_next(
        parser: &mut NameValuePairsIterator<'_>,
        expect_next: bool,
        expect_valid: bool,
        expected_name: &[u8],
        expected_value: &[u8],
    ) {
        assert_eq!(expect_next, parser.get_next());
        assert_eq!(expect_valid, parser.valid());
        if !expect_next || !expect_valid {
            return;
        }
        assert_eq!(expected_name, parser.name());
        assert_eq!(expected_value, parser.value());
    }

    #[test]
    fn name_value_pairs_copy_and_clone() {
        let data = b"alpha=\"\\\"a\\\"\"; beta=\" b \"; cappa=\"c;\"; delta=\"d\"";
        let mut parser_a = NameValuePairsIterator::new(data, b';');
        assert!(parser_a.valid());
        check_next(&mut parser_a, true, true, b"alpha", b"\"a\"");

        let mut parser_b = parser_a.clone();
        assert_eq!(b"\"a\"", parser_b.value());
        assert_eq!(b"\"a\"", parser_a.value());

        // Advancing a does not affect b.
        check_next(&mut parser_a, true, true, b"beta", b" b ");
        assert_eq!(b"\"a\"", parser_b.value());

        // Assigning b the state of a does not affect a.
        parser_b = parser_a.clone();
        assert_eq!(b" b ", parser_b.value());
        assert_eq!(b" b ", parser_a.value());

        // Advancing b does not affect a.
        check_next(&mut parser_b, true, true, b"cappa", b"c;");
        assert_eq!(b" b ", parser_a.value());
    }

    #[test]
    fn name_value_pairs_empty_input() {
        let mut parser = NameValuePairsIterator::new(b"", b';');
        assert!(parser.valid());
        check_next(&mut parser, false, true, b"", b"");
    }

    #[test]
    fn name_value_pairs() {
        let data = b"alpha=1; beta= 2 ;\
cappa =' 3; foo=';\
cappa =\" 3; foo=\";\
delta= \" \\\"4\\\" \"; e= \" '5'\"; e=6;\
f=\"\\\"\\h\\e\\l\\l\\o\\ \\w\\o\\r\\l\\d\\\"\";\
g=\"\"; h=\"hello\"";
        let mut parser = NameValuePairsIterator::new(data, b';');
        assert!(parser.valid());

        check_next(&mut parser, true, true, b"alpha", b"1");
        check_next(&mut parser, true, true, b"beta", b"2");

        // Single quotes are not quotes.
        check_next(&mut parser, true, true, b"cappa", b"' 3");
        check_next(&mut parser, true, true, b"foo", b"'");

        // Double quotes are, and can contain semicolons and equals signs.
        check_next(&mut parser, true, true, b"cappa", b" 3; foo=");

        check_next(&mut parser, true, true, b"delta", b" \"4\" ");
        check_next(&mut parser, true, true, b"e", b" '5'");
        check_next(&mut parser, true, true, b"e", b"6");
        check_next(&mut parser, true, true, b"f", b"\"hello world\"");
        check_next(&mut parser, true, true, b"g", b"");
        check_next(&mut parser, true, true, b"h", b"hello");
        check_next(&mut parser, false, true, b"", b"");
    }

    #[test]
    fn name_value_pairs_optional_values() {
        let data = b"alpha=1; beta;cappa ;  delta; e    ; f=1";

        // The default parser requires values.
        let mut default_parser = NameValuePairsIterator::new(data, b';');
        assert!(default_parser.valid());
        check_next(&mut default_parser, true, true, b"alpha", b"1");
        check_next(&mut default_parser, false, false, b"", b"");

        let mut required =
            NameValuePairsIterator::with_options(data, b';', Values::Required, Quotes::NotStrict);
        assert!(required.valid());
        check_next(&mut required, true, true, b"alpha", b"1");
        check_next(&mut required, false, false, b"", b"");

        let mut parser = NameValuePairsIterator::with_options(
            data,
            b';',
            Values::NotRequired,
            Quotes::NotStrict,
        );
        assert!(parser.valid());
        check_next(&mut parser, true, true, b"alpha", b"1");
        check_next(&mut parser, true, true, b"beta", b"");
        check_next(&mut parser, true, true, b"cappa", b"");
        check_next(&mut parser, true, true, b"delta", b"");
        check_next(&mut parser, true, true, b"e", b"");
        check_next(&mut parser, true, true, b"f", b"1");
        check_next(&mut parser, false, true, b"", b"");
        assert!(parser.valid());
    }

    /// Checks that `valid_part + invalid_part` yields the same pairs as
    /// `valid_part` and then fails.
    fn check_invalid(valid_part: &[u8], invalid_part: &[u8]) {
        let whole: Vec<u8> = [valid_part, invalid_part].concat();
        let mut valid_parser = NameValuePairsIterator::new(valid_part, b';');
        let mut invalid_parser = NameValuePairsIterator::new(&whole, b';');
        assert!(valid_parser.valid());
        assert!(invalid_parser.valid());

        while valid_parser.get_next() {
            assert!(invalid_parser.get_next());
            assert!(valid_parser.valid());
            assert!(invalid_parser.valid());
            assert_eq!(valid_parser.name(), invalid_parser.name());
            assert_eq!(valid_parser.value(), invalid_parser.value());
        }

        // The valid parser is exhausted, but still valid, and cleared.
        assert!(valid_parser.valid());
        assert!(valid_parser.name().is_empty());
        assert!(valid_parser.value().is_empty());
        assert!(valid_parser.raw_value().is_empty());
        assert!(!valid_parser.value_is_quoted());

        // The invalid parser stops, and is now invalid and cleared.
        assert!(!invalid_parser.get_next());
        assert!(!invalid_parser.valid());
        assert!(invalid_parser.name().is_empty());
        assert!(invalid_parser.value().is_empty());
        assert!(invalid_parser.raw_value().is_empty());
        assert!(!invalid_parser.value_is_quoted());
    }

    #[test]
    fn name_value_pairs_illegal_inputs() {
        check_invalid(b"alpha=1", b"; beta");
        check_invalid(b"", b"beta");
        check_invalid(b"alpha=1", b"; \"beta\"=2");
        check_invalid(b"", b"\"beta\"=2");
        check_invalid(b"alpha=1", b";beta=");
        check_invalid(b"alpha=1", b";beta=;cappa=2");
    }

    #[test]
    fn name_value_pairs_extra_separators() {
        let data = b" ; ;;alpha=1; ;; ; beta= 2;cappa=3;;; ; ";
        let mut parser = NameValuePairsIterator::new(data, b';');
        assert!(parser.valid());

        check_next(&mut parser, true, true, b"alpha", b"1");
        check_next(&mut parser, true, true, b"beta", b"2");
        check_next(&mut parser, true, true, b"cappa", b"3");
        check_next(&mut parser, false, true, b"", b"");
    }

    #[test]
    fn name_value_pairs_missing_end_quote() {
        let data = b"name=\"value";
        let mut parser = NameValuePairsIterator::new(data, b';');
        assert!(parser.valid());

        check_next(&mut parser, true, true, b"name", b"value");
        check_next(&mut parser, false, true, b"", b"");
    }

    #[test]
    fn name_value_pairs_strict_quotes_escaped_end_quote() {
        let data = b"foo=bar; name=\"value\\\"";
        let mut parser =
            NameValuePairsIterator::with_options(data, b';', Values::Required, Quotes::Strict);
        assert!(parser.valid());

        check_next(&mut parser, true, true, b"foo", b"bar");
        check_next(&mut parser, false, false, b"", b"");
    }

    #[test]
    fn name_value_pairs_strict_quotes_quote_in_value() {
        let data = b"foo=\"bar\"; name=\"va\"lue\"";
        let mut parser =
            NameValuePairsIterator::with_options(data, b';', Values::Required, Quotes::Strict);
        assert!(parser.valid());

        check_next(&mut parser, true, true, b"foo", b"bar");
        check_next(&mut parser, false, false, b"", b"");
    }

    #[test]
    fn name_value_pairs_strict_quotes_missing_end_quote() {
        let data = b"foo=\"bar\"; name=\"value";
        let mut parser =
            NameValuePairsIterator::with_options(data, b';', Values::Required, Quotes::Strict);
        assert!(parser.valid());

        check_next(&mut parser, true, true, b"foo", b"bar");
        check_next(&mut parser, false, false, b"", b"");
    }

    #[test]
    fn name_value_pairs_strict_quotes_single_quotes() {
        let data = b"foo=\"bar\"; name='value; ok=it'";
        let mut parser =
            NameValuePairsIterator::with_options(data, b';', Values::Required, Quotes::Strict);
        assert!(parser.valid());

        check_next(&mut parser, true, true, b"foo", b"bar");
        check_next(&mut parser, true, true, b"name", b"'value");
        check_next(&mut parser, true, true, b"ok", b"it'");
    }
}
