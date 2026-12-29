// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_request_headers.{h,cc}`: the headers of an HTTP
//! request, kept in insertion order, with case-insensitive names.
//!
//! Header names and values are byte strings (`&[u8]`, `Vec<u8>`), as in C++.
//!
//! C++ `CHECK`s that reject an invalid header name or value crash the
//! process. This port cannot panic on caller input, so such a call does
//! nothing: the headers are left unchanged. Callers can test the input with
//! `http_util::is_valid_header_name()` and `is_valid_header_value()` first.

use chromium_base::value::{Dict, Value};
use net_base_s1::url_util::is_localhost;
use net_log_s1::net_log_capture_mode::NetLogCaptureMode;
use net_log_s1::net_log_values::net_log_string_value;
use url_s2::gurl::GURL;

use crate::http_log_util::{elide_header_value_for_net_log, SplitAuthChallenge};
use crate::source_stream_type::{SourceStreamType, SourceStreamTypeSet};
use http_util::{is_valid_header_name, is_valid_header_value, trim_lws};

pub const CONNECT_METHOD: &[u8] = b"CONNECT";
pub const DELETE_METHOD: &[u8] = b"DELETE";
pub const GET_METHOD: &[u8] = b"GET";
pub const HEAD_METHOD: &[u8] = b"HEAD";
pub const OPTIONS_METHOD: &[u8] = b"OPTIONS";
pub const PATCH_METHOD: &[u8] = b"PATCH";
pub const POST_METHOD: &[u8] = b"POST";
pub const PUT_METHOD: &[u8] = b"PUT";
pub const TRACE_METHOD: &[u8] = b"TRACE";
pub const TRACK_METHOD: &[u8] = b"TRACK";

pub const ACCEPT: &[u8] = b"Accept";
pub const ACCEPT_CHARSET: &[u8] = b"Accept-Charset";
pub const ACCEPT_ENCODING: &[u8] = b"Accept-Encoding";
pub const ACCEPT_LANGUAGE: &[u8] = b"Accept-Language";
pub const AUTHORIZATION: &[u8] = b"Authorization";
pub const CACHE_CONTROL: &[u8] = b"Cache-Control";
pub const CONNECTION: &[u8] = b"Connection";
pub const CONTENT_LENGTH: &[u8] = b"Content-Length";
pub const CONTENT_TYPE: &[u8] = b"Content-Type";
pub const COOKIE: &[u8] = b"Cookie";
pub const DNT: &[u8] = b"DNT";
pub const HOST: &[u8] = b"Host";
pub const IF_MATCH: &[u8] = b"If-Match";
pub const IF_MODIFIED_SINCE: &[u8] = b"If-Modified-Since";
pub const IF_NONE_MATCH: &[u8] = b"If-None-Match";
pub const IF_RANGE: &[u8] = b"If-Range";
pub const IF_UNMODIFIED_SINCE: &[u8] = b"If-Unmodified-Since";
pub const ORIGIN: &[u8] = b"Origin";
pub const PING_FROM: &[u8] = b"Ping-From";
pub const PRAGMA: &[u8] = b"Pragma";
pub const PRIORITY: &[u8] = b"Priority";
pub const PROXY_AUTHORIZATION: &[u8] = b"Proxy-Authorization";
pub const PROXY_CONNECTION: &[u8] = b"Proxy-Connection";
pub const RANGE: &[u8] = b"Range";
pub const REFERER: &[u8] = b"Referer";
pub const SEC_GPC: &[u8] = b"Sec-GPC";
pub const SEC_PRIVATE_VERIFICATION_TOKEN: &[u8] = b"Sec-Private-Verification-Token";
pub const SEC_PURPOSE: &[u8] = b"Sec-Purpose";
pub const TRANSFER_ENCODING: &[u8] = b"Transfer-Encoding";
pub const UPGRADE_INSECURE_REQUESTS: &[u8] = b"Upgrade-Insecure-Requests";
pub const USER_AGENT: &[u8] = b"User-Agent";

/// Content codings that are advertised in `Accept-Encoding`.
const ENCODING_GZIP: &[u8] = b"gzip";
const ENCODING_DEFLATE: &[u8] = b"deflate";
const ENCODING_BROTLI: &[u8] = b"br";
const ENCODING_ZSTD: &[u8] = b"zstd";

/// A header name and value. Same as `HttpRequestHeaders::HeaderKeyValuePair`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeaderKeyValuePair {
    pub key: Vec<u8>,
    pub value: Vec<u8>,
}

impl HeaderKeyValuePair {
    /// Builds a pair from a key and a value. Both are copied.
    pub fn new(key: &[u8], value: &[u8]) -> Self {
        HeaderKeyValuePair {
            key: key.to_vec(),
            value: value.to_vec(),
        }
    }
}

/// The headers of an HTTP request. Same as `net::HttpRequestHeaders`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HttpRequestHeaders {
    headers: Vec<HeaderKeyValuePair>,
}

/// Iterates over the headers in insertion order. Same as
/// `HttpRequestHeaders::Iterator`: call `get_next()` first, then read `name()`
/// and `value()` while it returns true.
#[derive(Debug)]
pub struct Iterator<'a> {
    headers: &'a [HeaderKeyValuePair],
    started: bool,
    index: usize,
}

impl<'a> Iterator<'a> {
    /// Starts an iterator over `headers`. The iterator is not yet positioned on
    /// a header.
    pub fn new(headers: &'a HttpRequestHeaders) -> Self {
        Iterator {
            headers: &headers.headers,
            started: false,
            index: 0,
        }
    }

    /// Moves to the next header. Returns false when there is no header there.
    pub fn get_next(&mut self) -> bool {
        if !self.started {
            self.started = true;
            return self.index < self.headers.len();
        }
        if self.index >= self.headers.len() {
            return false;
        }
        self.index += 1;
        self.index < self.headers.len()
    }

    /// The name of the current header. The C++ code reads an invalid iterator
    /// here, which is undefined. This port returns an empty name instead.
    pub fn name(&self) -> &'a [u8] {
        self.headers
            .get(self.index)
            .map_or(&[][..], |header| header.key.as_slice())
    }

    /// The value of the current header. Returns an empty value when there is no
    /// current header, see `name()`.
    pub fn value(&self) -> &'a [u8] {
        self.headers
            .get(self.index)
            .map_or(&[][..], |header| header.value.as_slice())
    }
}

/// Returns true if `stream_type` may be advertised. `None` means that every
/// type is accepted.
fn supports_stream_type(
    accepted_stream_types: Option<SourceStreamTypeSet>,
    stream_type: SourceStreamType,
) -> bool {
    match accepted_stream_types {
        None => true,
        Some(set) => set.has(stream_type),
    }
}

/// Returns true if `c` is ASCII whitespace as in `base::IsAsciiWhitespace()`.
/// That includes `\v`, which Rust's `u8::is_ascii_whitespace()` does not.
fn is_base_ascii_whitespace(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// Trims ASCII whitespace from both ends, as `base::TRIM_WHITESPACE` does.
fn trim_base_ascii_whitespace(input: &[u8]) -> &[u8] {
    let start = input
        .iter()
        .position(|&c| !is_base_ascii_whitespace(c))
        .unwrap_or(input.len());
    let end = input
        .iter()
        .rposition(|&c| !is_base_ascii_whitespace(c))
        .map_or(start, |i| i + 1);
    &input[start..end]
}

/// Splits `input` at each occurrence of `\r\n`. Each piece is trimmed of
/// ASCII whitespace, and empty pieces are dropped. Same as
/// `base::SplitStringPieceUsingSubstr(headers, "\r\n", TRIM_WHITESPACE,
/// SPLIT_WANT_NONEMPTY)`.
fn split_header_lines(input: &[u8]) -> Vec<&[u8]> {
    let mut pieces = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i + 1 < input.len() {
        if input[i] == b'\r' && input[i + 1] == b'\n' {
            pieces.push(&input[start..i]);
            i += 2;
            start = i;
        } else {
            i += 1;
        }
    }
    pieces.push(&input[start..]);
    pieces
        .into_iter()
        .map(trim_base_ascii_whitespace)
        .filter(|piece| !piece.is_empty())
        .collect()
}

impl HttpRequestHeaders {
    /// Creates an empty set of headers.
    pub fn new() -> Self {
        HttpRequestHeaders::default()
    }

    /// Returns true if there are no headers.
    pub fn is_empty(&self) -> bool {
        self.headers.is_empty()
    }

    /// Returns true if a header named `key` exists. The name is compared
    /// case-insensitively.
    pub fn has_header(&self, key: &[u8]) -> bool {
        self.find_header(key).is_some()
    }

    /// Returns the value of the header named `key`, or `None`.
    pub fn get_header_view(&self, key: &[u8]) -> Option<&[u8]> {
        self.find_header(key)
            .map(|index| self.headers[index].value.as_slice())
    }

    /// Returns a copy of the value of the header named `key`, or `None`.
    pub fn get_header(&self, key: &[u8]) -> Option<Vec<u8>> {
        self.get_header_view(key).map(<[u8]>::to_vec)
    }

    /// Removes all headers.
    pub fn clear(&mut self) {
        self.headers.clear();
    }

    /// Sets the header `key` to `value`. Replaces the value of an existing
    /// header with the same name (case-insensitively), or appends a new one.
    /// Does nothing if the name or the value is invalid, see the module
    /// documentation.
    pub fn set_header(&mut self, key: &[u8], value: &[u8]) {
        if !is_valid_header_name(key) || !is_valid_header_value(value) {
            return;
        }
        self.set_header_internal(key, value);
    }

    /// Sets the header without checking the name or the value, for tests. The
    /// C++ name is `SetHeaderWithoutCheckForTesting`.
    pub fn set_header_without_check_for_testing(&mut self, key: &[u8], value: &[u8]) {
        self.set_header_internal(key, value);
    }

    /// Adds the header only if no header with that name exists. Does nothing
    /// if the name or the value is invalid.
    pub fn set_header_if_missing(&mut self, key: &[u8], value: &[u8]) {
        if !is_valid_header_name(key) || !is_valid_header_value(value) {
            return;
        }
        if self.find_header(key).is_none() {
            self.headers.push(HeaderKeyValuePair::new(key, value));
        }
    }

    /// Removes the header named `key`, if present.
    pub fn remove_header(&mut self, key: &[u8]) {
        if let Some(index) = self.find_header(key) {
            self.headers.remove(index);
        }
    }

    /// Parses one `key: value` line and sets the header. The value is trimmed
    /// of leading and trailing LWS. A line without a colon, with an empty or
    /// invalid name, or with an invalid value is ignored. (The C++ code logs
    /// `DFATAL` for these, which is a crash in debug builds.)
    pub fn add_header_from_string(&mut self, header_line: &[u8]) {
        let Some(key_end) = header_line.iter().position(|&c| c == b':') else {
            return;
        };
        if key_end == 0 {
            return;
        }
        let header_key = &header_line[..key_end];
        if !is_valid_header_name(header_key) {
            return;
        }
        let value_index = key_end + 1;
        if value_index < header_line.len() {
            let header_value = trim_lws(&header_line[value_index..]);
            if !is_valid_header_value(header_value) {
                return;
            }
            self.set_header(header_key, header_value);
        } else {
            // The colon is the last byte, so the value is empty.
            self.set_header(header_key, b"");
        }
    }

    /// Parses several header lines separated by `\r\n`. See
    /// `split_header_lines()` for how the lines are split.
    pub fn add_headers_from_string(&mut self, headers: &[u8]) {
        for header in split_header_lines(headers) {
            self.add_header_from_string(header);
        }
    }

    /// Sets every header of `other` on this object, in order.
    pub fn merge_from(&mut self, other: &HttpRequestHeaders) {
        for header in &other.headers {
            self.set_header(&header.key, &header.value);
        }
    }

    /// Exchanges the headers of `self` and `other`. Same as
    /// `HttpRequestHeaders::Swap()`.
    pub fn swap(&mut self, other: &mut HttpRequestHeaders) {
        std::mem::swap(&mut self.headers, &mut other.headers);
    }

    /// Serializes the headers as the header block of an HTTP request. Each
    /// header is written as `key: value\r\n`, followed by one more `\r\n`. The
    /// C++ name is `ToString`.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for header in &self.headers {
            out.extend_from_slice(&header.key);
            out.extend_from_slice(b": ");
            out.extend_from_slice(&header.value);
            out.extend_from_slice(b"\r\n");
        }
        out.extend_from_slice(b"\r\n");
        out
    }

    /// The NetLog parameters for these headers. `request_line` is logged as
    /// `line`. The header values are elided by `elide_header_value_for_net_log`.
    pub fn net_log_params(
        &self,
        request_line: &[u8],
        capture_mode: NetLogCaptureMode,
        split_challenge: SplitAuthChallenge,
    ) -> Dict {
        let mut dict = Dict::new();
        dict.insert("line".to_string(), net_log_string_value(request_line));
        let mut headers = Vec::with_capacity(self.headers.len());
        for header in &self.headers {
            let log_value = elide_header_value_for_net_log(
                capture_mode,
                &header.key,
                &header.value,
                split_challenge,
            );
            let mut entry = header.key.clone();
            entry.extend_from_slice(b": ");
            entry.extend_from_slice(&log_value);
            headers.push(net_log_string_value(&entry));
        }
        dict.insert("headers".to_string(), Value::List(headers));
        dict
    }

    /// The headers in insertion order.
    pub fn get_header_vector(&self) -> &[HeaderKeyValuePair] {
        &self.headers
    }

    /// Sets `Accept-Encoding` to the encodings this client supports, unless
    /// the header is already set.
    ///
    /// If there is a `Range` header, `identity` is set instead. `gzip` and
    /// `deflate` are advertised when the stream type is accepted. `br` and
    /// `zstd` are advertised only when enabled and the URL is cryptographic
    /// or on localhost. `accepted_stream_types` of `None` accepts every type.
    pub fn set_accept_encoding_if_missing(
        &mut self,
        url: &GURL,
        accepted_stream_types: Option<SourceStreamTypeSet>,
        enable_brotli: bool,
        enable_zstd: bool,
    ) {
        if self.has_header(ACCEPT_ENCODING) {
            return;
        }
        if self.has_header(RANGE) {
            self.set_header(ACCEPT_ENCODING, b"identity");
            return;
        }
        let mut advertised: Vec<&[u8]> = Vec::with_capacity(4);
        if supports_stream_type(accepted_stream_types, SourceStreamType::Gzip) {
            advertised.push(ENCODING_GZIP);
        }
        if supports_stream_type(accepted_stream_types, SourceStreamType::Deflate) {
            advertised.push(ENCODING_DEFLATE);
        }
        let can_use_advanced_encodings = url.scheme_is_cryptographic() || is_localhost(url);
        if enable_brotli
            && supports_stream_type(accepted_stream_types, SourceStreamType::Brotli)
            && can_use_advanced_encodings
        {
            advertised.push(ENCODING_BROTLI);
        }
        if enable_zstd
            && supports_stream_type(accepted_stream_types, SourceStreamType::Zstd)
            && can_use_advanced_encodings
        {
            advertised.push(ENCODING_ZSTD);
        }
        if !advertised.is_empty() {
            let value = advertised.join(&b", "[..]);
            self.set_header(ACCEPT_ENCODING, &value);
        }
    }

    /// The index of the header named `key`, compared case-insensitively.
    fn find_header(&self, key: &[u8]) -> Option<usize> {
        self.headers
            .iter()
            .position(|header| key.eq_ignore_ascii_case(&header.key))
    }

    /// Sets the header without checks. Replaces the value of an existing header
    /// with the same name, or appends a new header.
    fn set_header_internal(&mut self, key: &[u8], value: &[u8]) {
        match self.find_header(key) {
            Some(index) => self.headers[index].value = value.to_vec(),
            None => self.headers.push(HeaderKeyValuePair::new(key, value)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source_stream_type::SourceStreamType;
    use url_parse_s1::gurl;

    fn text(headers: &HttpRequestHeaders) -> String {
        String::from_utf8(headers.to_bytes()).expect("test headers are UTF-8")
    }

    #[test]
    fn swap_exchanges_the_headers() {
        let mut first = HttpRequestHeaders::new();
        first.set_header(b"Foo", b"bar");
        let mut second = HttpRequestHeaders::new();
        second.set_header(b"Baz", b"qux");
        second.set_header(b"Quux", b"corge");
        first.swap(&mut second);
        assert_eq!(text(&first), "Baz: qux\r\nQuux: corge\r\n\r\n");
        assert_eq!(text(&second), "Foo: bar\r\n\r\n");
    }

    #[test]
    fn has_header() {
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"Foo", b"bar");
        assert!(headers.has_header(b"foo"));
        assert!(headers.has_header(b"Foo"));
        assert!(!headers.has_header(b"Fo"));
    }

    #[test]
    fn set_header() {
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"Foo", b"bar");
        assert_eq!(text(&headers), "Foo: bar\r\n\r\n");
    }

    #[test]
    fn set_multiple_headers() {
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"Cookie-Monster", b"Nom nom nom");
        headers.set_header(b"Domo-Kun", b"Loves Chrome");
        assert_eq!(
            text(&headers),
            "Cookie-Monster: Nom nom nom\r\nDomo-Kun: Loves Chrome\r\n\r\n"
        );
    }

    #[test]
    fn set_header_twice() {
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"Foo", b"bar");
        headers.set_header(b"Foo", b"bar");
        assert_eq!(text(&headers), "Foo: bar\r\n\r\n");
    }

    #[test]
    fn set_header_twice_case_insensitive() {
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"Foo", b"bar");
        headers.set_header(b"FoO", b"Bar");
        assert_eq!(text(&headers), "Foo: Bar\r\n\r\n");
    }

    #[test]
    fn set_header_twice_same_prefix() {
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"FooBar", b"baz");
        headers.set_header(b"Foo", b"qux");
        assert_eq!(text(&headers), "FooBar: baz\r\nFoo: qux\r\n\r\n");
    }

    #[test]
    fn set_empty_header() {
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"Foo", b"Bar");
        headers.set_header(b"Bar", b"");
        assert_eq!(text(&headers), "Foo: Bar\r\nBar: \r\n\r\n");
    }

    #[test]
    fn set_header_invalid_is_ignored() {
        // C++ CHECKs here. This port leaves the headers unchanged.
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"Foo Bar", b"x");
        headers.set_header(b"Foo", b"a\r\nb");
        headers.set_header(b"", b"x");
        assert!(headers.is_empty());
    }

    #[test]
    fn set_header_if_missing() {
        let mut headers = HttpRequestHeaders::new();
        headers.set_header_if_missing(b"Foo", b"Bar");
        assert_eq!(text(&headers), "Foo: Bar\r\n\r\n");
        headers.set_header_if_missing(b"Foo", b"Baz");
        assert_eq!(text(&headers), "Foo: Bar\r\n\r\n");
    }

    #[test]
    fn remove_header() {
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"Foo", b"bar");
        headers.remove_header(b"Foo");
        assert_eq!(text(&headers), "\r\n");
    }

    #[test]
    fn remove_header_missing_header() {
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"Foo", b"bar");
        headers.remove_header(b"Bar");
        assert_eq!(text(&headers), "Foo: bar\r\n\r\n");
    }

    #[test]
    fn remove_header_case_insensitive() {
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"Foo", b"bar");
        headers.set_header(b"All-Your-Base", b"Belongs To Chrome");
        headers.remove_header(b"foo");
        assert_eq!(text(&headers), "All-Your-Base: Belongs To Chrome\r\n\r\n");
    }

    #[test]
    fn add_header_from_string() {
        let mut headers = HttpRequestHeaders::new();
        headers.add_header_from_string(b"Foo: bar");
        assert_eq!(text(&headers), "Foo: bar\r\n\r\n");
    }

    #[test]
    fn add_header_from_string_no_leading_whitespace() {
        let mut headers = HttpRequestHeaders::new();
        headers.add_header_from_string(b"Foo:bar");
        assert_eq!(text(&headers), "Foo: bar\r\n\r\n");
    }

    #[test]
    fn add_header_from_string_more_leading_whitespace() {
        let mut headers = HttpRequestHeaders::new();
        headers.add_header_from_string(b"Foo: \t  \t  bar");
        assert_eq!(text(&headers), "Foo: bar\r\n\r\n");
    }

    #[test]
    fn add_header_from_string_trailing_whitespace() {
        let mut headers = HttpRequestHeaders::new();
        headers.add_header_from_string(b"Foo: bar  \t  \t   ");
        assert_eq!(text(&headers), "Foo: bar\r\n\r\n");
    }

    #[test]
    fn add_header_from_string_leading_trailing_whitespace() {
        let mut headers = HttpRequestHeaders::new();
        headers.add_header_from_string(b"Foo: \t    bar\t       ");
        assert_eq!(text(&headers), "Foo: bar\r\n\r\n");
    }

    #[test]
    fn add_header_from_string_with_empty_value() {
        let mut headers = HttpRequestHeaders::new();
        headers.add_header_from_string(b"Foo:");
        assert_eq!(text(&headers), "Foo: \r\n\r\n");
    }

    #[test]
    fn add_header_from_string_with_whitespace_value() {
        let mut headers = HttpRequestHeaders::new();
        headers.add_header_from_string(b"Foo: ");
        assert_eq!(text(&headers), "Foo: \r\n\r\n");
    }

    #[test]
    fn add_header_from_string_malformed_is_ignored() {
        // The C++ code logs DFATAL here. These lines are ignored.
        let mut headers = HttpRequestHeaders::new();
        headers.add_header_from_string(b"Foo");
        headers.add_header_from_string(b": bar");
        headers.add_header_from_string(b"Foo Bar: x");
        headers.add_header_from_string(b"Foo: a\0b");
        assert!(headers.is_empty());
    }

    #[test]
    fn add_headers_from_string() {
        let mut headers = HttpRequestHeaders::new();
        headers.add_headers_from_string(b"A: 1\r\n \t \r\n\r\nB:2 \r\nC: 3");
        assert_eq!(text(&headers), "A: 1\r\nB: 2\r\nC: 3\r\n\r\n");
    }

    #[test]
    fn merge_from() {
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"A", b"A");
        headers.set_header(b"B", b"B");
        let mut headers2 = HttpRequestHeaders::new();
        headers2.set_header(b"B", b"b");
        headers2.set_header(b"C", b"c");
        headers.merge_from(&headers2);
        assert_eq!(text(&headers), "A: A\r\nB: b\r\nC: c\r\n\r\n");
    }

    #[test]
    fn assign() {
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"A", b"A");
        headers.set_header(b"B", b"B");
        let mut headers2 = HttpRequestHeaders::new();
        headers2.set_header(b"B", b"b");
        headers2.set_header(b"C", b"c");
        headers = headers2;
        assert_eq!(text(&headers), "B: b\r\nC: c\r\n\r\n");
    }

    #[test]
    fn copy() {
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"A", b"A");
        headers.set_header(b"B", b"B");
        let headers2 = headers.clone();
        assert_eq!(text(&headers), text(&headers2));
    }

    #[test]
    fn iterator_walks_headers_in_order() {
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"A", b"1");
        headers.set_header(b"B", b"2");
        let mut iter = Iterator::new(&headers);
        assert!(iter.get_next());
        assert_eq!((iter.name(), iter.value()), (&b"A"[..], &b"1"[..]));
        assert!(iter.get_next());
        assert_eq!((iter.name(), iter.value()), (&b"B"[..], &b"2"[..]));
        assert!(!iter.get_next());
        assert!(!iter.get_next());
        let empty = HttpRequestHeaders::new();
        assert!(!Iterator::new(&empty).get_next());
    }

    #[test]
    fn set_accept_encoding_if_missing() {
        let https_url = gurl("https://example.com");
        let http_url = gurl("http://example.com");
        {
            let mut headers = HttpRequestHeaders::new();
            headers.set_accept_encoding_if_missing(&https_url, None, true, true);
            assert_eq!(
                headers.get_header(ACCEPT_ENCODING),
                Some(b"gzip, deflate, br, zstd".to_vec())
            );
        }
        {
            let mut headers = HttpRequestHeaders::new();
            headers.set_accept_encoding_if_missing(&http_url, None, true, true);
            assert_eq!(
                headers.get_header(ACCEPT_ENCODING),
                Some(b"gzip, deflate".to_vec())
            );
        }
        {
            let mut headers = HttpRequestHeaders::new();
            headers.set_accept_encoding_if_missing(
                &https_url,
                Some(SourceStreamTypeSet::new()),
                true,
                true,
            );
            assert_eq!(headers.get_header(ACCEPT_ENCODING), None);
        }
        {
            let mut headers = HttpRequestHeaders::new();
            let set: SourceStreamTypeSet = [SourceStreamType::Brotli, SourceStreamType::Zstd]
                .into_iter()
                .collect();
            headers.set_accept_encoding_if_missing(&https_url, Some(set), true, true);
            assert_eq!(
                headers.get_header(ACCEPT_ENCODING),
                Some(b"br, zstd".to_vec())
            );
        }
    }

    #[test]
    fn set_accept_encoding_if_missing_keeps_existing_and_range() {
        let https_url = gurl("https://example.com");
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(ACCEPT_ENCODING, b"custom");
        headers.set_accept_encoding_if_missing(&https_url, None, true, true);
        assert_eq!(
            headers.get_header(ACCEPT_ENCODING),
            Some(b"custom".to_vec())
        );

        let mut ranged = HttpRequestHeaders::new();
        ranged.set_header(RANGE, b"bytes=0-1");
        ranged.set_accept_encoding_if_missing(&https_url, None, true, true);
        assert_eq!(
            ranged.get_header(ACCEPT_ENCODING),
            Some(b"identity".to_vec())
        );
    }

    #[test]
    fn net_log_params_elides_sensitive_values() {
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(COOKIE, b"name=value");
        headers.set_header(b"Boring", b"value");
        let dict =
            headers.net_log_params(b"GET / HTTP/1.1", NetLogCaptureMode::Default, split_none);
        assert_eq!(
            dict.get("line"),
            Some(&net_log_string_value(b"GET / HTTP/1.1"))
        );
        assert_eq!(
            dict.get("headers"),
            Some(&Value::List(vec![
                net_log_string_value(b"Cookie: [10 bytes were stripped]"),
                net_log_string_value(b"Boring: value"),
            ]))
        );
    }

    /// A split function for tests that have no authentication headers.
    fn split_none(challenge: &[u8]) -> crate::http_log_util::AuthChallengeParts {
        crate::http_log_util::AuthChallengeParts {
            challenge_text_has_comma: challenge.contains(&b','),
            auth_scheme: Vec::new(),
            params: 0..0,
        }
    }
}
