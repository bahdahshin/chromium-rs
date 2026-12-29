// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/url_request/redirect_util.h` and `redirect_util.cc`.
//!
//! `RedirectUtil` changes request headers for a redirect, reads the
//! Referrer-Policy header, and makes the fake headers of an internal redirect.

use std::sync::Arc;

use http_util::assemble_raw_headers;
use net_extras_s1::redirect_info::RedirectInfo;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_http_s1::http_request_headers::{CONTENT_LENGTH, CONTENT_TYPE, ORIGIN};
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::{is_same_origin_with, Origin};

/// `RedirectUtil::ResponseCode`: the status codes for a redirect that is made
/// without a response. 302 and 307 are both temporary. 302 turns a POST into a
/// GET and removes the upload data. Other 30x codes are valid but not used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResponseCode {
    /// `REDIRECT_302_FOUND`.
    Redirect302Found = 302,
    /// `REDIRECT_307_TEMPORARY_REDIRECT`.
    Redirect307TemporaryRedirect = 307,
}

/// `RedirectUtil::UpdateHttpRequest`: updates `request_headers` for a redirect.
///
/// `removed_headers` names the headers to remove. `modified_headers` is merged
/// in last, and so overrides the others. The C++ out parameter
/// `should_clear_upload` is the result: true when the request body must be
/// cleared, false otherwise.
///
/// The step that changes the method to GET, and the status code check, are
/// done in `RedirectInfo::compute_redirect_info`. They are not repeated here.
pub fn update_http_request<D: UrlFunctions>(
    deps: &D,
    original_url: &GURL,
    original_method: &str,
    redirect_info: &RedirectInfo,
    removed_headers: Option<&[Vec<u8>]>,
    modified_headers: Option<&HttpRequestHeaders>,
    request_headers: &mut HttpRequestHeaders,
) -> bool {
    let mut should_clear_upload = false;

    if let Some(removed) = removed_headers {
        for key in removed {
            request_headers.remove_header(key);
        }
    }

    // The status code check and the method change (step 12 of the HTTP-redirect
    // fetch) are in `compute_redirect_info`. The rest of step 12 is here: the
    // body is cleared, and the "request-body-headers" are removed.
    if redirect_info.new_method != original_method {
        // The Origin header is sent on anything that is not a GET or HEAD. A
        // redirect that changes the method drops it. This is a layering
        // violation that should move to //content (crbug.com/471397).
        request_headers.remove_header(ORIGIN);
        // This header should only be set further down the stack. Remove it
        // here in case it is set.
        request_headers.remove_header(CONTENT_LENGTH);
        // These are "request-body-headers". They are removed when the method
        // changes, per the Fetch spec.
        request_headers.remove_header(CONTENT_TYPE);
        request_headers.remove_header(b"Content-Encoding");
        request_headers.remove_header(b"Content-Language");
        request_headers.remove_header(b"Content-Location");
        should_clear_upload = true;
    }

    // A cross-origin redirect must not keep the same Origin value. Otherwise a
    // POST from origin A could be redirected back to A by a malicious origin M,
    // which bypasses CSRF protection. The Origin becomes "null", as in step 10
    // of the HTTP-redirect fetch algorithm.
    if !is_same_origin_with(deps, &redirect_info.new_url, original_url)
        && request_headers.has_header(ORIGIN)
    {
        request_headers.set_header(ORIGIN, &Origin::default().serialize());
    }

    if let Some(modified) = modified_headers {
        request_headers.merge_from(modified);
    }
    should_clear_upload
}

/// `RedirectUtil::GetReferrerPolicyHeader`: the normalized value of the
/// Referrer-Policy header, if there is one.
pub fn get_referrer_policy_header(
    response_headers: Option<&HttpResponseHeaders>,
) -> Option<Vec<u8>> {
    response_headers?.get_normalized_header(b"Referrer-Policy")
}

/// `RedirectUtil::SynthesizeRedirectHeaders`: makes the headers of a redirect
/// that has no response. `redirect_reason` and the Origin value are cut at
/// their first NUL, as the C++ `%s` format does.
///
/// The C++ constructor takes no dependencies. This port takes `deps`, which
/// `HttpResponseHeaders::new` needs.
pub fn synthesize_redirect_headers(
    deps: &dyn ResponseHeadersDeps,
    redirect_destination: &GURL,
    response_code: ResponseCode,
    redirect_reason: &[u8],
    request_headers: &HttpRequestHeaders,
) -> Arc<HttpResponseHeaders> {
    let mut header_string: Vec<u8> = Vec::new();
    header_string.extend_from_slice(
        format!("HTTP/1.1 {} Internal Redirect\n", response_code as i32).as_bytes(),
    );
    header_string.extend_from_slice(b"Location: ");
    header_string.extend_from_slice(c_str(redirect_destination.spec()));
    header_string.extend_from_slice(b"\n");
    header_string.extend_from_slice(b"Cross-Origin-Resource-Policy: Cross-Origin\n");
    header_string.extend_from_slice(b"Non-Authoritative-Reason: ");
    header_string.extend_from_slice(c_str(redirect_reason));

    if let Some(http_origin) = request_headers.get_header(ORIGIN) {
        // If this redirect is used in a cross-origin request, add CORS headers
        // so the redirect gets through. The destination is still subject to the
        // usual CORS policy.
        header_string.extend_from_slice(b"\nAccess-Control-Allow-Origin: ");
        header_string.extend_from_slice(c_str(&http_origin));
        header_string.extend_from_slice(b"\nAccess-Control-Allow-Credentials: true");
    }

    let raw = assemble_raw_headers(&header_string);
    Arc::new(HttpResponseHeaders::new(deps, &raw))
}

/// The bytes of `text` before the first NUL, as `std::string::c_str()` gives
/// them to `printf`.
fn c_str(text: &[u8]) -> &[u8] {
    match text.iter().position(|&byte| byte == 0) {
        Some(end) => &text[..end],
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_http_s1::http_request_headers::Iterator as HeaderIterator;
    use url_parse_s1::{gurl, Url};

    /// The name and value pairs of \`headers\`, in order.
    fn header_pairs(headers: &HttpRequestHeaders) -> Vec<(Vec<u8>, Vec<u8>)> {
        let mut iter = HeaderIterator::new(headers);
        let mut pairs = Vec::new();
        while iter.get_next() {
            pairs.push((iter.name().to_vec(), iter.value().to_vec()));
        }
        pairs
    }

    fn headers_from(pairs: &[(&str, &str)]) -> HttpRequestHeaders {
        let mut headers = HttpRequestHeaders::new();
        for (name, value) in pairs {
            headers.set_header(name.as_bytes(), value.as_bytes());
        }
        headers
    }

    #[test]
    fn update_http_request_for_each_case() {
        let original_url = gurl("https://www.example.com/test.php");
        // Each case: the original method, the new method, the new URL, whether
        // the upload is cleared, and the Origin header that is expected (None
        // for no Origin header).
        type Case = (
            &'static str,
            &'static str,
            &'static str,
            bool,
            Option<&'static [u8]>,
        );
        let cases: [Case; 6] = [
            (
                "POST",
                "POST",
                "https://www.example.com/redirected.php",
                false,
                Some(b"https://origin.example.com"),
            ),
            (
                "POST",
                "GET",
                "https://www.example.com/redirected.php",
                true,
                None,
            ),
            (
                "POST",
                "POST",
                "https://other.example.com/redirected.php",
                false,
                Some(b"null"),
            ),
            (
                "POST",
                "GET",
                "https://other.example.com/redirected.php",
                true,
                None,
            ),
            (
                "PUT",
                "GET",
                "https://www.example.com/redirected.php",
                true,
                None,
            ),
            (
                "FOOT",
                "GET",
                "https://www.example.com/redirected.php",
                true,
                None,
            ),
        ];
        for (original_method, new_method, new_url, expected_clear, expected_origin) in cases {
            let redirect_info = RedirectInfo {
                new_method: new_method.to_string(),
                new_url: gurl(new_url),
                ..RedirectInfo::default()
            };
            let modified = headers_from(&[("Header1", "Value1"), ("Header2", "Value2")]);
            let mut request = headers_from(&[
                ("Origin", "https://origin.example.com"),
                ("Content-Length", "100"),
                ("Content-Type", "text/plain; charset=utf-8"),
                ("Content-Encoding", "gzip"),
                ("Content-Language", "tlh"),
                ("Content-Location", "https://somewhere.test/"),
                ("Custom-Header-For-Test", "custom header value"),
                ("Header1", "Initial-Value1"),
            ]);
            let should_clear_upload = update_http_request(
                &Url::default(),
                &original_url,
                original_method,
                &redirect_info,
                None,
                Some(&modified),
                &mut request,
            );
            assert_eq!(
                expected_clear, should_clear_upload,
                "{original_method} {new_method} {new_url}"
            );

            let keep = |value: &'static str| {
                if expected_clear {
                    None
                } else {
                    Some(value.as_bytes().to_vec())
                }
            };
            assert_eq!(keep("100"), request.get_header(CONTENT_LENGTH));
            assert_eq!(
                keep("text/plain; charset=utf-8"),
                request.get_header(CONTENT_TYPE)
            );
            assert_eq!(keep("gzip"), request.get_header(b"Content-Encoding"));
            assert_eq!(keep("tlh"), request.get_header(b"Content-Language"));
            assert_eq!(
                keep("https://somewhere.test/"),
                request.get_header(b"Content-Location")
            );
            assert_eq!(
                Some(b"custom header value".to_vec()),
                request.get_header(b"Custom-Header-For-Test")
            );
            assert_eq!(
                expected_origin.map(<[u8]>::to_vec),
                request.get_header(ORIGIN)
            );
            assert_eq!(Some(b"Value1".to_vec()), request.get_header(b"Header1"));
            assert_eq!(Some(b"Value2".to_vec()), request.get_header(b"Header2"));
        }
    }

    #[test]
    fn removed_headers() {
        // Each case: the initial headers, the modified headers, the removed
        // headers, and the final headers.
        type Pairs = &'static [(&'static str, &'static str)];
        let cases: [(Pairs, Pairs, &[&str], Pairs); 7] = [
            (&[], &[], &[], &[]),
            (&[("A", "0")], &[], &["A"], &[]),
            (&[], &[], &["A"], &[]),
            (&[("A", "0"), ("B", "0")], &[], &["A", "B"], &[]),
            (&[("A", "0")], &[], &["A", "A"], &[]),
            (&[("A", "0")], &[("A", "1")], &["A"], &[("A", "1")]),
            (&[("A", "0"), ("B", "0")], &[], &["A"], &[("B", "0")]),
        ];
        for (initial, modified, removed, final_headers) in cases {
            let mut initial_headers = headers_from(initial);
            let modified_headers = headers_from(modified);
            let removed: Vec<Vec<u8>> = removed
                .iter()
                .map(|name| name.as_bytes().to_vec())
                .collect();
            update_http_request(
                &Url::default(),
                &gurl(""),
                "",
                &RedirectInfo::default(),
                Some(&removed),
                Some(&modified_headers),
                &mut initial_headers,
            );
            let expected = headers_from(final_headers);
            assert_eq!(header_pairs(&expected), header_pairs(&initial_headers));
        }
    }

    #[test]
    fn removed_headers_none_keeps_headers() {
        let mut initial_headers = headers_from(&[("A", "0")]);
        let modified_headers = HttpRequestHeaders::new();
        update_http_request(
            &Url::default(),
            &gurl(""),
            "",
            &RedirectInfo::default(),
            None,
            Some(&modified_headers),
            &mut initial_headers,
        );
        assert_eq!(
            header_pairs(&headers_from(&[("A", "0")])),
            header_pairs(&initial_headers)
        );
    }

    #[test]
    fn modified_headers_none_keeps_headers() {
        let mut initial_headers = headers_from(&[("A", "0")]);
        let removed: Vec<Vec<u8>> = Vec::new();
        update_http_request(
            &Url::default(),
            &gurl(""),
            "",
            &RedirectInfo::default(),
            Some(&removed),
            None,
            &mut initial_headers,
        );
        assert_eq!(
            header_pairs(&headers_from(&[("A", "0")])),
            header_pairs(&initial_headers)
        );
    }

    #[test]
    fn c_str_stops_at_nul() {
        assert_eq!(b"ab", c_str(b"ab\0cd"));
        assert_eq!(b"abc", c_str(b"abc"));
        assert_eq!(b"", c_str(b"\0x"));
    }

    #[test]
    fn response_codes_are_status_codes() {
        assert_eq!(302, ResponseCode::Redirect302Found as i32);
        assert_eq!(307, ResponseCode::Redirect307TemporaryRedirect as i32);
    }
}
