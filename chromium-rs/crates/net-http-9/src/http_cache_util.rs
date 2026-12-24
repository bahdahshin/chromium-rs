// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_cache_util.{h,cc}`.

use http_util::ValuesIterator;

use crate::headers::{RequestHeaders, ResponseHeaders};

/// `LOAD_NORMAL` from `net/base/load_flags_list.h`.
pub const LOAD_NORMAL: i32 = 0;
/// `LOAD_VALIDATE_CACHE` from `net/base/load_flags_list.h`.
pub const LOAD_VALIDATE_CACHE: i32 = 1 << 0;
/// `LOAD_BYPASS_CACHE` from `net/base/load_flags_list.h`.
pub const LOAD_BYPASS_CACHE: i32 = 1 << 1;
/// `LOAD_DISABLE_CACHE` from `net/base/load_flags_list.h`.
pub const LOAD_DISABLE_CACHE: i32 = 1 << 4;

/// A request header name and, when given, one token it must contain.
struct HeaderNameAndValue {
    name: &'static str,
    value: Option<&'static str>,
}

// If the request includes one of these request headers, then avoid caching
// to avoid getting confused.
const PASS_THROUGH_HEADERS: [HeaderNameAndValue; 3] = [
    // causes unexpected 412s
    HeaderNameAndValue {
        name: "if-unmodified-since",
        value: None,
    },
    // causes unexpected 412s
    HeaderNameAndValue {
        name: "if-match",
        value: None,
    },
    HeaderNameAndValue {
        name: "if-range",
        value: None,
    },
];

// If the request includes one of these request headers, then avoid reusing
// our cached copy if any.
const FORCE_FETCH_HEADERS: [HeaderNameAndValue; 2] = [
    HeaderNameAndValue {
        name: "cache-control",
        value: Some("no-cache"),
    },
    HeaderNameAndValue {
        name: "pragma",
        value: Some("no-cache"),
    },
];

// If the request includes one of these request headers, then force our
// cached copy (if any) to be revalidated before reusing it.
const FORCE_VALIDATE_HEADERS: [HeaderNameAndValue; 1] = [HeaderNameAndValue {
    name: "cache-control",
    value: Some("max-age=0"),
}];

/// Returns true if `headers` contains any of `search_headers`.
fn header_matches(headers: &impl RequestHeaders, search_headers: &[HeaderNameAndValue]) -> bool {
    for search_header in search_headers {
        let Some(header_value) = headers.get_header(search_header.name) else {
            continue;
        };
        let Some(wanted) = search_header.value else {
            return true;
        };
        // Matching is per list element, so "no-cache" also matches
        // "private, no-cache".
        if ValuesIterator::new(header_value, b',', true)
            .any(|value| value.eq_ignore_ascii_case(wanted.as_bytes()))
        {
            return true;
        }
    }
    false
}

/// Determines the cache load flags implied by `extra_headers`. Returns
/// `LOAD_NORMAL` when no special header is present.
pub fn get_load_flags_for_extra_headers(extra_headers: &impl RequestHeaders) -> i32 {
    // The order here is significant: the first matching group wins. Earlier
    // groups are stronger modes.
    //
    //   LOAD_DISABLE_CACHE   : no cache read or write
    //   LOAD_BYPASS_CACHE    : no cache read
    //   LOAD_VALIDATE_CACHE  : no cache read unless validation
    let special_headers: [(&[HeaderNameAndValue], i32); 3] = [
        (&PASS_THROUGH_HEADERS, LOAD_DISABLE_CACHE),
        (&FORCE_FETCH_HEADERS, LOAD_BYPASS_CACHE),
        (&FORCE_VALIDATE_HEADERS, LOAD_VALIDATE_CACHE),
    ];
    for (search, load_flag) in special_headers {
        if header_matches(extra_headers, search) {
            return load_flag;
        }
    }
    LOAD_NORMAL
}

/// Pairs a request validation header with the response header it is compared
/// against.
struct ValidationHeaderInfo {
    request_header_name: &'static str,
    related_response_header_name: &'static str,
}

const VALIDATION_HEADERS: [ValidationHeaderInfo; 2] = [
    ValidationHeaderInfo {
        request_header_name: "if-modified-since",
        related_response_header_name: "last-modified",
    },
    ValidationHeaderInfo {
        request_header_name: "if-none-match",
        related_response_header_name: "etag",
    },
];

/// Number of entries in `VALIDATION_HEADERS`.
const NUM_VALIDATION_HEADERS: usize = 2;

/// The validation headers from a request. An empty entry means that the
/// request did not send that header. A header that was sent with an empty
/// value is an error, so stored values are never empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationHeaders {
    values: [Vec<u8>; NUM_VALIDATION_HEADERS],
}

/// The error message from `ValidationHeaders::MaybeCreate` for an empty value.
pub const EMPTY_VALIDATION_HEADER_VALUE: &str = "Empty validation header value found";

impl ValidationHeaders {
    /// Parses `If-Modified-Since` and `If-None-Match` from `extra_headers`.
    ///
    /// Returns `Ok(None)` if neither header is present. Returns
    /// `Err` with a message if one of them is present with an empty value.
    pub fn maybe_create(
        extra_headers: &impl RequestHeaders,
    ) -> Result<Option<ValidationHeaders>, &'static str> {
        let mut values: [Vec<u8>; NUM_VALIDATION_HEADERS] = [Vec::new(), Vec::new()];
        let mut validation_header_found = false;
        // Check for conditionalization headers which may correspond with a
        // cache validation request.
        for (i, info) in VALIDATION_HEADERS.iter().enumerate() {
            if let Some(validation_value) = extra_headers.get_header(info.request_header_name) {
                if validation_value.is_empty() {
                    return Err(EMPTY_VALIDATION_HEADER_VALUE);
                }
                if let Some(slot) = values.get_mut(i) {
                    *slot = validation_value.to_vec();
                }
                validation_header_found = true;
            }
        }
        if validation_header_found {
            return Ok(Some(ValidationHeaders { values }));
        }
        Ok(None)
    }

    /// Returns true if `response_headers` satisfy every validator that the
    /// request sent. A validator is `ETag` for `If-None-Match` and
    /// `Last-Modified` for `If-Modified-Since`.
    pub fn matches(&self, response_headers: &impl ResponseHeaders) -> bool {
        for (value, info) in self.values.iter().zip(VALIDATION_HEADERS.iter()) {
            if value.is_empty() {
                continue;
            }
            // Retrieve either the cached response's "etag" or "last-modified"
            // header.
            let validator = response_headers.enumerate_header(info.related_response_header_name);
            match validator {
                Some(validator) if validator == value.as_slice() => {}
                _ => return false,
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Headers(Vec<(&'static str, &'static [u8])>);

    impl RequestHeaders for Headers {
        fn get_header(&self, name: &str) -> Option<&[u8]> {
            self.0
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, v)| *v)
        }
    }

    impl ResponseHeaders for Headers {
        fn header_values(&self, name: &str) -> Vec<&[u8]> {
            self.0
                .iter()
                .filter(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, v)| *v)
                .collect()
        }
    }

    #[test]
    fn validation_headers_match() {
        let if_none_match = Headers(vec![("If-None-Match", b"v1")]);
        let validation_headers = ValidationHeaders::maybe_create(&if_none_match)
            .expect("no error")
            .expect("present");
        assert!(validation_headers.matches(&Headers(vec![("Etag", b"v1")])));
        assert!(!validation_headers.matches(&Headers(vec![("Etag", b"v2")])));
        assert!(!validation_headers.matches(&Headers(vec![("Etag", b"")])));
        assert!(!validation_headers.matches(&Headers(vec![("Last-Modified", b"yesterday")])));
    }
}
