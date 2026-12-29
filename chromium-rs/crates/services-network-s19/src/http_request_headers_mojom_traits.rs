// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/http_request_headers_mojom_traits.{h,cc}`:
//! the `StructTraits` of `net::HttpRequestHeaders`, of its
//! `HeaderKeyValuePair`, and of `network::HttpRequestHeadersUpdateParams`.
//!
//! A header name or value that is not valid is rejected when it is read. The
//! C++ then sets a deserialization crash key, which
//! [`set_deserialization_crash_key_string`] does here too. `None` is the C++
//! `false`.

use chromium_mojom::services::network::public::mojom::http_request_headers as wire;
use http_util::{is_valid_header_name, is_valid_header_value, trim_lws};
use net_http_s1::http_request_headers::{HeaderKeyValuePair, HttpRequestHeaders};
use services_network_s2::crash_keys::set_deserialization_crash_key_string;
use services_network_s5::public::cpp::http_request_headers_update_params::HttpRequestHeadersUpdateParams;

/// `StructTraits<HttpRequestHeaderKeyValuePairDataView, HeaderKeyValuePair>::key`.
pub fn key(item: &HeaderKeyValuePair) -> &[u8] {
    &item.key
}

/// `StructTraits<HttpRequestHeaderKeyValuePairDataView, HeaderKeyValuePair>::value`.
pub fn value(item: &HeaderKeyValuePair) -> &[u8] {
    &item.value
}

/// `StructTraits<HttpRequestHeaderKeyValuePairDataView, HeaderKeyValuePair>::Read`.
/// The name is checked before the value is read, as in the C++. The value has
/// its leading and trailing whitespace removed before it is checked.
pub fn header_key_value_pair_from_mojom(
    input: &wire::HttpRequestHeaderKeyValuePair,
) -> Option<HeaderKeyValuePair> {
    let key = input.key.as_bytes();
    if !is_valid_header_name(key) {
        set_deserialization_crash_key_string(b"header_key");
        return None;
    }
    let value = trim_lws(&input.value);
    if !is_valid_header_value(value) {
        set_deserialization_crash_key_string(b"header_value");
        return None;
    }
    Some(HeaderKeyValuePair::new(key, value))
}

/// The mojom form of one pair, from its getters. `None` if the name is not
/// UTF-8, which the mojom string cannot hold.
pub fn header_key_value_pair_to_mojom(
    item: &HeaderKeyValuePair,
) -> Option<wire::HttpRequestHeaderKeyValuePair> {
    Some(wire::HttpRequestHeaderKeyValuePair {
        key: String::from_utf8(key(item).to_vec()).ok()?,
        value: value(item).to_vec(),
    })
}

/// `StructTraits<HttpRequestHeadersDataView, HttpRequestHeaders>::headers`.
pub fn headers(data: &HttpRequestHeaders) -> &[HeaderKeyValuePair] {
    data.get_header_vector()
}

/// `StructTraits<HttpRequestHeadersDataView, HttpRequestHeaders>::Read`. Each
/// pair is read in order, and a pair that does not read fails the whole set.
pub fn http_request_headers_from_mojom(
    input: &wire::HttpRequestHeaders,
) -> Option<HttpRequestHeaders> {
    let pairs = input
        .headers
        .iter()
        .map(header_key_value_pair_from_mojom)
        .collect::<Option<Vec<HeaderKeyValuePair>>>()?;
    let mut out = HttpRequestHeaders::new();
    for pair in &pairs {
        out.set_header(&pair.key, &pair.value);
    }
    Some(out)
}

/// The mojom struct of a header set, built from [`headers`]. `None` if a name
/// is not UTF-8.
pub fn http_request_headers_to_mojom(
    data: &HttpRequestHeaders,
) -> Option<wire::HttpRequestHeaders> {
    let headers = headers(data)
        .iter()
        .map(header_key_value_pair_to_mojom)
        .collect::<Option<Vec<_>>>()?;
    Some(wire::HttpRequestHeaders { headers })
}

/// `StructTraits<HttpRequestHeadersUpdateParamsDataView, ...>::removed_headers`.
pub fn removed_headers(data: &HttpRequestHeadersUpdateParams) -> &[Vec<u8>] {
    &data.removed_headers
}

/// `StructTraits<HttpRequestHeadersUpdateParamsDataView, ...>::modified_headers`.
pub fn modified_headers(data: &HttpRequestHeadersUpdateParams) -> &HttpRequestHeaders {
    &data.modified_headers
}

/// `StructTraits<HttpRequestHeadersUpdateParamsDataView, ...>::modified_cors_exempt_headers`.
pub fn modified_cors_exempt_headers(data: &HttpRequestHeadersUpdateParams) -> &HttpRequestHeaders {
    &data.modified_cors_exempt_headers
}

/// `StructTraits<HttpRequestHeadersUpdateParamsDataView, ...>::Read`: the
/// removed names, then the modified headers, then the modified CORS-exempt
/// headers. Any of them that does not read fails the whole update.
pub fn http_request_headers_update_params_from_mojom(
    data: &wire::HttpRequestHeadersUpdateParams,
) -> Option<HttpRequestHeadersUpdateParams> {
    let removed_headers = data
        .removed_headers
        .iter()
        .map(|name| name.as_bytes().to_vec())
        .collect();
    let modified_headers = http_request_headers_from_mojom(&data.modified_headers)?;
    let modified_cors_exempt_headers =
        http_request_headers_from_mojom(&data.modified_cors_exempt_headers)?;
    Some(HttpRequestHeadersUpdateParams {
        removed_headers,
        modified_headers,
        modified_cors_exempt_headers,
    })
}

/// The mojom struct of an update, built from the getters above. `None` if a
/// removed name or a header name is not UTF-8.
pub fn http_request_headers_update_params_to_mojom(
    data: &HttpRequestHeadersUpdateParams,
) -> Option<wire::HttpRequestHeadersUpdateParams> {
    let removed_headers = removed_headers(data)
        .iter()
        .map(|name| String::from_utf8(name.clone()).ok())
        .collect::<Option<Vec<String>>>()?;
    Some(wire::HttpRequestHeadersUpdateParams {
        removed_headers,
        modified_headers: http_request_headers_to_mojom(modified_headers(data))?,
        modified_cors_exempt_headers: http_request_headers_to_mojom(modified_cors_exempt_headers(
            data,
        ))?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(key: &str, value: &[u8]) -> wire::HttpRequestHeaderKeyValuePair {
        wire::HttpRequestHeaderKeyValuePair {
            key: key.to_string(),
            value: value.to_vec(),
        }
    }

    #[test]
    fn header_key_value_pair_round_trip() {
        let out = header_key_value_pair_from_mojom(&pair("Content-Type", b"text/plain"))
            .expect("valid pair reads");
        assert_eq!(out.key, b"Content-Type");
        assert_eq!(out.value, b"text/plain");
    }

    #[test]
    fn header_key_value_pair_with_invalid_key_is_rejected() {
        assert!(header_key_value_pair_from_mojom(&pair("Invalid Key", b"text/plain")).is_none());
    }

    #[test]
    fn header_key_value_pair_with_invalid_value_is_rejected() {
        assert!(
            header_key_value_pair_from_mojom(&pair("Content-Type", b"Invalid\nValue")).is_none()
        );
    }

    #[test]
    fn header_value_is_trimmed_before_it_is_checked() {
        let out = header_key_value_pair_from_mojom(&pair("X-Test", b" \t value \t "))
            .expect("padded value reads");
        assert_eq!(out.value, b"value");
    }

    #[test]
    fn http_request_headers_round_trip() {
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"Content-Type", b"text/plain");
        headers.set_header(b"Content-Length", b"10");
        headers.set_header(b"X-Test-Header", b"test");

        let wire = http_request_headers_to_mojom(&headers).expect("ASCII names");
        let out = http_request_headers_from_mojom(&wire).expect("valid headers read");
        assert_eq!(out.get_header_vector(), headers.get_header_vector());
    }

    #[test]
    fn http_request_headers_with_invalid_key_is_rejected() {
        let wire = wire::HttpRequestHeaders {
            headers: vec![pair("Invalid Key", b"valid-value")],
        };
        assert!(http_request_headers_from_mojom(&wire).is_none());
    }

    #[test]
    fn http_request_headers_with_invalid_value_is_rejected() {
        let wire = wire::HttpRequestHeaders {
            headers: vec![pair("Valid-Key", b"Invalid\nValue")],
        };
        assert!(http_request_headers_from_mojom(&wire).is_none());
    }

    #[test]
    fn update_params_round_trip() {
        let mut params = HttpRequestHeadersUpdateParams {
            removed_headers: vec![b"Content-Length".to_vec()],
            ..Default::default()
        };
        params
            .modified_headers
            .set_header(b"Content-Type", b"text/html");
        params
            .modified_cors_exempt_headers
            .set_header(b"X-Cors-Exempt", b"true");

        let wire = http_request_headers_update_params_to_mojom(&params).expect("ASCII names");
        let out = http_request_headers_update_params_from_mojom(&wire).expect("valid update reads");

        assert_eq!(out.removed_headers, params.removed_headers);
        assert_eq!(
            out.modified_headers.get_header_vector(),
            params.modified_headers.get_header_vector()
        );
        assert_eq!(
            out.modified_cors_exempt_headers.get_header_vector(),
            params.modified_cors_exempt_headers.get_header_vector()
        );
    }

    #[test]
    fn update_params_with_bad_modified_header_is_rejected() {
        let wire = wire::HttpRequestHeadersUpdateParams {
            removed_headers: Vec::new(),
            modified_headers: wire::HttpRequestHeaders {
                headers: vec![pair("Bad Name", b"v")],
            },
            modified_cors_exempt_headers: wire::HttpRequestHeaders::default(),
        };
        assert!(http_request_headers_update_params_from_mojom(&wire).is_none());
    }
}
