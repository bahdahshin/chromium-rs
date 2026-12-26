// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/url_utils.{h,cc}`.

use url_4::component::Component;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

/// `HaveSameSchemeHostAndPort`: whether `url1` and `url2` have the same
/// scheme, host, and port.
pub fn have_same_scheme_host_and_port(url1: &GURL, url2: &GURL) -> bool {
    url1.scheme() == url2.scheme()
        && url1.host() == url2.host()
        && url1.get_port() == url2.get_port()
}

/// `IsPathPrefix`. Treats `p1` and `p2` as lists of path components, and
/// returns whether `p1`'s list is a prefix of `p2`'s list. "/test" is not a
/// prefix of "/testing".
pub fn is_path_prefix(p1: &[u8], p2: &[u8]) -> bool {
    if p1.len() > p2.len() {
        return false;
    }
    // Necessary condition: `p1` is a byte prefix of `p2`.
    if !p2.starts_with(p1) {
        return false;
    }
    let Some(rest) = p2.get(p1.len()..) else {
        return false;
    };
    // Exact match.
    if rest.is_empty() {
        return true;
    }
    // `p1` ends in '/'.
    if p1.last() == Some(&b'/') {
        return true;
    }
    // `p1` does not end in '/': the first extra character of `p2` must be '/'.
    rest.first() == Some(&b'/')
}

/// `ToggleHTTPAndHTTPS`: converts `url` from HTTP to HTTPS, and vice versa.
/// If `url` is neither HTTP nor HTTPS, returns an empty URL.
pub fn toggle_http_and_https<D: UrlFunctions>(deps: &D, url: &GURL) -> GURL {
    let new_scheme: &'static [u8] = if url.scheme_is(b"http") {
        b"https"
    } else if url.scheme_is(b"https") {
        b"http"
    } else {
        return GURL::default();
    };
    let mut replacement: Replacements<'_, u8> = Replacements::default();
    replacement.set_scheme(
        new_scheme,
        Component {
            begin: 0,
            len: new_scheme.len() as i32,
        },
    );
    url.replace_components(deps, &replacement)
}

/// `HostForTopHosts`: the host of `url`, without a leading "www.", as it
/// would be for `HistoryService::TopHosts()`.
pub fn host_for_top_hosts(url: &GURL) -> Vec<u8> {
    let host = url.get_host();
    match host.strip_prefix(b"www.") {
        Some(rest) => rest.to_vec(),
        None => host,
    }
}

#[cfg(test)]
mod tests {
    use url_parse_s1::{gurl, Url};

    use super::*;

    #[test]
    fn have_same_scheme_host_and_port() {
        let true_cases = [
            ("http://www.google.com", "http://www.google.com"),
            ("http://www.google.com/a/b", "http://www.google.com/a/b"),
            ("http://www.google.com?test=3", "http://www.google.com/"),
            ("http://www.google.com/#hash", "http://www.google.com/?q"),
            (
                "http://www.google.com/",
                "http://www.google.com/test/with/dir/",
            ),
            (
                "http://www.google.com:360",
                "http://www.google.com:360/?q=1234",
            ),
            (
                "http://www.google.com:80",
                "http://www.google.com/gurl/is/smart",
            ),
            (
                "http://www.google.com/test",
                "http://www.google.com/test/with/dir/",
            ),
            (
                "http://www.google.com/test?",
                "http://www.google.com/test/with/dir/",
            ),
        ];
        for (s1, s2) in true_cases {
            assert!(
                super::have_same_scheme_host_and_port(&gurl(s1), &gurl(s2)),
                "{s1} {s2}"
            );
        }
        let false_cases = [
            ("http://www.google.co", "http://www.google.com"),
            ("http://google.com", "http://www.google.com"),
            ("http://www.google.com", "https://www.google.com"),
            (
                "http://www.google.com/path",
                "http://www.google.com:137/path",
            ),
            (
                "http://www.google.com/same/dir",
                "http://www.youtube.com/same/dir",
            ),
        ];
        for (s1, s2) in false_cases {
            assert!(
                !super::have_same_scheme_host_and_port(&gurl(s1), &gurl(s2)),
                "{s1} {s2}"
            );
        }
    }

    #[test]
    fn is_path_prefix() {
        let true_cases = [
            ("", ""),
            ("", "/"),
            ("/", "/"),
            ("/a/b", "/a/b"),
            ("/", "/test/with/dir/"),
            ("/test", "/test/with/dir/"),
            ("/test/", "/test/with/dir"),
        ];
        for (p1, p2) in true_cases {
            assert!(
                super::is_path_prefix(p1.as_bytes(), p2.as_bytes()),
                "{p1} {p2}"
            );
        }
        let false_cases = [
            ("/test", ""),
            ("/", ""),
            ("/a/b/", "/a/b"),
            ("/te", "/test"),
            ("/test", "/test-bed"),
            ("/test-", "/test"),
        ];
        for (p1, p2) in false_cases {
            assert!(
                !super::is_path_prefix(p1.as_bytes(), p2.as_bytes()),
                "{p1} {p2}"
            );
        }
    }

    #[test]
    fn toggle_http_and_https() {
        let deps = Url::default();
        assert_eq!(
            gurl("http://www.google.com/test?q#r"),
            super::toggle_http_and_https(&deps, &gurl("https://www.google.com/test?q#r"))
        );
        assert_eq!(
            gurl("https://www.google.com:137/"),
            super::toggle_http_and_https(&deps, &gurl("http://www.google.com:137/"))
        );
        assert_eq!(
            GURL::default(),
            super::toggle_http_and_https(&deps, &gurl("ftp://www.google.com/"))
        );
    }

    #[test]
    fn host_for_top_hosts() {
        assert_eq!(
            b"foo.com".to_vec(),
            super::host_for_top_hosts(&gurl("https://foo.com/bar"))
        );
        assert_eq!(
            b"foo.com".to_vec(),
            super::host_for_top_hosts(&gurl("http://foo.com:999/bar"))
        );
        assert_eq!(
            b"foo.com".to_vec(),
            super::host_for_top_hosts(&gurl("http://www.foo.com/bar"))
        );
        assert_eq!(
            b"foo.com".to_vec(),
            super::host_for_top_hosts(&gurl("HtTP://WWw.FoO.cOM/BAR"))
        );
    }
}
