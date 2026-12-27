// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `components/url_pattern/simple_url_pattern_matcher_unittest.cc`.
//! The cases are the C++ tables, with the same inputs and expected values. The
//! engine is [`super::test_support::FakeEngine`], not `liburlpattern`.

use super::test_support::FakeEngine;
use super::{PatternInit, SimpleUrlPatternMatcher};
use url_parse_s1::gurl;

struct Case {
    constructor: &'static str,
    base: Option<&'static str>,
    /// protocol, username, password, hostname, port, pathname, search, hash.
    expected_pattern: Option<[Option<&'static str>; 8]>,
    expected_error: Option<&'static str>,
    match_urls: &'static [&'static str],
    non_match_urls: &'static [&'static str],
}

fn check_pattern_init(actual: &PatternInit, expected: &[Option<&str>; 8]) {
    let got: [Option<&str>; 8] = [
        actual.protocol().as_deref(),
        actual.username().as_deref(),
        actual.password().as_deref(),
        actual.hostname().as_deref(),
        actual.port().as_deref(),
        actual.pathname().as_deref(),
        actual.search().as_deref(),
        actual.hash().as_deref(),
    ];
    assert_eq!(got, *expected, "PatternInit fields");
}

const CREATE_CASES: &[Case] = &[
    Case {
        constructor: "/foo",
        base: Some("https://example.com/foo/bar.html"),
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.com"),
            Some(""),
            Some("/foo"),
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &["https://example.com/foo", "https://example.com/foo?bar"],
        non_match_urls: &[
            "https://example.com/bar",
            "https://example.com/foo/",
            "https://example.com/foo/baz",
        ],
    },
    Case {
        constructor: "/foo/",
        base: Some("https://example.com/foo/bar.html"),
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.com"),
            Some(""),
            Some("/foo/"),
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &["https://example.com/foo/", "https://example.com/foo/?bar"],
        non_match_urls: &[
            "https://example.com/foo",
            "https://example.com/foo?bar",
            "https://example.com/foo/baz",
        ],
    },
    Case {
        constructor: "hoge",
        base: Some("https://example.com/foo/bar.html"),
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.com"),
            Some(""),
            Some("/foo/hoge"),
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &[
            "https://example.com/foo/hoge",
            "https://example.com/foo/hoge?bar",
        ],
        non_match_urls: &["https://example.com/hoge", "https://example.com/hoge/baz"],
    },
    Case {
        constructor: "hoge/",
        base: Some("https://example.com/foo/bar.html"),
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.com"),
            Some(""),
            Some("/foo/hoge/"),
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &[
            "https://example.com/foo/hoge/",
            "https://example.com/foo/hoge/?bar",
        ],
        non_match_urls: &["https://example.com/hoge", "https://example.com/hoge?bar"],
    },
    Case {
        constructor: "https://example.com/piyo/fuga",
        base: Some("https://example.com/foo/bar.html"),
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.com"),
            Some(""),
            Some("/piyo/fuga"),
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &[
            "https://example.com/piyo/fuga",
            "https://example.com/piyo/fuga?bar",
        ],
        non_match_urls: &[
            "https://example.com/foo/",
            "https://example.com/foo/piyo/fuga",
            "https://example.com/piyo",
        ],
    },
    Case {
        constructor: "https://example.net/piyo/fuga",
        base: Some("https://example.com/foo/bar.html"),
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.net"),
            Some(""),
            Some("/piyo/fuga"),
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &[
            "https://example.net/piyo/fuga",
            "https://example.net/piyo/fuga?bar",
        ],
        non_match_urls: &[
            "https://example.com/foo/",
            "https://example.com/foo/piyo/fuga",
        ],
    },
    Case {
        constructor: "https://example.com:443/piyo/fuga",
        base: Some("https://example.com/foo/bar.html"),
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.com"),
            Some(""),
            Some("/piyo/fuga"),
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &[
            "https://example.com/piyo/fuga",
            "https://example.com:443/piyo/fuga",
        ],
        non_match_urls: &[
            "https://example.com:444/piyo/fuga/",
            "https://example.com:80/piyo/fuga",
        ],
    },
    Case {
        constructor: "https://example.com:444/piyo/fuga",
        base: Some("https://example.com/foo/bar.html"),
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.com"),
            Some("444"),
            Some("/piyo/fuga"),
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &["https://example.com:444/piyo/fuga"],
        non_match_urls: &[
            "https://example.com/piyo/fuga/",
            "https://example.com:443/piyo/fuga",
            "https://example.com:80/piyo/fuga",
        ],
    },
    Case {
        constructor: "https://example.com",
        base: Some("https://example.com/foo/bar.html"),
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.com"),
            Some(""),
            None,
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &["https://example.com", "https://example.com/piyo/"],
        non_match_urls: &["https://example.net/"],
    },
    Case {
        constructor: "https://example.com/",
        base: Some("https://example.com/foo/bar.html"),
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.com"),
            Some(""),
            Some("/"),
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &["https://example.com"],
        non_match_urls: &["https://example.net/", "https://example.com/piyo/"],
    },
    Case {
        constructor: "hoge?*",
        base: Some("https://example.com/foo/bar.html"),
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.com"),
            Some(""),
            Some("/foo/hoge"),
            Some("*"),
            None,
        ]),
        expected_error: None,
        match_urls: &[
            "https://example.com/foo/hoge",
            "https://example.com/foo/hoge?bar",
        ],
        non_match_urls: &["https://example.com/hoge", "https://example.com/hoge/baz"],
    },
    Case {
        constructor: "hoge?*",
        base: Some("non-standard:example.com/foo/bar.html"),
        expected_pattern: Some([
            Some("non-standard"),
            None,
            None,
            Some(""),
            Some(""),
            Some("hoge"),
            Some("*"),
            None,
        ]),
        expected_error: None,
        match_urls: &["non-standard:hoge", "non-standard:hoge?bar"],
        non_match_urls: &[
            "non-standard:example.com/foo/hoge",
            "non-standard:example.com/foo/hoge?bar",
        ],
    },
    Case {
        constructor: "https://{:subdomain.}?example.com/piyo/fuga",
        base: Some("https://example.com/foo/bar.html"),
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("{:subdomain.}?example.com"),
            Some(""),
            Some("/piyo/fuga"),
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &[
            "https://example.com/piyo/fuga",
            "https://a.example.com/piyo/fuga",
        ],
        non_match_urls: &["https://example.net/piyo/fuga"],
    },
    Case {
        constructor: "\\/piyo\\/fuga",
        base: Some("https://example.com/foo/bar.html"),
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.com"),
            Some(""),
            Some("\\/piyo\\/fuga"),
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &[
            "https://example.com/piyo/fuga",
            "https://example.com/piyo/fuga?bar",
        ],
        non_match_urls: &["https://example.com\\/piyo/fuga"],
    },
    Case {
        constructor: "hoge/piyo",
        base: Some("non-standard:"),
        expected_pattern: Some([
            Some("non-standard"),
            None,
            None,
            Some(""),
            Some(""),
            Some("hoge/piyo"),
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &["non-standard:hoge/piyo", "non-standard:hoge/piyo"],
        non_match_urls: &["https://hoge/piyo"],
    },
    Case {
        constructor: "",
        base: Some("https://example.com/foo/bar.html"),
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.com"),
            Some(""),
            Some("/foo/"),
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &["https://example.com/foo/", "https://example.com/foo/?bar"],
        non_match_urls: &[
            "https://example.com/foo",
            "https://example.com/foo/bar",
            "https://example.com/foo/bar/baz",
        ],
    },
    Case {
        constructor: "{",
        base: Some("https://urlpattern.example/foo/bar"),
        expected_pattern: None,
        expected_error: Some("Failed to parse pattern for pathname"),
        match_urls: &[],
        non_match_urls: &[],
    },
    Case {
        constructor: "\t://example.com/",
        base: Some("https://urlpattern.example/foo/bar"),
        expected_pattern: None,
        expected_error: Some("Failed to parse pattern for protocol"),
        match_urls: &[],
        non_match_urls: &[],
    },
    Case {
        constructor: "/(\\d+)/",
        base: Some("https://urlpattern.example/foo/bar"),
        expected_pattern: None,
        expected_error: Some("Regexp groups are not supported for pathname"),
        match_urls: &[],
        non_match_urls: &[],
    },
    Case {
        constructor: "/foo/",
        base: Some(""),
        expected_pattern: None,
        expected_error: Some("Invalid base URL"),
        match_urls: &[],
        non_match_urls: &[],
    },
    Case {
        constructor: "https://example.com:443*",
        base: Some("https://example.com/foo/bar.html"),
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.com"),
            Some("443*"),
            None,
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &["https://example.com:4430/"],
        non_match_urls: &["https://example.com:4440/"],
    },
    Case {
        constructor: "https://example.com:*443",
        base: Some("https://example.com/foo/bar.html"),
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.com"),
            Some("*443"),
            None,
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &["https://example.com:1443/"],
        non_match_urls: &["https://example.com:1444/"],
    },
];

const CREATE_WITHOUT_BASE_CASES: &[Case] = &[
    Case {
        constructor: "https://example.com/piyo/fuga",
        base: None,
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.com"),
            Some(""),
            Some("/piyo/fuga"),
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &[
            "https://example.com/piyo/fuga",
            "https://example.com/piyo/fuga?bar",
        ],
        non_match_urls: &[
            "https://example.com/foo/",
            "https://example.com/foo/piyo/fuga",
            "https://example.com/piyo",
        ],
    },
    Case {
        constructor: "https://example.com/foo",
        base: None,
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.com"),
            Some(""),
            Some("/foo"),
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &["https://example.com/foo", "https://example.com/foo?bar"],
        non_match_urls: &[
            "https://example.com/bar",
            "https://example.com/foo/",
            "https://example.com/foo/bar",
            "https://subdomain.example.com/foo",
        ],
    },
    Case {
        constructor: "https://example.net/piyo/fuga",
        base: None,
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.net"),
            Some(""),
            Some("/piyo/fuga"),
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &[
            "https://example.net/piyo/fuga",
            "https://example.net/piyo/fuga?bar",
        ],
        non_match_urls: &[
            "https://example.com/foo/",
            "https://example.com/foo/piyo/fuga",
            "https://anexample.net/piyo/fuga",
            "https://example.net.com/piyo/fuga",
        ],
    },
    Case {
        constructor: "https://example.com:443/piyo/fuga",
        base: None,
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.com"),
            Some(""),
            Some("/piyo/fuga"),
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &[
            "https://example.com/piyo/fuga",
            "https://example.com:443/piyo/fuga",
        ],
        non_match_urls: &[
            "https://example.com:444/piyo/fuga/",
            "https://example.com:80/piyo/fuga",
        ],
    },
    Case {
        constructor: "https://example.com:444/piyo/fuga",
        base: None,
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.com"),
            Some("444"),
            Some("/piyo/fuga"),
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &["https://example.com:444/piyo/fuga"],
        non_match_urls: &[
            "https://example.com/piyo/fuga/",
            "https://example.com:443/piyo/fuga",
            "https://example.com:80/piyo/fuga",
        ],
    },
    Case {
        constructor: "https://example.com",
        base: None,
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.com"),
            Some(""),
            None,
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &[
            "https://example.com",
            "https://example.com/piyo/",
            "https://example.com/",
        ],
        non_match_urls: &["https://example.net/"],
    },
    Case {
        constructor: "https://example.com/",
        base: None,
        expected_pattern: Some([
            Some("https"),
            None,
            None,
            Some("example.com"),
            Some(""),
            Some("/"),
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &["https://example.com", "https://example.com/"],
        non_match_urls: &["https://example.net/", "https://example.com/piyo/"],
    },
    Case {
        constructor: "*://127.0.0.1::port/*",
        base: None,
        expected_pattern: Some([
            Some("*"),
            None,
            None,
            Some("127.0.0.1"),
            Some(":port"),
            Some("/*"),
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &[
            "http://127.0.0.1:8080/",
            "http://127.0.0.1:8080/secret",
            "https://127.0.0.1:8443/foo/bar",
        ],
        non_match_urls: &[
            "http://127.0.0.1/",
            "https://127.0.0.1:443/",
            "http://example.com:8080/",
        ],
    },
    Case {
        constructor: "*://127.0.0.1::port/secret",
        base: None,
        expected_pattern: Some([
            Some("*"),
            None,
            None,
            Some("127.0.0.1"),
            Some(":port"),
            Some("/secret"),
            None,
            None,
        ]),
        expected_error: None,
        match_urls: &[
            "http://127.0.0.1:8080/secret",
            "https://127.0.0.1:8443/secret?query=1",
        ],
        non_match_urls: &["http://127.0.0.1:8080/public", "http://127.0.0.1/secret"],
    },
    Case {
        constructor: ":proto://:user::pass@example.com::port/path?foo=:bar#section-:id",
        base: None,
        expected_pattern: Some([
            Some(":proto"),
            Some(":user"),
            Some(":pass"),
            Some("example.com"),
            Some(":port"),
            Some("/path"),
            Some("foo=:bar"),
            Some("section-:id"),
        ]),
        expected_error: None,
        match_urls: &["https://alice:secret@example.com:8443/path?foo=baz#section-42"],
        non_match_urls: &[
            "https://example.com:8443/path?foo=baz#section-42",
            "https://alice:secret@example.com/path?foo=baz#section-42",
            "https://alice:secret@example.com:8443/path?foo=#section-42",
            "https://alice:secret@example.com:8443/path?foo=baz#section-",
        ],
    },
    Case {
        constructor: "non-standard:hoge?*",
        base: None,
        expected_pattern: None,
        expected_error: Some("Protocol may not be omitted"),
        match_urls: &[],
        non_match_urls: &[],
    },
    Case {
        constructor: "\\/piyo\\/fuga",
        base: None,
        expected_pattern: None,
        expected_error: Some("Protocol may not be omitted"),
        match_urls: &[],
        non_match_urls: &[],
    },
    Case {
        constructor: "non-standard:hoge/piyo",
        base: None,
        expected_pattern: None,
        expected_error: Some("Protocol may not be omitted"),
        match_urls: &[],
        non_match_urls: &[],
    },
    Case {
        constructor: "/foo",
        base: None,
        expected_pattern: None,
        expected_error: Some("Protocol may not be omitted"),
        match_urls: &[],
        non_match_urls: &[],
    },
    Case {
        constructor: "/foo/",
        base: None,
        expected_pattern: None,
        expected_error: Some("Protocol may not be omitted"),
        match_urls: &[],
        non_match_urls: &[],
    },
    Case {
        constructor: "hoge",
        base: None,
        expected_pattern: None,
        expected_error: Some("Protocol may not be omitted"),
        match_urls: &[],
        non_match_urls: &[],
    },
    Case {
        constructor: "hoge/",
        base: None,
        expected_pattern: None,
        expected_error: Some("Protocol may not be omitted"),
        match_urls: &[],
        non_match_urls: &[],
    },
    Case {
        constructor: "",
        base: None,
        expected_pattern: None,
        expected_error: Some("Protocol may not be omitted"),
        match_urls: &[],
        non_match_urls: &[],
    },
    Case {
        constructor: "https://example.com/{",
        base: None,
        expected_pattern: None,
        expected_error: Some("Failed to parse pattern for pathname"),
        match_urls: &[],
        non_match_urls: &[],
    },
    Case {
        constructor: "\t://example.com/",
        base: None,
        expected_pattern: None,
        expected_error: Some("Failed to parse pattern for protocol"),
        match_urls: &[],
        non_match_urls: &[],
    },
    Case {
        constructor: "https://example.com/(\\d+)/",
        base: None,
        expected_pattern: None,
        expected_error: Some("Regexp groups are not supported for pathname"),
        match_urls: &[],
        non_match_urls: &[],
    },
    Case {
        constructor: "https://example.com:(\\d+)/",
        base: None,
        expected_pattern: None,
        expected_error: Some("Regexp groups are not supported for port"),
        match_urls: &[],
        non_match_urls: &[],
    },
];

/// TEST_F(SimpleUrlPatternMatcherTest, Create)
#[test]
fn create() {
    let engine = FakeEngine;
    for case in CREATE_CASES {
        let base_url = gurl(case.base.unwrap_or(""));
        let context = format!(
            "constructor_string: \"{}\", base_url: \"{}\"",
            case.constructor,
            case.base.unwrap_or("")
        );
        match case.expected_error {
            None => {
                let matcher =
                    SimpleUrlPatternMatcher::create(&engine, case.constructor, Some(&base_url))
                        .unwrap_or_else(|error| panic!("{context}: {error}"));
                let mut protocol_out = None;
                let mut flag = false;
                let pattern = SimpleUrlPatternMatcher::create_pattern_init(
                    &engine,
                    case.constructor,
                    Some(&base_url),
                    &mut protocol_out,
                    &mut flag,
                )
                .unwrap_or_else(|error| panic!("{context}: {error}"));
                if let Some(expected) = &case.expected_pattern {
                    check_pattern_init(&pattern, expected);
                }
                for url in case.match_urls {
                    assert!(matcher.match_url(&engine, &gurl(url)), "{context}: {url}");
                }
                for url in case.non_match_urls {
                    assert!(!matcher.match_url(&engine, &gurl(url)), "{context}: {url}");
                }
            }
            Some(error) => {
                match SimpleUrlPatternMatcher::create(&engine, case.constructor, Some(&base_url)) {
                    Ok(_) => panic!("{context}: expected an error"),
                    Err(actual) => assert_eq!(actual, error, "{context}"),
                }
            }
        }
    }
}

/// TEST_F(SimpleUrlPatternMatcherTest, CreateWithoutBaseUrl)
#[test]
fn create_without_base_url() {
    let engine = FakeEngine;
    for case in CREATE_WITHOUT_BASE_CASES {
        assert_eq!(case.base, None);
        let context = format!("constructor_string: \"{}\"", case.constructor);
        match case.expected_error {
            None => {
                let matcher = SimpleUrlPatternMatcher::create(&engine, case.constructor, None)
                    .unwrap_or_else(|error| panic!("{context}: {error}"));
                for url in case.match_urls {
                    assert!(matcher.match_url(&engine, &gurl(url)), "{context}: {url}");
                }
                for url in case.non_match_urls {
                    assert!(!matcher.match_url(&engine, &gurl(url)), "{context}: {url}");
                }
            }
            Some(error) => match SimpleUrlPatternMatcher::create(&engine, case.constructor, None) {
                Ok(_) => panic!("{context}: expected an error"),
                Err(actual) => assert_eq!(actual, error, "{context}"),
            },
        }
    }
}

/// TEST_F(SimpleUrlPatternMatcherTest, HostOnlyMatch)
#[test]
fn host_only_match() {
    let engine = FakeEngine;
    assert!(gurl("https://user:pw@example.com:443/foo/bar?potato=baked#baz").is_valid());
    // Add escape sequence to the pattern version of the URL.
    let matcher = SimpleUrlPatternMatcher::create(
        &engine,
        "https://user\\:pw@example.com:443/foo/bar?potato=baked#baz",
        None,
    )
    .unwrap_or_else(|error| panic!("{error}"));

    // A URL with a different host fails to match.
    assert!(!matcher.host_only_match(
        &engine,
        &gurl("https://user:pw@different.net:443/foo/bar?potato=baked#baz")
    ));
    // A URL with the same host always matches, whatever the other components.
    // Different scheme.
    assert!(matcher.host_only_match(
        &engine,
        &gurl("http://user:pw@example.com:443/foo/bar?potato=baked#baz")
    ));
    // Different port.
    assert!(matcher.host_only_match(
        &engine,
        &gurl("https://user:pw@example.com:80/foo/bar?potato=baked#baz")
    ));
    // Different path.
    assert!(matcher.host_only_match(
        &engine,
        &gurl("https://user:pw@example.com:443/yeet?potato=baked#baz")
    ));
    // Different username.
    assert!(matcher.host_only_match(
        &engine,
        &gurl("https://otheruser:pw@example.com:443/foo/bar?potato=baked#baz")
    ));
    // Different password.
    assert!(matcher.host_only_match(
        &engine,
        &gurl("https://user:otherpw@example.com:443/foo/bar?potato=baked#baz")
    ));
    // Different query.
    assert!(matcher.host_only_match(
        &engine,
        &gurl("https://user:pw@example.com:443/foo/bar?beans=refried#baz")
    ));
    // Different fragment.
    assert!(matcher.host_only_match(
        &engine,
        &gurl("https://user:pw@example.com:443/foo/bar?potato=baked#frobulate")
    ));
}
