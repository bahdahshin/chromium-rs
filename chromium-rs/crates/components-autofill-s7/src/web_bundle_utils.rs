// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/web_package/web_bundle_utils.h` and `.cc`.
//!
//! The C++ functions use `net::HttpResponseHeaders`, which needs the time and
//! content-type parsers of Chromium ([`ResponseHeadersDeps`]). The mojom
//! `HttpResponseHeaders` holds the raw header bytes, as its typemap does.
//!
//! The C++ `base::Uuid::ParseCaseInsensitive` is not in any crate. The check
//! is local: [`is_valid_uuid_case_insensitive`] follows `base/uuid.cc`.

use chromium_mojom::components::web_package::mojom::web_bundle_parser::BundleResponse;
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as MojomHttpResponseHeaders;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use http_util::http_util::assemble_raw_headers;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::{get_http_reason_phrase, HttpStatusCode};
use url_s2::gurl::GURL;

/// `kDefaultMaxMemoryPerProcess`: the max memory limit per process of
/// subresource web bundles, in bytes. The network service keeps the binary of
/// a subresource web bundle in memory, so the limit protects it from OOM
/// attacks.
pub const DEFAULT_MAX_MEMORY_PER_PROCESS: u64 = 10 * 1024 * 1024;

/// `kContentTypeOptionsHeaderName`.
const CONTENT_TYPE_OPTIONS_HEADER_NAME: &[u8] = b"x-content-type-options";
/// `kCrLf`.
const CR_LF: &[u8] = b"\r\n";
/// `kNoSniffHeaderValue`.
const NO_SNIFF_HEADER_VALUE: &[u8] = b"nosniff";
/// The scheme of `uuid-in-package:` URLs, with the colon.
const UUID_IN_PACKAGE_SCHEME: &[u8] = b"uuid-in-package:";

/// `CreateResourceResponse`: the response head of a bundle response.
pub fn create_resource_response(
    deps: &dyn ResponseHeadersDeps,
    response: &BundleResponse,
) -> URLResponseHead {
    create_resource_response_from_header_string(deps, &create_header_string(response))
}

/// `CreateHeaderString`: the raw header block of a bundle response. It starts
/// with the status line, has one "name: value" line per header, and ends with
/// an empty line.
///
/// The C++ returns a `std::string`, which may hold any bytes. The port returns
/// the bytes.
pub fn create_header_string(response: &BundleResponse) -> Vec<u8> {
    let mut header_strings: Vec<u8> = Vec::new();
    header_strings.extend_from_slice(b"HTTP/1.1 ");
    header_strings.extend_from_slice(response.response_code.to_string().as_bytes());
    header_strings.extend_from_slice(b" ");
    // The C++ default argument of `net::GetHttpReasonPhrase` is
    // "Unknown Status Code", which is used for codes that are not listed.
    header_strings.extend_from_slice(
        get_http_reason_phrase(
            HttpStatusCode(response.response_code),
            "Unknown Status Code",
        )
        .as_bytes(),
    );
    header_strings.extend_from_slice(CR_LF);
    for (name, value) in &response.response_headers {
        header_strings.extend_from_slice(name.as_bytes());
        header_strings.extend_from_slice(b": ");
        header_strings.extend_from_slice(value.as_bytes());
        header_strings.extend_from_slice(CR_LF);
    }
    header_strings.extend_from_slice(CR_LF);
    assemble_raw_headers(&header_strings)
}

/// `CreateResourceResponseFromHeaderString`: the response head for a raw
/// header block. Sets the mime type and charset from the headers.
pub fn create_resource_response_from_header_string(
    deps: &dyn ResponseHeadersDeps,
    header_string: &[u8],
) -> URLResponseHead {
    let mut response_head = URLResponseHead::default();
    let headers = HttpResponseHeaders::new(deps, header_string);
    let (mime_type, charset) = headers.get_mime_type_and_charset(deps);
    // The mojom strings are UTF-8. The C++ strings can hold any bytes, and
    // mojo rejects the others on the receiving side.
    response_head.mime_type = String::from_utf8_lossy(&mime_type).into_owned();
    response_head.charset = String::from_utf8_lossy(&charset).into_owned();
    response_head.headers = Some(MojomHttpResponseHeaders {
        headers: headers.raw_headers().to_vec(),
    });
    response_head
}

/// `HasNoSniffHeader`: true if `response` has "X-Content-Type-Options:
/// nosniff". A response without headers has no such header, so the port
/// returns false.
pub fn has_no_sniff_header(deps: &dyn ResponseHeadersDeps, response: &URLResponseHead) -> bool {
    let Some(raw_headers) = response.headers.as_ref() else {
        return false;
    };
    let headers = HttpResponseHeaders::new(deps, &raw_headers.headers);
    headers
        .enumerate_header(None, CONTENT_TYPE_OPTIONS_HEADER_NAME)
        .is_some_and(|value| value.eq_ignore_ascii_case(NO_SNIFF_HEADER_VALUE))
}

/// `IsValidUuidInPackageURL`: true if `url` is a valid uuid-in-package URL, that
/// is, the scheme `uuid-in-package:` (in any case) followed by a UUID.
pub fn is_valid_uuid_in_package_url(url: &GURL) -> bool {
    let spec = url.spec();
    spec.len() >= UUID_IN_PACKAGE_SCHEME.len()
        && spec[..UUID_IN_PACKAGE_SCHEME.len()].eq_ignore_ascii_case(UUID_IN_PACKAGE_SCHEME)
        && is_valid_uuid_case_insensitive(&spec[UUID_IN_PACKAGE_SCHEME.len()..])
}

/// `base::Uuid::ParseCaseInsensitive(input).is_valid()`, as `base/uuid.cc`
/// checks it: 36 characters, a hyphen at positions 8, 13, 18 and 23, and a
/// hexadecimal digit everywhere else. Either case is accepted.
pub fn is_valid_uuid_case_insensitive(input: &[u8]) -> bool {
    const UUID_LENGTH: usize = 36;
    if input.len() != UUID_LENGTH {
        return false;
    }
    input.iter().enumerate().all(|(index, &byte)| {
        if matches!(index, 8 | 13 | 18 | 23) {
            byte == b'-'
        } else {
            byte.is_ascii_hexdigit()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_in_package_url_cases() {
        let url = |spec: &str| url_parse_s1::gurl(spec);
        assert!(is_valid_uuid_in_package_url(&url(
            "uuid-in-package:f81d4fae-7dec-11d0-a765-00a0c91e6bf6"
        )));
        assert!(is_valid_uuid_in_package_url(&url(
            "uuid-in-package:00000000-0000-0000-0000-000000000000"
        )));
        assert!(!is_valid_uuid_in_package_url(&url(
            "uuid-in-package:00000000-0000-0000-0000-000000000000-0"
        )));
        assert!(!is_valid_uuid_in_package_url(&url(
            "uuid-in-package:00000000-0000-0000-0000-00000000000"
        )));
        assert!(!is_valid_uuid_in_package_url(&url(
            "uuid-in-package:00000000-0000-0000-0000-00000000000g"
        )));
        assert!(!is_valid_uuid_in_package_url(&url(
            "uuid-in-package:00000000-0000-0000-00000000-00000000"
        )));
        assert!(!is_valid_uuid_in_package_url(&url(
            "urn:guid:00000000-0000-0000-0000-000000000000"
        )));
        assert!(!is_valid_uuid_in_package_url(&url(
            "uri:uuid:00000000-0000-0000-0000-000000000000"
        )));
        assert!(is_valid_uuid_in_package_url(&url(
            "uuid-in-package:F81D4FAE-7DEC-11D0-A765-00A0C91E6BF6"
        )));
    }

    #[test]
    fn uuid_requires_hyphens_and_hex() {
        assert!(is_valid_uuid_case_insensitive(
            b"00000000-0000-0000-0000-000000000000"
        ));
        assert!(!is_valid_uuid_case_insensitive(
            b"00000000000000000000000000000000000x"
        ));
        assert!(!is_valid_uuid_case_insensitive(b""));
    }

    #[test]
    fn header_string_uses_default_reason_phrase_for_unknown_code() {
        let response = BundleResponse {
            response_code: 999,
            ..Default::default()
        };
        let text = String::from_utf8(create_header_string(&response)).expect("ascii");
        assert!(text.starts_with("HTTP/1.1 999 Unknown Status Code\0"));
    }

    #[test]
    fn header_string_has_status_line_headers_and_blank_line() {
        let response = BundleResponse {
            response_code: 200,
            response_headers: [
                ("content-type".to_owned(), "text/html".to_owned()),
                ("x-content-type-options".to_owned(), "nosniff".to_owned()),
            ]
            .into_iter()
            .collect(),
            ..Default::default()
        };
        // `HttpUtil::AssembleRawHeaders` turns each CRLF into a NUL, so the
        // raw block ends with two NULs.
        let header_string = create_header_string(&response);
        let text = String::from_utf8(header_string).expect("ascii");
        assert!(text.starts_with("HTTP/1.1 200 "));
        assert!(text.contains("\0content-type: text/html\0"));
        assert!(text.ends_with("\0\0"));
    }
}
