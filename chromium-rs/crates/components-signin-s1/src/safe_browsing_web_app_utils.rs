// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/safe_browsing/core/browser/utils/safe_browsing_web_app_utils.h` and `.cc`.

use chromium_proto::components::safe_browsing::core::common::proto::csd::SafeBrowsingWebAppKey;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;
use url_s3::url_canon_stdurl::default_port_for_scheme;

/// `GetSafeBrowsingWebAppKey`: the key of a web app, from its start URL and its
/// manifest ID.
///
/// The URL specs are ASCII, since the canonical form escapes other bytes. If a
/// part of the key is not valid UTF-8, the key is `None`.
pub fn get_safe_browsing_web_app_key(
    start_url: &GURL,
    manifest_id: &GURL,
) -> Option<SafeBrowsingWebAppKey> {
    let deps = Url::default();
    let app_origin = Origin::create(&deps, start_url);
    if app_origin.opaque() {
        return None;
    }
    if manifest_id.is_valid() && !app_origin.is_same_origin_with_url(&deps, manifest_id) {
        return None;
    }
    let url_for_id = if manifest_id.is_valid() {
        manifest_id
    } else {
        start_url
    };
    let id_path_piece = url_for_id.path_for_request_piece();
    if id_path_piece.is_empty() {
        return None;
    }
    // Drops the leading slash.
    let id_path = ascii_string(id_path_piece.get(1..).unwrap_or_default())?;
    let start_host = ascii_string(start_url.host())?;
    let start_url_origin =
        if i32::from(app_origin.port()) != default_port_for_scheme(start_url.scheme()) {
            let port = ascii_string(start_url.port())?;
            format!("{start_host}:{port}")
        } else {
            start_host
        };
    Some(SafeBrowsingWebAppKey {
        start_url_origin: Some(start_url_origin),
        id_or_start_path: Some(id_path),
        unknown_fields: Vec::new(),
    })
}

/// The bytes as a string, or `None` if they are not valid UTF-8.
pub(crate) fn ascii_string(bytes: &[u8]) -> Option<String> {
    String::from_utf8(bytes.to_vec()).ok()
}

#[cfg(test)]
mod tests {
    use url_parse_s1::gurl;

    use super::*;

    struct TestCase {
        start_url: &'static str,
        manifest_id: &'static str,
        expected_start_url_origin: &'static str,
        expected_id_or_start_path: &'static str,
    }

    fn case(
        start_url: &'static str,
        manifest_id: &'static str,
        expected_start_url_origin: &'static str,
        expected_id_or_start_path: &'static str,
    ) -> TestCase {
        TestCase {
            start_url,
            manifest_id,
            expected_start_url_origin,
            expected_id_or_start_path,
        }
    }

    #[test]
    fn get_safe_browsing_web_app_key_test() {
        let basic_cases = [
            // Taking the id_or_start_path from the manifest_id.
            case(
                "https://example.test",
                "https://example.test/path",
                "example.test",
                "path",
            ),
            case(
                "https://example.test/index.html",
                "https://example.test/path",
                "example.test",
                "path",
            ),
            case(
                "https://example.test/path",
                "https://example.test/path",
                "example.test",
                "path",
            ),
            // Taking the id_or_start_path from the start_url because there is no manifest_id.
            case("https://example.test/path", "", "example.test", "path"),
            // Leading slash is removed from the path.
            case("https://example.test", "", "example.test", ""),
            case("https://example.test/", "", "example.test", ""),
            case(
                "https://example.test",
                "https://example.test",
                "example.test",
                "",
            ),
            case(
                "https://example.test",
                "https://example.test/",
                "example.test",
                "",
            ),
            // Scheme can be non-https.
            case("http://example.test/path", "", "example.test", "path"),
            case(
                "http://example.test",
                "http://example.test/path",
                "example.test",
                "path",
            ),
            // Subdomains are kept.
            case(
                "http://www.sub.example.test/path",
                "",
                "www.sub.example.test",
                "path",
            ),
            case(
                "http://www.sub.example.test",
                "http://www.sub.example.test/path",
                "www.sub.example.test",
                "path",
            ),
            // Default port number is ignored.
            case("https://example.test:443/path", "", "example.test", "path"),
            case(
                "https://example.test",
                "https://example.test:443/path",
                "example.test",
                "path",
            ),
            // Non-default port number is included.
            case(
                "https://example.test:8888/path",
                "",
                "example.test:8888",
                "path",
            ),
            case(
                "https://example.test:8888",
                "https://example.test:8888/path",
                "example.test:8888",
                "path",
            ),
            // Fragment is removed.
            case(
                "https://example.test/path#heading",
                "",
                "example.test",
                "path",
            ),
            case(
                "https://example.test",
                "https://example.test/path#heading",
                "example.test",
                "path",
            ),
            // Username and password are ignored.
            case(
                "https://user:pass@example.test/path",
                "",
                "example.test",
                "path",
            ),
            case(
                "https://example.test",
                "https://user:pass@example.test/path",
                "example.test",
                "path",
            ),
            // Query params are retained.
            case(
                "https://example.test/path?hello=world",
                "",
                "example.test",
                "path?hello=world",
            ),
            case(
                "https://example.test",
                "https://example.test/path?hello=world",
                "example.test",
                "path?hello=world",
            ),
            // Characters are URL-escaped.
            case(
                "https://example.test/\u{1F600}",
                "",
                "example.test",
                "%F0%9F%98%80",
            ),
            case(
                "https://example.test",
                "https://example.test/\u{1F600}",
                "example.test",
                "%F0%9F%98%80",
            ),
        ];
        for test_case in basic_cases {
            let actual = get_safe_browsing_web_app_key(
                &gurl(test_case.start_url),
                &gurl(test_case.manifest_id),
            );
            let actual = actual.expect("the key exists for a valid start URL");
            assert_eq!(
                actual.start_url_origin(),
                test_case.expected_start_url_origin
            );
            assert_eq!(
                actual.id_or_start_path(),
                test_case.expected_id_or_start_path
            );
        }
    }

    #[test]
    fn get_safe_browsing_web_app_key_invalid() {
        let invalid_cases = [
            // Invalid app origin.
            case("", "", "", ""),
            case("", "https://example.test", "", ""),
            // Different origins.
            case("https://example.test", "https://other.test", "", ""),
            // Different origins (schemes differ).
            case("http://example.test", "https://example.test", "", ""),
            // Path has length 0.
            case("bogus://fake", "", "", ""),
        ];
        for test_case in invalid_cases {
            assert_eq!(
                get_safe_browsing_web_app_key(
                    &gurl(test_case.start_url),
                    &gurl(test_case.manifest_id)
                ),
                None,
                "{},{}",
                test_case.start_url,
                test_case.manifest_id
            );
        }
    }
}
