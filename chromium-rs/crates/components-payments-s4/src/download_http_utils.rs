// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/network/download_http_utils.{h,cc}`.

use http_util::byte_range::HttpByteRange;
use http_util::http_util::parse_range_header;
use net_http_s1::http_request_headers::{HttpRequestHeaders, RANGE};

/// `download::ParseRangeHeader`: the single byte range of the `Range` request
/// header. `None` if there is no such header, if it does not parse, or if it
/// has more than one range, which is not supported.
pub fn parse_range_header_of_request(
    request_headers: &HttpRequestHeaders,
) -> Option<HttpByteRange> {
    let range_header = request_headers.get_header(RANGE)?;
    let byte_ranges = parse_range_header(&range_header)?;
    // Multiple ranges are not supported, and neither is an empty list.
    match <[HttpByteRange; 1]>::try_from(byte_ranges) {
        Ok([byte_range]) => Some(byte_range),
        Err(_) => None,
    }
}

/// `download::ValidateRequestHeaders`: a `Range` header, if present, must be
/// a single byte range.
pub fn validate_request_headers(request_headers: &HttpRequestHeaders) -> bool {
    if request_headers.has_header(RANGE) {
        return parse_range_header_of_request(request_headers).is_some();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_range_header_test() {
        let mut request_headers = HttpRequestHeaders::new();
        assert!(parse_range_header_of_request(&request_headers).is_none());

        request_headers.set_header(b"Range", b"bytes=5-10");
        let byte_range = parse_range_header_of_request(&request_headers).unwrap();
        assert_eq!(5, byte_range.first_byte_position());
        assert_eq!(10, byte_range.last_byte_position());

        request_headers.clear();
        request_headers.set_header(b"Range", b"bytes=5-");
        let byte_range = parse_range_header_of_request(&request_headers).unwrap();
        assert_eq!(5, byte_range.first_byte_position());
        assert_eq!(-1, byte_range.last_byte_position());

        request_headers.clear();
        request_headers.set_header(b"Range", b"bytes=-5");
        let byte_range = parse_range_header_of_request(&request_headers).unwrap();
        assert!(byte_range.is_suffix_byte_range());
        assert!(!byte_range.has_first_byte_position());
        assert!(!byte_range.has_last_byte_position());
        assert_eq!(5, byte_range.suffix_length());

        request_headers.clear();
        request_headers.set_header(b"Range", b"bytes=5-10, 11-12");
        // Multiple ranges are not supported.
        assert!(parse_range_header_of_request(&request_headers).is_none());
    }

    #[test]
    fn validate_request_headers_test() {
        let mut request_headers = HttpRequestHeaders::new();
        assert!(validate_request_headers(&request_headers));

        request_headers.set_header(b"Range", b"bytes=5-10");
        assert!(validate_request_headers(&request_headers));

        request_headers.clear();
        request_headers.set_header(b"Range", b"kales=5-10");
        assert!(!validate_request_headers(&request_headers));
    }
}
