// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/http_response_headers_mojom_traits.{h,cc}`:
//! the `StructTraits` of `scoped_refptr<net::HttpResponseHeaders>`.
//!
//! The C++ `IsNull` and `SetToNull` are `Option::is_none` and `None` here, as
//! the field is an `Option<Arc<HttpResponseHeaders>>` in the caller.

use std::sync::Arc;

use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as Wire;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};

/// `StructTraits::IsNull`: the headers are null when the pointer is null.
pub fn is_null(headers: &Option<Arc<HttpResponseHeaders>>) -> bool {
    headers.is_none()
}

/// `StructTraits::SetToNull`.
pub fn set_to_null(output: &mut Option<Arc<HttpResponseHeaders>>) {
    *output = None;
}

/// `StructTraits::headers`: the serialized header block, without the cookie
/// headers (`SerializeForMojoIpc`).
pub fn headers(headers: &HttpResponseHeaders) -> Vec<u8> {
    headers.serialize_for_mojo_ipc()
}

/// `StructTraits::Read`. The block is parsed as the raw headers that came from
/// the network. Always succeeds, as in C++.
pub fn read(
    deps: &dyn ResponseHeadersDeps,
    data: &Wire,
    out: &mut Option<Arc<HttpResponseHeaders>>,
) -> bool {
    *out = Some(Arc::new(HttpResponseHeaders::new(deps, &data.headers)));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::Time;
    use net_http_s1::http_status_code::HttpStatusCode;

    /// Test dependencies for the parser: the same as the other crates' tests.
    struct TestDeps;

    impl ResponseHeadersDeps for TestDeps {
        fn cache_control_immutable_enabled(&self) -> bool {
            false
        }
        fn record_enumeration(
            &self,
            _histogram: &str,
            _sample: HttpStatusCode,
            _boundary: HttpStatusCode,
        ) {
        }
        fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
            None
        }
        fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
            None
        }
        fn parse_content_type(
            &self,
            value: &[u8],
            mime_type: &mut Vec<u8>,
            _charset: &mut Vec<u8>,
            had_charset: &mut bool,
        ) {
            let end = value.iter().position(|&b| b == b';').unwrap_or(value.len());
            *mime_type = value[..end].trim_ascii().to_vec();
            *had_charset = false;
        }
    }

    /// `HttpResponseHeadersToSimpleString`: the status line and each header
    /// line, one per line.
    fn simple_string(headers: &HttpResponseHeaders) -> String {
        let mut text = String::from_utf8_lossy(&headers.get_status_line()).into_owned();
        text.push('\n');
        let mut iter = 0;
        while let Some((name, value)) = headers.enumerate_header_lines(&mut iter) {
            text.push_str(&String::from_utf8_lossy(&name));
            text.push_str(": ");
            text.push_str(&String::from_utf8_lossy(&value));
            text.push('\n');
        }
        text
    }

    #[test]
    fn http_response_headers() {
        let raw = b"HTTP/1.1 200 OK\nContent-Type: text/plain\nContent-Length: 10\nSet-Cookie: foo=bar; httponly\nSet-Cookie: bar=foo\nX-Test-Header: test\nSet-Cookie2: bar2=foo2\n";
        let assembled = http_util::http_util::assemble_raw_headers(raw);
        let input = HttpResponseHeaders::new(&TestDeps, &assembled);

        let data = Wire {
            headers: headers(&input),
        };
        let mut out = None;
        assert!(read(&TestDeps, &data, &mut out));
        let out = out.expect("read sets the headers");

        // Cookie headers are dropped and not serialized over IPC.
        assert_eq!(
            simple_string(&out),
            "HTTP/1.1 200 OK\nContent-Type: text/plain\nContent-Length: 10\nX-Test-Header: test\n"
        );
        assert!(!is_null(&Some(out)));
    }

    #[test]
    fn null_handling() {
        let mut headers_slot: Option<Arc<HttpResponseHeaders>> = None;
        assert!(is_null(&headers_slot));
        let raw = b"HTTP/1.1 200 OK\n";
        headers_slot = Some(Arc::new(HttpResponseHeaders::new(&TestDeps, raw)));
        assert!(!is_null(&headers_slot));
        set_to_null(&mut headers_slot);
        assert!(is_null(&headers_slot));
    }
}
