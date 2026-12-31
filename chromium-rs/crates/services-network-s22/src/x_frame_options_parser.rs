// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/x_frame_options_parser.{h,cc}`.

use chromium_mojom::services::network::public::mojom::x_frame_options::XFrameOptionsValue;
use net_http_s1::http_response_headers::HttpResponseHeaders;

/// `base::TrimWhitespaceASCII(value, TRIM_ALL)`: the six ASCII whitespace
/// bytes at both ends.
fn trim_ascii_whitespace(value: &[u8]) -> &[u8] {
    let is_ws = |b: &u8| matches!(*b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c);
    let start = value.iter().position(|b| !is_ws(b)).unwrap_or(value.len());
    let end = value
        .iter()
        .rposition(|b| !is_ws(b))
        .map_or(start, |i| i + 1);
    &value[start..end.max(start)]
}

/// `ParseXFrameOptions`: the combined value of all `X-Frame-Options` lines.
/// `ALLOW-FROM` is not supported.
pub fn parse_x_frame_options(headers: &HttpResponseHeaders) -> XFrameOptionsValue {
    // Process the 'X-Frame-Options' header:
    // https://html.spec.whatwg.org/multipage/browsing-the-web.html#the-x-frame-options-header
    //
    // Note that we do not support the 'ALLOW-FROM' value defined in RFC7034.
    let mut result = XFrameOptionsValue::kNone;
    let mut iter = 0usize;
    while let Some(value) = headers.enumerate_header(Some(&mut iter), b"x-frame-options") {
        let trimmed = trim_ascii_whitespace(value);
        let current = if trimmed.eq_ignore_ascii_case(b"deny") {
            XFrameOptionsValue::kDeny
        } else if trimmed.eq_ignore_ascii_case(b"allowall") {
            XFrameOptionsValue::kAllowAll
        } else if trimmed.eq_ignore_ascii_case(b"sameorigin") {
            XFrameOptionsValue::kSameOrigin
        } else {
            XFrameOptionsValue::kInvalid
        };
        if result == XFrameOptionsValue::kNone {
            result = current;
        } else if result != current {
            result = XFrameOptionsValue::kConflict;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::response_headers;
    use XFrameOptionsValue::{kAllowAll, kConflict, kDeny, kInvalid, kNone, kSameOrigin};

    /// Builds the raw block of the C++ test, with NUL line ends.
    fn construct_header(value: Option<&str>) -> HttpResponseHeaders {
        let mut raw = b"HTTP/1.1 200 OK".to_vec();
        if let Some(value) = value {
            raw.extend_from_slice(b"\nX-Frame-Options: ");
            raw.extend_from_slice(value.as_bytes());
        }
        raw.extend_from_slice(b"\n\n");
        for byte in raw.iter_mut() {
            if *byte == b'\n' {
                *byte = 0;
            }
        }
        response_headers(&raw)
    }

    #[test]
    fn parse() {
        let cases: &[(Option<&str>, XFrameOptionsValue)] = &[
            // Single values:
            (None, kNone),
            (Some("DENY"), kDeny),
            (Some("SAMEORIGIN"), kSameOrigin),
            (Some("ALLOWALL"), kAllowAll),
            (Some("NOT-A-VALUE"), kInvalid),
            (Some("DeNy"), kDeny),
            (Some("SaMeOrIgIn"), kSameOrigin),
            (Some("AllOWaLL"), kAllowAll),
            // Repeated values:
            (Some("DENY,DENY"), kDeny),
            (Some("SAMEORIGIN,SAMEORIGIN"), kSameOrigin),
            (Some("ALLOWALL,ALLOWALL"), kAllowAll),
            (Some("DENY,DeNy"), kDeny),
            (Some("SAMEORIGIN,SaMeOrIgIn"), kSameOrigin),
            (Some("ALLOWALL,AllOWaLL"), kAllowAll),
            (Some("INVALID,INVALID"), kInvalid),
            (Some("INVALID,DIFFERENTLY-INVALID"), kInvalid),
            // Conflicting values:
            (Some("ALLOWALL,DENY"), kConflict),
            (Some("ALLOWALL,SAMEORIGIN"), kConflict),
            (Some("ALLOWALL,INVALID"), kConflict),
            (Some("DENY,ALLOWALL"), kConflict),
            (Some("DENY,SAMEORIGIN"), kConflict),
            (Some("DENY,INVALID"), kConflict),
            (Some("SAMEORIGIN,ALLOWALL"), kConflict),
            (Some("SAMEORIGIN,DENY"), kConflict),
            (Some("SAMEORIGIN,INVALID"), kConflict),
            (Some("INVALID,DENY"), kConflict),
            (Some("INVALID,SAMEORIGIN"), kConflict),
            (Some("INVALID,ALLOWALL"), kConflict),
        ];
        for (header, expected) in cases {
            let headers = construct_header(*header);
            assert_eq!(parse_x_frame_options(&headers), *expected, "{header:?}");
        }
    }
}
