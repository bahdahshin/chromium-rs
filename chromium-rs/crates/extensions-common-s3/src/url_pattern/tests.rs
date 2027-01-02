// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `url_pattern.rs`, ported from `url_pattern_unittest.cc`.
//!
//! The C++ tests use the ICU IDNA and case folding. Here the IDNA is
//! [`TestIdna`], which maps only the characters that these tests use. The case
//! folding is [`TestCase`], which maps the characters that these tests use.

use super::*;
use content_public_s3::url_constants::CHROME_UI_SCHEME;
use extensions_common_s1::constants::EXTENSION_SCHEME;
use net_base_s1::registry_controlled_domain::{
    PrivateRegistryFilter, RuleList, UnknownRegistryFilter,
};
use url_4::scheme_registry::SchemeType;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

const ALL_SCHEMES: i32 = UrlPattern::SCHEME_HTTP
    | UrlPattern::SCHEME_HTTPS
    | UrlPattern::SCHEME_FILE
    | UrlPattern::SCHEME_FTP
    | UrlPattern::SCHEME_CHROMEUI
    | UrlPattern::SCHEME_EXTENSION
    | UrlPattern::SCHEME_FILESYSTEM
    | UrlPattern::SCHEME_WS
    | UrlPattern::SCHEME_WSS
    | UrlPattern::SCHEME_DATA
    | UrlPattern::SCHEME_UUID_IN_PACKAGE;

/// The IDNA mappings that the tests use: the full stops of the other scripts
/// map to `.`, a soft hyphen is removed, and ASCII is lower-cased. Any other
/// character that is not ASCII is not mapped.
struct TestIdna;

impl Idna for TestIdna {
    fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
        // U+0261 LATIN SMALL LETTER SCRIPT G, with the punycode that the C++
        // test expects for the whole name.
        if String::from_utf16(host).is_ok_and(|name| name == "\u{261}oogle.com") {
            return Some("xn--oogle-qmc.com".encode_utf16().collect());
        }
        let mut result = Vec::with_capacity(host.len());
        for &unit in host {
            match unit {
                // U+3002, U+FF0E and U+FF61 are full stops.
                0x3002 | 0xFF0E | 0xFF61 => result.push(u16::from(b'.')),
                // U+00AD is a soft hyphen, which is removed.
                0x00AD => {}
                // U+103F maps to the punycode "xn--gkd", as in the C++ comment.
                0x103F => result.extend("xn--gkd".encode_utf16()),
                0..=0x7F => result.push(u16::from((unit as u8).to_ascii_lowercase())),
                _ => return None,
            }
        }
        Some(result)
    }
}

/// The case folding that the tests use: `Ä`, `É`, `Ö` and `Ü` and the
/// combining acute accent are the only non-ASCII characters of the tests that
/// change. NFD splits the precomposed letters, and NFC composes them again.
struct TestCase;

/// The public suffix list that the tests use: the public suffixes and the
/// private one, `appspot.com`.
fn suffix_set() -> RuleList {
    RuleList::new(&["com", "net", "org", "co.uk"], &["appspot.com"])
}

/// The schemes that content and the extensions system register as standard
/// schemes in the C++ tests: `chrome` and `chrome-extension`. The registry is
/// process-wide, so an earlier test may have added them already.
fn setup() {
    let _ = url_4::scheme_registry::add_standard_scheme(CHROME_UI_SCHEME, SchemeType::WithHost);
    let _ = url_4::scheme_registry::add_standard_scheme(EXTENSION_SCHEME, SchemeType::WithHost);
}

/// `GURL(spec)`, with [`TestIdna`] for host names that are not ASCII.
fn gurl(spec: &str) -> GURL {
    gurl_bytes(spec.as_bytes())
}

/// `GURL(spec)` for a spec that may not be UTF-8.
fn gurl_bytes(spec: &[u8]) -> GURL {
    GURL::from_bytes(&Url::with_idna(&TestIdna), spec)
}

const PRECOMPOSED: [(char, char); 4] = [('É', 'E'), ('é', 'e'), ('ç', 'c'), ('ñ', 'n')];

impl CaseCanonicalizer for TestCase {
    fn normalize_nfd(&self, text: &str) -> String {
        let mut result = String::new();
        for c in text.chars() {
            match PRECOMPOSED
                .iter()
                .find(|(precomposed, _)| *precomposed == c)
            {
                Some((_, base)) => {
                    result.push(*base);
                    result.push('\u{0301}');
                }
                None => result.push(c),
            }
        }
        result
    }
    fn fold_case(&self, text: &str) -> String {
        text.chars().flat_map(char::to_lowercase).collect()
    }
    fn normalize_nfc(&self, text: &str) -> String {
        let mut result = String::new();
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if chars.peek() == Some(&'\u{0301}') {
                let composed = PRECOMPOSED
                    .iter()
                    .find(|(_, base)| *base == c)
                    .map(|(precomposed, _)| *precomposed);
                if let Some(composed) = composed {
                    chars.next();
                    result.push(composed);
                    continue;
                }
            }
            result.push(c);
        }
        result
    }
}

#[test]
fn parse_invalid() {
    setup();
    let invalid_patterns: [(&str, ParseResult); 25] = [
        ("http", ParseResult::MissingSchemeSeparator),
        ("http:", ParseResult::WrongSchemeSeparator),
        ("http:/", ParseResult::WrongSchemeSeparator),
        ("about://", ParseResult::WrongSchemeSeparator),
        ("http://", ParseResult::EmptyHost),
        ("http:///", ParseResult::EmptyHost),
        ("http://:1234/", ParseResult::EmptyHost),
        ("http://./", ParseResult::EmptyHost),
        ("http://../", ParseResult::EmptyHost),
        ("http://*./", ParseResult::EmptyHost),
        ("http://*../", ParseResult::EmptyHost),
        // Stripping multiple trailing dots exposes the numeric final label
        // ("example.2"), which is rejected as an invalid IPv4 host.
        ("http://example.2../", ParseResult::InvalidHost),
        // %2e is URL-encoded '.'.
        ("http://%2e/", ParseResult::EmptyHost),
        ("http://*.%2e/", ParseResult::EmptyHost),
        // U+3002 IDEOGRAPHIC FULL STOP, mapped to '.'.
        ("http://\u{3002}/", ParseResult::EmptyHost),
        ("http://*.\u{3002}/", ParseResult::EmptyHost),
        // U+FF0E FULLWIDTH FULL STOP, mapped to '.'.
        ("http://*.\u{FF0E}/", ParseResult::EmptyHost),
        // U+FF61 HALFWIDTH IDEOGRAPHIC FULL STOP, mapped to '.'.
        ("http://*.\u{FF61}/", ParseResult::EmptyHost),
        // U+00AD SOFT HYPHEN, stripped during host canonicalization.
        ("http://.\u{AD}/", ParseResult::EmptyHost),
        ("http://*foo/bar", ParseResult::InvalidHostWildcard),
        ("http://foo.*.bar/baz", ParseResult::InvalidHostWildcard),
        ("http://fo.*.ba:123/baz", ParseResult::InvalidHostWildcard),
        ("http:/bar", ParseResult::WrongSchemeSeparator),
        ("http://bar", ParseResult::EmptyPath),
        ("http://foo.*/bar", ParseResult::InvalidHostWildcard),
    ];
    for (pattern_text, expected) in invalid_patterns {
        let mut pattern = UrlPattern::new(UrlPattern::SCHEME_ALL);
        assert_eq!(
            expected,
            pattern.parse_with_idna(pattern_text, &TestIdna),
            "{pattern_text}"
        );
    }
    {
        // Cannot use a C string, because this contains a null byte.
        let mut pattern = UrlPattern::new(UrlPattern::SCHEME_ALL);
        assert_eq!(
            ParseResult::InvalidHost,
            pattern.parse_with_idna("http://\0www/", &TestIdna)
        );
    }
}

#[test]
fn ports() {
    setup();
    // (pattern, expected result, expected port)
    let test_patterns: [(&str, ParseResult, &str); 17] = [
        ("http://foo:1234/", ParseResult::Success, "1234"),
        ("http://foo:1234/bar", ParseResult::Success, "1234"),
        ("http://*.foo:1234/", ParseResult::Success, "1234"),
        ("http://*.foo:1234/bar", ParseResult::Success, "1234"),
        ("http://foo:/", ParseResult::InvalidPort, "*"),
        ("http://*:1234/", ParseResult::Success, "1234"),
        ("http://*:*/", ParseResult::Success, "*"),
        ("http://foo:*/", ParseResult::Success, "*"),
        ("http://*.foo:/", ParseResult::InvalidPort, "*"),
        ("http://foo:com/", ParseResult::InvalidPort, "*"),
        ("http://foo:123456/", ParseResult::InvalidPort, "*"),
        ("http://foo:80:80/monkey", ParseResult::InvalidPort, "*"),
        ("file://foo:1234/bar", ParseResult::Success, "*"),
        // GetWebUIURLString("foo:1234/bar").
        ("chrome://foo:1234/bar", ParseResult::InvalidPort, "*"),
        // Port-like strings in the path should not trigger a warning.
        ("http://*/:1234", ParseResult::Success, "*"),
        ("http://*.foo/bar:1234", ParseResult::Success, "*"),
        ("http://foo/bar:1234/path", ParseResult::Success, "*"),
    ];
    for (pattern_text, expected_result, expected_port) in test_patterns {
        let mut pattern = UrlPattern::new(UrlPattern::SCHEME_ALL);
        assert_eq!(
            expected_result,
            pattern.parse(pattern_text),
            "Got unexpected result for URL pattern: {pattern_text}"
        );
        assert_eq!(
            expected_port,
            pattern.port(),
            "Got unexpected port for URL pattern: {pattern_text}"
        );
    }
}

#[test]
fn ipv6_patterns() {
    setup();
    // (pattern, expected host, expected port)
    let success_patterns = [
        (
            "http://[2607:f8b0:4005:805::200e]/",
            "[2607:f8b0:4005:805::200e]",
            "*",
        ),
        (
            "http://[2607:f8b0:4005:805::200e]/*",
            "[2607:f8b0:4005:805::200e]",
            "*",
        ),
        (
            "http://[2607:f8b0:4005:805::200e]:8888/*",
            "[2607:f8b0:4005:805::200e]",
            "8888",
        ),
    ];
    for (pattern_text, expected_host, expected_port) in success_patterns {
        let mut pattern = UrlPattern::new(UrlPattern::SCHEME_HTTP);
        assert_eq!(
            ParseResult::Success,
            pattern.parse(pattern_text),
            "{pattern_text}"
        );
        assert_eq!(expected_host, pattern.host(), "{pattern_text}");
        assert_eq!(expected_port, pattern.port(), "{pattern_text}");
    }

    let failure_patterns = [
        // No port specified, but port separator.
        (
            "http://[2607:f8b0:4005:805::200e]:/*",
            ParseResult::InvalidPort,
        ),
        // No host.
        ("http://[]:8888/*", ParseResult::EmptyHost),
        // No closing bracket (`]`).
        (
            "http://[2607:f8b0:4005:805::200e/*",
            ParseResult::InvalidHost,
        ),
        // Two closing brackets (`]]`).
        (
            "http://[2607:f8b0:4005:805::200e]]/*",
            ParseResult::InvalidHost,
        ),
        // Two open brackets (`[[`).
        (
            "http://[[2607:f8b0:4005:805::200e]/*",
            ParseResult::InvalidHost,
        ),
        // Too few colons in the last chunk.
        (
            "http://[2607:f8b0:4005:805:200e]/*",
            ParseResult::InvalidHost,
        ),
        // Non-hex piece.
        (
            "http://[2607:f8b0:4005:805:200e:12:bogus]/*",
            ParseResult::InvalidHost,
        ),
        (
            "http://[[2607:f8b0:4005:805::200e]:abc/*",
            ParseResult::InvalidPort,
        ),
    ];
    for (pattern_text, expected_failure) in failure_patterns {
        let mut pattern = UrlPattern::new(UrlPattern::SCHEME_HTTP);
        assert_eq!(
            expected_failure,
            pattern.parse(pattern_text),
            "{pattern_text}"
        );
    }
}

// Verify percent encoding behavior.
#[test]
fn percent_encoded_ascii() {
    setup();
    {
        let mut pattern = UrlPattern::new(ALL_SCHEMES);
        assert_eq!(ParseResult::Success, pattern.parse("http://*/%40*"));
        assert_eq!("http", pattern.scheme());
        assert_eq!("", pattern.host());
        assert!(pattern.match_subdomains());
        assert!(!pattern.match_all_urls());
        assert_eq!("/%40*", pattern.path());
    }
    {
        let mut pattern = UrlPattern::new(ALL_SCHEMES);
        assert_eq!(ParseResult::Success, pattern.parse("http://*/@*"));
        assert_eq!("http", pattern.scheme());
        assert_eq!("", pattern.host());
        assert!(pattern.match_subdomains());
        assert!(!pattern.match_all_urls());
        assert_eq!("/@*", pattern.path());
    }
}

// Verify percent encoding behavior.
#[test]
fn percent_encoded_non_ascii() {
    setup();
    {
        let mut pattern = UrlPattern::new(ALL_SCHEMES);
        assert_eq!(
            ParseResult::Success,
            pattern.parse("http://*/%F0%9F%90%B1*")
        );
        assert_eq!("http", pattern.scheme());
        assert_eq!("", pattern.host());
        assert!(pattern.match_subdomains());
        assert!(!pattern.match_all_urls());
        assert_eq!("/%F0%9F%90%B1*", pattern.path());
    }
    {
        let mut pattern = UrlPattern::new(ALL_SCHEMES);
        assert_eq!(ParseResult::Success, pattern.parse("http://*/\u{1F431}*"));
        assert_eq!("http", pattern.scheme());
        assert_eq!("", pattern.host());
        assert!(pattern.match_subdomains());
        assert!(!pattern.match_all_urls());
        assert_eq!("/\u{1F431}*", pattern.path());
    }
}

// all pages for a given scheme
#[test]
fn match1() {
    setup();
    let mut pattern = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(ParseResult::Success, pattern.parse("http://*/*"));
    assert_eq!("http", pattern.scheme());
    assert_eq!("", pattern.host());
    assert!(pattern.match_subdomains());
    assert!(!pattern.match_all_urls());
    assert_eq!("/*", pattern.path());
    assert!(pattern.matches_url(&gurl("http://google.com")));
    assert!(pattern.matches_url(&gurl("http://yahoo.com")));
    assert!(pattern.matches_url(&gurl("http://google.com/foo")));
    assert!(!pattern.matches_url(&gurl("https://google.com")));
    assert!(pattern.matches_url(&gurl("http://74.125.127.100/search")));
}

#[test]
fn match2() {
    setup();
    let mut pattern = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(ParseResult::Success, pattern.parse("https://*/foo*"));
    assert_eq!("https", pattern.scheme());
    assert_eq!("", pattern.host());
    assert!(pattern.match_subdomains());
    assert!(!pattern.match_all_urls());
    assert_eq!("/foo*", pattern.path());
    assert!(pattern.matches_url(&gurl("https://www.google.com/foo")));
    assert!(pattern.matches_url(&gurl("https://www.google.com/foobar")));
    assert!(!pattern.matches_url(&gurl("http://www.google.com/foo")));
    assert!(!pattern.matches_url(&gurl("https://www.google.com/")));
    assert!(pattern.matches_url(&gurl("filesystem:https://www.google.com/foobar/")));
}

// subdomains
#[test]
fn match3() {
    setup();
    let mut pattern = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(
        ParseResult::Success,
        pattern.parse("http://*.google.com/foo*bar")
    );
    assert_eq!("http", pattern.scheme());
    assert_eq!("google.com", pattern.host());
    assert!(pattern.match_subdomains());
    assert!(!pattern.match_all_urls());
    assert_eq!("/foo*bar", pattern.path());
    assert!(pattern.matches_url(&gurl("http://google.com/foobar")));
    assert!(pattern.matches_url(&gurl("http://www.google.com/foobar")));
    assert!(pattern.matches_url(&gurl("http://www.google.com/foo?bar")));
    assert!(!pattern.matches_url(&gurl("http://wwwgoogle.com/foobar")));
    assert!(pattern.matches_url(&gurl("http://monkey.images.google.com/foooobar")));
    assert!(!pattern.matches_url(&gurl("http://yahoo.com/foobar")));
    assert!(pattern.matches_url(&gurl("filesystem:http://google.com/foo/bar")));
    assert!(!pattern.matches_url(&gurl("filesystem:http://google.com/temporary/foobar")));
}

// glob escaping
#[test]
fn match5() {
    setup();
    let mut pattern = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(ParseResult::Success, pattern.parse("file:///foo?bar\\*baz"));
    assert_eq!("file", pattern.scheme());
    assert_eq!("", pattern.host());
    assert!(!pattern.match_subdomains());
    assert!(!pattern.match_all_urls());
    assert_eq!("/foo?bar\\*baz", pattern.path());
    assert!(pattern.matches_url(&gurl("file:///foo?bar\\hellobaz")));
    assert!(!pattern.matches_url(&gurl("file:///fooXbar\\hellobaz")));
}

// ip addresses
#[test]
fn match6() {
    setup();
    let mut pattern = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(ParseResult::Success, pattern.parse("http://127.0.0.1/*"));
    assert_eq!("http", pattern.scheme());
    assert_eq!("127.0.0.1", pattern.host());
    assert!(!pattern.match_subdomains());
    assert!(!pattern.match_all_urls());
    assert_eq!("/*", pattern.path());
    assert!(pattern.matches_url(&gurl("http://127.0.0.1")));
}

// subdomain matching with ip addresses
#[test]
fn match7() {
    setup();
    let mut pattern = UrlPattern::new(ALL_SCHEMES);
    // allowed, but useless
    assert_eq!(ParseResult::Success, pattern.parse("http://*.0.0.1/*"));
    assert_eq!("http", pattern.scheme());
    // Canonicalization forces 0.0.1 to 0.0.0.1.
    assert_eq!("0.0.0.1", pattern.host());
    assert!(pattern.match_subdomains());
    assert!(!pattern.match_all_urls());
    assert_eq!("/*", pattern.path());
    // Subdomain matching is never done if the argument has an IP address host.
    assert!(!pattern.matches_url(&gurl("http://127.0.0.1")));
}

// unicode
#[test]
fn match8() {
    setup();
    let mut pattern = UrlPattern::new(ALL_SCHEMES);
    // The below is the ASCII encoding of the following URL:
    // http://*.\u{103f}/a\u{81}\u{103f}*
    assert_eq!(
        ParseResult::Success,
        pattern.parse("http://*.xn--gkd/a%C2%81%E1*")
    );
    assert_eq!("http", pattern.scheme());
    assert_eq!("xn--gkd", pattern.host());
    assert!(pattern.match_subdomains());
    assert!(!pattern.match_all_urls());
    assert_eq!("/a%C2%81%E1*", pattern.path());
    assert!(pattern.matches_url(&gurl("http://abc.\u{103f}/a\u{81}\u{103f}xyz")));
    assert!(pattern.matches_url(&gurl("http://\u{103f}/a\u{81}\u{103f}\u{103f}")));
}

// chrome://
#[test]
fn match9() {
    setup();
    let mut pattern = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(ParseResult::Success, pattern.parse("chrome://favicon/*"));
    assert_eq!("chrome", pattern.scheme());
    assert_eq!("favicon", pattern.host());
    assert!(!pattern.match_subdomains());
    assert!(!pattern.match_all_urls());
    assert_eq!("/*", pattern.path());
    assert!(pattern.matches_url(&gurl("chrome://favicon/http://google.com")));
    assert!(pattern.matches_url(&gurl("chrome://favicon/https://google.com")));
    assert!(!pattern.matches_url(&gurl("chrome://history")));
}

// *://
#[test]
fn match10() {
    setup();
    let mut pattern = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(ParseResult::Success, pattern.parse("*://*/*"));
    assert!(pattern.matches_scheme("http"));
    assert!(pattern.matches_scheme("https"));
    assert!(!pattern.matches_scheme("chrome"));
    assert!(!pattern.matches_scheme("file"));
    assert!(!pattern.matches_scheme("ftp"));
    assert!(pattern.match_subdomains());
    assert!(!pattern.match_all_urls());
    assert_eq!("/*", pattern.path());
    assert!(pattern.matches_url(&gurl("http://127.0.0.1")));
    assert!(!pattern.matches_url(&gurl("chrome://favicon/http://google.com")));
    assert!(!pattern.matches_url(&gurl("file:///foo/bar")));
    assert!(!pattern.matches_url(&gurl("file://localhost/foo/bar")));
}

// <all_urls>
#[test]
fn match11() {
    setup();
    let mut pattern = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(ParseResult::Success, pattern.parse("<all_urls>"));
    assert!(pattern.matches_scheme("chrome"));
    assert!(pattern.matches_scheme("http"));
    assert!(pattern.matches_scheme("https"));
    assert!(pattern.matches_scheme("file"));
    assert!(pattern.matches_scheme("filesystem"));
    assert!(pattern.matches_scheme("chrome-extension"));
    assert!(pattern.match_subdomains());
    assert!(pattern.match_all_urls());
    assert_eq!("/*", pattern.path());
    assert!(pattern.matches_url(&gurl("chrome://favicon/http://google.com")));
    assert!(pattern.matches_url(&gurl("http://127.0.0.1")));
    assert!(pattern.matches_url(&gurl("file:///foo/bar")));
    assert!(pattern.matches_url(&gurl("file://localhost/foo/bar")));
    // Make sure the properties are the same when creating an <all_urls> pattern
    // via SetMatchAllURLs and by parsing <all_urls>.
    let mut pattern2 = UrlPattern::new(ALL_SCHEMES);
    pattern2.set_match_all_urls(true);
    assert_eq!(pattern.valid_schemes(), pattern2.valid_schemes());
    assert_eq!(pattern.match_subdomains(), pattern2.match_subdomains());
    assert_eq!(pattern.path(), pattern2.path());
    assert_eq!(pattern.match_all_urls(), pattern2.match_all_urls());
    assert_eq!(pattern.scheme(), pattern2.scheme());
    assert_eq!(pattern.port(), pattern2.port());
    assert_eq!(pattern.get_as_string(), pattern2.get_as_string());
}

// SCHEME_ALL matches all schemes.
#[test]
fn match12() {
    setup();
    let mut pattern = UrlPattern::new(UrlPattern::SCHEME_ALL);
    assert_eq!(ParseResult::Success, pattern.parse("<all_urls>"));
    assert!(pattern.matches_scheme("chrome"));
    assert!(pattern.matches_scheme("http"));
    assert!(pattern.matches_scheme("https"));
    assert!(pattern.matches_scheme("file"));
    assert!(pattern.matches_scheme("filesystem"));
    assert!(pattern.matches_scheme("javascript"));
    assert!(pattern.matches_scheme("data"));
    assert!(pattern.matches_scheme("about"));
    assert!(pattern.matches_scheme("chrome-extension"));
    assert!(pattern.match_subdomains());
    assert!(pattern.match_all_urls());
    assert_eq!("/*", pattern.path());
    assert!(pattern.matches_url(&gurl("chrome://favicon/http://google.com")));
    assert!(pattern.matches_url(&gurl("http://127.0.0.1")));
    assert!(pattern.matches_url(&gurl("file:///foo/bar")));
    assert!(pattern.matches_url(&gurl("file://localhost/foo/bar")));
    assert!(pattern.matches_url(&gurl("chrome://newtab")));
    assert!(pattern.matches_url(&gurl("about:blank")));
    assert!(pattern.matches_url(&gurl("about:version")));
    assert!(pattern.matches_url(&gurl("data:text/html;charset=utf-8,<html>asdf</html>")));
}

#[test]
fn doesnt_match_invalid() {
    setup();
    let mut pattern = UrlPattern::new(ALL_SCHEMES);
    // Even the all_urls pattern shouldn't match an invalid URL.
    assert_eq!(ParseResult::Success, pattern.parse(ALL_URLS_PATTERN));
    assert!(!pattern.matches_url(&gurl("http:")));
}

#[test]
fn wildcard_matches_pathless_url() {
    setup();
    let mut pattern = UrlPattern::new(UrlPattern::SCHEME_ALL);
    // The all_urls pattern should match a valid URL with no path.
    assert_eq!(ParseResult::Success, pattern.parse(ALL_URLS_PATTERN));
    assert!(pattern.matches_url(&gurl("javascript:")));
}

#[test]
fn nonwildcard_doesnt_match_pathless_url() {
    setup();
    let mut pattern = UrlPattern::new(UrlPattern::SCHEME_ALL);
    // Any pattern other than the all_urls pattern should not match a valid URL
    // with no path, because any such pattern must contain a nonempty path.
    assert_eq!(ParseResult::Success, pattern.parse("*://*/*"));
    assert!(!pattern.matches_url(&gurl("javascript:")));
}

// SCHEME_ALL and specific schemes.
#[test]
fn match13() {
    setup();
    let test_cases = [
        ("about:*", "about:blank"),
        ("about:blank", "about:blank"),
        ("about:*", "about:version"),
        ("chrome-extension://*/*", "chrome-extension://FTW"),
        ("data:*", "data:monkey"),
        ("javascript:*", "javascript:atemyhomework"),
    ];
    for (pattern_text, matches) in test_cases {
        let mut pattern = UrlPattern::new(UrlPattern::SCHEME_ALL);
        assert_eq!(
            ParseResult::Success,
            pattern.parse(pattern_text),
            " while parsing {pattern_text}"
        );
        assert!(
            pattern.matches_url(&gurl(matches)),
            " while matching {matches}"
        );
    }
    // Negative test.
    let mut pattern = UrlPattern::new(UrlPattern::SCHEME_ALL);
    assert_eq!(ParseResult::Success, pattern.parse("data:*"));
    assert!(!pattern.matches_url(&gurl("about:blank")));
}

// file scheme with empty hostname
#[test]
fn match14() {
    setup();
    let mut pattern = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(ParseResult::Success, pattern.parse("file:///foo*"));
    assert_eq!("file", pattern.scheme());
    assert_eq!("", pattern.host());
    assert!(!pattern.match_subdomains());
    assert!(!pattern.match_all_urls());
    assert_eq!("/foo*", pattern.path());
    assert!(!pattern.matches_url(&gurl("file://foo")));
    assert!(!pattern.matches_url(&gurl("file://foobar")));
    assert!(pattern.matches_url(&gurl("file:///foo")));
    assert!(pattern.matches_url(&gurl("file:///foobar")));
    assert!(pattern.matches_url(&gurl("file://localhost/foo")));
}

// file scheme without hostname part
#[test]
fn match15() {
    setup();
    let mut pattern = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(ParseResult::Success, pattern.parse("file://foo*"));
    assert_eq!("file", pattern.scheme());
    assert_eq!("", pattern.host());
    assert!(!pattern.match_subdomains());
    assert!(!pattern.match_all_urls());
    assert_eq!("/foo*", pattern.path());
    assert!(!pattern.matches_url(&gurl("file://foo")));
    assert!(!pattern.matches_url(&gurl("file://foobar")));
    assert!(pattern.matches_url(&gurl("file:///foo")));
    assert!(pattern.matches_url(&gurl("file:///foobar")));
    assert!(pattern.matches_url(&gurl("file://localhost/foo")));
}

// file scheme with hostname
#[test]
fn match16() {
    setup();
    let mut pattern = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(ParseResult::Success, pattern.parse("file://localhost/foo*"));
    assert_eq!("file", pattern.scheme());
    // Since hostname is ignored for file://.
    assert_eq!("", pattern.host());
    assert!(!pattern.match_subdomains());
    assert!(!pattern.match_all_urls());
    assert_eq!("/foo*", pattern.path());
    assert!(!pattern.matches_url(&gurl("file://foo")));
    assert!(!pattern.matches_url(&gurl("file://foobar")));
    assert!(pattern.matches_url(&gurl("file:///foo")));
    assert!(pattern.matches_url(&gurl("file:///foobar")));
    assert!(pattern.matches_url(&gurl("file://localhost/foo")));
}

// Specific port
#[test]
fn match17() {
    setup();
    let mut pattern = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(
        ParseResult::Success,
        pattern.parse("http://www.example.com:80/foo")
    );
    assert_eq!("http", pattern.scheme());
    assert_eq!("www.example.com", pattern.host());
    assert!(!pattern.match_subdomains());
    assert!(!pattern.match_all_urls());
    assert_eq!("/foo", pattern.path());
    assert_eq!("80", pattern.port());
    assert!(pattern.matches_url(&gurl("http://www.example.com:80/foo")));
    assert!(pattern.matches_url(&gurl("http://www.example.com/foo")));
    assert!(!pattern.matches_url(&gurl("http://www.example.com:8080/foo")));
    assert!(!pattern.matches_url(&gurl("filesystem:http://www.example.com:8080/foo/")));
    assert!(!pattern.matches_url(&gurl("filesystem:http://www.example.com/f/foo")));
}

// Explicit port wildcard
#[test]
fn match18() {
    setup();
    let mut pattern = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(
        ParseResult::Success,
        pattern.parse("http://www.example.com:*/foo")
    );
    assert_eq!("http", pattern.scheme());
    assert_eq!("www.example.com", pattern.host());
    assert!(!pattern.match_subdomains());
    assert!(!pattern.match_all_urls());
    assert_eq!("/foo", pattern.path());
    assert_eq!("*", pattern.port());
    assert!(pattern.matches_url(&gurl("http://www.example.com:80/foo")));
    assert!(pattern.matches_url(&gurl("http://www.example.com/foo")));
    assert!(pattern.matches_url(&gurl("http://www.example.com:8080/foo")));
    assert!(!pattern.matches_url(&gurl("filesystem:http://www.example.com:8080/foo/")));
}

// chrome-extension://
#[test]
fn match19() {
    setup();
    let mut pattern = UrlPattern::new(UrlPattern::SCHEME_EXTENSION);
    assert_eq!(
        ParseResult::Success,
        pattern.parse("chrome-extension://ftw/*")
    );
    assert_eq!(EXTENSION_SCHEME, pattern.scheme());
    assert_eq!("ftw", pattern.host());
    assert!(!pattern.match_subdomains());
    assert!(!pattern.match_all_urls());
    assert_eq!("/*", pattern.path());
    assert!(pattern.matches_url(&gurl("chrome-extension://ftw")));
    assert!(pattern.matches_url(&gurl("chrome-extension://ftw/http://google.com")));
    assert!(pattern.matches_url(&gurl("chrome-extension://ftw/https://google.com")));
    assert!(!pattern.matches_url(&gurl("chrome-extension://foobar")));
    assert!(pattern.matches_url(&gurl("filesystem:chrome-extension://ftw/t/file.txt")));
}

#[test]
fn get_as_string() {
    setup();
    let test_cases = [
        "http://www/",
        "http://*/*",
        "chrome://*/*",
        "chrome://newtab/",
        "about:*",
        "about:blank",
        "chrome-extension://*/*",
        "chrome-extension://ftw/",
        "data:*",
        "data:monkey",
        "javascript:*",
        "javascript:atemyhomework",
        "http://www.example.com:8080/foo",
    ];
    for pattern_text in test_cases {
        let mut pattern = UrlPattern::new(UrlPattern::SCHEME_ALL);
        assert_eq!(
            ParseResult::Success,
            pattern.parse(pattern_text),
            "Error parsing {pattern_text}"
        );
        assert_eq!(pattern_text, pattern.get_as_string());
    }
}

/// `Overlaps(pattern1, pattern2)`: asserts that each pattern overlaps the other.
fn assert_overlaps(pattern1: &UrlPattern, pattern2: &UrlPattern) {
    assert!(
        pattern1.overlaps_with(pattern2),
        "{} does not overlap {}",
        pattern1.get_as_string(),
        pattern2.get_as_string()
    );
    assert!(
        pattern2.overlaps_with(pattern1),
        "{} does not overlap {}",
        pattern2.get_as_string(),
        pattern1.get_as_string()
    );
}

#[test]
fn overlaps() {
    setup();
    let pattern1 = UrlPattern::with_pattern(ALL_SCHEMES, "http://www.google.com/foo/*");
    let pattern2 = UrlPattern::with_pattern(ALL_SCHEMES, "https://www.google.com/foo/*");
    let pattern3 = UrlPattern::with_pattern(ALL_SCHEMES, "http://*.google.com/foo/*");
    let pattern4 = UrlPattern::with_pattern(ALL_SCHEMES, "http://*.yahooo.com/foo/*");
    let pattern5 = UrlPattern::with_pattern(ALL_SCHEMES, "http://www.yahooo.com/bar/*");
    let pattern6 = UrlPattern::with_pattern(ALL_SCHEMES, "http://www.yahooo.com/bar/baz/*");
    let pattern7 = UrlPattern::with_pattern(ALL_SCHEMES, "file:///*");
    let pattern8 = UrlPattern::with_pattern(ALL_SCHEMES, "*://*/*");
    let pattern9 = UrlPattern::with_pattern(UrlPattern::SCHEME_HTTPS, "*://*/*");
    let pattern10 = UrlPattern::with_pattern(ALL_SCHEMES, "<all_urls>");
    assert_overlaps(&pattern1, &pattern1);
    assert!(!pattern1.overlaps_with(&pattern2));
    assert_overlaps(&pattern1, &pattern3);
    assert!(!pattern1.overlaps_with(&pattern4));
    assert!(!pattern3.overlaps_with(&pattern4));
    assert!(!pattern4.overlaps_with(&pattern5));
    assert_overlaps(&pattern5, &pattern6);
    // Test that scheme restrictions work.
    assert_overlaps(&pattern1, &pattern8);
    assert!(!pattern1.overlaps_with(&pattern9));
    assert_overlaps(&pattern1, &pattern10);
    // Test that '<all_urls>' includes file URLs, while scheme '*' does not.
    assert!(!pattern7.overlaps_with(&pattern8));
    assert_overlaps(&pattern7, &pattern10);
    // Test that wildcard schemes are handled correctly, especially when compared
    // to each-other.
    let pattern11 = UrlPattern::with_pattern(ALL_SCHEMES, "http://example.com/*");
    let pattern12 = UrlPattern::with_pattern(ALL_SCHEMES, "*://example.com/*");
    let pattern13 = UrlPattern::with_pattern(ALL_SCHEMES, "*://example.com/foo/*");
    let pattern14 = UrlPattern::with_pattern(ALL_SCHEMES, "*://google.com/*");
    assert_overlaps(&pattern8, &pattern12);
    assert_overlaps(&pattern9, &pattern12);
    assert_overlaps(&pattern10, &pattern12);
    assert_overlaps(&pattern11, &pattern12);
    assert_overlaps(&pattern12, &pattern13);
    assert_overlaps(&pattern11, &pattern13);
    assert!(!pattern14.overlaps_with(&pattern12));
    assert!(!pattern14.overlaps_with(&pattern13));
}

#[test]
fn convert_to_explicit_schemes() {
    setup();
    let all_urls =
        UrlPattern::with_pattern(ALL_SCHEMES, "<all_urls>").convert_to_explicit_schemes();
    let all_schemes =
        UrlPattern::with_pattern(ALL_SCHEMES, "*://google.com/foo").convert_to_explicit_schemes();
    let monkey = UrlPattern::with_pattern(
        UrlPattern::SCHEME_HTTP | UrlPattern::SCHEME_HTTPS | UrlPattern::SCHEME_FTP,
        "http://google.com/monkey",
    )
    .convert_to_explicit_schemes();
    assert_eq!(11, all_urls.len());
    assert_eq!(2, all_schemes.len());
    assert_eq!(1, monkey.len());
    assert_eq!("http://*/*", all_urls[0].get_as_string());
    assert_eq!("https://*/*", all_urls[1].get_as_string());
    assert_eq!("file:///*", all_urls[2].get_as_string());
    assert_eq!("ftp://*/*", all_urls[3].get_as_string());
    assert_eq!("chrome://*/*", all_urls[4].get_as_string());
    assert_eq!("chrome-extension://*/*", all_urls[5].get_as_string());
    assert_eq!("filesystem://*/*", all_urls[6].get_as_string());
    assert_eq!("ws://*/*", all_urls[7].get_as_string());
    assert_eq!("wss://*/*", all_urls[8].get_as_string());
    assert_eq!("data:/*", all_urls[9].get_as_string());
    assert_eq!("uuid-in-package:/*", all_urls[10].get_as_string());
    assert_eq!("http://google.com/foo", all_schemes[0].get_as_string());
    assert_eq!("https://google.com/foo", all_schemes[1].get_as_string());
    assert_eq!("http://google.com/monkey", monkey[0].get_as_string());
}

#[test]
fn ignore_ports() {
    setup();
    let pattern_str = "http://www.example.com:8080/foo";
    let url = gurl("http://www.example.com:1234/foo");
    let mut pattern = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(ParseResult::Success, pattern.parse(pattern_str));
    assert_eq!(pattern_str, pattern.get_as_string());
    assert!(!pattern.matches_url(&url));
}

#[test]
fn ignore_missing_backslashes() {
    setup();
    let pattern_str1 = "http://www.example.com/example";
    let pattern_str2 = "http://www.example.com/example/*";
    let url1 = gurl("http://www.example.com/example");
    let url2 = gurl("http://www.example.com/example/");
    let mut pattern1 = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(ParseResult::Success, pattern1.parse(pattern_str1));
    let mut pattern2 = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(ParseResult::Success, pattern2.parse(pattern_str2));
    // Same patterns should match same urls.
    assert!(pattern1.matches_url(&url1));
    assert!(pattern2.matches_url(&url2));
    // The not terminated path should match the terminated pattern.
    assert!(pattern2.matches_url(&url1));
    // The terminated path however should not match the unterminated pattern.
    assert!(!pattern1.matches_url(&url2));
}

#[test]
fn equals() {
    setup();
    let test_cases = [
        // schemes
        (
            "http://en.google.com/blah/*/foo",
            "https://en.google.com/blah/*/foo",
            false,
        ),
        (
            "https://en.google.com/blah/*/foo",
            "https://en.google.com/blah/*/foo",
            true,
        ),
        (
            "https://en.google.com/blah/*/foo",
            "ftp://en.google.com/blah/*/foo",
            false,
        ),
        // subdomains
        (
            "https://en.google.com/blah/*/foo",
            "https://fr.google.com/blah/*/foo",
            false,
        ),
        (
            "https://www.google.com/blah/*/foo",
            "https://*.google.com/blah/*/foo",
            false,
        ),
        (
            "https://*.google.com/blah/*/foo",
            "https://*.google.com/blah/*/foo",
            true,
        ),
        // domains
        (
            "http://en.example.com/blah/*/foo",
            "http://en.google.com/blah/*/foo",
            false,
        ),
        // ports
        (
            "http://en.google.com:8000/blah/*/foo",
            "http://en.google.com/blah/*/foo",
            false,
        ),
        (
            "http://fr.google.com:8000/blah/*/foo",
            "http://fr.google.com:8000/blah/*/foo",
            true,
        ),
        (
            "http://en.google.com:8000/blah/*/foo",
            "http://en.google.com:8080/blah/*/foo",
            false,
        ),
        // paths
        (
            "http://en.google.com/blah/*/foo",
            "http://en.google.com/blah/*",
            false,
        ),
        ("http://en.google.com/*", "http://en.google.com/", false),
        ("http://en.google.com/*", "http://en.google.com/*", true),
        // all_urls
        ("<all_urls>", "<all_urls>", true),
        ("<all_urls>", "http://*/*", false),
    ];
    for (pattern1_text, pattern2_text, expected_equal) in test_cases {
        let mut pattern1 = UrlPattern::new(UrlPattern::SCHEME_ALL);
        let mut pattern2 = UrlPattern::new(UrlPattern::SCHEME_ALL);
        let _ = pattern1.parse(pattern1_text);
        let _ = pattern2.parse(pattern2_text);
        assert_eq!(
            expected_equal,
            pattern1 == pattern2,
            "{pattern1_text} {pattern2_text}"
        );
    }
}

#[test]
fn can_reuse_pattern_with_parse() {
    setup();
    let mut pattern1 = UrlPattern::new(UrlPattern::SCHEME_ALL);
    assert_eq!(ParseResult::Success, pattern1.parse("http://aa.com/*"));
    assert_eq!(ParseResult::Success, pattern1.parse("http://bb.com/*"));
    assert!(pattern1.matches_url(&gurl("http://bb.com/path")));
    assert!(!pattern1.matches_url(&gurl("http://aa.com/path")));

    let mut pattern2 = UrlPattern::with_pattern(UrlPattern::SCHEME_ALL, ALL_URLS_PATTERN);
    assert_eq!(ParseResult::Success, pattern2.parse("http://aa.com/*"));
    assert!(!pattern2.matches_url(&gurl("http://bb.com/path")));
    assert!(pattern2.matches_url(&gurl("http://aa.com/path")));
    assert!(!pattern2.matches_url(&gurl("http://sub.aa.com/path")));

    let mut pattern3 = UrlPattern::with_pattern(UrlPattern::SCHEME_ALL, "http://aa.com/*");
    assert_eq!(ParseResult::Success, pattern3.parse("http://aa.com:88/*"));
    assert!(!pattern3.matches_url(&gurl("http://aa.com/path")));
    assert!(pattern3.matches_url(&gurl("http://aa.com:88/path")));
}

/// `NeitherContains(a, b)`: neither pattern encompasses the other.
fn assert_neither_contains(a: &UrlPattern, b: &UrlPattern) {
    assert!(
        !a.contains(b),
        "{} encompasses {}",
        a.get_as_string(),
        b.get_as_string()
    );
    assert!(
        !b.contains(a),
        "{} encompasses {}",
        b.get_as_string(),
        a.get_as_string()
    );
}

/// `StrictlyContains(a, b)`: `a` encompasses `b`, but not the other way around.
fn assert_strictly_contains(a: &UrlPattern, b: &UrlPattern) {
    assert!(
        a.contains(b),
        "{} does not encompass {}",
        a.get_as_string(),
        b.get_as_string()
    );
    assert!(
        !b.contains(a),
        "{} encompasses {}",
        b.get_as_string(),
        a.get_as_string()
    );
}

#[test]
fn subset() {
    setup();
    let pattern1 = UrlPattern::with_pattern(ALL_SCHEMES, "http://www.google.com/foo/*");
    let pattern2 = UrlPattern::with_pattern(ALL_SCHEMES, "https://www.google.com/foo/*");
    let pattern3 = UrlPattern::with_pattern(ALL_SCHEMES, "http://*.google.com/foo/*");
    let pattern4 = UrlPattern::with_pattern(ALL_SCHEMES, "http://*.yahooo.com/foo/*");
    let pattern5 = UrlPattern::with_pattern(ALL_SCHEMES, "http://www.yahooo.com/bar/*");
    let pattern6 = UrlPattern::with_pattern(ALL_SCHEMES, "http://www.yahooo.com/bar/baz/*");
    let pattern7 = UrlPattern::with_pattern(ALL_SCHEMES, "file:///*");
    let pattern8 = UrlPattern::with_pattern(ALL_SCHEMES, "*://*/*");
    let pattern9 = UrlPattern::with_pattern(UrlPattern::SCHEME_HTTPS, "*://*/*");
    let pattern10 = UrlPattern::with_pattern(ALL_SCHEMES, "<all_urls>");
    let pattern11 = UrlPattern::with_pattern(ALL_SCHEMES, "http://example.com/*");
    let pattern12 = UrlPattern::with_pattern(ALL_SCHEMES, "*://example.com/*");
    let pattern13 = UrlPattern::with_pattern(ALL_SCHEMES, "*://example.com/foo/*");
    let pattern14 = UrlPattern::with_pattern(ALL_SCHEMES, "http://yahoo.com/*");
    let pattern15 = UrlPattern::with_pattern(ALL_SCHEMES, "http://*.yahoo.com/*");

    // All patterns should encompass themselves.
    for pattern in [
        &pattern1, &pattern2, &pattern3, &pattern4, &pattern5, &pattern6, &pattern7, &pattern8,
        &pattern9, &pattern10, &pattern11, &pattern12, &pattern13,
    ] {
        assert!(pattern.contains(pattern), "{}", pattern.get_as_string());
    }

    // pattern1's relationship to the other patterns.
    assert_neither_contains(&pattern1, &pattern2);
    assert_strictly_contains(&pattern3, &pattern1);
    assert_neither_contains(&pattern1, &pattern4);
    assert_neither_contains(&pattern1, &pattern5);
    assert_neither_contains(&pattern1, &pattern6);
    assert_neither_contains(&pattern1, &pattern7);
    assert_strictly_contains(&pattern8, &pattern1);
    assert_neither_contains(&pattern1, &pattern9);
    assert_strictly_contains(&pattern10, &pattern1);
    assert_neither_contains(&pattern1, &pattern11);
    assert_neither_contains(&pattern1, &pattern12);
    assert_neither_contains(&pattern1, &pattern13);

    // pattern2's relationship to the other patterns.
    assert_neither_contains(&pattern2, &pattern3);
    assert_neither_contains(&pattern2, &pattern4);
    assert_neither_contains(&pattern2, &pattern5);
    assert_neither_contains(&pattern2, &pattern6);
    assert_neither_contains(&pattern2, &pattern7);
    assert_strictly_contains(&pattern8, &pattern2);
    assert_strictly_contains(&pattern9, &pattern2);
    assert_strictly_contains(&pattern10, &pattern2);
    assert_neither_contains(&pattern2, &pattern11);
    assert_neither_contains(&pattern2, &pattern12);
    assert_neither_contains(&pattern2, &pattern13);

    // Specifically test file:// URLs.
    assert_neither_contains(&pattern7, &pattern8);
    assert_neither_contains(&pattern7, &pattern9);
    assert_strictly_contains(&pattern10, &pattern7);

    // <all_urls> encompasses everything.
    for other in [
        &pattern1, &pattern2, &pattern3, &pattern4, &pattern5, &pattern6, &pattern7, &pattern8,
        &pattern9, &pattern11, &pattern12, &pattern13,
    ] {
        assert_strictly_contains(&pattern10, other);
    }

    // More...
    assert_strictly_contains(&pattern12, &pattern11);
    assert_neither_contains(&pattern11, &pattern13);
    assert_strictly_contains(&pattern12, &pattern13);
    assert_strictly_contains(&pattern15, &pattern14);
}

#[test]
fn matches_single_origin() {
    setup();
    let graph = suffix_set();
    let single_origin = |pattern: &str, schemes: i32| {
        UrlPattern::with_pattern(schemes, pattern).matches_single_origin(&graph)
    };
    assert!(!single_origin("http://*/", UrlPattern::SCHEME_ALL));
    assert!(!single_origin(
        "https://*.google.com/*",
        UrlPattern::SCHEME_ALL
    ));
    assert!(single_origin("http://google.com/", UrlPattern::SCHEME_ALL));
    assert!(single_origin("http://google.com/*", UrlPattern::SCHEME_ALL));
    assert!(single_origin(
        "http://www.google.com/",
        UrlPattern::SCHEME_ALL
    ));
    assert!(!single_origin(
        "*://www.google.com/",
        UrlPattern::SCHEME_ALL
    ));
    assert!(!single_origin("http://*.com/", UrlPattern::SCHEME_ALL));
    assert!(!single_origin(
        "http://*.google.com/foo/bar",
        UrlPattern::SCHEME_ALL
    ));
    assert!(single_origin(
        "http://www.google.com/foo/bar",
        UrlPattern::SCHEME_ALL
    ));
    assert!(!single_origin(
        "*://*.google.com/foo/bar",
        UrlPattern::SCHEME_HTTPS
    ));
    assert!(single_origin(
        "https://www.google.com/",
        UrlPattern::SCHEME_HTTPS
    ));
    assert!(!single_origin(
        "http://*.google.com/foo/bar",
        UrlPattern::SCHEME_HTTP
    ));
    assert!(single_origin(
        "http://www.google.com/foo/bar",
        UrlPattern::SCHEME_HTTP
    ));
}

#[test]
fn trailing_dot_domain() {
    setup();
    let normal_domain = gurl("http://example.com/");
    let trailing_dot_domain = gurl("http://example.com./");
    let multiple_trailing_dots_domain = gurl("http://example.com../");

    // Both patterns should match trailing dot and non trailing dot domains.
    let pattern = UrlPattern::with_pattern(UrlPattern::SCHEME_HTTP, "*://example.com/*");
    assert!(pattern.matches_url(&normal_domain));
    assert!(pattern.matches_url(&trailing_dot_domain));
    assert!(pattern.matches_url(&multiple_trailing_dots_domain));

    let trailing_pattern = UrlPattern::with_pattern(UrlPattern::SCHEME_HTTP, "*://example.com./*");
    assert_eq!("example.com", trailing_pattern.host());
    assert_eq!("*://example.com/*", trailing_pattern.get_as_string());
    assert!(trailing_pattern.matches_url(&normal_domain));
    assert!(trailing_pattern.matches_url(&trailing_dot_domain));
    assert!(trailing_pattern.matches_url(&multiple_trailing_dots_domain));

    let multiple_trailing_pattern =
        UrlPattern::with_pattern(UrlPattern::SCHEME_HTTP, "*://example.com../*");
    assert_eq!("example.com", multiple_trailing_pattern.host());
    assert_eq!(
        "*://example.com/*",
        multiple_trailing_pattern.get_as_string()
    );
    assert!(multiple_trailing_pattern.matches_url(&normal_domain));
    assert!(multiple_trailing_pattern.matches_url(&trailing_dot_domain));
    assert!(multiple_trailing_pattern.matches_url(&multiple_trailing_dots_domain));

    let mut set_host_dot_pattern = UrlPattern::new(UrlPattern::SCHEME_HTTP);
    assert!(set_host_dot_pattern.set_scheme("http"));
    set_host_dot_pattern.set_host(".");
    set_host_dot_pattern.set_match_subdomains(true);
    set_host_dot_pattern.set_path("/*");
    assert!(!set_host_dot_pattern.matches_url(&normal_domain));
    assert!(!set_host_dot_pattern.matches_effective_tld(
        &suffix_set(),
        PrivateRegistryFilter::ExcludePrivateRegistries,
        UnknownRegistryFilter::ExcludeUnknownRegistries,
    ));
}

#[test]
fn matches_effective_tld() {
    setup();
    let graph = suffix_set();
    // (pattern, public, public or private, public or unknown)
    let tests = [
        ("*://*/*", true, true, true),
        ("*://*:*/*", true, true, true),
        ("<all_urls>", true, true, true),
        ("http://*/*", true, true, true),
        ("https://*/*", true, true, true),
        ("*://*/maps", true, true, true),
        ("https://*.com/*", true, true, true),
        ("https://*.com./*", true, true, true),
        ("https://*.com../*", true, true, true),
        ("*://*.com\u{3002}/*", true, true, true),
        ("*://*.co.uk/*", true, true, true),
        ("*://*.com/maps", true, true, true),
        ("http://*.com:80/*", true, true, true),
        ("*://*.appspot.com/*", false, true, false),
        ("*://*.notatld/*", false, false, true),
        ("*://*.example.com/*", false, false, false),
    ];
    for (
        pattern_text,
        matches_public_tld,
        matches_public_or_private_tld,
        matches_public_or_unknown_tld,
    ) in tests
    {
        let mut pattern = UrlPattern::new(UrlPattern::SCHEME_ALL);
        assert_eq!(
            ParseResult::Success,
            pattern.parse_with_idna(pattern_text, &TestIdna),
            "{pattern_text}"
        );
        let matches = |private, unknown| {
            pattern.matches_effective_tld_with_idna(&TestIdna, &graph, private, unknown)
        };
        use PrivateRegistryFilter::{ExcludePrivateRegistries, IncludePrivateRegistries};
        use UnknownRegistryFilter::{ExcludeUnknownRegistries, IncludeUnknownRegistries};
        assert_eq!(
            matches_public_tld,
            matches(ExcludePrivateRegistries, ExcludeUnknownRegistries),
            "{pattern_text}"
        );
        assert_eq!(
            matches_public_or_private_tld,
            matches(IncludePrivateRegistries, ExcludeUnknownRegistries),
            "{pattern_text}"
        );
        assert_eq!(
            matches_public_or_unknown_tld,
            matches(ExcludePrivateRegistries, IncludeUnknownRegistries),
            "{pattern_text}"
        );
        assert_eq!(
            matches_public_or_unknown_tld || matches_public_or_private_tld,
            matches(IncludePrivateRegistries, IncludeUnknownRegistries),
            "{pattern_text}"
        );
    }
}

#[test]
fn uncanonicalized_url() {
    setup();
    {
        let pattern = UrlPattern::with_pattern(UrlPattern::SCHEME_ALL, "*://*.gOoGle.com/*");
        assert!(pattern.matches_url(&gurl("https://google.com")));
        assert!(pattern.matches_url(&gurl("https://maps.google.com")));
        assert!(!pattern.matches_url(&gurl("https://example.com")));
        assert_eq!("*://*.google.com/*", pattern.get_as_string());
    }
    {
        let mut pattern = UrlPattern::new(UrlPattern::SCHEME_ALL);
        assert_eq!(
            ParseResult::Success,
            pattern.parse_with_idna("https://*.\u{261}oogle.com/*", &TestIdna)
        );
        let canonicalized_host = "xn--oogle-qmc.com";
        assert_eq!(canonicalized_host, pattern.host());
        assert_eq!(
            format!("https://*.{canonicalized_host}/*"),
            pattern.get_as_string()
        );
        assert!(!pattern.matches_url(&gurl("https://google.com")));
        assert!(pattern.matches_url(&gurl(&format!("https://{canonicalized_host}/"))));
        assert!(pattern.matches_host_with_idna("\u{261}oogle.com", &TestIdna));
    }
    {
        let mut pattern = UrlPattern::new(UrlPattern::SCHEME_ALL);
        assert_eq!(
            ParseResult::InvalidHost,
            pattern.parse_with_idna("https://\u{FDD0}zyx.com/*", &TestIdna)
        );
    }
}

#[test]
fn case_insensitive_match() {
    setup();
    let mut pattern = UrlPattern::new(UrlPattern::SCHEME_EXTENSION);
    assert_eq!(
        ParseResult::Success,
        pattern.parse("chrome-extension://*/path.html")
    );
    let lowercase_url = gurl("chrome-extension://abcdefghijklmnoabcdefghijklmno/path.html");
    let uppercase_url = gurl("chrome-extension://abcdefghijklmnoabcdefghijklmno/Path.html");

    // By default (case_sensitive = true), matching is case-sensitive.
    assert!(pattern.matches_url(&lowercase_url));
    assert!(!pattern.matches_url(&uppercase_url));
    assert!(pattern.matches_path("/path.html"));
    assert!(!pattern.matches_path("/Path.html"));

    // When case_sensitive = false, path matching is case-insensitive.
    assert!(pattern.matches_url_with_case(&lowercase_url, false, &TestCase));
    assert!(pattern.matches_url_with_case(&uppercase_url, false, &TestCase));
    assert!(pattern.matches_path_with_case("/path.html", false, &TestCase));
    assert!(pattern.matches_path_with_case("/Path.html", false, &TestCase));

    // Test Unicode / non-ASCII UTF-8 case folding.
    let mut utf_pattern = UrlPattern::new(UrlPattern::SCHEME_EXTENSION);
    assert_eq!(
        ParseResult::Success,
        utf_pattern.parse("chrome-extension://*/caf\u{e9}.html")
    );
    assert!(utf_pattern.matches_path("/caf\u{e9}.html"));
    assert!(!utf_pattern.matches_path("/CAF\u{c9}.html"));
    assert!(utf_pattern.matches_path("/caf%C3%A9.html"));
    assert!(!utf_pattern.matches_path("/CAF%C3%89.html"));
    assert!(utf_pattern.matches_path_with_case("/caf\u{e9}.html", false, &TestCase));
    assert!(utf_pattern.matches_path_with_case("/CAF\u{c9}.html", false, &TestCase));
    assert!(utf_pattern.matches_path_with_case("/Caf\u{e9}.html", false, &TestCase));
    assert!(utf_pattern.matches_path_with_case("/caf%C3%A9.html", false, &TestCase));
    assert!(utf_pattern.matches_path_with_case("/CAF%C3%89.html", false, &TestCase));

    // Unicode canonical normalization (NFC vs NFD) should match when
    // case_sensitive = false, and remain distinct when case_sensitive = true.
    // NFD "cafe\u{301}.html" ('e' + U+0301) vs NFC "caf\u{e9}.html" (U+00E9).
    assert!(!utf_pattern.matches_path("/cafe\u{301}.html"));
    assert!(!utf_pattern.matches_path("/cafe%CC%81.html"));
    assert!(utf_pattern.matches_path_with_case("/cafe\u{301}.html", false, &TestCase));
    assert!(utf_pattern.matches_path_with_case("/cafe%CC%81.html", false, &TestCase));
    assert!(utf_pattern.matches_path_with_case("/CAFE\u{301}.html", false, &TestCase));
    assert!(utf_pattern.matches_path_with_case("/CAFE%CC%81.html", false, &TestCase));

    // Reverse direction: NFD in pattern, NFC in test path.
    let mut nfd_pattern = UrlPattern::new(UrlPattern::SCHEME_EXTENSION);
    assert_eq!(
        ParseResult::Success,
        nfd_pattern.parse("chrome-extension://*/cafe\u{301}.html")
    );
    assert!(!nfd_pattern.matches_path("/caf\u{e9}.html"));
    assert!(nfd_pattern.matches_path_with_case("/caf\u{e9}.html", false, &TestCase));
    assert!(nfd_pattern.matches_path_with_case("/caf%C3%A9.html", false, &TestCase));
    assert!(nfd_pattern.matches_path_with_case("/CAF%C3%89.html", false, &TestCase));

    // Wildcard "/*" suffix with NFC pattern and NFD test path.
    let mut wildcard_nfc_pattern = UrlPattern::new(UrlPattern::SCHEME_EXTENSION);
    assert_eq!(
        ParseResult::Success,
        wildcard_nfc_pattern.parse("chrome-extension://*/caf\u{e9}/*")
    );
    assert!(!wildcard_nfc_pattern.matches_path("/cafe\u{301}"));
    assert!(wildcard_nfc_pattern.matches_path_with_case("/cafe\u{301}", false, &TestCase));
    assert!(wildcard_nfc_pattern.matches_path_with_case("/cafe%CC%81/sub.html", false, &TestCase));
}

#[test]
fn intersection() {
    setup();
    let test_cases = [
        // Identical.
        ("<all_urls>", "<all_urls>", "<all_urls>"),
        (
            "https://google.com/*",
            "https://google.com/*",
            "https://google.com/*",
        ),
        // <all_urls> always returns the other pattern.
        (
            "<all_urls>",
            "https://*.google.com/*",
            "https://*.google.com/*",
        ),
        ("<all_urls>", "*://*/*", "*://*/*"),
        // Scheme intersection.
        (
            "https://google.com/*",
            "*://google.com/*",
            "https://google.com/*",
        ),
        // Host intersection.
        (
            "https://*.google.com/*",
            "https://google.com/*",
            "https://google.com/*",
        ),
        (
            "https://*.maps.google.com/*",
            "https://*.google.com/*",
            "https://*.maps.google.com/*",
        ),
        // Path intersection.
        (
            "https://google.com/*",
            "https://google.com/foo*",
            "https://google.com/foo*",
        ),
        (
            "https://google.com/foo*",
            "https://google.com/foo",
            "https://google.com/foo",
        ),
        // Paths can be interesting, and we support intersections on a best-effort
        // basis.
        (
            "https://google.com/*a*",
            "https://google.com/*",
            "https://google.com/*a*",
        ),
        (
            "https://google.com/foo*",
            "https://google.com/fo*",
            "https://google.com/foo*",
        ),
        (
            "https://google.com/*a*",
            "https://google.com/*ab*",
            "https://google.com/*ab*",
        ),
        // Technically, these do intersect - e.g., https://google.com/ab. However,
        // we don't support that level of path intersection.
        ("https://google.com/*a*", "https://google.com/*b*", ""),
        // Port intersection.
        (
            "https://google.com/*",
            "https://google.com:80/*",
            "https://google.com:80/*",
        ),
        (
            "https://google.com:*/*",
            "https://google.com:*/*",
            "https://google.com/*",
        ),
        // Multi-component intersection (the fun ones).
        (
            "https://*.google.com/maps",
            "https://google.com/*",
            "https://google.com/maps",
        ),
        ("*://google.com/*", "https://*/*", "https://google.com/*"),
        (
            "*://*.com/foo",
            "https://google.com/*",
            "https://google.com/foo",
        ),
        // No intersection.
        ("*://*/foo", "*://*/bar", ""),
        ("http://*/*", "https://*/*", ""),
        ("*://*.com/*", "https://chromium.org/*", ""),
        // File URLs.
        ("file:///usr/me", "file:///*", "file:///usr/me"),
        ("file:///usr/*", "file:///*", "file:///usr/*"),
        ("file:///etc/passwd", "file:///usr/*", ""),
    ];
    for (pattern1_text, pattern2_text, expected_intersection) in test_cases {
        let mut pattern1 = UrlPattern::new(UrlPattern::SCHEME_ALL);
        assert_eq!(
            ParseResult::Success,
            pattern1.parse(pattern1_text),
            "Pattern failed to parse: {pattern1_text}"
        );
        let mut pattern2 = UrlPattern::new(UrlPattern::SCHEME_ALL);
        assert_eq!(
            ParseResult::Success,
            pattern2.parse(pattern2_text),
            "Pattern failed to parse: {pattern2_text}"
        );
        // Intersection of two UrlPatterns should be identical regardless of which
        // is the "first".
        let intersection1 = pattern1.create_intersection(&pattern2);
        let intersection2 = pattern2.create_intersection(&pattern1);
        if expected_intersection.is_empty() {
            assert!(intersection1.is_none(), "{pattern1_text} {pattern2_text}");
            assert!(intersection2.is_none(), "{pattern1_text} {pattern2_text}");
        } else {
            let intersection1 = intersection1.expect("intersection");
            assert_eq!(expected_intersection, intersection1.get_as_string());
            let intersection2 = intersection2.expect("intersection");
            assert_eq!(expected_intersection, intersection2.get_as_string());
        }
    }
}

// Tests the special case of UrlPattern::create_intersection() with different
// valid schemes.
#[test]
fn valid_scheme_intersection() {
    setup();
    // Special case: scheme mask intersection.
    let scheme_test_cases = [
        (
            UrlPattern::SCHEME_ALL,
            UrlPattern::SCHEME_ALL,
            UrlPattern::SCHEME_ALL,
        ),
        (
            UrlPattern::SCHEME_ALL,
            UrlPattern::SCHEME_HTTP,
            UrlPattern::SCHEME_HTTP,
        ),
        (
            UrlPattern::SCHEME_HTTPS | UrlPattern::SCHEME_HTTP,
            UrlPattern::SCHEME_HTTP,
            UrlPattern::SCHEME_HTTP,
        ),
        (
            UrlPattern::SCHEME_HTTP,
            UrlPattern::SCHEME_HTTPS,
            UrlPattern::SCHEME_NONE,
        ),
    ];
    for (scheme1, scheme2, expected_scheme) in scheme_test_cases {
        let mut pattern1 = UrlPattern::new(scheme1);
        assert_eq!(ParseResult::Success, pattern1.parse(ALL_URLS_PATTERN));
        let mut pattern2 = UrlPattern::new(scheme2);
        assert_eq!(ParseResult::Success, pattern2.parse(ALL_URLS_PATTERN));
        let intersection1 = pattern1.create_intersection(&pattern2);
        let intersection2 = pattern2.create_intersection(&pattern1);
        if expected_scheme == UrlPattern::SCHEME_NONE {
            assert!(intersection1.is_none(), "{scheme1}, {scheme2}");
            assert!(intersection2.is_none(), "{scheme1}, {scheme2}");
        } else {
            let intersection1 = intersection1.expect("intersection");
            assert_eq!(expected_scheme, intersection1.valid_schemes());
            let intersection2 = intersection2.expect("intersection");
            assert_eq!(expected_scheme, intersection2.valid_schemes());
        }
    }
}

// Tests that <all_urls> patterns correctly check schemes when testing if one
// contains the other.
#[test]
fn contains_schemes() {
    setup();
    let http = UrlPattern::with_pattern(UrlPattern::SCHEME_HTTP, ALL_URLS_PATTERN);
    let chrome = UrlPattern::with_pattern(UrlPattern::SCHEME_CHROMEUI, ALL_URLS_PATTERN);
    let http_and_https = UrlPattern::with_pattern(
        UrlPattern::SCHEME_HTTP | UrlPattern::SCHEME_HTTPS,
        ALL_URLS_PATTERN,
    );
    let http_https_and_chrome = UrlPattern::with_pattern(
        UrlPattern::SCHEME_HTTP | UrlPattern::SCHEME_HTTPS | UrlPattern::SCHEME_CHROMEUI,
        ALL_URLS_PATTERN,
    );

    // Each pattern, and the other patterns it should contain. A pattern always
    // contains itself.
    let all_patterns = [&http, &chrome, &http_and_https, &http_https_and_chrome];
    let contains_map: [(&UrlPattern, Vec<&UrlPattern>); 4] = [
        (&http, vec![]),
        (&chrome, vec![]),
        (&http_and_https, vec![&http]),
        (
            &http_https_and_chrome,
            vec![&http, &http_and_https, &chrome],
        ),
    ];
    // Verify that each pattern contains exactly the expected patterns.
    for (pattern, contains_patterns) in contains_map {
        for other_pattern in all_patterns {
            let expect_contains = std::ptr::eq(pattern, other_pattern)
                || contains_patterns
                    .iter()
                    .any(|candidate| std::ptr::eq(*candidate, other_pattern));
            assert_eq!(
                expect_contains,
                pattern.contains(other_pattern),
                "Checking if {} contains {}",
                pattern.valid_schemes(),
                other_pattern.valid_schemes()
            );
        }
    }

    // Fun edge case for bonus points: `http` doesn't contain all the valid
    // schemes of the other pattern, but does in practice (since the scheme is
    // restricted to http by the match pattern).
    assert!(http.contains(&UrlPattern::with_pattern(
        UrlPattern::SCHEME_HTTP | UrlPattern::SCHEME_HTTPS,
        "http://google.com/*"
    )));
}

// Tests the handling of whitespace, along with various "."s.
#[test]
fn whitespace_host_parsing() {
    setup();
    // Note: A host consisting solely of "." is rejected as kEmptyHost.
    let hosts = [" ", " .", ". ", ". .", ". . .", " . "];
    for host in hosts {
        let pattern_str = format!("https://{host}/*");
        let mut pattern = UrlPattern::new(UrlPattern::SCHEME_HTTPS);
        assert_eq!(
            ParseResult::Success,
            pattern.parse(&pattern_str),
            "Testing Host: '{host}'"
        );

        let match_subdomains_pattern_str = format!("https://*.{host}/*");
        let mut match_subdomains_pattern = UrlPattern::new(UrlPattern::SCHEME_HTTPS);
        assert_eq!(
            ParseResult::Success,
            match_subdomains_pattern.parse(&match_subdomains_pattern_str),
            "Testing Host: '{host}'"
        );

        let url = gurl(&format!("https://{host}/foo"));
        assert!(url.is_valid());
        let subdomain_url = gurl(&format!("https://foo.{host}/foo"));
        assert!(subdomain_url.is_valid());

        // Both the root pattern and the subdomain-matching pattern should match
        // the root URL.
        assert!(pattern.matches_url(&url), "{host}");
        assert!(match_subdomains_pattern.matches_url(&url), "{host}");
        // Only the subdomain-matching pattern should match the subdomain URL.
        assert!(!pattern.matches_url(&subdomain_url), "{host}");
        assert!(
            match_subdomains_pattern.matches_url(&subdomain_url),
            "{host}"
        );
    }
}

// Verifies that intersecting two patterns where one pattern's scheme is
// excluded from the other pattern's valid scheme mask results in an empty
// intersection (None) rather than a crash.
#[test]
fn valid_scheme_and_pattern_intersection() {
    setup();
    let pattern1 = UrlPattern::with_pattern(
        UrlPattern::get_valid_scheme_mask_for_extensions(),
        "chrome-extension://abcdefghijklmnoabcdefghijklmno/*",
    );
    // Extension::kValidHostPermissionSchemes, from extension.cc.
    let pattern2_schemes = UrlPattern::SCHEME_CHROMEUI
        | UrlPattern::SCHEME_HTTP
        | UrlPattern::SCHEME_HTTPS
        | UrlPattern::SCHEME_FILE
        | UrlPattern::SCHEME_FTP
        | UrlPattern::SCHEME_WS
        | UrlPattern::SCHEME_WSS
        | UrlPattern::SCHEME_UUID_IN_PACKAGE;
    let pattern2 = UrlPattern::with_pattern(pattern2_schemes, ALL_URLS_PATTERN);
    assert!(pattern1.create_intersection(&pattern2).is_none());
    assert!(pattern2.create_intersection(&pattern1).is_none());
}

// Test that percent-encoded characters in a pattern match the same characters
// in the path. The pattern ends in "/*".
#[test]
fn percent_encoded_path_matches_wildcard_suffix() {
    setup();
    let mut pattern = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(
        ParseResult::Success,
        pattern.parse("http://example.com/caf\u{e9}/*")
    );
    // The pattern ending in "/*" should match both "/caf\u{e9}" and "/caf%C3%A9", as
    // well as paths with trailing slashes and subpaths.
    assert!(pattern.matches_path("/caf\u{e9}"));
    assert!(pattern.matches_path("/caf%C3%A9"));
    assert!(pattern.matches_path("/caf\u{e9}/"));
    assert!(pattern.matches_path("/caf%C3%A9/"));
    assert!(pattern.matches_path("/caf\u{e9}/file.html"));
    assert!(pattern.matches_path("/caf%C3%A9/file.html"));

    // Case sensitivity is preserved.
    assert!(!pattern.matches_path("/CAF\u{c9}"));
    assert!(!pattern.matches_path("/CAF%C3%89"));
    assert!(pattern.matches_path_with_case("/CAF\u{c9}", false, &TestCase));
    assert!(pattern.matches_path_with_case("/CAF%C3%89", false, &TestCase));

    // MatchesURL should also work as expected with GURL paths.
    assert!(pattern.matches_url(&gurl("http://example.com/caf\u{e9}")));
    assert!(pattern.matches_url(&gurl("http://example.com/caf%C3%A9")));
    assert!(pattern.matches_url(&gurl("http://example.com/caf\u{e9}/file.html")));
    assert!(!pattern.matches_url(&gurl("http://example.com/CAF\u{c9}")));
    assert!(pattern.matches_url_with_case(&gurl("http://example.com/CAF\u{c9}"), false, &TestCase));

    // Verify behavior when the pattern itself contains percent-encoded
    // characters.
    let mut pattern_escaped = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(
        ParseResult::Success,
        pattern_escaped.parse("http://example.com/caf%C3%A9/*")
    );
    assert!(pattern_escaped.matches_path("/caf\u{e9}"));
    assert!(pattern_escaped.matches_path("/caf%C3%A9"));
    assert!(pattern_escaped.matches_url(&gurl("http://example.com/caf\u{e9}")));
    assert!(pattern_escaped.matches_url(&gurl("http://example.com/caf%C3%A9")));
    assert!(!pattern_escaped.matches_url(&gurl("http://example.com/CAF\u{c9}")));
    assert!(pattern_escaped.matches_url_with_case(
        &gurl("http://example.com/CAF\u{c9}"),
        false,
        &TestCase
    ));

    // Both pattern formats should overlap.
    assert!(pattern.overlaps_with(&pattern_escaped));
    assert!(pattern_escaped.overlaps_with(&pattern));
}

// Test percent-encoded bytes that do not form valid UTF-8 sequences (e.g.
// isolated lead byte 0xE1 or 0xFF).
#[test]
fn non_utf8_percent_encoded_path_matching() {
    setup();
    let mut pattern = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(
        ParseResult::Success,
        pattern.parse("http://example.com/foo%E1*")
    );
    assert!(pattern.matches_path("/foo%E1bar"));
    assert!(pattern.matches_path("/foo%E1"));
    assert!(!pattern.matches_path("/foo%E2bar"));
    assert!(!pattern.matches_path_with_case("/foo%E2bar", false, &TestCase));

    // Also test when passed through GURL, which escapes invalid UTF-8 bytes to
    // percent-encoded ASCII.
    assert!(pattern.matches_url(&gurl_bytes(b"http://example.com/foo\xe1bar")));
    assert!(!pattern.matches_url(&gurl_bytes(b"http://example.com/foo\xe2bar")));

    let mut pattern2 = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(
        ParseResult::Success,
        pattern2.parse("http://example.com/caf\u{e9}%E1*")
    );
    assert!(pattern2.matches_path("/caf\u{e9}%E1bar"));
    assert!(!pattern2.matches_path("/caf\u{e9}%e1bar"));
    assert!(pattern2.matches_path_with_case("/caf\u{e9}%e1bar", false, &TestCase));
    assert!(pattern2.matches_path("/caf\u{e9}%E1"));
    assert!(!pattern2.matches_path("/caf\u{e9}%E2bar"));
    assert!(!pattern2.matches_path_with_case("/caf\u{e9}%E2bar", false, &TestCase));

    // If a path contains BOTH non-ASCII UTF-8 characters and non-UTF-8
    // percent-encoded bytes (like "caf\u{e9}%E1"), case-insensitive matching across
    // differing UTF-8 character case (e.g. "CAF\u{c9}%E1" vs "caf\u{e9}%E1*") will fail.
    // This is because the non-UTF-8 bytes force fallback to raw ASCII matching,
    // which cannot fold multi-byte UTF-8 sequences.
    assert!(!pattern2.matches_path_with_case("/CAF\u{c9}%E1bar", false, &TestCase));
    assert!(!pattern2.matches_path_with_case("/CAF%C3%89%E1bar", false, &TestCase));
}

// Test that percent-encoded characters matching pure ASCII strings or having
// different hex casing still match correctly via unescaping.
#[test]
fn percent_encoded_ascii_path_matching() {
    setup();
    let mut pattern = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(
        ParseResult::Success,
        pattern.parse("http://example.com/foo%C3%A9*")
    );
    // Both strings are ASCII strings in their escaped forms, but unescaping
    // normalizes percent-encoding hex casing (%c3%a9 vs %C3%A9).
    assert!(pattern.matches_path("/foo%c3%a9bar"));
    assert!(pattern.matches_path("/foo%C3%A9bar"));
    assert!(pattern.matches_path_with_case("/foo%c3%a9bar", false, &TestCase));
    assert!(pattern.matches_path_with_case("/foo%C3%A9bar", false, &TestCase));
    assert!(pattern.matches_path_with_case("/FOO%c3%a9bar", false, &TestCase));

    // Test percent-encoded ASCII characters (e.g. %61 for 'a') vs literal ASCII.
    let mut pattern_ascii_escaped = UrlPattern::new(ALL_SCHEMES);
    assert_eq!(
        ParseResult::Success,
        pattern_ascii_escaped.parse("http://example.com/foo%61*")
    );
    assert!(pattern_ascii_escaped.matches_path("/fooabar"));
    assert!(pattern_ascii_escaped.matches_path("/foo%61bar"));
    assert!(pattern_ascii_escaped.matches_path_with_case("/FOOABAR", false, &TestCase));
    assert!(pattern_ascii_escaped.matches_path_with_case("/FOO%61BAR", false, &TestCase));
}
