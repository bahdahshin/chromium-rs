// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_cache_util.{h,cc}`: the load flags that the request
//! headers imply, and the validation headers (`If-Modified-Since` and
//! `If-None-Match`) of a cache validation request.

use http_util::ValuesIterator;
use net_base_s2::load_flags::{
    LOAD_BYPASS_CACHE, LOAD_DISABLE_CACHE, LOAD_NORMAL, LOAD_VALIDATE_CACHE,
};
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_http_s1::http_response_headers::HttpResponseHeaders;

/// A header name, and the value that it must have. `None` matches any value.
struct HeaderNameAndValue {
    name: &'static [u8],
    value: Option<&'static [u8]>,
}

/// Headers that make the cache pass the request through: `LOAD_DISABLE_CACHE`.
const PASS_THROUGH_HEADERS: &[HeaderNameAndValue] = &[
    // Causes unexpected 412s.
    HeaderNameAndValue {
        name: b"if-unmodified-since",
        value: None,
    },
    // Causes unexpected 412s.
    HeaderNameAndValue {
        name: b"if-match",
        value: None,
    },
    HeaderNameAndValue {
        name: b"if-range",
        value: None,
    },
];

/// Headers that force a fetch from the network: `LOAD_BYPASS_CACHE`.
const FORCE_FETCH_HEADERS: &[HeaderNameAndValue] = &[
    HeaderNameAndValue {
        name: b"cache-control",
        value: Some(b"no-cache"),
    },
    HeaderNameAndValue {
        name: b"pragma",
        value: Some(b"no-cache"),
    },
];

/// Headers that force a validation: `LOAD_VALIDATE_CACHE`.
const FORCE_VALIDATE_HEADERS: &[HeaderNameAndValue] = &[HeaderNameAndValue {
    name: b"cache-control",
    value: Some(b"max-age=0"),
}];

/// Returns true if `headers` has one of `search_headers`. A header with a value
/// matches when one of its comma-separated values equals that value,
/// ignoring ASCII case.
fn header_matches(headers: &HttpRequestHeaders, search_headers: &[HeaderNameAndValue]) -> bool {
    for search_header in search_headers {
        let Some(header_value) = headers.get_header(search_header.name) else {
            continue;
        };

        let Some(wanted) = search_header.value else {
            return true;
        };

        for value in ValuesIterator::new(&header_value, b',', true) {
            if value.eq_ignore_ascii_case(wanted) {
                return true;
            }
        }
    }
    false
}

/// A request header and the response header that it is validated against.
struct ValidationHeaderInfo {
    request_header_name: &'static [u8],
    related_response_header_name: &'static [u8],
}

const VALIDATION_HEADERS: [ValidationHeaderInfo; 2] = [
    ValidationHeaderInfo {
        request_header_name: b"if-modified-since",
        related_response_header_name: b"last-modified",
    },
    ValidationHeaderInfo {
        request_header_name: b"if-none-match",
        related_response_header_name: b"etag",
    },
];

/// `net::http_cache_util::GetLoadFlagsForExtraHeaders`. The order of the
/// checks is significant: the first matching group wins.
pub fn get_load_flags_for_extra_headers(extra_headers: &HttpRequestHeaders) -> i32 {
    // Some headers imply load flags. The former modes trump latter modes, so
    // if we find a matching header we can stop.
    let special_headers: [(&[HeaderNameAndValue], i32); 3] = [
        (PASS_THROUGH_HEADERS, LOAD_DISABLE_CACHE),
        (FORCE_FETCH_HEADERS, LOAD_BYPASS_CACHE),
        (FORCE_VALIDATE_HEADERS, LOAD_VALIDATE_CACHE),
    ];
    for (search, load_flag) in special_headers {
        if header_matches(extra_headers, search) {
            return load_flag;
        }
    }
    LOAD_NORMAL
}

/// `net::http_cache_util::ValidationHeaders`: the values of the
/// `If-Modified-Since` and `If-None-Match` request headers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationHeaders {
    /// Indexed like [`VALIDATION_HEADERS`]. An empty value means that the
    /// header was absent.
    values: [Vec<u8>; 2],
}

impl ValidationHeaders {
    /// Parses the validation headers of `extra_headers`.
    ///
    /// Returns `Ok(Some(_))` if one or more validation headers are present,
    /// `Ok(None)` if none is, and `Err` with a message if a validation header
    /// has an empty value.
    pub fn maybe_create(
        extra_headers: &HttpRequestHeaders,
    ) -> Result<Option<ValidationHeaders>, &'static str> {
        let mut values: [Vec<u8>; 2] = [Vec::new(), Vec::new()];
        let mut validation_header_found = false;
        // Check for conditionalization headers which may correspond with a
        // cache validation request.
        for (info, slot) in VALIDATION_HEADERS.iter().zip(values.iter_mut()) {
            if let Some(validation_value) = extra_headers.get_header(info.request_header_name) {
                if validation_value.is_empty() {
                    return Err("Empty validation header value found");
                }
                *slot = validation_value;
                validation_header_found = true;
            }
        }
        if validation_header_found {
            Ok(Some(ValidationHeaders { values }))
        } else {
            Ok(None)
        }
    }

    /// Checks that `response_headers` satisfy the validation conditions. Each
    /// stored validator must equal the first value of the related response
    /// header, `Last-Modified` or `ETag`.
    pub fn matches(&self, response_headers: &HttpResponseHeaders) -> bool {
        for (info, stored) in VALIDATION_HEADERS.iter().zip(self.values.iter()) {
            if stored.is_empty() {
                continue;
            }

            // Retrieve either the cached response's "etag" or "last-modified"
            // header.
            let validator =
                response_headers.enumerate_header(None, info.related_response_header_name);

            match validator {
                Some(validator) if validator == stored.as_slice() => {}
                _ => return false,
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_http_s1::http_response_headers::Builder;
    use net_http_s1::http_version::HttpVersion;

    #[test]
    fn validation_headers_match() {
        let mut if_none_match = HttpRequestHeaders::new();
        if_none_match.set_header(net_http_s1::http_request_headers::IF_NONE_MATCH, b"v1");

        let maybe_validation_headers = ValidationHeaders::maybe_create(&if_none_match);
        // The C++ test checks both the expected and the optional.
        assert!(maybe_validation_headers.is_ok());
        let validation_headers = maybe_validation_headers
            .ok()
            .flatten()
            .expect("validation headers present");

        let headers = |name: &[u8], value: &[u8]| {
            Builder::new(HttpVersion::new(1, 1), b"200 OK")
                .add_header(name, value)
                .build()
        };

        assert!(validation_headers.matches(&headers(b"Etag", b"v1")));
        assert!(!validation_headers.matches(&headers(b"Etag", b"v2")));
        assert!(!validation_headers.matches(&headers(b"Etag", b"")));
        assert!(!validation_headers.matches(&headers(b"Last-Modified", b"yesterday")));
    }
}
