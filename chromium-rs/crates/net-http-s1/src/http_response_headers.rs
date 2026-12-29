// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_response_headers.{h,cc}`: the status line and the
//! headers of an HTTP response, with freshness and validator logic.
//!
//! ## How the headers are stored
//!
//! As in C++, the headers are kept in one byte buffer, `raw_headers`: the
//! status line, a NUL, then each header as `name:value` followed by a NUL, and
//! a final NUL. A header that is folded across several lines (or that holds a
//! comma-separated list) is split into several entries of `parsed`. The entries
//! after the first one have an empty name, and they are continuations.
//!
//! ## Dependencies that are not in this crate
//!
//! Some C++ code uses `base::Time` parsing, `net/base/mime_util` and the
//! feature list. Those are not ported yet, so the functions that need them take
//! a `&dyn ResponseHeadersDeps`. See that trait for the exact calls.

use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

use chromium_base::escape::escape_non_ascii;
use chromium_base::pickle::{Pickle, PickleIterator};
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use http_util::{
    assemble_raw_headers, is_non_coalescing_header, parse_content_range_header_for_206, trim_lws,
    trim_lws_range, HeadersIterator, HttpByteRange, ValuesIterator,
};
use net_log_s1::net_log_capture_mode::NetLogCaptureMode;
use net_log_s1::net_log_values::net_log_string_value;

use crate::http_log_util::{elide_header_value_for_net_log, SplitAuthChallenge};
use crate::http_status_code::{try_to_get_http_status_code, HttpStatusCode};
use crate::http_version::HttpVersion;
use crate::parse_number::{parse_int64, parse_uint32, ParseIntError, ParseIntFormat};

/// The `Content-Range` header name.
pub const CONTENT_RANGE: &[u8] = b"Content-Range";
/// The `Last-Modified` header name.
pub const LAST_MODIFIED: &[u8] = b"Last-Modified";
/// The `Vary` header name.
pub const VARY: &[u8] = b"Vary";
/// The `cache-control` header name.
pub const CACHE_CONTROL: &[u8] = b"cache-control";
/// The `no-store` directive.
pub const NO_STORE: &[u8] = b"no-store";
/// The `no-cache` directive.
pub const NO_CACHE: &[u8] = b"no-cache";
/// The `immutable` directive.
pub const IMMUTABLE: &[u8] = b"immutable";
/// The `must-revalidate` directive.
pub const MUST_REVALIDATE: &[u8] = b"must-revalidate";
/// The `max-age=` directive prefix.
pub const MAX_AGE: &[u8] = b"max-age=";
/// The `stale-while-revalidate=` directive prefix.
pub const STALE_WHILE_REVALIDATE: &[u8] = b"stale-while-revalidate=";

/// Name of the `Activate-Storage-Access` header. Not a `k` constant in C++
/// (`kActivateStorageAccessHeader` in the .cc file).
const ACTIVATE_STORAGE_ACCESS_HEADER: &[u8] = b"activate-storage-access";

/// Name of the UMA histogram recorded when a response is parsed.
const HTTP_RESPONSE_CODE_HISTOGRAM: &str = "Net.HttpResponseCode2";

/// Whether a response may be used without asking the server. Same as
/// `ValidationType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidationType {
    /// The resource is fresh.
    None,
    /// The resource requires asynchronous revalidation.
    Asynchronous,
    /// The resource requires synchronous revalidation.
    Synchronous,
}

/// Options for `persist()`. Same as the C++ `PersistOptions`, which is an int
/// that is a bit set. `PERSIST_RAW` is -1 and is not a bit.
pub type PersistOptions = i32;

/// Raw, unparsed headers.
pub const PERSIST_RAW: PersistOptions = -1;
/// Parsed headers, with everything kept.
pub const PERSIST_ALL: PersistOptions = 0;
/// Leaves out `Set-Cookie` and related headers.
pub const PERSIST_SANS_COOKIES: PersistOptions = 1 << 0;
/// Leaves out the authentication challenge headers.
pub const PERSIST_SANS_CHALLENGES: PersistOptions = 1 << 1;
/// Leaves out the hop-by-hop headers.
pub const PERSIST_SANS_HOP_BY_HOP: PersistOptions = 1 << 2;
/// Leaves out the headers that a cache may not store.
pub const PERSIST_SANS_NON_CACHEABLE: PersistOptions = 1 << 3;
/// Leaves out `Content-Range`.
pub const PERSIST_SANS_RANGES: PersistOptions = 1 << 4;
/// Leaves out `Strict-Transport-Security`.
pub const PERSIST_SANS_SECURITY_STATE: PersistOptions = 1 << 5;

/// How long a response stays fresh, and how long it may be stale. Same as
/// `HttpResponseHeaders::FreshnessLifetimes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FreshnessLifetimes {
    pub freshness: TimeDelta,
    pub staleness: TimeDelta,
}

impl Default for FreshnessLifetimes {
    fn default() -> Self {
        FreshnessLifetimes {
            freshness: TimeDelta::ZERO,
            staleness: TimeDelta::ZERO,
        }
    }
}

/// The parts of a `cache-control` value that freshness uses. Same as
/// `HttpResponseHeaders::CacheControlFreshnessDirectives`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct CacheControlFreshnessDirectives {
    immutable: bool,
    must_revalidate: bool,
    max_age: Option<TimeDelta>,
    stale_while_revalidate: Option<TimeDelta>,
}

/// Functions that this crate does not implement. The C++ code calls them from
/// `base` and from `net/base`. Each implementation must do the same as the
/// C++ function it stands for.
pub trait ResponseHeadersDeps {
    /// `base::Time::FromUTCString(text.c_str(), &result)`. The caller passes
    /// the bytes up to the first NUL, as `c_str()` would.
    fn time_from_utc_string(&self, text: &[u8]) -> Option<Time>;

    /// `base::Time::FromString(text.c_str(), &result)`, with local time. The
    /// caller passes the bytes up to the first NUL.
    fn time_from_string(&self, text: &[u8]) -> Option<Time>;

    /// `HttpUtil::ParseContentType(value, mime_type, charset, had_charset,
    /// nullptr)`. It appends to nothing: it sets `mime_type`, `charset` and
    /// `had_charset` as the C++ function does. Only `mime_type` and `charset`
    /// are read back by the caller.
    fn parse_content_type(
        &self,
        value: &[u8],
        mime_type: &mut Vec<u8>,
        charset: &mut Vec<u8>,
        had_charset: &mut bool,
    );

    /// `base::FeatureList::IsEnabled(features::kCacheControlImmutable)`.
    fn cache_control_immutable_enabled(&self) -> bool;

    /// `UMA_HISTOGRAM_ENUMERATION(histogram, sample, boundary)`.
    fn record_enumeration(&self, histogram: &str, sample: HttpStatusCode, boundary: HttpStatusCode);
}

/// A callback that receives parsed response headers. Same as
/// `ResponseHeadersCallback`.
pub type ResponseHeadersCallback = Arc<dyn Fn(Arc<HttpResponseHeaders>)>;

/// One header line in `raw_headers`, or a continuation of the header before
/// it. A continuation has `name_begin == name_end`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ParsedHeader {
    name_begin: usize,
    name_end: usize,
    value_begin: usize,
    value_end: usize,
}

impl ParsedHeader {
    /// True if this entry continues the header before it.
    fn is_continuation(&self) -> bool {
        self.name_begin == self.name_end
    }
}

/// The set of lower-case header names used by the filters. Same as the C++
/// `HeaderSet`.
type HeaderSet = HashSet<Vec<u8>>;

/// Builds an `HttpResponseHeaders` from a version, a status, and headers.
/// Same as `HttpResponseHeaders::Builder`.
#[derive(Debug)]
pub struct Builder {
    version: HttpVersion,
    status: Vec<u8>,
    headers: Vec<(Vec<u8>, Vec<u8>)>,
}

impl Builder {
    /// Starts a builder. The C++ `DCHECK` that the version is 1.0, 1.1 or 2.0
    /// is not checked here, because it is only checked in debug builds.
    pub fn new(version: HttpVersion, status: &[u8]) -> Self {
        Builder {
            version,
            status: status.to_vec(),
            headers: Vec::new(),
        }
    }

    /// Adds a header. The C++ `DCHECK`s on the name and the value are not
    /// checked here.
    pub fn add_header(&mut self, name: &[u8], value: &[u8]) -> &mut Self {
        self.headers.push((name.to_vec(), value.to_vec()));
        self
    }

    /// Builds the headers. Same as `Builder::Build()`.
    pub fn build(&self) -> Arc<HttpResponseHeaders> {
        Arc::new(HttpResponseHeaders::from_builder(
            self.version,
            &self.status,
            &self.headers,
        ))
    }
}

/// The headers of an HTTP response. Same as `net::HttpResponseHeaders`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpResponseHeaders {
    parsed: Vec<ParsedHeader>,
    raw_headers: Vec<u8>,
    response_code: i32,
    http_version: HttpVersion,
}

// Helper functions that are not members in C++.

/// Returns true if `s` contains a NUL byte.
fn has_embedded_nulls(s: &[u8]) -> bool {
    s.contains(&0)
}

/// Panics if `s` contains a NUL byte. A NUL ends a header line in the raw
/// headers, so one inside a value could add a header. Same as
/// `CheckDoesNotHaveEmbeddedNulls()`.
fn check_does_not_have_embedded_nulls(s: &[u8]) {
    assert!(!has_embedded_nulls(s), "embedded NUL in the headers");
}

/// Removes leading spaces, as `RemoveLeadingSpaces()` does.
fn remove_leading_spaces(s: &[u8]) -> &[u8] {
    let n = s.iter().take_while(|&&c| c == b' ').count();
    &s[n..]
}

/// Returns true if `value` starts with `prefix`, ignoring ASCII case. Same as
/// `base::StartsWith(..., INSENSITIVE_ASCII)`.
fn starts_with_ci(value: &[u8], prefix: &[u8]) -> bool {
    value.len() >= prefix.len() && value[..prefix.len()].eq_ignore_ascii_case(prefix)
}

/// Removes `prefix` from `value` if it is there, ignoring ASCII case. Same as
/// `base::RemovePrefix(value, prefix, INSENSITIVE_ASCII)`.
fn remove_prefix_ci<'a>(value: &'a [u8], prefix: &[u8]) -> Option<&'a [u8]> {
    if starts_with_ci(value, prefix) {
        Some(&value[prefix.len()..])
    } else {
        None
    }
}

/// Lower-cases ASCII letters, as `base::ToLowerASCII()` does.
fn to_lower_ascii(s: &[u8]) -> Vec<u8> {
    s.to_ascii_lowercase()
}

/// Returns the value of the ASCII decimal digits in `s`, saturated at
/// `i32::MAX`. The caller checks that `s` has only digits. Same as
/// `base::StringToInt()` on such input, which saturates on overflow.
fn saturating_digits_to_i32(s: &[u8]) -> i32 {
    let mut value: i64 = 0;
    for &c in s {
        value = value.saturating_mul(10).saturating_add(i64::from(c - b'0'));
        if value > i64::from(i32::MAX) {
            return i32::MAX;
        }
    }
    value as i32
}

/// Parses the status code and the reason phrase of a status line, and appends
/// them to `append_to`. Returns the status code. Same as `ParseStatus()`.
///
/// Panics if the reason phrase has a NUL, as the C++ CHECK does.
fn parse_status(status: &[u8], append_to: &mut Vec<u8>) -> i32 {
    let status = remove_leading_spaces(status);
    let first_non_digit = status
        .iter()
        .position(|c| !c.is_ascii_digit())
        .unwrap_or(status.len());
    if first_non_digit == 0 {
        // Missing response status number. Assume 200.
        append_to.extend_from_slice(b" 200");
        return HttpStatusCode::HTTP_OK.0;
    }
    let code = &status[..first_non_digit];
    append_to.push(b' ');
    append_to.extend_from_slice(code);
    let response_code = saturating_digits_to_i32(code);

    let mut status = &status[first_non_digit..];
    status = remove_leading_spaces(status);
    // Remove trailing spaces.
    let end = status
        .iter()
        .rposition(|&c| c != b' ')
        .map_or(0, |last| last + 1);
    status = &status[..end];
    if status.is_empty() {
        return response_code;
    }
    check_does_not_have_embedded_nulls(status);
    append_to.push(b' ');
    append_to.extend_from_slice(status);
    response_code
}

/// Adds the header containing commas, splitting the values at each comma. The
/// caller passes the header as byte ranges of `raw`. Same as
/// `AddHeaderContainingCommas()`.
fn add_header_containing_commas(
    parsed: &mut Vec<ParsedHeader>,
    name: Range<usize>,
    values: Range<usize>,
    raw: &[u8],
) {
    let (mut name_begin, mut name_end) = (name.start, name.end);
    let name_bytes = raw.get(name_begin..name_end).unwrap_or(&[]);
    if values.start == values.end || is_non_coalescing_header(name_bytes) {
        add_header_not_containing_commas(parsed, name_begin..name_end, values);
        return;
    }
    let value_bytes = raw.get(values.clone()).unwrap_or(&[]);
    let mut it = ValuesIterator::new(value_bytes, b',', false);
    while it.next().is_some() {
        let value = values.start + it.value_begin()..values.start + it.value_end();
        add_header_not_containing_commas(parsed, name_begin..name_end, value);
        name_begin = values.end;
        name_end = values.end;
    }
}

/// Adds one entry. Same as `AddHeaderNotContainingCommas()`.
fn add_header_not_containing_commas(
    parsed: &mut Vec<ParsedHeader>,
    name: Range<usize>,
    value: Range<usize>,
) {
    parsed.push(ParsedHeader {
        name_begin: name.start,
        name_end: name.end,
        value_begin: value.start,
        value_end: value.end,
    });
}

/// Returns true if the header named `name` is one that a response update
/// must keep. Same as `ShouldUpdateHeader()`.
fn should_update_header(name: &[u8]) -> bool {
    const NON_UPDATED_HEADERS: &[&[u8]] = &[
        b"connection",
        b"proxy-connection",
        b"keep-alive",
        b"www-authenticate",
        b"proxy-authenticate",
        b"proxy-authorization",
        b"te",
        b"trailer",
        b"transfer-encoding",
        b"upgrade",
        b"content-location",
        b"content-md5",
        b"etag",
        b"content-encoding",
        b"content-range",
        b"content-type",
        b"content-length",
        b"x-frame-options",
        b"x-xss-protection",
    ];
    const NON_UPDATED_HEADER_PREFIXES: &[&[u8]] = &[b"x-content-", b"x-webkit-"];
    if NON_UPDATED_HEADERS
        .iter()
        .any(|header| name.eq_ignore_ascii_case(header))
    {
        return false;
    }
    !NON_UPDATED_HEADER_PREFIXES
        .iter()
        .any(|prefix| starts_with_ci(name, prefix))
}

/// Returns true if the status code is one that redirects. Same as
/// `IsRedirectResponseCode()`.
fn is_redirect_code(response_code: i32) -> bool {
    response_code == HttpStatusCode::HTTP_MOVED_PERMANENTLY.0
        || response_code == HttpStatusCode::HTTP_FOUND.0
        || response_code == HttpStatusCode::HTTP_SEE_OTHER.0
        || response_code == HttpStatusCode::HTTP_TEMPORARY_REDIRECT.0
        || response_code == HttpStatusCode::HTTP_PERMANENT_REDIRECT.0
}

/// Returns the bytes before the first NUL, as `std::string::c_str()` would
/// give them to a C function.
fn c_str_bytes(value: &[u8]) -> &[u8] {
    let end = value.iter().position(|&c| c == 0).unwrap_or(value.len());
    &value[..end]
}

/// Returns true if the `ETag` and the dates make the response have a strong
/// validator. Same as `HttpUtil::HasStrongValidators()`. It is here, not in
/// `http-util`, because it needs `Time::FromString`.
fn has_strong_validators(
    deps: &dyn ResponseHeadersDeps,
    version: HttpVersion,
    etag_header: Option<&[u8]>,
    last_modified_header: Option<&[u8]>,
    date_header: Option<&[u8]>,
) -> bool {
    if version < HttpVersion::new(1, 1) {
        return false;
    }
    if let Some(etag) = etag_header.filter(|etag| !etag.is_empty()) {
        match etag.iter().position(|&c| c == b'/') {
            None | Some(0) => return true,
            Some(slash) => {
                let trimmed_etag = trim_lws(&etag[..slash]);
                if !trimmed_etag.eq_ignore_ascii_case(b"w") {
                    return true;
                }
            }
        }
    }
    let Some(last_modified) =
        last_modified_header.and_then(|v| deps.time_from_string(c_str_bytes(v)))
    else {
        return false;
    };
    let Some(date) = date_header.and_then(|v| deps.time_from_string(c_str_bytes(v))) else {
        return false;
    };
    (date - last_modified).in_secs() >= 60
}

/// Returns true if the response has validators. Same as
/// `HttpUtil::HasValidators()`. It is here, not in `http-util`, because it
/// needs `Time::FromString`.
fn has_validators(
    deps: &dyn ResponseHeadersDeps,
    version: HttpVersion,
    etag_header: Option<&[u8]>,
    last_modified_header: Option<&[u8]>,
) -> bool {
    if version < HttpVersion::new(1, 0) {
        return false;
    }
    if let Some(last_modified) = last_modified_header {
        if deps.time_from_string(c_str_bytes(last_modified)).is_some() {
            return true;
        }
    }
    version >= HttpVersion::new(1, 1) && etag_header.is_some_and(|etag| !etag.is_empty())
}

impl HttpResponseHeaders {
    /// Parses headers that are in the `name: value` form, one per line. Returns
    /// `None` if the input has a NUL, or if it is longer than `i32::MAX`. Same
    /// as `TryToCreate()`.
    pub fn try_to_create(deps: &dyn ResponseHeadersDeps, headers: &[u8]) -> Option<Arc<Self>> {
        if has_embedded_nulls(headers) || headers.len() > i32::MAX as usize {
            return None;
        }
        Some(Arc::new(Self::new(deps, &assemble_raw_headers(headers))))
    }

    /// Builds the headers of a `data:` URL, with only `Content-Type`. Returns
    /// `None` if the content type has a NUL, or is longer than `i32::MAX`. Same
    /// as `TryToCreateForDataURL()`.
    pub fn try_to_create_for_data_url(
        deps: &dyn ResponseHeadersDeps,
        content_type: &[u8],
    ) -> Option<Arc<Self>> {
        if has_embedded_nulls(content_type) || content_type.len() > i32::MAX as usize {
            return None;
        }
        let mut raw_headers = b"HTTP/1.1 200 OK\0Content-Type:".to_vec();
        raw_headers.extend_from_slice(content_type);
        raw_headers.extend_from_slice(b"\0\0");
        Some(Arc::new(Self::new(deps, &raw_headers)))
    }

    /// Parses a raw header block, as received from the network. Records the
    /// response code in the `Net.HttpResponseCode2` histogram. Same as the
    /// C++ `HttpResponseHeaders(std::string_view)` constructor.
    pub fn new(deps: &dyn ResponseHeadersDeps, raw_input: &[u8]) -> Self {
        let mut headers = HttpResponseHeaders {
            parsed: Vec::new(),
            raw_headers: Vec::new(),
            response_code: -1,
            http_version: HttpVersion::default(),
        };
        headers.parse(raw_input);
        if let Some(status_code) = try_to_get_http_status_code(headers.response_code) {
            deps.record_enumeration(
                HTTP_RESPONSE_CODE_HISTOGRAM,
                status_code,
                HttpStatusCode::HTTP_STATUS_CODE_MAX,
            );
        }
        headers
    }

    /// Reads the raw headers from a pickle. Same as the C++
    /// `HttpResponseHeaders(base::PickleIterator*)` constructor. If the string
    /// cannot be read, the headers are empty, with response code -1. In that
    /// case the C++ `http_version_` member is not set, and here it is 0.0.
    pub fn from_pickle_iterator(iter: &mut PickleIterator<'_>) -> Self {
        let mut headers = HttpResponseHeaders {
            parsed: Vec::new(),
            raw_headers: Vec::new(),
            response_code: -1,
            http_version: HttpVersion::default(),
        };
        if let Some(raw_input) = iter.read_string() {
            headers.parse(raw_input);
        }
        headers
    }

    /// Builds the headers from a status and headers that are already split.
    /// Same as the C++ `BuilderPassKey` constructor.
    fn from_builder(version: HttpVersion, status: &[u8], headers: &[(Vec<u8>, Vec<u8>)]) -> Self {
        let mut formatted_status = Vec::new();
        let response_code = parse_status(status, &mut formatted_status);
        let major = version.major_value();
        let minor = version.minor_value();
        assert!(major <= 9 && minor <= 9, "HTTP version out of range");
        let mut raw = Vec::new();
        raw.extend_from_slice(b"HTTP/");
        raw.push(b'0'.wrapping_add(major as u8));
        raw.push(b'.');
        raw.push(b'0'.wrapping_add(minor as u8));
        raw.extend_from_slice(&formatted_status);
        raw.push(0);
        let mut parsed = Vec::new();
        for (name, value) in headers {
            let name_begin = raw.len();
            raw.extend_from_slice(name);
            let name_end = raw.len();
            raw.push(b':');
            let values_begin = raw.len();
            raw.extend_from_slice(value);
            let values_end = raw.len();
            check_does_not_have_embedded_nulls(&raw[name_begin..values_end]);
            raw.push(0);
            let (values_begin, values_end) = trim_lws_range(&raw, values_begin, values_end);
            if value.contains(&b',') {
                add_header_containing_commas(
                    &mut parsed,
                    name_begin..name_end,
                    values_begin..values_end,
                    &raw,
                );
            } else {
                add_header_not_containing_commas(
                    &mut parsed,
                    name_begin..name_end,
                    values_begin..values_end,
                );
            }
        }
        raw.push(0);
        HttpResponseHeaders {
            parsed,
            raw_headers: raw,
            response_code,
            http_version: version,
        }
    }

    /// Parses the raw input into `raw_headers` and `parsed`. Same as
    /// `Parse()`.
    fn parse(&mut self, raw_input: &[u8]) {
        let line_end = raw_input.iter().position(|&c| c == 0);
        let has_headers = match line_end {
            Some(end) => end + 1 != raw_input.len() && raw_input.get(end + 1) != Some(&0),
            None => false,
        };
        let status_line = &raw_input[..line_end.unwrap_or(raw_input.len())];
        self.parse_status_line(status_line, has_headers);
        // Terminate the status line with a NUL.
        self.raw_headers.push(0);
        let Some(line_end) = line_end else {
            // Ensure the headers end with a double NUL.
            self.raw_headers.push(0);
            return;
        };
        let status_line_len = self.raw_headers.len();
        self.raw_headers
            .extend_from_slice(&raw_input[line_end + 1..]);
        while self.raw_headers.len() < 2
            || self.raw_headers[self.raw_headers.len() - 2] != 0
            || self.raw_headers[self.raw_headers.len() - 1] != 0
        {
            self.raw_headers.push(0);
        }
        let mut headers = HeadersIterator::new(&self.raw_headers[status_line_len..], &[0u8]);
        let mut found = Vec::new();
        while headers.get_next() {
            found.push((
                status_line_len + headers.name_begin()..status_line_len + headers.name_end(),
                status_line_len + headers.values_begin()..status_line_len + headers.values_end(),
            ));
        }
        for (name, values) in found {
            add_header_containing_commas(&mut self.parsed, name, values, &self.raw_headers);
        }
    }

    /// Parses the HTTP version from the status line. Same as `ParseVersion()`.
    /// Returns 0.0 when the version is missing or malformed.
    fn parse_version(line: &[u8]) -> HttpVersion {
        if !starts_with_ci(line, b"http") {
            return HttpVersion::default();
        }
        let mut p = 4;
        if p >= line.len() || line[p] != b'/' {
            return HttpVersion::default();
        }
        let Some(dot) = line[p..].iter().position(|&c| c == b'.').map(|i| i + p) else {
            return HttpVersion::default();
        };
        if dot + 1 == line.len() {
            return HttpVersion::default();
        }
        // From `/` to the first digit, and from `.` to the second digit.
        p += 1;
        let dot = dot + 1;
        let (Some(&major), Some(&minor)) = (line.get(p), line.get(dot)) else {
            return HttpVersion::default();
        };
        if !(major.is_ascii_digit() && minor.is_ascii_digit()) {
            return HttpVersion::default();
        }
        HttpVersion::new(u16::from(major - b'0'), u16::from(minor - b'0'))
    }

    /// Parses the status line, and sets the version and the response code.
    /// Same as `ParseStatusLine()`.
    fn parse_status_line(&mut self, line: &[u8], has_headers: bool) {
        let parsed_http_version = Self::parse_version(line);
        let zero_nine = HttpVersion::new(0, 9);
        if parsed_http_version == zero_nine && !has_headers {
            self.http_version = zero_nine;
            self.raw_headers = b"HTTP/0.9".to_vec();
        } else if parsed_http_version == HttpVersion::new(2, 0) {
            self.http_version = HttpVersion::new(2, 0);
            self.raw_headers = b"HTTP/2.0".to_vec();
        } else if parsed_http_version >= HttpVersion::new(1, 1) {
            self.http_version = HttpVersion::new(1, 1);
            self.raw_headers = b"HTTP/1.1".to_vec();
        } else {
            self.http_version = HttpVersion::new(1, 0);
            self.raw_headers = b"HTTP/1.0".to_vec();
        }
        let Some(space) = line.iter().position(|&c| c == b' ') else {
            // Missing response status. Assume 200 OK.
            self.raw_headers.extend_from_slice(b" 200 OK");
            self.response_code = HttpStatusCode::HTTP_OK.0;
            return;
        };
        self.response_code = parse_status(&line[space + 1..], &mut self.raw_headers);
    }

    /// Returns the bytes `begin..end` of `raw_headers`. Same as `subrange()`.
    fn subrange(&self, begin: usize, end: usize) -> &[u8] {
        self.raw_headers.get(begin..end).unwrap_or(&[])
    }

    /// The name of a parsed header. Same as `header_name()`.
    fn header_name(&self, parsed: &ParsedHeader) -> &[u8] {
        self.subrange(parsed.name_begin, parsed.name_end)
    }

    /// The value of a parsed header. Same as `header_value()`.
    fn header_value(&self, parsed: &ParsedHeader) -> &[u8] {
        self.subrange(parsed.value_begin, parsed.value_end)
    }

    /// The index of the first header named `search` at or after `from`.
    /// Same as `FindHeader()`.
    fn find_header(&self, from: usize, search: &[u8]) -> Option<usize> {
        (from..self.parsed.len()).find(|&i| {
            let parsed = &self.parsed[i];
            !parsed.is_continuation()
                && parsed.name_end - parsed.name_begin == search.len()
                && search.eq_ignore_ascii_case(self.header_name(parsed))
        })
    }

    /// The index of the last continuation entry of the header at `i`.
    fn last_of_group(&self, i: usize) -> usize {
        let mut k = i;
        while k + 1 < self.parsed.len() && self.parsed[k + 1].is_continuation() {
            k += 1;
        }
        k
    }

    /// Parses a delta-seconds value, such as `max-age=`. Same as
    /// `ParseSeconds()`.
    fn parse_seconds(value: &[u8]) -> Option<TimeDelta> {
        let value = trim_spaces(value);
        if value.is_empty() || !value.iter().all(u8::is_ascii_digit) {
            return None;
        }
        let mut seconds: i64 = 0;
        for &c in value {
            seconds = seconds
                .saturating_mul(10)
                .saturating_add(i64::from(c - b'0'));
        }
        let max_seconds = TimeDelta::from_micros(i64::MAX - 1).in_secs();
        seconds = seconds.min(max_seconds);
        Some(TimeDelta::from_secs(seconds))
    }

    /// Returns the value of the first `cache-control` directive that starts
    /// with `directive` and whose value parses as seconds. Same as
    /// `GetCacheControlHeaderValueForTesting()`.
    fn get_cache_control_header_value(&self, directive: &[u8]) -> Option<TimeDelta> {
        let mut iter = 0;
        while let Some(value) = self.enumerate_header(Some(&mut iter), CACHE_CONTROL) {
            if let Some(directive_value) = remove_prefix_ci(value, directive) {
                if let Some(delta) = Self::parse_seconds(directive_value) {
                    return Some(delta);
                }
            }
        }
        None
    }

    /// Replaces the headers with the ones in `raw_headers`, which is parsed
    /// again. The names in `headers_to_remove` are left out. Same as
    /// `MergeWithHeaders()`.
    fn merge_with_headers(&mut self, mut raw_headers: Vec<u8>, headers_to_remove: &HeaderSet) {
        let mut i = 0;
        while i < self.parsed.len() {
            let k = self.last_of_group(i);
            let name = to_lower_ascii(self.header_name(&self.parsed[i]));
            if !headers_to_remove.contains(&name) {
                raw_headers.extend_from_slice(
                    self.subrange(self.parsed[i].name_begin, self.parsed[k].value_end),
                );
                raw_headers.push(0);
            }
            i = k + 1;
        }
        raw_headers.push(0);
        self.raw_headers.clear();
        self.parsed.clear();
        self.parse(&raw_headers);
    }

    /// Returns `raw_headers` up to the first NUL, followed by a NUL. The start
    /// of each `remove_*` and `update` function. Same as the `std::string`
    /// construction from `raw_headers_.c_str()`.
    fn status_line_with_nul(&self) -> Vec<u8> {
        let mut out = self.get_status_line();
        out.push(0);
        out
    }

    /// Replaces the headers with the headers of `new_headers` that may be
    /// updated, as a 304 or 206 response does. Same as `Update()`.
    pub fn update(&mut self, new_headers: &HttpResponseHeaders) {
        let mut new_raw_headers = self.status_line_with_nul();
        let mut updated_headers = HeaderSet::new();
        let mut i = 0;
        while i < new_headers.parsed.len() {
            let k = new_headers.last_of_group(i);
            let name = new_headers.header_name(&new_headers.parsed[i]);
            if should_update_header(name) {
                updated_headers.insert(to_lower_ascii(name));
                new_raw_headers.extend_from_slice(new_headers.subrange(
                    new_headers.parsed[i].name_begin,
                    new_headers.parsed[k].value_end,
                ));
                new_raw_headers.push(0);
            }
            i = k + 1;
        }
        self.merge_with_headers(new_raw_headers, &updated_headers);
    }

    /// Removes every header named `name`. Same as `RemoveHeader()`.
    pub fn remove_header(&mut self, name: &[u8]) {
        let new_raw_headers = self.status_line_with_nul();
        let mut to_remove = HeaderSet::new();
        to_remove.insert(to_lower_ascii(name));
        self.merge_with_headers(new_raw_headers, &to_remove);
    }

    /// Removes every header named in `header_names`. Same as `RemoveHeaders()`.
    pub fn remove_headers(&mut self, header_names: &[&[u8]]) {
        let new_raw_headers = self.status_line_with_nul();
        let mut to_remove = HeaderSet::new();
        for header_name in header_names {
            to_remove.insert(to_lower_ascii(header_name));
        }
        self.merge_with_headers(new_raw_headers, &to_remove);
    }

    /// Removes the header lines named `name` whose value is exactly `value`.
    /// Same as `RemoveHeaderLine()`.
    pub fn remove_header_line(&mut self, name: &[u8], value: &[u8]) {
        let name_lowercase = to_lower_ascii(name);
        let mut new_raw_headers = self.get_status_line();
        new_raw_headers.push(0);
        let mut iter = 0;
        while let Some((old_name, old_value)) = self.enumerate_header_lines(&mut iter) {
            if name_lowercase == to_lower_ascii(&old_name) && value == old_value.as_slice() {
                continue;
            }
            new_raw_headers.extend_from_slice(&old_name);
            new_raw_headers.push(b':');
            new_raw_headers.push(b' ');
            new_raw_headers.extend_from_slice(&old_value);
            new_raw_headers.push(0);
        }
        new_raw_headers.push(0);
        self.raw_headers.clear();
        self.parsed.clear();
        self.parse(&new_raw_headers);
    }

    /// Adds a header at the end. Same as `AddHeader()`. The C++ `DCHECK`s on
    /// the name and the value are not checked here.
    pub fn add_header(&mut self, name: &[u8], value: &[u8]) {
        let mut new_raw_headers = self
            .raw_headers
            .get(..self.raw_headers.len().saturating_sub(1))
            .unwrap_or(&[])
            .to_vec();
        new_raw_headers.extend_from_slice(name);
        new_raw_headers.extend_from_slice(b": ");
        new_raw_headers.extend_from_slice(value);
        new_raw_headers.push(0);
        new_raw_headers.push(0);
        self.raw_headers.clear();
        self.parsed.clear();
        self.parse(&new_raw_headers);
    }

    /// Replaces the header named `name` with one with `value`. Same as
    /// `SetHeader()`.
    pub fn set_header(&mut self, name: &[u8], value: &[u8]) {
        self.remove_header(name);
        self.add_header(name, value);
    }

    /// Adds a `Set-Cookie` header. Same as `AddCookie()`.
    pub fn add_cookie(&mut self, cookie_string: &[u8]) {
        self.add_header(b"Set-Cookie", cookie_string);
    }

    /// Replaces the status line. Panics if it has a NUL, as the C++ CHECK
    /// does. Same as `ReplaceStatusLine()`.
    pub fn replace_status_line(&mut self, new_status: &[u8]) {
        check_does_not_have_embedded_nulls(new_status);
        let mut new_raw_headers = new_status.to_vec();
        new_raw_headers.push(0);
        self.merge_with_headers(new_raw_headers, &HeaderSet::new());
    }

    /// Changes the headers for a 206 response to `byte_range`. Same as
    /// `UpdateWithNewRange()`. The C++ `DCHECK`s on the range are not checked.
    pub fn update_with_new_range(
        &mut self,
        byte_range: &HttpByteRange,
        resource_size: i64,
        replace_status_line: bool,
    ) {
        self.remove_header(b"Content-Length");
        self.remove_header(b"Content-Range");
        let start = byte_range.first_byte_position();
        let end = byte_range.last_byte_position();
        let range_len = end.wrapping_sub(start).wrapping_add(1);
        if replace_status_line {
            self.replace_status_line(b"HTTP/1.1 206 Partial Content");
        }
        self.add_header(
            CONTENT_RANGE,
            format!("bytes {start}-{end}/{resource_size}").as_bytes(),
        );
        self.add_header(b"Content-Length", range_len.to_string().as_bytes());
    }

    /// Returns the value of all headers named `name`, joined with `, `. Same
    /// as `GetNormalizedHeader()`.
    pub fn get_normalized_header(&self, name: &[u8]) -> Option<Vec<u8>> {
        let mut value: Option<Vec<u8>> = None;
        let mut i = 0;
        while i < self.parsed.len() {
            let Some(found) = self.find_header(i, name) else {
                break;
            };
            i = found;
            if let Some(joined) = value.as_mut() {
                joined.extend_from_slice(b", ");
            } else {
                value = Some(Vec::new());
            }
            let out = value.get_or_insert_with(Vec::new);
            let value_begin = self.parsed[i].value_begin;
            let mut value_end = self.parsed[i].value_end;
            i += 1;
            while i < self.parsed.len() && self.parsed[i].is_continuation() {
                value_end = self.parsed[i].value_end;
                i += 1;
            }
            out.extend_from_slice(self.subrange(value_begin, value_end));
        }
        value
    }

    /// The status line, up to the first NUL. Same as `GetStatusLine()`.
    pub fn get_status_line(&self) -> Vec<u8> {
        let end = self
            .raw_headers
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(self.raw_headers.len());
        self.raw_headers[..end].to_vec()
    }

    /// The HTTP version of the response. Same as `GetHttpVersion()`.
    pub fn get_http_version(&self) -> HttpVersion {
        self.http_version
    }

    /// The reason phrase of the status line. Same as `GetStatusText()`. The C++
    /// CHECKs that the status line has a space in it, and returns empty text
    /// when it does not, as this port does.
    pub fn get_status_text(&self) -> Vec<u8> {
        let status_text = self.get_status_line();
        let Some(first_space) = status_text.iter().position(|&c| c == b' ') else {
            return Vec::new();
        };
        let begin = first_space + 1;
        if begin >= status_text.len() {
            return Vec::new();
        }
        let Some(second_space) = status_text[begin..].iter().position(|&c| c == b' ') else {
            return Vec::new();
        };
        let text_begin = begin + second_space + 1;
        if text_begin >= status_text.len() {
            return Vec::new();
        }
        status_text[text_begin..].to_vec()
    }

    /// Returns the next header line and its value, with continuations joined.
    /// Returns `None` at the end. Same as `EnumerateHeaderLines()`, which
    /// returns the name and the value instead of writing them.
    pub fn enumerate_header_lines(&self, iter: &mut usize) -> Option<(Vec<u8>, Vec<u8>)> {
        let mut i = *iter;
        if i >= self.parsed.len() {
            return None;
        }
        let name = self.header_name(&self.parsed[i]).to_vec();
        let value_begin = self.parsed[i].value_begin;
        let mut value_end = self.parsed[i].value_end;
        i += 1;
        while i < self.parsed.len() && self.parsed[i].is_continuation() {
            value_end = self.parsed[i].value_end;
            i += 1;
        }
        let value = self.subrange(value_begin, value_end).to_vec();
        *iter = i;
        Some((name, value))
    }

    /// Returns the next value of the header named `name`, starting at `iter`.
    /// Pass `None` to start from the first. Same as the C++ `EnumerateHeader()`
    /// that returns `std::optional`.
    pub fn enumerate_header(&self, iter: Option<&mut usize>, name: &[u8]) -> Option<&[u8]> {
        let found = match iter.as_deref().copied() {
            None | Some(0) => self.find_header(0, name),
            Some(i) => {
                if i >= self.parsed.len() {
                    None
                } else if !self.parsed[i].is_continuation() {
                    self.find_header(i, name)
                } else {
                    Some(i)
                }
            }
        };
        let i = found?;
        if let Some(it) = iter {
            *it = i + 1;
        }
        Some(self.header_value(&self.parsed[i]))
    }

    /// Like `enumerate_header()`, but copies the value into `value`. On failure
    /// `value` is cleared. Same as the C++ overload that takes `std::string*`.
    pub fn enumerate_header_value(
        &self,
        iter: Option<&mut usize>,
        name: &[u8],
        value: &mut Vec<u8>,
    ) -> bool {
        match self.enumerate_header(iter, name) {
            None => {
                value.clear();
                false
            }
            Some(found) => {
                value.clear();
                value.extend_from_slice(found);
                true
            }
        }
    }

    /// Returns true if one of the headers named `name` has the value `value`,
    /// ignoring ASCII case. Same as `HasHeaderValue()`.
    pub fn has_header_value(&self, name: &[u8], value: &[u8]) -> bool {
        let mut iter = 0;
        while let Some(temp) = self.enumerate_header(Some(&mut iter), name) {
            if value.eq_ignore_ascii_case(temp) {
                return true;
            }
        }
        false
    }

    /// Returns true if a header named `name` exists. Same as `HasHeader()`.
    pub fn has_header(&self, name: &[u8]) -> bool {
        self.find_header(0, name).is_some()
    }

    /// The MIME type and the charset of the `Content-Type` header. Returns
    /// empty values when the header is missing. Same as
    /// `GetMimeTypeAndCharset()`.
    pub fn get_mime_type_and_charset(&self, deps: &dyn ResponseHeadersDeps) -> (Vec<u8>, Vec<u8>) {
        let mut mime_type = Vec::new();
        let mut charset = Vec::new();
        let Some(combined_value) = self.get_normalized_header(b"content-type") else {
            return (mime_type, charset);
        };
        let mut had_charset = false;
        let it = ValuesIterator::new(&combined_value, b',', true);
        for value in it {
            deps.parse_content_type(value, &mut mime_type, &mut charset, &mut had_charset);
        }
        (mime_type, charset)
    }

    /// The MIME type of the response, or `None` if it is empty. Same as
    /// `GetMimeType()`, which returns whether the type is non-empty.
    pub fn get_mime_type(&self, deps: &dyn ResponseHeadersDeps) -> Option<Vec<u8>> {
        let (mime_type, _) = self.get_mime_type_and_charset(deps);
        if mime_type.is_empty() {
            None
        } else {
            Some(mime_type)
        }
    }

    /// The charset of the response, or `None` if it is empty. Same as
    /// `GetCharset()`.
    pub fn get_charset(&self, deps: &dyn ResponseHeadersDeps) -> Option<Vec<u8>> {
        let (_, charset) = self.get_mime_type_and_charset(deps);
        if charset.is_empty() {
            None
        } else {
            Some(charset)
        }
    }

    /// Returns true for a redirect with a `Location` header. If `location` is
    /// given, it is set to the escaped location when the result is true. Same
    /// as `IsRedirect()`.
    pub fn is_redirect(&self, location: Option<&mut Vec<u8>>) -> bool {
        if !is_redirect_code(self.response_code) {
            return false;
        }
        let mut from = 0;
        let found = loop {
            let Some(i) = self.find_header(from, b"location") else {
                return false;
            };
            if self.parsed[i].value_begin != self.parsed[i].value_end {
                break i;
            }
            from = i + 1;
        };
        if let Some(location) = location {
            *location = escape_non_ascii(self.header_value(&self.parsed[found])).into_bytes();
        }
        true
    }

    /// Returns true if the `Activate-Storage-Access` header is `retry` and
    /// allows `expected_origin`, or `*`. Same as `HasStorageAccessRetryHeader()`.
    pub fn has_storage_access_retry_header(&self, expected_origin: Option<&[u8]>) -> bool {
        let Some(header_value) = self.get_normalized_header(ACTIVATE_STORAGE_ACCESS_HEADER) else {
            return false;
        };
        let Some(item) = crate::structured_headers::parse_item(&header_value) else {
            return false;
        };
        if item.item.get_if_token() != Some("retry") {
            return false;
        }
        item.params.iter().any(|(key, value)| {
            if key != "allowed-origin" {
                return false;
            }
            if value.get_if_token() == Some("*") {
                return true;
            }
            let Some(expected) = expected_origin else {
                return false;
            };
            value.get_if_string().map(str::as_bytes) == Some(expected)
        })
    }

    /// Returns true for a status code that redirects. Same as the static
    /// `IsRedirectResponseCode()`.
    pub fn is_redirect_response_code(response_code: i32) -> bool {
        is_redirect_code(response_code)
    }

    /// Returns whether the response must be validated again at `current_time`.
    /// Same as `RequiresValidation()`.
    pub fn requires_validation(
        &self,
        deps: &dyn ResponseHeadersDeps,
        request_time: Time,
        response_time: Time,
        current_time: Time,
    ) -> ValidationType {
        let lifetimes = self.get_freshness_lifetimes(deps, response_time);
        if lifetimes.freshness == TimeDelta::ZERO && lifetimes.staleness == TimeDelta::ZERO {
            return ValidationType::Synchronous;
        }
        let age = self.get_current_age(deps, request_time, response_time, current_time);
        if lifetimes.freshness > age {
            return ValidationType::None;
        }
        if lifetimes.freshness + lifetimes.staleness > age {
            return ValidationType::Asynchronous;
        }
        ValidationType::Synchronous
    }

    /// Returns true if `Cache-Control` has `no-cache` or `no-store`. Same as
    /// `HasCacheRestriction()`.
    fn has_cache_restriction(&self) -> bool {
        let mut iter = 0;
        while let Some(value) = self.enumerate_header(Some(&mut iter), CACHE_CONTROL) {
            if value.eq_ignore_ascii_case(NO_CACHE) || value.eq_ignore_ascii_case(NO_STORE) {
                return true;
            }
        }
        false
    }

    /// Reads the freshness directives of `Cache-Control`. Same as
    /// `ParseCacheControlDirectivesForFreshness()`.
    fn parse_cache_control_directives_for_freshness(&self) -> CacheControlFreshnessDirectives {
        let mut directives = CacheControlFreshnessDirectives::default();
        let mut iter = 0;
        while let Some(value) = self.enumerate_header(Some(&mut iter), CACHE_CONTROL) {
            if value.eq_ignore_ascii_case(IMMUTABLE) {
                directives.immutable = true;
            } else if value.eq_ignore_ascii_case(MUST_REVALIDATE) {
                directives.must_revalidate = true;
            } else if directives.max_age.is_none() && remove_prefix_ci(value, MAX_AGE).is_some() {
                let rest = remove_prefix_ci(value, MAX_AGE).unwrap_or(&[]);
                directives.max_age = Self::parse_seconds(rest);
            } else if directives.stale_while_revalidate.is_none()
                && remove_prefix_ci(value, STALE_WHILE_REVALIDATE).is_some()
            {
                let rest = remove_prefix_ci(value, STALE_WHILE_REVALIDATE).unwrap_or(&[]);
                directives.stale_while_revalidate = Self::parse_seconds(rest);
            }
        }
        directives
    }

    /// How long the response is fresh, and how long it may be stale. Same as
    /// `GetFreshnessLifetimes()`.
    pub fn get_freshness_lifetimes(
        &self,
        deps: &dyn ResponseHeadersDeps,
        response_time: Time,
    ) -> FreshnessLifetimes {
        let mut lifetimes = FreshnessLifetimes::default();
        if self.has_cache_restriction() {
            return lifetimes;
        }
        let directives = self.parse_cache_control_directives_for_freshness();
        if self.has_header_value(b"pragma", b"no-cache")
            && (!directives.immutable || !deps.cache_control_immutable_enabled())
        {
            return lifetimes;
        }
        lifetimes.staleness = if directives.must_revalidate {
            TimeDelta::ZERO
        } else {
            directives.stale_while_revalidate.unwrap_or(TimeDelta::ZERO)
        };
        if let Some(max_age) = directives.max_age {
            lifetimes.freshness = max_age;
            return lifetimes;
        }
        let date_value = self.get_date_value(deps).unwrap_or(response_time);
        if let Some(expires_value) = self.get_expires_value(deps) {
            if expires_value > date_value {
                lifetimes.freshness = expires_value - date_value;
                return lifetimes;
            }
            // The freshness stays zero.
            return lifetimes;
        }
        let code = self.response_code;
        if (code == HttpStatusCode::HTTP_OK.0
            || code == HttpStatusCode::HTTP_NON_AUTHORITATIVE_INFORMATION.0
            || code == HttpStatusCode::HTTP_PARTIAL_CONTENT.0)
            && !directives.must_revalidate
        {
            if let Some(last_modified_value) = self.get_last_modified_value(deps) {
                if last_modified_value <= date_value {
                    lifetimes.freshness = divide_by_ten(date_value - last_modified_value);
                    return lifetimes;
                }
            }
        }
        if code == HttpStatusCode::HTTP_MULTIPLE_CHOICES.0
            || code == HttpStatusCode::HTTP_MOVED_PERMANENTLY.0
            || code == HttpStatusCode::HTTP_PERMANENT_REDIRECT.0
            || code == HttpStatusCode::HTTP_GONE.0
        {
            lifetimes.freshness = TimeDelta::MAX;
            // It should never be stale.
            lifetimes.staleness = TimeDelta::ZERO;
            return lifetimes;
        }
        lifetimes
    }

    /// The age of the response at `current_time`. Same as `GetCurrentAge()`.
    pub fn get_current_age(
        &self,
        deps: &dyn ResponseHeadersDeps,
        request_time: Time,
        response_time: Time,
        current_time: Time,
    ) -> TimeDelta {
        let date_value = self.get_date_value(deps).unwrap_or(response_time);
        let age_value = self.get_age_value().unwrap_or(TimeDelta::ZERO);
        let apparent_age = max_delta(TimeDelta::ZERO, response_time - date_value);
        let response_delay = response_time - request_time;
        let corrected_age_value = age_value + response_delay;
        let corrected_initial_age = max_delta(apparent_age, corrected_age_value);
        let resident_time = current_time - response_time;
        corrected_initial_age + resident_time
    }

    /// The `max-age` directive, if it has a valid value. Same as
    /// `GetMaxAgeValue()`.
    pub fn get_max_age_value(&self) -> Option<TimeDelta> {
        self.get_cache_control_header_value(MAX_AGE)
    }

    /// The `Age` header, if valid. An overflowing value is saturated. Same as
    /// `GetAgeValue()`.
    pub fn get_age_value(&self) -> Option<TimeDelta> {
        let value = self.enumerate_header(None, b"Age")?;
        let seconds = match parse_uint32(value, ParseIntFormat::NonNegative) {
            Ok(seconds) => seconds,
            Err(ParseIntError::FailedOverflow) => u32::MAX,
            Err(_) => return None,
        };
        Some(TimeDelta::from_secs(i64::from(seconds)))
    }

    /// The `Date` header. Same as `GetDateValue()`.
    pub fn get_date_value(&self, deps: &dyn ResponseHeadersDeps) -> Option<Time> {
        self.get_time_valued_header(deps, b"Date")
    }

    /// The `Last-Modified` header. Same as `GetLastModifiedValue()`.
    pub fn get_last_modified_value(&self, deps: &dyn ResponseHeadersDeps) -> Option<Time> {
        self.get_time_valued_header(deps, LAST_MODIFIED)
    }

    /// The `Expires` header. Same as `GetExpiresValue()`.
    pub fn get_expires_value(&self, deps: &dyn ResponseHeadersDeps) -> Option<Time> {
        self.get_time_valued_header(deps, b"Expires")
    }

    /// The `stale-while-revalidate` directive, if valid. Same as
    /// `GetStaleWhileRevalidateValue()`.
    pub fn get_stale_while_revalidate_value(&self) -> Option<TimeDelta> {
        self.get_cache_control_header_value(STALE_WHILE_REVALIDATE)
    }

    /// The header `name` as a time. `Expires: 0` is the minimum time. Same as
    /// `GetTimeValuedHeader()`.
    pub fn get_time_valued_header(
        &self,
        deps: &dyn ResponseHeadersDeps,
        name: &[u8],
    ) -> Option<Time> {
        let value = self.enumerate_header(None, name)?;
        if name == b"Expires" && value == b"0" {
            return Some(Time::from_origin(TimeDelta::MIN));
        }
        deps.time_from_utc_string(c_str_bytes(value))
    }

    /// Returns true if the connection is kept alive. Same as `IsKeepAlive()`.
    pub fn is_keep_alive(&self) -> bool {
        if self.http_version < HttpVersion::new(1, 0) {
            return false;
        }
        for header in [b"connection".as_slice(), b"proxy-connection".as_slice()] {
            let mut iterator = 0;
            while let Some(token) = self.enumerate_header(Some(&mut iterator), header) {
                if token.eq_ignore_ascii_case(b"keep-alive") {
                    return true;
                }
                if token.eq_ignore_ascii_case(b"close") {
                    return false;
                }
            }
        }
        self.http_version != HttpVersion::new(1, 0)
    }

    /// Returns true if the response has a strong validator. Same as
    /// `HasStrongValidators()`.
    pub fn has_strong_validators(&self, deps: &dyn ResponseHeadersDeps) -> bool {
        has_strong_validators(
            deps,
            self.get_http_version(),
            self.enumerate_header(None, b"etag"),
            self.enumerate_header(None, b"Last-Modified"),
            self.enumerate_header(None, b"Date"),
        )
    }

    /// Returns true if the response has a validator. Same as `HasValidators()`.
    pub fn has_validators(&self, deps: &dyn ResponseHeadersDeps) -> bool {
        has_validators(
            deps,
            self.get_http_version(),
            self.enumerate_header(None, b"etag"),
            self.enumerate_header(None, b"Last-Modified"),
        )
    }

    /// The `Content-Length` header, in bytes. Same as `GetContentLength()`.
    /// The C++ type `base::ByteSize` is not ported, so this returns the number
    /// of bytes.
    pub fn get_content_length(&self) -> Option<u64> {
        let result = self.get_int64_header_value(b"content-length")?;
        u64::try_from(result).ok()
    }

    /// A header whose value is a non-negative 64-bit integer. Same as
    /// `GetInt64HeaderValue()`.
    pub fn get_int64_header_value(&self, header: &[u8]) -> Option<i64> {
        let value = self.enumerate_header(None, header)?;
        if value.is_empty() || value[0] == b'+' {
            return None;
        }
        let result = parse_int64(value, ParseIntFormat::OptionallyNegative).ok()?;
        if result < 0 {
            return None;
        }
        Some(result)
    }

    /// Reads a `Content-Range` header for a 206 response. Returns false when
    /// there is no valid header, and then sets the three outputs to -1. Same as
    /// `GetContentRangeFor206()`.
    pub fn get_content_range_for_206(
        &self,
        first_byte_position: &mut i64,
        last_byte_position: &mut i64,
        instance_length: &mut i64,
    ) -> bool {
        *first_byte_position = -1;
        *last_byte_position = -1;
        *instance_length = -1;
        let Some(content_range) = self.enumerate_header(None, CONTENT_RANGE) else {
            return false;
        };
        match parse_content_range_header_for_206(content_range) {
            Some(range) => {
                *first_byte_position = range.first_byte_position;
                *last_byte_position = range.last_byte_position;
                *instance_length = range.instance_length;
                true
            }
            None => false,
        }
    }

    /// The NetLog parameters for these headers. The first entry is the status
    /// line, and then each header, with its value elided. Same as
    /// `NetLogParams()`.
    pub fn net_log_params(
        &self,
        capture_mode: NetLogCaptureMode,
        split_challenge: SplitAuthChallenge,
    ) -> Dict {
        let mut headers = vec![net_log_string_value(&self.get_status_line())];
        let mut iterator = 0;
        while let Some((name, value)) = self.enumerate_header_lines(&mut iterator) {
            let log_value =
                elide_header_value_for_net_log(capture_mode, &name, &value, split_challenge);
            let mut entry = name;
            entry.extend_from_slice(b": ");
            entry.extend_from_slice(&log_value);
            headers.push(net_log_string_value(&entry));
        }
        let mut dict = Dict::new();
        dict.insert("headers".to_string(), Value::List(headers));
        dict
    }

    /// Returns true if the response uses chunked transfer encoding. Same as
    /// `IsChunkEncoded()`.
    pub fn is_chunk_encoded(&self) -> bool {
        self.get_http_version() >= HttpVersion::new(1, 1)
            && self.has_header_value(b"Transfer-Encoding", b"chunked")
    }

    /// Returns the response code. Same as `response_code()`.
    pub fn response_code(&self) -> i32 {
        self.response_code
    }

    /// Returns the raw header buffer. Same as `raw_headers()`.
    pub fn raw_headers(&self) -> &[u8] {
        &self.raw_headers
    }

    /// Returns true if `name` is a cookie-setting header. Same as
    /// `IsCookieResponseHeader()`.
    pub fn is_cookie_response_header(name: &[u8]) -> bool {
        COOKIE_RESPONSE_HEADERS
            .iter()
            .any(|header| name.eq_ignore_ascii_case(header))
    }

    /// The value for tracing: the response code, and one entry for each parsed
    /// value. The C++ `WriteIntoTrace()` writes the same structure to perfetto,
    /// which is not in the workspace.
    pub fn write_into_trace(&self) -> Dict {
        let headers = self
            .parsed
            .iter()
            .map(|parsed| {
                let mut header = Dict::new();
                header.insert(
                    "name".to_string(),
                    net_log_string_value(self.header_name(parsed)),
                );
                header.insert(
                    "value".to_string(),
                    net_log_string_value(self.header_value(parsed)),
                );
                Value::Dict(header)
            })
            .collect();
        let mut dict = Dict::new();
        dict.insert("response_code".to_string(), Value::Int(self.response_code));
        dict.insert("headers".to_string(), Value::List(headers));
        dict
    }

    /// Returns true if the two responses have the same version, code, raw
    /// headers and parsed entries. Same as `StrictlyEquals()`.
    pub fn strictly_equals(&self, other: &HttpResponseHeaders) -> bool {
        self == other
    }

    /// Writes the headers to `pickle`. Same as `Persist()`.
    pub fn persist(&self, pickle: &mut Pickle, options: PersistOptions) {
        if options == PERSIST_RAW {
            pickle.write_string(&self.raw_headers);
            return;
        }
        let serialized = self.serialize(options);
        pickle.write_string(&serialized);
    }

    /// The bytes used by Mojo IPC. Same as `SerializeForMojoIpc()`.
    pub fn serialize_for_mojo_ipc(&self) -> Vec<u8> {
        self.serialize(PERSIST_SANS_COOKIES)
    }

    /// Serializes the headers, without the ones that `options` removes. Same
    /// as `Serialize()`. Panics for `PERSIST_RAW`, as the C++ CHECK does.
    fn serialize(&self, options: PersistOptions) -> Vec<u8> {
        assert!(options != PERSIST_RAW, "PERSIST_RAW cannot be serialized");
        let mut filter_headers = HeaderSet::new();
        if options & PERSIST_SANS_NON_CACHEABLE == PERSIST_SANS_NON_CACHEABLE {
            self.add_non_cacheable_headers(&mut filter_headers);
        }
        if options & PERSIST_SANS_COOKIES == PERSIST_SANS_COOKIES {
            add_cookie_headers(&mut filter_headers);
        }
        if options & PERSIST_SANS_CHALLENGES == PERSIST_SANS_CHALLENGES {
            add_challenge_headers(&mut filter_headers);
        }
        if options & PERSIST_SANS_HOP_BY_HOP == PERSIST_SANS_HOP_BY_HOP {
            add_hop_by_hop_headers(&mut filter_headers);
        }
        if options & PERSIST_SANS_RANGES == PERSIST_SANS_RANGES {
            add_hop_content_range_headers(&mut filter_headers);
        }
        if options & PERSIST_SANS_SECURITY_STATE == PERSIST_SANS_SECURITY_STATE {
            add_security_state_headers(&mut filter_headers);
        }
        let mut blob = Vec::with_capacity(self.raw_headers.len());
        blob.extend_from_slice(self.get_status_line().as_slice());
        blob.push(0);
        let mut i = 0;
        while i < self.parsed.len() {
            let k = self.last_of_group(i);
            let header = to_lower_ascii(self.header_name(&self.parsed[i]));
            if !filter_headers.contains(&header) {
                blob.extend_from_slice(
                    self.subrange(self.parsed[i].name_begin, self.parsed[k].value_end),
                );
                blob.push(0);
            }
            i = k + 1;
        }
        blob.push(0);
        blob
    }

    /// Adds the names that a `Cache-Control: no-cache="..."` directive lists.
    /// Same as `AddNonCacheableHeaders()`.
    fn add_non_cacheable_headers(&self, result: &mut HeaderSet) {
        const PREFIX: &[u8] = b"no-cache=\"";
        let mut iter = 0;
        while let Some(value) = self.enumerate_header(Some(&mut iter), CACHE_CONTROL) {
            if value.len() <= PREFIX.len() || !value.starts_with(PREFIX) {
                continue;
            }
            if value.last() != Some(&b'"') {
                continue;
            }
            let remaining = &value[PREFIX.len()..value.len() - 1];
            for item in remaining.split(|&c| c == b',') {
                if item.is_empty() {
                    continue;
                }
                let item = trim_lws(item);
                if !item.is_empty() {
                    result.insert(to_lower_ascii(item));
                }
            }
        }
    }
}

/// Adds the lower-case names to `set`. Helper for the `add_*_headers`
/// functions.
fn add_names(set: &mut HeaderSet, names: &[&[u8]]) {
    for name in names {
        set.insert(name.to_vec());
    }
}

/// Same as `AddHopByHopHeaders()`.
fn add_hop_by_hop_headers(set: &mut HeaderSet) {
    add_names(set, HOP_BY_HOP_RESPONSE_HEADERS);
}

/// Same as `AddCookieHeaders()`.
fn add_cookie_headers(set: &mut HeaderSet) {
    add_names(set, COOKIE_RESPONSE_HEADERS);
}

/// Same as `AddChallengeHeaders()`.
fn add_challenge_headers(set: &mut HeaderSet) {
    add_names(set, CHALLENGE_RESPONSE_HEADERS);
}

/// Same as `AddHopContentRangeHeaders()`. The C++ code inserts `Content-Range`
/// with its capital letters, and the filter compares lower-case names, so this
/// never matches. This port keeps that behaviour.
fn add_hop_content_range_headers(set: &mut HeaderSet) {
    set.insert(CONTENT_RANGE.to_vec());
}

/// Same as `AddSecurityStateHeaders()`.
fn add_security_state_headers(set: &mut HeaderSet) {
    add_names(set, SECURITY_STATE_HEADERS);
}

/// `TimeDelta / 10`. A finite value is divided. An infinite one stays infinite,
/// as the C++ `operator/` does.
fn divide_by_ten(delta: TimeDelta) -> TimeDelta {
    if delta.is_infinite() {
        delta
    } else {
        TimeDelta::from_micros(delta.in_micros() / 10)
    }
}

/// The larger of two durations, as `std::max` returns it.
fn max_delta(a: TimeDelta, b: TimeDelta) -> TimeDelta {
    if a >= b {
        a
    } else {
        b
    }
}

/// Removes leading and trailing spaces. Same as `base::TrimString(value, " ",
/// TRIM_ALL)`.
fn trim_spaces(value: &[u8]) -> &[u8] {
    let start = value.iter().position(|&c| c != b' ').unwrap_or(value.len());
    let end = value
        .iter()
        .rposition(|&c| c != b' ')
        .map_or(start, |i| i + 1);
    &value[start..end]
}

/// Names of the cookie headers. Same as `kCookieResponseHeaders`.
const COOKIE_RESPONSE_HEADERS: &[&[u8]] = &[b"set-cookie", b"set-cookie2", b"clear-site-data"];
/// Names of the challenge headers. Same as `kChallengeResponseHeaders`.
const CHALLENGE_RESPONSE_HEADERS: &[&[u8]] = &[b"www-authenticate", b"proxy-authenticate"];
/// Names of the hop-by-hop headers. Same as `kHopByHopResponseHeaders`.
const HOP_BY_HOP_RESPONSE_HEADERS: &[&[u8]] = &[
    b"connection",
    b"proxy-connection",
    b"keep-alive",
    b"trailer",
    b"transfer-encoding",
    b"upgrade",
];
/// Names of the security state headers. Same as `kSecurityStateHeaders`.
const SECURITY_STATE_HEADERS: &[&[u8]] = &[b"strict-transport-security"];

#[cfg(test)]
mod tests;
