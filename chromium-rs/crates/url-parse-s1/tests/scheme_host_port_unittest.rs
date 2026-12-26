// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `url/scheme_host_port_unittest.cc`. The fuzz tests (FUZZ_TEST_F) are
//! not ported: they need the fuzzing domains of `url/fuzz_test_utils.h`.
//!
//! The C++ test uses ICU for IDN hosts. Only the name "☃.net" is used here, so
//! [`TestIdna`] maps that name and nothing else.

use third_party_api::icu::Idna;
use url_4::scheme_registry::{SchemeType, ScopedSchemeRegistryForTests};
use url_parse_s1::{Url, GURL};
use url_s2::url_util::{
    add_local_scheme, add_standard_scheme, enable_non_standard_schemes_for_android_web_view,
};
use url_s3::scheme_host_port::SchemeHostPort;

/// Stands in for ICU: lowercases ASCII, and maps "☃.net" to "xn--n3h.net".
/// Any other name with non-ASCII characters is not valid.
struct TestIdna;

impl Idna for TestIdna {
    fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
        let snowman: Vec<u16> = "☃.net".encode_utf16().collect();
        if host == snowman.as_slice() {
            return Some("xn--n3h.net".encode_utf16().collect());
        }
        if host.iter().any(|&c| c >= 0x80) {
            return None;
        }
        Some(
            host.iter()
                .map(|&c| {
                    if (0x41..=0x5a).contains(&c) {
                        c + 0x20
                    } else {
                        c
                    }
                })
                .collect(),
        )
    }
}

static IDNA: TestIdna = TestIdna;

/// The URL parser of the crate, with the IDNA stand-in.
fn deps() -> Url<'static> {
    Url::with_idna(&IDNA)
}

/// `GURL(spec)` with the IDNA stand-in.
fn url(spec: &str) -> GURL {
    GURL::from_bytes(&deps(), spec.as_bytes())
}

/// `SchemeHostPort(scheme, host, port)`.
fn tuple(scheme: &[u8], host: &[u8], port: u16) -> SchemeHostPort {
    SchemeHostPort::new(&IDNA, scheme, host, port)
}

/// `SchemeHostPort::GetURL()`.
fn get_url(t: &SchemeHostPort) -> GURL {
    t.get_url(&deps())
}

/// `GURL(tuple.Serialize())`.
fn serialized_url(t: &SchemeHostPort) -> GURL {
    GURL::from_bytes(&deps(), &t.serialize())
}

/// `ExpectParsedUrlsEqual`: the URLs are equal, and every component is the same.
fn expect_parsed_urls_equal(a: &GURL, b: &GURL) {
    assert_eq!(a, b);
    let a_parsed = a.parsed_for_possibly_invalid_spec();
    let b_parsed = b.parsed_for_possibly_invalid_spec();
    let pairs = [
        (a_parsed.scheme, b_parsed.scheme),
        (a_parsed.username, b_parsed.username),
        (a_parsed.password, b_parsed.password),
        (a_parsed.host, b_parsed.host),
        (a_parsed.port, b_parsed.port),
        (a_parsed.path, b_parsed.path),
        (a_parsed.query, b_parsed.query),
        (a_parsed.r#ref, b_parsed.r#ref),
    ];
    for (x, y) in pairs {
        assert_eq!(x.begin, y.begin);
        assert_eq!(x.len, y.len);
    }
}

/// `SchemeHostPortTest` fixture: the scheme registry is restored at the end.
fn scoped_registry() -> ScopedSchemeRegistryForTests {
    ScopedSchemeRegistryForTests::new()
}

fn assert_invalid_tuple(t: &SchemeHostPort) {
    assert_eq!(t.scheme(), b"");
    assert_eq!(t.host(), b"");
    assert_eq!(t.port(), 0);
    assert!(!t.is_valid());
}

#[test]
fn invalid() {
    let _registry = scoped_registry();
    let invalid = SchemeHostPort::default();
    assert_eq!(invalid.scheme(), b"");
    assert_eq!(invalid.host(), b"");
    assert_eq!(invalid.port(), 0);
    assert!(!invalid.is_valid());
    assert_eq!(invalid, invalid);

    let urls = [
        // about:, data:, javascript: and other no-access schemes translate into
        // an invalid SchemeHostPort.
        "about:blank",
        "about:blank#ref",
        "about:blank?query=123",
        "about:srcdoc",
        "about:srcdoc#ref",
        "about:srcdoc?query=123",
        "data:text/html,Hello!",
        "javascript:alert(1)",
        // Non-special URLs which don't have an opaque path.
        "git:/",
        "git://",
        "git:///",
        "git://host/",
        "git://host/path",
        // GURLs where GURL::is_valid returns false translate into an invalid
        // SchemeHostPort.
        "file://example.com:443/etc/passwd",
        "#!^%!$!&*",
        // These schemes do not follow the generic URL syntax.
        "blob:https://example.com/uuid-goes-here",
        "filesystem:https://example.com/temporary/yay.png",
    ];

    for test in urls {
        let gurl = url(test);
        let t = SchemeHostPort::from_gurl(&deps(), &gurl);
        assert_invalid_tuple(&t);
        assert_eq!(t, t);
        assert_eq!(t, invalid);
        assert_eq!(invalid, t);
        expect_parsed_urls_equal(&serialized_url(&t), &get_url(&t));
    }
}

#[test]
fn explicit_construction() {
    let _registry = scoped_registry();
    let cases: [(&str, &str, u16); 7] = [
        ("http", "example.com", 80),
        ("http", "example.com", 123),
        ("http", "example.com", 0), // 0 is a valid port for http.
        ("https", "example.com", 443),
        ("https", "example.com", 123),
        ("file", "", 0), // 0 indicates "no port" for file: scheme.
        ("file", "example.com", 0),
    ];

    for (scheme, host, port) in cases {
        let t = tuple(scheme.as_bytes(), host.as_bytes(), port);
        assert_eq!(t.scheme(), scheme.as_bytes());
        assert_eq!(t.host(), host.as_bytes());
        assert_eq!(t.port(), port);
        assert!(t.is_valid());
        assert_eq!(t, t);
        expect_parsed_urls_equal(&serialized_url(&t), &get_url(&t));
    }
}

#[test]
fn invalid_construction() {
    let _registry = scoped_registry();
    let cases: [(&str, &str, u16); 21] = [
        ("", "", 0),
        ("data", "", 0),
        ("blob", "", 0),
        ("filesystem", "", 0),
        ("http", "", 80),
        ("data", "example.com", 80),
        ("git", "", 0),
        ("git", "example.com", 80),
        ("http", "☃.net", 80),
        ("http\nmore", "example.com", 80),
        ("http\rmore", "example.com", 80),
        ("http\n", "example.com", 80),
        ("http\r", "example.com", 80),
        ("http", "example.com\nnot-example.com", 80),
        ("http", "example.com\rnot-example.com", 80),
        ("http", "example.com\n", 80),
        ("http", "example.com\r", 80),
        ("HTTP", "example.com", 80),
        ("HTTPS", "example.com", 443),
        ("FILE", "example.com", 0),
        ("file", "", 80), // Can't have a port for file: scheme.
    ];

    for (scheme, host, port) in cases {
        let t = tuple(scheme.as_bytes(), host.as_bytes(), port);
        assert_invalid_tuple(&t);
        assert_eq!(t, t);
        expect_parsed_urls_equal(&serialized_url(&t), &get_url(&t));
    }
}

#[test]
fn invalid_construction_with_embedded_nulls() {
    let _registry = scoped_registry();
    // Each case is the bytes of the C++ string with its explicit length.
    let cases: [(&[u8], &[u8], u16); 6] = [
        (b"http\0more", b"example.com", 80),
        (b"http\0", b"example.com", 80),
        (b"\0http", b"example.com", 80),
        (b"http", b"example.com\0not-example.com", 80),
        (b"http", b"example.com\0", 80),
        (b"http", b"\0example.com", 80),
    ];

    for (scheme, host, port) in cases {
        let t = tuple(scheme, host, port);
        assert_invalid_tuple(&t);
        expect_parsed_urls_equal(&serialized_url(&t), &get_url(&t));
    }
}

#[test]
fn gurl_construction() {
    let _registry = scoped_registry();
    let cases: [(&str, &str, &str, u16); 13] = [
        ("http://192.168.9.1/", "http", "192.168.9.1", 80),
        ("http://[2001:db8::1]/", "http", "[2001:db8::1]", 80),
        ("http://☃.net/", "http", "xn--n3h.net", 80),
        ("http://example.com/", "http", "example.com", 80),
        ("http://example.com:123/", "http", "example.com", 123),
        ("https://example.com/", "https", "example.com", 443),
        ("https://example.com:123/", "https", "example.com", 123),
        ("file:///etc/passwd", "file", "", 0),
        ("file://example.com/etc/passwd", "file", "example.com", 0),
        ("http://u:p@example.com/", "http", "example.com", 80),
        ("http://u:p@example.com/path", "http", "example.com", 80),
        ("http://u:p@example.com/path?123", "http", "example.com", 80),
        (
            "http://u:p@example.com/path?123#hash",
            "http",
            "example.com",
            80,
        ),
    ];

    for (input, scheme, host, port) in cases {
        let gurl = url(input);
        assert!(gurl.is_valid(), "{input}");
        let t = SchemeHostPort::from_gurl(&deps(), &gurl);
        assert_eq!(t.scheme(), scheme.as_bytes(), "{input}");
        assert_eq!(t.host(), host.as_bytes(), "{input}");
        assert_eq!(t.port(), port, "{input}");
        assert!(t.is_valid(), "{input}");
        assert_eq!(t, t);
        expect_parsed_urls_equal(&serialized_url(&t), &get_url(&t));
    }
}

#[test]
fn serialization() {
    let _registry = scoped_registry();
    let cases = [
        ("http://192.168.9.1/", "http://192.168.9.1"),
        ("http://[2001:db8::1]/", "http://[2001:db8::1]"),
        ("http://☃.net/", "http://xn--n3h.net"),
        ("http://example.com/", "http://example.com"),
        ("http://example.com:123/", "http://example.com:123"),
        ("https://example.com/", "https://example.com"),
        ("https://example.com:123/", "https://example.com:123"),
        ("file:///etc/passwd", "file://"),
        ("file://example.com/etc/passwd", "file://example.com"),
        ("https://example.com:0/", "https://example.com:0"),
    ];

    for (input, expected) in cases {
        let t = SchemeHostPort::from_gurl(&deps(), &url(input));
        assert_eq!(t.serialize(), expected.as_bytes(), "{input}");
        expect_parsed_urls_equal(&serialized_url(&t), &get_url(&t));
    }
}

#[test]
fn comparison() {
    let _registry = scoped_registry();
    // These tuples are arranged in increasing order.
    let tuples = [
        ("http", "a", 80),
        ("http", "b", 80),
        ("https", "a", 80),
        ("https", "b", 80),
        ("http", "a", 81),
        ("http", "b", 81),
        ("https", "a", 81),
        ("https", "b", 81),
    ];

    for (i, &(scheme, host, port)) in tuples.iter().enumerate() {
        let current = tuple(scheme.as_bytes(), host.as_bytes(), port);
        for (j, &(scheme_j, host_j, port_j)) in tuples.iter().enumerate().skip(i) {
            let to_compare = tuple(scheme_j.as_bytes(), host_j.as_bytes(), port_j);
            assert_eq!(i < j, current < to_compare, "{i} < {j}");
            assert_eq!(j < i, to_compare < current, "{j} < {i}");
        }
    }
}

// Among schemes with a host but no port (SCHEME_WITH_HOST), only file: allows
// an empty host. For the tuples that may have an empty host, GetURL() must
// match the GURL that the tuple serializes to.
#[test]
fn empty_host_gurl_conversion() {
    let _registry = scoped_registry();
    add_standard_scheme("chrome", SchemeType::WithHost).expect("add chrome");
    add_local_scheme("local-nonstandard").expect("add local-nonstandard");

    assert!(!url("chrome:").is_valid());
    assert!(!url("chrome://").is_valid());
    let chrome_tuple = tuple(b"chrome", b"", 0);
    assert!(!chrome_tuple.is_valid());
    assert!(!get_url(&chrome_tuple).is_valid());
    expect_parsed_urls_equal(&serialized_url(&chrome_tuple), &get_url(&chrome_tuple));

    let file_tuple = tuple(b"file", b"", 0);
    assert!(file_tuple.is_valid());
    expect_parsed_urls_equal(&url("file:///"), &get_url(&file_tuple));
    expect_parsed_urls_equal(&serialized_url(&file_tuple), &get_url(&file_tuple));

    let local_tuple = tuple(b"local-nonstandard", b"", 0);
    assert!(local_tuple.is_valid());
    expect_parsed_urls_equal(&serialized_url(&local_tuple), &get_url(&local_tuple));
}

#[test]
fn invalid_scheme_with_android_web_view_hack() {
    let _registry = scoped_registry();
    enable_non_standard_schemes_for_android_web_view().expect("enable");

    let invalid_schemes: [&[u8]; 8] = [
        b"",
        b"\0",
        b"UPPER",
        b"1abc",
        b"bad:scheme",
        b"bad_scheme",
        b"bad scheme",
        b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaA",
    ];
    for scheme in invalid_schemes {
        let t = tuple(scheme, b"", 0);
        assert!(!t.is_valid(), "{scheme:?}");
    }

    for scheme in ["a+b-c.0", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"] {
        let valid = tuple(scheme.as_bytes(), b"", 0);
        assert!(valid.is_valid(), "{scheme}");
        expect_parsed_urls_equal(&serialized_url(&valid), &get_url(&valid));
    }
}

#[test]
fn local_non_standard_scheme_validation() {
    let _registry = scoped_registry();
    add_local_scheme("local-nonstandard").expect("add local-nonstandard");

    // Non-standard schemes are parsed as non-special URLs, which cannot have
    // a port without a host.
    assert!(!tuple(b"local-nonstandard", b"", 123).is_valid());
    assert!(tuple(b"local-nonstandard", b"host", 123).is_valid());

    // Non-empty hosts must be canonical under non-special URL rules.
    assert!(!tuple(b"local-nonstandard", b"\x15", 0).is_valid());
    assert!(!tuple(b"local-nonstandard", b"a/b", 0).is_valid());
    assert!(!tuple(b"local-nonstandard", b"a:b", 0).is_valid());
    assert!(!tuple(b"local-nonstandard", b"a b", 0).is_valid());

    // Test round-tripping of valid host/port pairs.
    let valid_cases: [(&str, u16); 5] = [
        ("", 0),
        ("host", 0),
        ("host", 123),
        ("[::1]", 0),
        ("%1F", 0),
    ];
    for (host, port) in valid_cases {
        let t = tuple(b"local-nonstandard", host.as_bytes(), port);
        assert!(t.is_valid(), "{host}:{port}");
        expect_parsed_urls_equal(&serialized_url(&t), &get_url(&t));
        assert_eq!(t, SchemeHostPort::from_gurl(&deps(), &get_url(&t)));
    }
}

#[test]
fn serialize_port_without_default_port() {
    let _registry = scoped_registry();
    add_standard_scheme("host-port-only", SchemeType::WithHostAndPort).expect("add host-port-only");

    let with_port = tuple(b"host-port-only", b"example.com", 123);
    assert!(with_port.is_valid());
    assert_eq!(with_port.serialize(), b"host-port-only://example.com:123");
    expect_parsed_urls_equal(
        &url("host-port-only://example.com:123/"),
        &get_url(&with_port),
    );
    assert_eq!(
        with_port,
        SchemeHostPort::from_gurl(&deps(), &get_url(&with_port))
    );

    let port_zero = tuple(b"host-port-only", b"example.com", 0);
    assert!(port_zero.is_valid());
    assert_eq!(port_zero.serialize(), b"host-port-only://example.com");
    expect_parsed_urls_equal(&url("host-port-only://example.com/"), &get_url(&port_zero));
    assert_eq!(
        port_zero,
        SchemeHostPort::from_gurl(&deps(), &get_url(&port_zero))
    );
}
