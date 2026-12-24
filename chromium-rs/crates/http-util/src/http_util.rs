// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers for HTTP header and range parsing.
//!
//! Ported from `net/http/http_util.{h,cc}` (the `HttpUtil` class), and from
//! `net/http/http_byte_range.{h,cc}` for the range parsers. The C++ static
//! methods are free functions here. Inputs and outputs are byte slices, since
//! header values are not guaranteed to be UTF-8.
//!
//! See the crate documentation for what was left out.

use std::collections::BTreeSet;

use crate::byte_range::HttpByteRange;
use crate::iterators::ValuesIterator;
use crate::parse_number::{is_ascii_whitespace, parse_digits_saturating_i64, string_to_int64};
use crate::tokenizer::Tokenizer;

/// Standard range unit used by HTTP range headers.
const BYTES_UNIT: &[u8] = b"bytes";

/// The "HTTP_LWS" characters: space and horizontal tab.
pub fn is_lws(c: u8) -> bool {
    c == b' ' || c == b'\t'
}

/// Returns true if `c` is a control character (CTL) per RFC 5234 Appendix B.1.
pub fn is_control_char(c: u8) -> bool {
    c <= 0x1F || c == 0x7F
}

/// Returns `input` with leading and trailing LWS removed.
pub fn trim_lws(input: &[u8]) -> &[u8] {
    let (begin, end) = trim_lws_range(input, 0, input.len());
    input.get(begin..end).unwrap_or(&[])
}

/// Narrows the range `[begin, end)` of `input` past leading and trailing LWS.
///
/// Returns the new `(begin, end)`. C++ `HttpUtil::TrimLWS` reads past `end`
/// when it is larger than the input. Here `end` is clamped to the input length.
pub fn trim_lws_range(input: &[u8], begin: usize, end: usize) -> (usize, usize) {
    let mut begin = begin;
    let mut end = end.min(input.len());
    while begin < end && input.get(begin).is_some_and(|&c| is_lws(c)) {
        begin += 1;
    }
    while begin < end && input.get(end - 1).is_some_and(|&c| is_lws(c)) {
        end -= 1;
    }
    (begin, end)
}

/// Returns true if `c` is a valid `tchar` per RFC 7230 Section 3.2.6.
pub fn is_token_char(c: u8) -> bool {
    c > 0x20
        && c < 0x7F
        && !matches!(
            c,
            b'(' | b')'
                | b'<'
                | b'>'
                | b'@'
                | b','
                | b';'
                | b':'
                | b'\\'
                | b'"'
                | b'/'
                | b'['
                | b']'
                | b'?'
                | b'='
                | b'{'
                | b'}'
        )
}

/// Returns true if `s` is a non-empty `token` per RFC 7230 Section 3.2.6.
pub fn is_token(s: &[u8]) -> bool {
    !s.is_empty() && s.iter().all(|&c| is_token_char(c))
}

/// Returns true if `s` is a valid `parmname` per RFC 5987 Section 3.2.1.
pub fn is_parm_name(s: &[u8]) -> bool {
    !s.is_empty()
        && s.iter()
            .all(|&c| is_token_char(c) && c != b'*' && c != b'\'' && c != b'%')
}

/// Returns false if `value` contains NUL, CR or LF.
///
/// This is a sanity check and does not fully validate RFC 7230 header values.
pub fn is_valid_header_value(value: &[u8]) -> bool {
    !value.iter().any(|&c| c == 0 || c == b'\r' || c == b'\n')
}

/// Returns true if `name` is a valid HTTP header name, which is a token.
pub fn is_valid_header_name(name: &[u8]) -> bool {
    is_token(name)
}

/// Returns true if the method is "safe" per RFC 7231 Section 4.2.1.
pub fn is_method_safe(method: &[u8]) -> bool {
    method == b"GET" || method == b"HEAD" || method == b"OPTIONS" || method == b"TRACE"
}

/// Returns true if the method is idempotent per RFC 7231 Section 4.2.2.
pub fn is_method_idempotent(method: &[u8]) -> bool {
    is_method_safe(method) || method == b"PUT" || method == b"DELETE"
}

/// Fields that may not be set by scripts. From the Fetch standard.
const FORBIDDEN_HEADER_FIELDS: &[&str] = &[
    "accept-charset",
    "accept-encoding",
    "access-control-request-headers",
    "access-control-request-method",
    "connection",
    "content-length",
    "cookie",
    "cookie2",
    "date",
    "dnt",
    "expect",
    "host",
    "keep-alive",
    "origin",
    "referer",
    "set-cookie",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
    "user-agent",
    "via",
];

/// Fields that are unsafe only when their value names a forbidden method.
const FORBIDDEN_HEADER_FIELDS_WITH_FORBIDDEN_METHOD: &[&str] = &[
    "x-http-method",
    "x-http-method-override",
    "x-method-override",
];

/// Method names from the Fetch standard that the fields above may not carry.
const FORBIDDEN_METHODS: &[&str] = &["connect", "trace", "track"];

fn starts_with_ignore_case(s: &[u8], prefix: &[u8]) -> bool {
    s.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

/// Returns true if it is safe to let scripts set a header with this `name`
/// and `value`. See <https://fetch.spec.whatwg.org/#forbidden-request-header>.
///
/// The value is only inspected for the `X-HTTP-Method*` headers. This does
/// not check header validity.
pub fn is_safe_header(name: &[u8], value: &[u8]) -> bool {
    if starts_with_ignore_case(name, b"proxy-") || starts_with_ignore_case(name, b"sec-") {
        return false;
    }
    if FORBIDDEN_HEADER_FIELDS
        .iter()
        .any(|field| name.eq_ignore_ascii_case(field.as_bytes()))
    {
        return false;
    }
    let has_method_check = FORBIDDEN_HEADER_FIELDS_WITH_FORBIDDEN_METHOD
        .iter()
        .any(|field| name.eq_ignore_ascii_case(field.as_bytes()));
    if has_method_check {
        for method in ValuesIterator::new(value, b',', true) {
            if FORBIDDEN_METHODS
                .iter()
                .any(|forbidden| method.eq_ignore_ascii_case(forbidden.as_bytes()))
            {
                return false;
            }
        }
    }
    true
}

/// Headers whose repeated occurrences must not be joined with commas, because
/// their values may themselves contain commas.
const NON_COALESCING_HEADERS: &[&str] = &[
    "date",
    "expires",
    "last-modified",
    "location",
    "retry-after",
    "set-cookie",
    "www-authenticate",
    "proxy-authenticate",
    "strict-transport-security",
];

/// Returns true if repeated occurrences of header `name` must not be merged.
pub fn is_non_coalescing_header(name: &[u8]) -> bool {
    NON_COALESCING_HEADERS
        .iter()
        .any(|header| name.eq_ignore_ascii_case(header.as_bytes()))
}

/// Unquotes `s` as the C++ `UnquoteImpl` does. Returns `None` when `s` is not a
/// quoted string. With `strict`, inner unescaped quotes and an escaped final
/// quote are also rejected.
fn unquote_impl(s: &[u8], strict: bool) -> Option<Vec<u8>> {
    let (&first, _) = s.split_first()?;
    if first != b'"' {
        return None;
    }
    if s.len() < 2 || s.first() != s.last() {
        return None;
    }
    let inner = s.get(1..s.len() - 1)?;

    let mut prev_escape = false;
    let mut out = Vec::with_capacity(inner.len());
    for &c in inner {
        if c == b'\\' && !prev_escape {
            prev_escape = true;
            continue;
        }
        if strict && !prev_escape && c == b'"' {
            return None;
        }
        prev_escape = false;
        out.push(c);
    }
    if strict && prev_escape {
        return None;
    }
    Some(out)
}

/// Strips the quotes from a quoted string and unescapes quoted-pairs. If `s`
/// is not a quoted string, it is returned unchanged.
pub fn unquote(s: &[u8]) -> Vec<u8> {
    unquote_impl(s, false).unwrap_or_else(|| s.to_vec())
}

/// Like [`unquote`], but returns `None` unless `s` is a well-formed quoted
/// string.
pub fn strict_unquote(s: &[u8]) -> Option<Vec<u8>> {
    unquote_impl(s, true)
}

/// Escapes `"` and `\` in `s` and surrounds the result with quotes.
pub fn quote(s: &[u8]) -> Vec<u8> {
    let mut escaped = Vec::with_capacity(s.len() + 2);
    escaped.push(b'"');
    for &c in s {
        if c == b'"' || c == b'\\' {
            escaped.push(b'\\');
        }
        escaped.push(c);
    }
    escaped.push(b'"');
    escaped
}

/// Returns the offset of the "HTTP" that starts a status line. Up to 4 bytes of
/// junk may come before it. Returns `None` if it is not found.
pub fn locate_start_of_status_line(buf: &[u8]) -> Option<usize> {
    const SLOP: usize = 4;
    const HTTP_LEN: usize = 4;
    if buf.len() < HTTP_LEN {
        return None;
    }
    let i_max = (buf.len() - HTTP_LEN).min(SLOP);
    (0..=i_max).find(|&i| {
        buf.get(i..i + HTTP_LEN)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"http"))
    })
}

/// Shared implementation of the end-of-headers search. Returns the index just
/// past the terminating blank line, or `None` if there is none.
fn locate_end_of_headers_helper(
    buf: &[u8],
    start: usize,
    accept_empty_header_list: bool,
) -> Option<usize> {
    let mut last_c: u8 = 0;
    let mut was_lf = false;
    if accept_empty_header_list {
        // An empty header list ends with a single line break at the start.
        last_c = b'\n';
        was_lf = true;
    }

    for (i, &c) in buf.iter().enumerate().skip(start) {
        if c == b'\n' {
            if was_lf {
                return Some(i + 1);
            }
            was_lf = true;
        } else if c != b'\r' || last_c != b'\n' {
            was_lf = false;
        }
        last_c = c;
    }
    None
}

/// Returns the index just past the end-of-headers marker, where the marker is
/// LF, optionally preceded by CR, then LF, or `None` if it is not found. The first line of `buf` is taken as
/// the status line, even if it is empty. The search starts at `start`.
pub fn locate_end_of_headers(buf: &[u8], start: usize) -> Option<usize> {
    locate_end_of_headers_helper(buf, start, false)
}

/// Like [`locate_end_of_headers`], but for header lists without a status line,
/// such as trailers and multipart parts. A single leading line break counts as
/// an empty header list.
pub fn locate_end_of_additional_headers(buf: &[u8], start: usize) -> Option<usize> {
    locate_end_of_headers_helper(buf, start, true)
}

/// A header line can be continued only if it names a non-blank header.
fn is_line_segment_continuable(line: &[u8]) -> bool {
    if line.is_empty() {
        return false;
    }
    let Some(colon) = line.iter().position(|&c| c == b':') else {
        return false;
    };
    match line.get(..colon).and_then(|name| name.first()) {
        None => false,
        Some(&first) => !is_lws(first),
    }
}

/// Returns `line` with its leading LWS removed. If it is all LWS, the result is
/// empty.
fn remove_leading_non_lws(line: &[u8]) -> &[u8] {
    match line.iter().position(|&c| !is_lws(c)) {
        Some(i) => line.get(i..).unwrap_or(&[]),
        None => &[],
    }
}

/// Builds the "raw headers" form used by `HttpResponseHeaders`.
///
/// Line endings are normalized to NUL. Continuation lines (starting with LWS)
/// are joined to the previous header with a single space. Any NUL bytes in the
/// input are removed first, so they cannot be read as line terminators. Junk
/// before the status line is dropped. `input` should end at the end-of-headers
/// marker.
pub fn assemble_raw_headers(input: &[u8]) -> Vec<u8> {
    let mut input = input;
    if let Some(offset) = locate_start_of_status_line(input) {
        input = input.get(offset..).unwrap_or(&[]);
    }

    // Copy the status line.
    let status_line_end = input
        .iter()
        .position(|&c| c == b'\r' || c == b'\n')
        .unwrap_or(input.len());
    let mut raw = Vec::with_capacity(input.len() + 2);
    raw.extend_from_slice(input.get(..status_line_end).unwrap_or(&[]));
    let rest = input.get(status_line_end..).unwrap_or(&[]);

    // Every following line is a header line segment. A segment that starts
    // with LWS continues the previous one.
    let mut lines = Tokenizer::new(rest, b"\r\n");
    let mut prev_line_continuable = false;
    while let Some(line) = lines.next_token() {
        if prev_line_continuable && line.first().is_some_and(|&c| is_lws(c)) {
            raw.push(b' ');
            raw.extend_from_slice(remove_leading_non_lws(line));
        } else {
            raw.push(b'\n');
            raw.extend_from_slice(line);
            prev_line_continuable = is_line_segment_continuable(line);
        }
    }
    raw.extend_from_slice(b"\n\n");

    raw.retain(|&c| c != 0);
    for c in raw.iter_mut() {
        if *c == b'\n' {
            *c = 0;
        }
    }
    raw
}

/// Converts assembled raw headers back to HTTP response format. Each NUL
/// becomes CRLF, and a final CRLF is added. Empty fields are skipped.
pub fn convert_headers_back_to_http_response(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len() + 2);
    let mut tokens = Tokenizer::new(raw, &[0u8]);
    while let Some(token) = tokens.next_token() {
        out.extend_from_slice(token);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b"\r\n");
    out
}

/// Strips a trailing `-region` from a language tag and trims whitespace.
fn base_language_code(code: &[u8]) -> &[u8] {
    let base = match code.iter().position(|&c| c == b'-') {
        Some(pos) => code.get(..pos).unwrap_or(&[]),
        None => code,
    };
    trim_whitespace(base)
}

/// Trims ASCII whitespace from both ends, the same set as `base::kWhitespaceASCII`.
fn trim_whitespace(s: &[u8]) -> &[u8] {
    let begin = s
        .iter()
        .position(|&c| !is_ascii_whitespace(c))
        .unwrap_or(s.len());
    let end = s
        .iter()
        .rposition(|&c| !is_ascii_whitespace(c))
        .map_or(begin, |i| i + 1);
    s.get(begin..end.max(begin)).unwrap_or(&[])
}

/// Collects language tags without duplicates, joined by commas.
#[derive(Default)]
struct AcceptLanguageBuilder<'a> {
    out: Vec<u8>,
    seen: BTreeSet<&'a [u8]>,
}

impl<'a> AcceptLanguageBuilder<'a> {
    fn add(&mut self, language: &'a [u8]) {
        if self.seen.insert(language) {
            if self.out.is_empty() {
                self.out = language.to_vec();
            } else {
                self.out.push(b',');
                self.out.extend_from_slice(language);
            }
        }
    }

    fn finish(self) -> Vec<u8> {
        self.out
    }
}

/// Expands a comma-separated language list by adding each base language, such
/// as `en` for `en-US`, after its regional variants. See
/// <https://www.w3.org/International/questions/qa-lang-priorities#langtagdetail>.
///
/// Q-values are not supported.
pub fn expand_language_list(language_prefs: &[u8]) -> Vec<u8> {
    if language_prefs.is_empty() {
        return Vec::new();
    }
    let languages: Vec<&[u8]> = language_prefs
        .split(|&c| c == b',')
        .map(trim_whitespace)
        .collect();

    let mut builder = AcceptLanguageBuilder::default();
    for (i, &language) in languages.iter().enumerate() {
        builder.add(language);

        let base = base_language_code(language);
        // 'x' and 'i' are not primary language subtags (RFC 5646 Section 2.1.1).
        if base == b"x" || base == b"i" {
            continue;
        }
        let next_is_same_family = languages
            .get(i + 1)
            .is_some_and(|&next| base_language_code(next) == base);
        if !next_is_same_family {
            builder.add(base);
        }
    }
    builder.finish()
}

/// Gives each language in a comma-separated list a descending q-value, for
/// the `Accept-Language` request header.
///
/// The first language has no q-value, which means 1.0. Each later language is
/// 0.1 lower than the one before, down to a floor of 0.1. Tokens are not
/// trimmed.
pub fn generate_accept_language_header(raw_language_list: &[u8]) -> Vec<u8> {
    // q-values are tracked as integers 10 times their real value.
    const QVALUE_DECREMENT_10: u32 = 1;
    let mut qvalue10: u32 = 10;
    let mut out: Vec<u8> = Vec::new();
    let mut tokens = Tokenizer::new(raw_language_list, b",");
    while let Some(language) = tokens.next_token() {
        if qvalue10 == 10 {
            out = language.to_vec();
        } else {
            out.push(b',');
            out.extend_from_slice(language);
            out.extend_from_slice(format!(";q=0.{qvalue10}").as_bytes());
        }
        // q=0 is never useful.
        if qvalue10 > QVALUE_DECREMENT_10 {
            qvalue10 -= QVALUE_DECREMENT_10;
        }
    }
    out
}

/// Returns true if `s` contains a space or a horizontal tab.
fn contains_lws(s: &[u8]) -> bool {
    s.iter().any(|&c| is_lws(c))
}

/// Inserts `a` and `b` into `set` if either one is present, so that the two
/// names stay in step.
fn mirror_pair(set: &mut BTreeSet<Vec<u8>>, a: &[u8], b: &[u8]) {
    if set.contains(a) {
        set.insert(b.to_vec());
    }
    if set.contains(b) {
        set.insert(a.to_vec());
    }
}

/// Parses an `Accept-Encoding` value into the set of encodings the client
/// accepts, all lowercase.
///
/// Returns `None` if the value is malformed. An empty value yields `{"*"}`.
/// Otherwise `identity` is added, along with the `gzip`/`x-gzip` and
/// `compress`/`x-compress` aliases. Encodings with a zero q-value are left out.
pub fn parse_accept_encoding(accept_encoding: &[u8]) -> Option<BTreeSet<Vec<u8>>> {
    if accept_encoding.contains(&b'"') {
        return None;
    }
    let mut allowed: BTreeSet<Vec<u8>> = BTreeSet::new();

    let mut tokens = Tokenizer::new(accept_encoding, b",");
    while let Some(token) = tokens.next_token() {
        let entry = trim_lws(token);
        let Some(semicolon) = entry.iter().position(|&c| c == b';') else {
            if contains_lws(entry) {
                return None;
            }
            allowed.insert(entry.to_ascii_lowercase());
            continue;
        };

        let encoding = trim_lws(entry.get(..semicolon).unwrap_or(&[]));
        if contains_lws(encoding) {
            return None;
        }
        let params = trim_lws(entry.get(semicolon + 1..).unwrap_or(&[]));
        let equals = params.iter().position(|&c| c == b'=')?;
        let param_name = trim_lws(params.get(..equals).unwrap_or(&[]));
        if !param_name.eq_ignore_ascii_case(b"q") {
            return None;
        }
        let qvalue = trim_lws(params.get(equals + 1..).unwrap_or(&[]));
        let &first = qvalue.first()?;

        if first == b'1' {
            if "1.000".as_bytes().starts_with(qvalue) {
                allowed.insert(encoding.to_ascii_lowercase());
                continue;
            }
            return None;
        }
        if first != b'0' {
            return None;
        }
        if qvalue.len() == 1 {
            // q=0: the encoding is not acceptable.
            continue;
        }
        if qvalue.len() <= 2 || qvalue.len() > 5 {
            return None;
        }
        if qvalue.get(1) != Some(&b'.') {
            return None;
        }
        let mut nonzero_number = false;
        for &c in qvalue.get(2..).unwrap_or(&[]) {
            if !c.is_ascii_digit() {
                return None;
            }
            if c != b'0' {
                nonzero_number = true;
            }
        }
        if nonzero_number {
            allowed.insert(encoding.to_ascii_lowercase());
        }
    }

    // RFC 7231 Section 5.3.4: no Accept-Encoding header means no preference.
    if allowed.is_empty() {
        allowed.insert(b"*".to_vec());
        return Some(allowed);
    }

    // Every browser must support "identity".
    allowed.insert(b"identity".to_vec());
    mirror_pair(&mut allowed, b"gzip", b"x-gzip");
    mirror_pair(&mut allowed, b"compress", b"x-compress");
    Some(allowed)
}

/// Parses a `Content-Encoding` value into the lowercase set of encodings used.
///
/// Returns `None` if the value contains `"`, `=`, `;` or `*`, or if an encoding
/// contains LWS inside it.
pub fn parse_content_encoding(content_encoding: &[u8]) -> Option<BTreeSet<Vec<u8>>> {
    if content_encoding
        .iter()
        .any(|&c| matches!(c, b'"' | b'=' | b';' | b'*'))
    {
        return None;
    }
    let mut used: BTreeSet<Vec<u8>> = BTreeSet::new();
    let mut tokens = Tokenizer::new(content_encoding, b",");
    while let Some(token) = tokens.next_token() {
        let encoding = trim_lws(token);
        if contains_lws(encoding) {
            return None;
        }
        used.insert(encoding.to_ascii_lowercase());
    }
    Some(used)
}

/// Parses a `Range` header value (RFC 7233 Section 2.1), such as `bytes=0-99`.
///
/// Returns `None` if the header is malformed or has no ranges. Ranges that
/// fail validation are not returned, even when earlier ones parsed.
pub fn parse_range_header(ranges_specifier: &[u8]) -> Option<Vec<HttpByteRange>> {
    let equal = ranges_specifier.iter().position(|&c| c == b'=')?;
    let unit = trim_lws(ranges_specifier.get(..equal).unwrap_or(&[]));
    if !unit.eq_ignore_ascii_case(BYTES_UNIT) {
        return None;
    }

    let set = ranges_specifier.get(equal + 1..).unwrap_or(&[]);
    let mut ranges = Vec::new();
    for value in ValuesIterator::new(set, b',', true) {
        let minus = value.iter().position(|&c| c == b'-')?;
        let first_bytes = trim_lws(value.get(..minus).unwrap_or(&[]));
        let mut range = HttpByteRange::new();
        if !first_bytes.is_empty() {
            range.set_first_byte_position(string_to_int64(first_bytes)?);
        }

        let last_bytes = trim_lws(value.get(minus + 1..).unwrap_or(&[]));
        if !last_bytes.is_empty() {
            let last = string_to_int64(last_bytes)?;
            if range.has_first_byte_position() {
                range.set_last_byte_position(last);
            } else {
                range.set_suffix_length(last);
            }
        } else if !range.has_first_byte_position() {
            return None;
        }

        if !range.is_valid() {
            return None;
        }
        ranges.push(range);
    }
    if ranges.is_empty() {
        None
    } else {
        Some(ranges)
    }
}

/// Parses the single-range form of the Fetch standard's `bytes` range header.
///
/// `allow_whitespace` accepts optional tabs and spaces around `=` and `-`. At
/// least one side of the range must have digits. Digits that overflow `i64`
/// saturate to `i64::MAX`. The result is not checked with
/// [`HttpByteRange::is_valid`], so callers must do that.
/// See <https://fetch.spec.whatwg.org/#simple-range-header-value>.
pub fn parse_fetch_single_range(
    range_header_value: &[u8],
    allow_whitespace: bool,
) -> Option<HttpByteRange> {
    if !range_header_value.starts_with(BYTES_UNIT) {
        return None;
    }
    let mut parser = SingleRangeParser {
        input: range_header_value,
        pos: BYTES_UNIT.len(),
        allow_whitespace,
    };

    if !parser.consume_delimiter(b'=') {
        return None;
    }
    let range_start = parser.parse_decimal();
    if !parser.consume_delimiter(b'-') {
        return None;
    }
    let range_end = parser.parse_decimal();

    // Reject trailing input and empty ranges.
    if parser.pos < range_header_value.len() || (range_start.is_none() && range_end.is_none()) {
        return None;
    }

    match (range_start, range_end) {
        (None, Some(end)) => Some(HttpByteRange::suffix(end)),
        (Some(start), None) => Some(HttpByteRange::right_unbounded(start)),
        (Some(start), Some(end)) => Some(HttpByteRange::bounded(start, end)),
        (None, None) => None,
    }
}

/// Cursor over a `bytes=` range header, used by [`parse_fetch_single_range`].
struct SingleRangeParser<'a> {
    input: &'a [u8],
    pos: usize,
    allow_whitespace: bool,
}

impl SingleRangeParser<'_> {
    fn peek(&self) -> Option<u8> {
        self.input.get(self.pos).copied()
    }

    fn skip_optional_whitespace(&mut self) {
        if !self.allow_whitespace {
            return;
        }
        while matches!(self.peek(), Some(b' ' | b'\t')) {
            self.pos += 1;
        }
    }

    /// Skips optional whitespace, then consumes `delimiter`, then skips
    /// optional whitespace again. Returns false if the delimiter is missing.
    fn consume_delimiter(&mut self, delimiter: u8) -> bool {
        self.skip_optional_whitespace();
        if self.peek() != Some(delimiter) {
            return false;
        }
        self.pos += 1;
        self.skip_optional_whitespace();
        true
    }

    fn parse_decimal(&mut self) -> Option<i64> {
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.pos += 1;
        }
        let digits = self.input.get(start..self.pos).unwrap_or(&[]);
        parse_digits_saturating_i64(digits)
    }
}

/// The three values of a `Content-Range` header for a 206 response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentRange {
    /// Inclusive position of the first byte of the range.
    pub first_byte_position: i64,
    /// Inclusive position of the last byte of the range.
    pub last_byte_position: i64,
    /// Size in bytes of the whole object.
    pub instance_length: i64,
}

/// Parses a `Content-Range` header value for a 206 response (RFC 2616
/// Section 14.16): `bytes first-last/length`.
///
/// Returns `None` unless all three values are present and valid.
pub fn parse_content_range_header_for_206(content_range_spec: &[u8]) -> Option<ContentRange> {
    let spec = trim_lws(content_range_spec);
    let space = spec.iter().position(|&c| c == b' ')?;

    // The unit must be "bytes".
    let unit = trim_lws(spec.get(..space).unwrap_or(&[]));
    if !unit.eq_ignore_ascii_case(BYTES_UNIT) {
        return None;
    }

    let after_space = spec.get(space + 1..).unwrap_or(&[]);
    let minus = after_space.iter().position(|&c| c == b'-')?;
    let after_minus = after_space.get(minus + 1..).unwrap_or(&[]);
    let slash = after_minus.iter().position(|&c| c == b'/')?;

    let first_byte_position = string_to_int64(trim_lws(after_space.get(..minus).unwrap_or(&[])))?;
    if first_byte_position < 0 {
        return None;
    }
    let last_byte_position = string_to_int64(trim_lws(after_minus.get(..slash).unwrap_or(&[])))?;
    if last_byte_position < first_byte_position {
        return None;
    }
    let instance_length = string_to_int64(trim_lws(after_minus.get(slash + 1..).unwrap_or(&[])))?;
    if instance_length <= last_byte_position {
        return None;
    }

    Some(ContentRange {
        first_byte_position,
        last_byte_position,
        instance_length,
    })
}

/// The status codes that have their own histogram buckets. Returns `0` (for
/// invalid codes) followed by every code from 100 to 599.
pub fn status_codes_for_histogram() -> Vec<i32> {
    let mut codes = vec![0];
    codes.extend(100..=599);
    codes
}

/// Maps `code` to one of the values in [`status_codes_for_histogram`].
/// Codes outside 100..=599 map to 0.
pub fn map_status_code_for_histogram(code: i32) -> i32 {
    if (100..=599).contains(&code) {
        code
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nul_to_pipe(v: &[u8]) -> String {
        v.iter()
            .map(|&c| if c == 0 { '|' } else { char::from(c) })
            .collect()
    }

    fn pipe_to_nul(s: &str) -> Vec<u8> {
        s.bytes().map(|b| if b == b'|' { 0 } else { b }).collect()
    }

    #[test]
    fn is_safe_header() {
        let unsafe_headers = [
            "sec-",
            "sEc-",
            "sec-foo",
            "sEc-FoO",
            "proxy-",
            "pRoXy-",
            "proxy-foo",
            "pRoXy-FoO",
            "accept-charset",
            "accept-encoding",
            "access-control-request-headers",
            "access-control-request-method",
            "connection",
            "content-length",
            "cookie",
            "cookie2",
            "date",
            "dnt",
            "expect",
            "host",
            "keep-alive",
            "origin",
            "referer",
            "set-cookie",
            "te",
            "trailer",
            "transfer-encoding",
            "upgrade",
            "user-agent",
            "via",
        ];
        for header in unsafe_headers {
            assert!(!super::is_safe_header(header.as_bytes(), b""), "{header}");
            let upper = header.to_ascii_uppercase();
            assert!(!super::is_safe_header(upper.as_bytes(), b""), "{header}");
        }

        let safe_headers = [
            "foo",
            "x-",
            "x-foo",
            "content-disposition",
            "update",
            "accept-charseta",
            "accept_charset",
            "accept-encodinga",
            "accept_encoding",
            "access-control-request-headersa",
            "access-control-request-header",
            "access_control_request_header",
            "access-control-request-methoda",
            "access_control_request_method",
            "connectiona",
            "content-lengtha",
            "content_length",
            "content-transfer-encoding",
            "cookiea",
            "cookie2a",
            "cookie3",
            "content-transfer-encodinga",
            "content_transfer_encoding",
            "datea",
            "expecta",
            "hosta",
            "keep-alivea",
            "keep_alive",
            "origina",
            "referera",
            "referrer",
            "tea",
            "trailera",
            "transfer-encodinga",
            "transfer_encoding",
            "upgradea",
            "user-agenta",
            "user_agent",
            "viaa",
            // The following three headers are safe unless a value names a
            // forbidden method.
            "x-http-method",
            "x-http-method-override",
            "x-method-override",
        ];
        for header in safe_headers {
            assert!(super::is_safe_header(header.as_bytes(), b""), "{header}");
            let upper = header.to_ascii_uppercase();
            assert!(super::is_safe_header(upper.as_bytes(), b""), "{header}");
        }

        let disallowed_values: [(&str, bool); 13] = [
            ("connect", false),
            ("trace", false),
            ("track", false),
            ("CONNECT", false),
            ("cOnnEcT", false),
            ("get", true),
            ("get,post", true),
            ("get,connect", false),
            ("get, connect", false),
            ("get,connect ", false),
            ("get,connect ,post", false),
            ("get,,,,connect", false),
            ("trace,get,PUT", false),
        ];
        for header in [
            "x-http-method",
            "x-http-method-override",
            "x-method-override",
        ] {
            for (value, is_safe) in disallowed_values {
                assert_eq!(
                    is_safe,
                    super::is_safe_header(header.as_bytes(), value.as_bytes()),
                    "{header}: {value}"
                );
            }
        }
    }

    #[test]
    fn unquote() {
        // Replace <backslash> " with ".
        assert_eq!(super::unquote(b"\"xyz\\\"abc\""), b"xyz\"abc");
        // Replace <backslash> <backslash> with <backslash>.
        assert_eq!(super::unquote(b"\"xyz\\\\abc\""), b"xyz\\abc");
        assert_eq!(super::unquote(b"\"xyz\\\\\\\\\\\\abc\""), b"xyz\\\\\\abc");
        // Replace <backslash> X with X.
        assert_eq!(super::unquote(b"\"xyz\\Xabc\""), b"xyzXabc");
        // Act as the identity on unquoted inputs.
        assert_eq!(super::unquote(b"X"), b"X");
        assert_eq!(super::unquote(b"\""), b"\"");
        // Allow quotes in the middle of the input.
        assert_eq!(super::unquote(b"\"foo\"bar\""), b"foo\"bar");
        // Allow the final quote to be escaped.
        assert_eq!(super::unquote(b"\"foo\\\""), b"foo");
    }

    #[test]
    fn strict_unquote() {
        assert_eq!(
            super::strict_unquote(b"\"xyz\\\"abc\""),
            Some(b"xyz\"abc".to_vec())
        );
        assert_eq!(
            super::strict_unquote(b"\"xyz\\\\abc\""),
            Some(b"xyz\\abc".to_vec())
        );
        assert_eq!(
            super::strict_unquote(b"\"xyz\\\\\\\\\\\\abc\""),
            Some(b"xyz\\\\\\abc".to_vec())
        );
        assert_eq!(
            super::strict_unquote(b"\"xyz\\Xabc\""),
            Some(b"xyzXabc".to_vec())
        );
        // Empty quoted string.
        assert_eq!(super::strict_unquote(b"\"\""), Some(Vec::new()));

        // Unquoted inputs, and the empty string.
        assert_eq!(super::strict_unquote(b"X"), None);
        assert_eq!(super::strict_unquote(b""), None);

        // Mismatched quotes.
        assert_eq!(super::strict_unquote(b"\""), None);
        assert_eq!(super::strict_unquote(b"\"xyz"), None);
        assert_eq!(super::strict_unquote(b"\"abc'"), None);

        // Escaped terminal quote.
        assert_eq!(super::strict_unquote(b"\"abc\\\""), None);
        assert_eq!(super::strict_unquote(b"\"\\\""), None);

        // An escaped backslash before the terminal quote is allowed.
        assert_eq!(super::strict_unquote(b"\"\\\\\""), Some(b"\\".to_vec()));

        // Single quotes do not act as quote marks.
        assert_eq!(super::strict_unquote(b"'x\"'"), None);
        assert_eq!(super::strict_unquote(b"\"x'\""), Some(b"x'".to_vec()));
        assert_eq!(super::strict_unquote(b"''"), None);
    }

    #[test]
    fn quote() {
        assert_eq!(super::quote(b"xyz\"abc"), b"\"xyz\\\"abc\"");
        assert_eq!(super::quote(b"xyz\\abc"), b"\"xyz\\\\abc\"");
        assert_eq!(super::quote(b"xyzXabc"), b"\"xyzXabc\"");
    }

    #[test]
    fn locate_end_of_headers() {
        let tests: &[(&[u8], Option<usize>)] = &[
            (b"\r\n", None),
            (b"\n", None),
            (b"\r", None),
            (b"foo", None),
            (b"\r\n\r\n", Some(4)),
            (b"foo\r\nbar\r\n\r\n", Some(12)),
            (b"foo\nbar\n\n", Some(9)),
            (b"foo\r\nbar\r\n\r\njunk", Some(12)),
            (b"foo\nbar\n\njunk", Some(9)),
            (b"foo\nbar\n\r\njunk", Some(10)),
            (b"foo\nbar\r\n\njunk", Some(10)),
        ];
        for (input, expected) in tests {
            assert_eq!(
                super::locate_end_of_headers(input, 0),
                *expected,
                "{input:?}"
            );
        }
    }

    #[test]
    fn locate_end_of_additional_headers() {
        let tests: &[(&[u8], Option<usize>)] = &[
            (b"\r\n", Some(2)),
            (b"\n", Some(1)),
            (b"\r", None),
            (b"foo", None),
            (b"\r\n\r\n", Some(2)),
            (b"foo\r\nbar\r\n\r\n", Some(12)),
            (b"foo\nbar\n\n", Some(9)),
            (b"foo\r\nbar\r\n\r\njunk", Some(12)),
            (b"foo\nbar\n\njunk", Some(9)),
            (b"foo\nbar\n\r\njunk", Some(10)),
            (b"foo\nbar\r\n\njunk", Some(10)),
        ];
        for (input, expected) in tests {
            assert_eq!(
                super::locate_end_of_additional_headers(input, 0),
                *expected,
                "{input:?}"
            );
        }
    }

    #[test]
    fn locate_start_of_status_line() {
        assert_eq!(super::locate_start_of_status_line(b"HTTP"), Some(0));
        assert_eq!(
            super::locate_start_of_status_line(b"HTTP/1.1 200 OK"),
            Some(0)
        );
        assert_eq!(
            super::locate_start_of_status_line(b"xxxxHTTP/1.1 200 OK"),
            Some(4)
        );
        assert_eq!(
            super::locate_start_of_status_line(b"xxxxxHTTP/1.1 200 OK"),
            None
        );
        assert_eq!(super::locate_start_of_status_line(b"HTT"), None);
    }

    #[test]
    fn assemble_raw_headers() {
        // '|' stands for NUL in both input and expected output.
        let tests: &[(&str, &str)] = &[
            (
                "HTTP/1.0 200 OK\r\nFoo: 1\r\nBar: 2\r\n\r\n",
                "HTTP/1.0 200 OK|Foo: 1|Bar: 2||",
            ),
            (
                "HTTP/1.0 200 OK\nFoo: 1\nBar: 2\n\n",
                "HTTP/1.0 200 OK|Foo: 1|Bar: 2||",
            ),
            // Valid line continuation (single SP).
            (
                "HTTP/1.0 200 OK\nFoo: 1\n continuation\nBar: 2\n\n",
                "HTTP/1.0 200 OK|Foo: 1 continuation|Bar: 2||",
            ),
            // Valid line continuation (single HT).
            (
                "HTTP/1.0 200 OK\nFoo: 1\n\tcontinuation\nBar: 2\n\n",
                "HTTP/1.0 200 OK|Foo: 1 continuation|Bar: 2||",
            ),
            // Valid line continuation (multiple SP).
            (
                "HTTP/1.0 200 OK\nFoo: 1\n   continuation\nBar: 2\n\n",
                "HTTP/1.0 200 OK|Foo: 1 continuation|Bar: 2||",
            ),
            // Valid line continuation (multiple HT).
            (
                "HTTP/1.0 200 OK\nFoo: 1\n\t\t\tcontinuation\nBar: 2\n\n",
                "HTTP/1.0 200 OK|Foo: 1 continuation|Bar: 2||",
            ),
            // Valid line continuation (mixed HT, SP).
            (
                "HTTP/1.0 200 OK\nFoo: 1\n \t \t continuation\nBar: 2\n\n",
                "HTTP/1.0 200 OK|Foo: 1 continuation|Bar: 2||",
            ),
            // Valid multi-line continuation.
            (
                "HTTP/1.0 200 OK\nFoo: 1\n continuation1\n\tcontinuation2\n  continuation3\nBar: 2\n\n",
                "HTTP/1.0 200 OK|Foo: 1 continuation1 continuation2 continuation3|Bar: 2||",
            ),
            // Continuation of a quoted value. Unlike Firefox, the LWS is not kept.
            (
                "HTTP/1.0 200 OK\nEtag: \"34534-d3\n    134q\"\nBar: 2\n\n",
                "HTTP/1.0 200 OK|Etag: \"34534-d3 134q\"|Bar: 2||",
            ),
            // Valid multi-line continuation, full LWS lines. One SP per continued line.
            (
                "HTTP/1.0 200 OK\nFoo: 1\n         \n\t\t\t\t\n\t  continuation\nBar: 2\n\n",
                "HTTP/1.0 200 OK|Foo: 1   continuation|Bar: 2||",
            ),
            // Valid multi-line continuation, all LWS.
            (
                "HTTP/1.0 200 OK\nFoo: 1\n         \n\t\t\t\t\n\t  \nBar: 2\n\n",
                "HTTP/1.0 200 OK|Foo: 1   |Bar: 2||",
            ),
            // Valid line continuation (no value bytes in the first line).
            (
                "HTTP/1.0 200 OK\nFoo:\n value\nBar: 2\n\n",
                "HTTP/1.0 200 OK|Foo: value|Bar: 2||",
            ),
            // Not a line continuation (can't continue status line).
            (
                "HTTP/1.0 200 OK\n Foo: 1\nBar: 2\n\n",
                "HTTP/1.0 200 OK| Foo: 1|Bar: 2||",
            ),
            // Not a line continuation (can't continue status line).
            (
                "HTTP/1.0\n 200 OK\nFoo: 1\nBar: 2\n\n",
                "HTTP/1.0| 200 OK|Foo: 1|Bar: 2||",
            ),
            // Not a line continuation (can't continue status line).
            (
                "HTTP/1.0 404\n Not Found\nFoo: 1\nBar: 2\n\n",
                "HTTP/1.0 404| Not Found|Foo: 1|Bar: 2||",
            ),
            // Unterminated status line.
            ("HTTP/1.0 200 OK", "HTTP/1.0 200 OK||"),
            // Single terminated, with headers.
            (
                "HTTP/1.0 200 OK\nFoo: 1\nBar: 2\n",
                "HTTP/1.0 200 OK|Foo: 1|Bar: 2||",
            ),
            // Not terminated, with headers.
            (
                "HTTP/1.0 200 OK\nFoo: 1\nBar: 2",
                "HTTP/1.0 200 OK|Foo: 1|Bar: 2||",
            ),
            // Not a line continuation (VT).
            (
                "HTTP/1.0 200 OK\nFoo: 1\n\x0BInvalidContinuation\nBar: 2\n\n",
                "HTTP/1.0 200 OK|Foo: 1|\x0BInvalidContinuation|Bar: 2||",
            ),
            // Not a line continuation (formfeed).
            (
                "HTTP/1.0 200 OK\nFoo: 1\n\x0CInvalidContinuation\nBar: 2\n\n",
                "HTTP/1.0 200 OK|Foo: 1|\x0CInvalidContinuation|Bar: 2||",
            ),
            // Not a line continuation: header names cannot be continued.
            (
                "HTTP/1.0 200 OK\nServ\n er: Apache\n\tInvalidContinuation\nBar: 2\n\n",
                "HTTP/1.0 200 OK|Serv| er: Apache|\tInvalidContinuation|Bar: 2||",
            ),
            // Not a line continuation: no value to continue.
            (
                "HTTP/1.0 200 OK\nFoo: 1\ngarbage\n  not-a-continuation\nBar: 2\n\n",
                "HTTP/1.0 200 OK|Foo: 1|garbage|  not-a-continuation|Bar: 2||",
            ),
            // Not a line continuation: no valid name.
            (
                "HTTP/1.0 200 OK\n: 1\n  garbage\nBar: 2\n\n",
                "HTTP/1.0 200 OK|: 1|  garbage|Bar: 2||",
            ),
            // Not a line continuation: no valid name (whitespace).
            (
                "HTTP/1.0 200 OK\n   : 1\n  garbage\nBar: 2\n\n",
                "HTTP/1.0 200 OK|   : 1|  garbage|Bar: 2||",
            ),
            // NULs in the status line are not line separators.
            (
                "HTTP/1.0 200 OK|Bar2:0|Baz2:1\r\nFoo: 1\r\nBar: 2\r\n\r\n",
                "HTTP/1.0 200 OKBar2:0Baz2:1|Foo: 1|Bar: 2||",
            ),
            // NULs in a header line are not line separators.
            (
                "HTTP/1.0 200 OK\nFoo: 1|Foo2: 3\nBar: 2\n\n",
                "HTTP/1.0 200 OK|Foo: 1Foo2: 3|Bar: 2||",
            ),
            // A NUL at the start of a line is not LWS.
            (
                "HTTP/1.0 200 OK\nFoo: 1\n|Blah: 3\nBar: 2\n\n",
                "HTTP/1.0 200 OK|Foo: 1|Blah: 3|Bar: 2||",
            ),
            // Leading slop before the status line.
            (
                "xxxHTTP/1.0 200 OK\r\nFoo: 1\r\n\r\n",
                "HTTP/1.0 200 OK|Foo: 1||",
            ),
        ];
        for (input, expected) in tests {
            let raw = super::assemble_raw_headers(&pipe_to_nul(input));
            assert_eq!(nul_to_pipe(&raw), *expected, "input={input:?}");
        }
    }

    #[test]
    fn is_valid_header_value() {
        let invalid = [
            "X-Requested-With: chrome\0Sec-Unsafe: injected",
            "X-Requested-With: chrome\r\nSec-Unsafe: injected",
            "X-Requested-With: chrome\nSec-Unsafe: injected",
            "X-Requested-With: chrome\rSec-Unsafe: injected",
        ];
        for value in invalid {
            assert!(!super::is_valid_header_value(value.as_bytes()), "{value:?}");
        }

        // Every character RFC 7230 Section 3.2.6 permits is allowed.
        let mut allowed = b"\t".to_vec();
        allowed.extend(0x20u8..0x7F);
        allowed.extend(0x80u8..=0xFF);
        assert!(super::is_valid_header_value(&allowed));
    }

    #[test]
    fn is_token_char() {
        for i in 0u8..=255 {
            let expected = !(i >= 0x7F
                || i <= 0x20
                || matches!(
                    i,
                    b'(' | b')'
                        | b'<'
                        | b'>'
                        | b'@'
                        | b','
                        | b';'
                        | b':'
                        | b'\\'
                        | b'"'
                        | b'/'
                        | b'['
                        | b']'
                        | b'?'
                        | b'='
                        | b'{'
                        | b'}'
                ));
            assert_eq!(expected, super::is_token_char(i), "i={i}");
        }
    }

    #[test]
    fn is_token() {
        assert!(super::is_token(b"valid"));
        assert!(super::is_token(b"!"));
        assert!(super::is_token(b"~"));

        assert!(!super::is_token(b""));
        assert!(!super::is_token(b"hello, world"));
        assert!(!super::is_token(b" "));
        assert!(!super::is_token(b"\0"));
        assert!(!super::is_token(b"\x01"));
        assert!(!super::is_token(b"\x7F"));
        assert!(!super::is_token(b"\x80"));
        assert!(!super::is_token(b"\xFF"));
    }

    #[test]
    fn is_parm_name() {
        assert!(super::is_parm_name(b"filename"));
        assert!(super::is_parm_name(b"filename.ext"));

        assert!(!super::is_parm_name(b""));
        assert!(!super::is_parm_name(b"file*"));
        assert!(!super::is_parm_name(b"file'name"));
        assert!(!super::is_parm_name(b"file%20name"));
        assert!(!super::is_parm_name(b"file name"));
    }

    #[test]
    fn is_lws() {
        assert!(!super::is_lws(b'\x0B'));
        assert!(!super::is_lws(0));
        assert!(!super::is_lws(b'1'));
        assert!(!super::is_lws(b'a'));
        assert!(!super::is_lws(b'.'));
        assert!(!super::is_lws(b'\n'));
        assert!(!super::is_lws(b'\r'));
        assert!(super::is_lws(b'\t'));
        assert!(super::is_lws(b' '));
    }

    #[test]
    fn trim_lws() {
        // (input, begin, end, expected begin, expected end)
        let cases: &[(&[u8], usize, usize, usize, usize)] = &[(b" \t a \t b\t \t", 0, 11, 3, 8)];
        for &(input, begin, end, expected_begin, expected_end) in cases {
            assert_eq!(
                super::trim_lws_range(input, begin, end),
                (expected_begin, expected_end)
            );
            let slice = input.get(begin..end).unwrap_or(&[]);
            let expected = input.get(expected_begin..expected_end).unwrap_or(&[]);
            assert_eq!(super::trim_lws(slice), expected);
        }
    }

    #[test]
    fn is_control_char() {
        for c in [b'1', b'a', b'.', b'$', 0x7E, 0x80, 0xFF] {
            assert!(!super::is_control_char(c), "{c}");
        }
        for c in [0, b'\x0B', b'\n', b'\r', b'\t', 0x01, 0x7F] {
            assert!(super::is_control_char(c), "{c}");
        }
    }

    fn encodings_string(set: &BTreeSet<Vec<u8>>) -> String {
        set.iter()
            .map(|e| String::from_utf8_lossy(e).into_owned())
            .collect::<Vec<_>>()
            .join("|")
    }

    #[test]
    fn parse_accept_encoding() {
        let tests: &[(&str, &str)] = &[
            ("", "*"),
            ("identity;q=1, *;q=0", "identity"),
            ("identity", "identity"),
            ("FOO, Bar", "bar|foo|identity"),
            ("foo; q=1", "foo|identity"),
            ("abc, foo; Q=1.0", "abc|foo|identity"),
            ("abc, foo;q= 1.00 , bar", "abc|bar|foo|identity"),
            ("abc, foo; q=1.000, bar", "abc|bar|foo|identity"),
            ("abc, foo ; q = 0 , bar", "abc|bar|identity"),
            ("abc, foo; q=0.0, bar", "abc|bar|identity"),
            ("abc, foo; q=0.00, bar", "abc|bar|identity"),
            ("abc, foo; q=0.000, bar", "abc|bar|identity"),
            ("abc, foo; q=0.001, bar", "abc|bar|foo|identity"),
            ("gzip", "gzip|identity|x-gzip"),
            ("x-gzip", "gzip|identity|x-gzip"),
            ("compress", "compress|identity|x-compress"),
            ("x-compress", "compress|identity|x-compress"),
            ("foo bar", "INVALID"),
            ("foo;", "INVALID"),
            ("foo;w=1", "INVALID"),
            ("foo;q+1", "INVALID"),
            ("foo;q=2", "INVALID"),
            ("foo;q=1.001", "INVALID"),
            ("foo;q=0.", "INVALID"),
            ("foo,\"bar\"", "INVALID"),
        ];
        for (value, expected) in tests {
            let reformatted = match super::parse_accept_encoding(value.as_bytes()) {
                None => "INVALID".to_string(),
                Some(set) => encodings_string(&set),
            };
            assert_eq!(*expected, reformatted, "value={value:?}");
        }
    }

    #[test]
    fn parse_content_encoding() {
        let tests: &[(&str, &str)] = &[
            ("", ""),
            ("identity;q=1, *;q=0", "INVALID"),
            ("identity", "identity"),
            ("FOO, zergli , Bar", "bar|foo|zergli"),
            ("foo, *", "INVALID"),
            ("foo,\"bar\"", "INVALID"),
        ];
        for (value, expected) in tests {
            let reformatted = match super::parse_content_encoding(value.as_bytes()) {
                None => "INVALID".to_string(),
                Some(set) => encodings_string(&set),
            };
            assert_eq!(*expected, reformatted, "value={value:?}");
        }
    }

    #[test]
    fn expand_language_list() {
        assert_eq!(super::expand_language_list(b""), b"");
        assert_eq!(super::expand_language_list(b"en-US"), b"en-US,en");
        assert_eq!(super::expand_language_list(b"fr"), b"fr");

        // The base language is added after all regional codes...
        assert_eq!(
            super::expand_language_list(b"en-US,en-CA"),
            b"en-US,en-CA,en"
        );

        // ... but before other language families.
        assert_eq!(
            super::expand_language_list(b"en-US,en-CA,fr"),
            b"en-US,en-CA,en,fr"
        );
        assert_eq!(
            super::expand_language_list(b"en-US,en-CA,fr,en-AU"),
            b"en-US,en-CA,en,fr,en-AU"
        );
        assert_eq!(
            super::expand_language_list(b"en-US,en-CA,fr-CA"),
            b"en-US,en-CA,en,fr-CA,fr"
        );

        // A base language is added even if it is already in the list.
        assert_eq!(
            super::expand_language_list(b"en-US,fr-CA,it,fr,es-AR,it-IT"),
            b"en-US,en,fr-CA,fr,it,es-AR,es,it-IT"
        );
        // Whitespace is trimmed.
        assert_eq!(super::expand_language_list(b"en-US, fr"), b"en-US,en,fr");

        // 'x' and 'i' are not expanded as languages.
        assert_eq!(
            super::expand_language_list(b"x-private-agreement-subtags"),
            b"x-private-agreement-subtags"
        );
        assert_eq!(super::expand_language_list(b"i-klingon"), b"i-klingon");
    }

    #[test]
    fn generate_accept_language_header() {
        assert!(super::generate_accept_language_header(b"").is_empty());
        assert_eq!(super::generate_accept_language_header(b"es"), b"es");
        assert_eq!(
            super::generate_accept_language_header(b"en-US,fr,de"),
            b"en-US,fr;q=0.9,de;q=0.8"
        );
        assert_eq!(
            super::generate_accept_language_header(b"en-US,fr,de,ko,zh-CN,ja"),
            b"en-US,fr;q=0.9,de;q=0.8,ko;q=0.7,zh-CN;q=0.6,ja;q=0.5"
        );
        assert_eq!(
            super::generate_accept_language_header(b"en,fr,de,ko,zh-CN,ja,es,it,pt,nl,sv"),
            b"en,fr;q=0.9,de;q=0.8,ko;q=0.7,zh-CN;q=0.6,ja;q=0.5,es;q=0.4,it;q=0.3,pt;q=0.2,nl;q=0.1,sv;q=0.1"
        );
    }

    #[test]
    fn status_codes_for_histogram() {
        let codes = super::status_codes_for_histogram();
        assert_eq!(501, codes.len());
        assert_eq!(0, codes[0]);
        for i in 100..=599 {
            assert_eq!(i, codes[usize::try_from(i - 100 + 1).unwrap_or(0)]);
            assert_eq!(i, super::map_status_code_for_histogram(i));
        }
        assert_eq!(0, super::map_status_code_for_histogram(-1));
        assert_eq!(0, super::map_status_code_for_histogram(0));
        assert_eq!(0, super::map_status_code_for_histogram(99));
        assert_eq!(0, super::map_status_code_for_histogram(600));
    }

    #[test]
    fn parse_content_range_header() {
        // (spec, first, last, instance), where None means the call fails.
        type Case = (&'static str, Option<(i64, i64, i64)>);
        let tests: &[Case] = &[
            ("", None),
            ("megabytes 0-10/50", None),
            ("0-10/50", None),
            ("Bytes 0-50/51", Some((0, 50, 51))),
            ("bytes 0-50/51", Some((0, 50, 51))),
            ("bytes\t0-50/51", None),
            ("    bytes 0-50/51", Some((0, 50, 51))),
            ("    bytes    0    -   50  \t / \t51", Some((0, 50, 51))),
            ("bytes 0\t-\t50\t/\t51\t", Some((0, 50, 51))),
            ("  \tbytes\t\t\t 0\t-\t50\t/\t51\t", Some((0, 50, 51))),
            ("\t   bytes \t  0    -   50   /   5   1", None),
            ("\t   bytes \t  0    -   5 0   /   51", None),
            ("bytes 50-0/51", None),
            ("bytes * /*", None),
            ("bytes *   /    *   ", None),
            ("bytes 0-50/*", None),
            ("bytes 0-50  /    * ", None),
            (
                "bytes 0-10000000000/10000000001",
                Some((0, 10000000000, 10000000001)),
            ),
            ("bytes 0-10000000000/10000000000", None),
            // 64-bit wraparound.
            ("bytes 0 - 9223372036854775807 / 100", None),
            // 64-bit wraparound.
            ("bytes 0 - 100 / -9223372036854775808", None),
            ("bytes */50", None),
            ("bytes 0-50/10", None),
            ("bytes 40-50/45", None),
            ("bytes 0-50/-10", None),
            ("bytes 0-0/1", Some((0, 0, 1))),
            ("bytes 0-40000000000000000000/40000000000000000001", None),
            ("bytes 1-/100", None),
            ("bytes -/100", None),
            ("bytes -1/100", None),
            ("bytes 0-1233/*", None),
            ("bytes -123 - -1/100", None),
        ];
        for (spec, expected) in tests {
            let got = super::parse_content_range_header_for_206(spec.as_bytes()).map(|r| {
                (
                    r.first_byte_position,
                    r.last_byte_position,
                    r.instance_length,
                )
            });
            assert_eq!(*expected, got, "spec={spec:?}");
        }
    }

    #[test]
    fn parse_range_header() {
        let ranges = super::parse_range_header(b"bytes=0-99").expect("valid");
        assert_eq!(1, ranges.len());
        assert_eq!(0, ranges[0].first_byte_position());
        assert_eq!(99, ranges[0].last_byte_position());

        let ranges = super::parse_range_header(b"bytes=100-").expect("valid");
        assert_eq!(1, ranges.len());
        assert_eq!(100, ranges[0].first_byte_position());
        assert!(!ranges[0].has_last_byte_position());

        let ranges = super::parse_range_header(b"bytes=-50").expect("valid");
        assert_eq!(1, ranges.len());
        assert!(ranges[0].is_suffix_byte_range());
        assert_eq!(50, ranges[0].suffix_length());

        assert!(super::parse_range_header(b"bytes").is_none());
        assert!(super::parse_range_header(b"bytes=100").is_none());
    }

    /// Single-range rejection cases. Each must fail to parse.
    #[test]
    fn parse_fetch_single_range_rejects_invalid() {
        let cases: &[&str] = &[
            "",
            "byte=0-",
            "bytes",
            "bytes\t \t",
            "bytes=0-5,15-",
            "bytes=0-5, 15-",
            "bytes=0-5,",
            "bytes=-",
            "bytes=x-5",
            "bytes=5",
            "bytes=5-x",
            "bytes=x",
            "5-",
            "Bytes=0-5",
            "bytes=-5-10",
            // Trailing whitespace after the range is not allowed by the spec.
            "bytes=5-10 ",
            // Multiple ranges are not a single range.
            "bytes=0-10,15-20",
            // Extra '=' or '-' delimiters are rejected.
            "bytes==0-5",
            "bytes=0--5",
            "bytes=0-5-",
            "bytes=-0-5",
        ];
        for value in cases {
            assert!(
                super::parse_fetch_single_range(value.as_bytes(), true).is_none(),
                "{value:?}"
            );
        }
    }

    /// Syntactically valid but semantically invalid ranges still parse. Callers
    /// check `is_valid()`.
    #[test]
    fn parse_fetch_single_range_parses_semantic_invalid() {
        let zero_suffix = super::parse_fetch_single_range(b"bytes=-0", true).expect("parses");
        assert!(zero_suffix.is_suffix_byte_range());
        assert_eq!(0, zero_suffix.suffix_length());
        assert!(!zero_suffix.is_valid());

        let reversed = super::parse_fetch_single_range(b"bytes=10-5", true).expect("parses");
        assert!(!reversed.is_suffix_byte_range());
        assert_eq!(10, reversed.first_byte_position());
        assert_eq!(5, reversed.last_byte_position());
        assert!(!reversed.is_valid());

        let overflow = super::parse_fetch_single_range(b"bytes=999999999999999999999-5", true)
            .expect("parses");
        assert!(!overflow.is_valid());
    }

    #[test]
    fn parse_fetch_single_range_accepts_normal() {
        let cases: &[(&str, i64, i64)] = &[
            ("bytes=5-10", 5, 10),
            ("bytes=00005-00010", 5, 10),
            ("bytes=0-0", 0, 0),
        ];
        for (value, first, last) in cases {
            let range = super::parse_fetch_single_range(value.as_bytes(), true).expect(value);
            assert!(!range.is_suffix_byte_range());
            assert_eq!(*first, range.first_byte_position());
            assert_eq!(*last, range.last_byte_position());
        }
    }

    #[test]
    fn parse_fetch_single_range_accepts_suffix() {
        for value in ["bytes=-5", "bytes=-\t 5"] {
            let range = super::parse_fetch_single_range(value.as_bytes(), true).expect(value);
            assert!(range.is_suffix_byte_range());
            assert_eq!(5, range.suffix_length());
        }
    }

    #[test]
    fn parse_fetch_single_range_accepts_open_ended() {
        for value in ["bytes=5-", "bytes= 5 - ", "bytes \t =\t 5-"] {
            let range = super::parse_fetch_single_range(value.as_bytes(), true).expect(value);
            assert!(!range.is_suffix_byte_range());
            assert_eq!(5, range.first_byte_position());
            assert!(!range.has_last_byte_position());
        }
    }

    #[test]
    fn parse_fetch_single_range_accepts_whitespace_when_allowed() {
        for value in [
            "bytes =5-10",
            "bytes= 5-10",
            "bytes=5 -10",
            "bytes=5- 10",
            "bytes=5\t-\t10",
        ] {
            let range = super::parse_fetch_single_range(value.as_bytes(), true).expect(value);
            assert_eq!(5, range.first_byte_position());
            assert_eq!(10, range.last_byte_position());
            assert!(
                super::parse_fetch_single_range(value.as_bytes(), false).is_none(),
                "{value}"
            );
        }
    }

    #[test]
    fn parse_fetch_single_range_accepts_boundary_values() {
        let open_ended = super::parse_fetch_single_range(b"bytes=0-", true).expect("parses");
        assert!(!open_ended.is_suffix_byte_range());
        assert_eq!(0, open_ended.first_byte_position());
        assert!(!open_ended.has_last_byte_position());

        let suffix = super::parse_fetch_single_range(b"bytes=-1", true).expect("parses");
        assert!(suffix.is_suffix_byte_range());
        assert_eq!(1, suffix.suffix_length());
    }

    #[test]
    fn parse_fetch_single_range_accepts_valid_in_strict_mode() {
        for value in ["bytes=5-10", "bytes=5-", "bytes=-5"] {
            assert!(super::parse_fetch_single_range(value.as_bytes(), false).is_some());
        }
    }

    #[test]
    fn parse_fetch_single_range_saturates_overflow() {
        let max = i64::MAX;

        let bounded = super::parse_fetch_single_range(b"bytes=5-999999999999999999999", true)
            .expect("parses");
        assert!(!bounded.is_suffix_byte_range());
        assert_eq!(5, bounded.first_byte_position());
        assert_eq!(max, bounded.last_byte_position());

        let open_ended =
            super::parse_fetch_single_range(b"bytes=999999999999999999999-", true).expect("parses");
        assert!(!open_ended.is_suffix_byte_range());
        assert_eq!(max, open_ended.first_byte_position());
        assert!(!open_ended.has_last_byte_position());

        let suffix =
            super::parse_fetch_single_range(b"bytes=-999999999999999999999", true).expect("parses");
        assert!(suffix.is_suffix_byte_range());
        assert_eq!(max, suffix.suffix_length());
    }
}
