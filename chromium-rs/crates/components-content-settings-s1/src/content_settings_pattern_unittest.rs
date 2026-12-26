// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_settings/core/common/content_settings_pattern_unittest.cc`.

use net_base_s1::registry_controlled_domain::RuleList;
use url_4::scheme_registry::SchemeType as RegistrySchemeType;
use url_4::scheme_registry::{add_standard_scheme, ScopedSchemeRegistryForTests};
use url_s2::gurl::GURL;

use crate::content_settings_pattern::{
    CompareDomains, ContentSettingsPattern, Relation, SchemeType, Scope,
};

/// `GURL(spec)`.
fn gurl(spec: &str) -> GURL {
    url_parse_s1::gurl(spec)
}

/// The schemes of `components_test_suite.cc`.
const NON_WILDCARD_DOMAIN_NON_PORT_SCHEMES: [&str; 6] = [
    "chrome-extension",
    "chrome-search",
    "chrome",
    "chrome-untrusted",
    "devtools",
    "isolated-app",
];

/// The public suffixes that the tests need, in place of the built-in list.
fn suffixes() -> RuleList {
    RuleList::new(
        &["com", "net", "org", "jp", "uk", "co.uk", "ck", "*.ck"],
        &[],
    )
}

/// `Pattern(str)`: a pattern from a specification.
fn pattern(spec: &str) -> ContentSettingsPattern {
    ContentSettingsPattern::from_string(spec)
}

#[test]
fn real_world_patterns() {
    let _registry = setup();
    // This is the place for real world patterns that unveiled bugs.
    assert_eq!("[*.]ikea.com", pattern("[*.]ikea.com").to_string());
}

#[test]
fn gurl_ports() {
    let _registry = setup();
    // Document and verify GURL behavior.
    let mut url = gurl("http://mail.google.com:80");
    assert_eq!(-1, url.int_port());
    assert_eq!(b"", url.get_port().as_slice());

    url = gurl("http://mail.google.com");
    assert_eq!(-1, url.int_port());
    assert_eq!(b"", url.get_port().as_slice());

    url = gurl("https://mail.google.com:443");
    assert_eq!(-1, url.int_port());
    assert_eq!(b"", url.get_port().as_slice());

    url = gurl("https://mail.google.com");
    assert_eq!(-1, url.int_port());
    assert_eq!(b"", url.get_port().as_slice());

    url = gurl("http://mail.google.com");
    assert_eq!(-1, url.int_port());
    assert_eq!(b"", url.get_port().as_slice());
}

#[test]
fn from_url() {
    let _registry = setup();
    // NOTICE: When content settings pattern are created from a GURL the
    // following happens:
    // - If the GURL scheme is "http" the scheme wildcard is used. Otherwise the
    //   GURL scheme is used.
    // - A domain wildcard is added to the GURL host.
    // - A port wildcard is used instead of the schemes default port.
    //   In case of non-default ports the specific GURL port is used.
    let mut pattern = ContentSettingsPattern::from_url(&gurl("http://www.youtube.com"));
    assert!(pattern.is_valid());
    assert_eq!("[*.]www.youtube.com", pattern.to_string());

    // Patterns created from a URL.
    pattern = ContentSettingsPattern::from_url(&gurl("http://www.google.com"));
    assert!(pattern.matches(&gurl("http://www.google.com")));
    assert!(pattern.matches(&gurl("http://foo.www.google.com")));
    assert!(pattern.matches(&gurl("http://www.google.com:80")));
    assert!(pattern.matches(&gurl("http://www.google.com:81")));
    assert!(!pattern.matches(&gurl("https://mail.google.com")));
    assert!(pattern.matches(&gurl("https://www.google.com")));

    pattern = ContentSettingsPattern::from_url(&gurl("http://www.google.com:80"));
    assert!(pattern.matches(&gurl("http://www.google.com")));
    assert!(pattern.matches(&gurl("http://www.google.com:80")));
    assert!(pattern.matches(&gurl("http://www.google.com:81")));

    pattern = ContentSettingsPattern::from_url(&gurl("https://www.google.com:443"));
    assert!(pattern.matches(&gurl("https://www.google.com")));
    assert!(pattern.matches(&gurl("https://foo.www.google.com")));
    assert!(pattern.matches(&gurl("https://www.google.com:443")));
    assert!(!pattern.matches(&gurl("https://www.google.com:444")));
    assert!(!pattern.matches(&gurl("http://www.google.com:443")));

    pattern = ContentSettingsPattern::from_url(&gurl("https://127.0.0.1"));
    assert!(pattern.is_valid());
    assert_eq!("https://127.0.0.1:443", pattern.to_string());

    pattern = ContentSettingsPattern::from_url(&gurl("http://[::1]"));
    assert!(pattern.is_valid());

    pattern = ContentSettingsPattern::from_url(&gurl("file:///foo/bar.html"));
    assert!(pattern.is_valid());
    assert_eq!("file:///foo/bar.html", pattern.to_string());

    // WebUI and other portless schemes shouldn't use domain wildcards.
    pattern = ContentSettingsPattern::from_url(&gurl("chrome://test"));
    assert!(pattern.is_valid());
    assert!(!pattern.matches(&gurl("chrome://foo.test")));

    pattern = ContentSettingsPattern::from_url(&gurl("chrome-untrusted://test"));
    assert!(pattern.is_valid());
    assert!(!pattern.matches(&gurl("chrome-untrusted://foo.test")));

    pattern = ContentSettingsPattern::from_url(&gurl("devtools://devtools"));
    assert!(pattern.is_valid());
    assert!(!pattern.matches(&gurl("devtools://foo.devtools")));

    // Ports should be ignored for portless schemes.
    pattern = ContentSettingsPattern::from_url(&gurl("devtools://devtools"));
    assert!(pattern.matches(&gurl("devtools://devtools:80")));
    assert!(pattern.matches(&gurl("devtools://devtools:81")));

    // Open item (crbug.com/40252232): Including a port with a portless scheme should
    // return an invalid pattern.
    pattern = ContentSettingsPattern::from_url(&gurl("devtools://devtools:80"));
    assert!(pattern.matches(&gurl("devtools://devtools:80")));
    assert!(pattern.matches(&gurl("devtools://devtools:81")));

    // Unknown schemes shouldn't create valid ContentSettingsPatterns.
    pattern = ContentSettingsPattern::from_url(&gurl("invalid://test"));
    assert!(!pattern.is_valid());
}

#[test]
fn filesystem_urls() {
    let _registry = setup();
    let mut pattern = ContentSettingsPattern::from_url(&gurl("http://www.google.com"));
    assert!(pattern.matches(&gurl("filesystem:http://www.google.com/temporary/")));
    assert!(pattern.matches(&gurl("filesystem:http://foo.www.google.com/temporary/")));
    assert!(pattern.matches(&gurl("filesystem:http://www.google.com:80/temporary/")));
    assert!(pattern.matches(&gurl("filesystem:http://www.google.com:81/temporary/")));

    pattern = ContentSettingsPattern::from_url(&gurl("https://www.google.com"));
    assert!(pattern.matches(&gurl("filesystem:https://www.google.com/temporary/")));
    assert!(pattern.matches(&gurl("filesystem:https://www.google.com:443/temporary/")));
    assert!(pattern.matches(&gurl("filesystem:https://foo.www.google.com/temporary/")));
    assert!(!pattern.matches(&gurl("filesystem:https://www.google.com:81/temporary/")));

    // A pattern from a filesystem URLs is equivalent to a pattern from the inner
    // URL of the filesystem URL.
    let pattern2 =
        ContentSettingsPattern::from_url(&gurl("filesystem:https://www.google.com/temporary/"));
    assert_eq!(Relation::Identity, pattern.compare(&pattern2));
    assert_eq!("https://[*.]www.google.com:443", pattern2.to_string());

    // Open item (msramek): Filesystem URLs do not return correct paths. For example,
    // GURL("filesystem:file:///temporary/test.txt").inner_url().path() returns
    // only '/temporary' instead of 'temporary/test.txt'. crbug.com/568110.
    pattern = ContentSettingsPattern::from_url(&gurl("filesystem:file:///temporary/foo/bar"));
    assert!(pattern.matches(&gurl("filesystem:file:///temporary/")));
    assert!(pattern.matches(&gurl("filesystem:file:///temporary/test.txt")));
    assert!(pattern.matches(&gurl("file:///temporary")));
    assert!(!pattern.matches(&gurl("file://foo/bar")));

    let pattern2 =
        ContentSettingsPattern::from_url(&gurl("filesystem:file:///persistent/foo2/bar2"));
    assert_eq!(Relation::DisjointOrderPre, pattern.compare(&pattern2));
    assert_eq!(Relation::DisjointOrderPost, pattern2.compare(&pattern));
}

#[test]
fn from_url_no_wildcard() {
    let _registry = setup();
    // If no port is specifed GURLs always use the default port for the schemes
    // HTTP and HTTPS. Hence a GURL always carries a port specification either
    // explicitly or implicitly. Therefore if a content settings pattern is
    // created from a GURL with no wildcard, specific values are used for the
    // scheme, host and port part of the pattern.
    // Creating content settings patterns from strings behaves different. Pattern
    // parts that are omitted in pattern specifications (strings), are completed
    // with a wildcard.
    let mut pattern = ContentSettingsPattern::from_url_no_wildcard(&gurl("http://www.example.com"));
    assert!(pattern.is_valid());
    assert_eq!("http://www.example.com:80", pattern.to_string());
    assert!(pattern.matches(&gurl("http://www.example.com")));
    assert!(!pattern.matches(&gurl("https://www.example.com")));
    assert!(!pattern.matches(&gurl("http://foo.www.example.com")));

    pattern = ContentSettingsPattern::from_url_no_wildcard(&gurl("https://www.example.com"));
    assert!(pattern.is_valid());
    assert_eq!("https://www.example.com:443", pattern.to_string());
    assert!(!pattern.matches(&gurl("http://www.example.com")));
    assert!(pattern.matches(&gurl("https://www.example.com")));
    assert!(!pattern.matches(&gurl("http://foo.www.example.com")));

    // Pattern for filesystem URLs
    pattern = ContentSettingsPattern::from_url_no_wildcard(&gurl(
        "filesystem:http://www.google.com/temporary/",
    ));
    assert!(pattern.is_valid());
    assert!(pattern.matches(&gurl("http://www.google.com")));
    assert!(!pattern.matches(&gurl("http://foo.www.google.com")));
    assert!(pattern.matches(&gurl("filesystem:http://www.google.com/persistent/")));
    assert!(!pattern.matches(&gurl("filesystem:https://www.google.com/persistent/")));
    assert!(!pattern.matches(&gurl("filesystem:https://www.google.com:81/temporary/")));
    assert!(!pattern.matches(&gurl("filesystem:https://foo.www.google.com/temporary/")));

    pattern = ContentSettingsPattern::from_url_no_wildcard(&gurl("chrome://test"));
    assert!(pattern.is_valid());
    assert!(pattern.matches(&gurl("chrome://test")));

    pattern = ContentSettingsPattern::from_url_no_wildcard(&gurl("chrome-untrusted://test"));
    assert!(pattern.is_valid());
    assert!(pattern.matches(&gurl("chrome-untrusted://test")));

    pattern = ContentSettingsPattern::from_url_no_wildcard(&gurl("devtools://devtools"));
    assert!(pattern.is_valid());
    assert!(pattern.matches(&gurl("devtools://devtools")));
}

#[test]
fn url_to_schemeful_site_pattern() {
    let _registry = setup();
    let graph = suffixes();
    let site = |spec: &str| {
        ContentSettingsPattern::from_url_to_schemeful_site_pattern(&gurl(spec), &graph).to_string()
    };

    // Only uses the eTLD+1 (aka registrable domain)
    assert_eq!("http://[*.]google.com", site("http://mail.google.com"));
    assert_eq!(
        "http://[*.]google.com",
        site("http://www.foo.mail.google.com")
    );
    assert_eq!("http://[*.]google.com", site("http://google.com"));

    // Includes the (right) scheme
    assert_eq!("http://[*.]google.com", site("http://google.com"));
    assert_eq!("https://[*.]google.com", site("https://google.com"));

    // Strips the port
    assert_eq!("http://[*.]google.com", site("http://google.com:3000"));
    assert_eq!("http://[*.]google.com", site("http://google.com:80"));
    assert_eq!("https://[*.]google.com", site("https://google.com:443"));

    // Strips the path
    assert_eq!("http://[*.]google.com", site("http://google.com/example/"));
    assert_eq!(
        "http://[*.]google.com",
        site("http://google.com/example/example.html")
    );

    // Opaque origins shouldn't match anything.
    assert_eq!("", site("data:text/html,<body>Hello World</body>"));

    // This should mirror SchemefulSite which considers file URLs equal, ignoring
    // the path.
    assert_eq!("file:///*", site("file:///foo/bar.html"));

    assert_eq!("https://127.0.0.1", site("https://127.0.0.1:8080"));
    assert_eq!("https://[::1]", site("https://[::1]:8080"));
    assert_eq!("https://localhost", site("https://localhost:3000"));

    // Invalid patterns
    assert!(!ContentSettingsPattern::from_url_to_schemeful_site_pattern(
        &gurl("invalid://test:3000"),
        &graph
    )
    .is_valid());
    assert!(!ContentSettingsPattern::from_url_to_schemeful_site_pattern(
        &gurl("invalid://test.com/path"),
        &graph
    )
    .is_valid());

    // URL patterns that are not currently matched
    assert_eq!("", site("filesystem:http://www.google.com/temporary/"));
    assert_eq!("", site("chrome://test"));
    assert_eq!("", site("devtools://devtools/"));
}

/// The static `wildcard()` goes through a fast path and avoids the builder
/// pattern. Its behavior must be the same.
#[test]
fn valid_wildcard_fast_path() {
    let _registry = setup();
    let mut builder = ContentSettingsPattern::create_builder();
    builder
        .with_scheme_wildcard()
        .with_domain_wildcard()
        .with_port_wildcard()
        .with_path_wildcard();
    let built_wildcard = builder.build();
    assert_eq!(built_wildcard, ContentSettingsPattern::wildcard());
}

#[test]
fn wildcard() {
    let _registry = setup();
    assert!(ContentSettingsPattern::wildcard().is_valid());
    assert!(ContentSettingsPattern::wildcard().matches(&gurl("http://www.google.com")));
    assert!(ContentSettingsPattern::wildcard().matches(&gurl("https://www.google.com")));
    assert!(ContentSettingsPattern::wildcard().matches(&gurl("https://myhost:8080")));
    assert!(ContentSettingsPattern::wildcard().matches(&gurl("file:///foo/bar.txt")));
    assert_eq!("*", ContentSettingsPattern::wildcard().to_string());
    assert_eq!(
        Relation::Identity,
        ContentSettingsPattern::wildcard().compare(&ContentSettingsPattern::wildcard())
    );
}

/// The lines that need non-ASCII host names are left out: their canonical form
/// needs the UTS 46 mapping of ICU, which is not ported (see lib.rs).
#[test]
fn trim_trailing_dots_from_host() {
    let _registry = setup();
    assert!(pattern("www.example.com").is_valid());
    assert!(pattern("www.example.com").matches(&gurl("http://www.example.com")));
    assert!(pattern("www.example.com").matches(&gurl("http://www.example.com.")));
    assert!(pattern("www.example.com").matches(&gurl("http://www.example.com..")));
    assert!(pattern("https://example.com..").matches(&gurl("https://example.com")));
    assert!(pattern("https://example.com").matches(&gurl("https://example.com..")));
    assert!(pattern("www.example.com.").is_valid());
    assert_eq!("www.example.com", pattern("www.example.com.").to_string());
    assert!(pattern("www.example.com.") == pattern("www.example.com"));
    assert!(pattern("www.example.com.") == pattern("www.example.com."));
    assert!(pattern("www.example.com..") == pattern("www.example.com"));
    assert!(pattern("http://www.example.com..") == pattern("http://www.example.com"));
    assert!(pattern(".").is_valid());
    assert_eq!(".", pattern(".").to_string());
    assert!(pattern("http://.").matches(&gurl("http://.")));
    assert!(pattern("a..b").is_valid());
    assert_eq!("a..b", pattern("a..b").to_string());
    assert!(pattern("a..b").matches(&gurl("http://a..b")));
    assert!(pattern("a..b.").is_valid());
    assert_eq!("a..b", pattern("a..b.").to_string());
    assert!(pattern("a..b.").matches(&gurl("http://a..b.")));
    assert!(pattern("..").is_valid()); // Equivalent to Pattern(".").
    assert!(pattern("a..").is_valid()); // Equivalent to Pattern("a").

    // Hosts that end in a numeric label (or punycode resulting in one) are
    // treated as IPv4 addresses per WHATWG URL spec. When preceding labels are
    // non-numeric, they are broken IPv4 addresses and must be rejected even when
    // multiple trailing dots are present.
    assert!(!pattern("example.2").is_valid());
    assert!(!pattern("example.2.").is_valid());
    assert!(!pattern("example.2..").is_valid());

    // Valid patterns with trailing dots that resolve to IPv4.
    assert!(pattern("1..").is_valid());
    assert_eq!("0.0.0.1", pattern("1..").to_string());
    assert!(pattern("1..") == pattern("0.0.0.1"));
}

#[test]
fn from_string_with_no_wildcards() {
    let _registry = setup();
    // HTTP patterns with default port.
    assert!(pattern("http://www.example.com:80").is_valid());
    assert_eq!(
        "http://www.example.com:80",
        pattern("http://www.example.com:80").to_string()
    );
    // HTTP patterns with none default port.
    assert!(pattern("http://www.example.com:81").is_valid());
    assert_eq!(
        "http://www.example.com:81",
        pattern("http://www.example.com:81").to_string()
    );
    // HTTPS patterns with default port.
    assert!(pattern("https://www.example.com:443").is_valid());
    assert_eq!(
        "https://www.example.com:443",
        pattern("https://www.example.com:443").to_string()
    );
    // HTTPS patterns with none default port.
    assert!(pattern("https://www.example.com:8080").is_valid());
    assert_eq!(
        "https://www.example.com:8080",
        pattern("https://www.example.com:8080").to_string()
    );
}

#[test]
fn from_string_file_patterns() {
    let _registry = setup();
    // "/" is an invalid file path.
    assert!(!pattern("file:///").is_valid());
    // Non-empty domains aren't allowed in file patterns.
    assert!(!pattern("file://foo/").is_valid());
    assert!(!pattern("file://localhost/foo/bar/test.html").is_valid());
    assert!(!pattern("file://*").is_valid());
    assert!(!pattern("file://*/").is_valid());
    assert!(!pattern("file://*/*").is_valid());
    assert!(!pattern("file://*/foo/bar/test.html").is_valid());
    assert!(!pattern("file://[*.]/").is_valid());

    // This is the only valid file path wildcard format.
    assert!(pattern("file:///*").is_valid());
    assert_eq!("file:///*", pattern("file:///*").to_string());

    // It matches every file pattern.
    let file_wildcard = pattern("file:///*");
    assert!(file_wildcard.matches(&gurl("file:///tmp/test.html")));
    assert!(file_wildcard.matches(&gurl("file://localhost/tmp/test.html")));

    // Wildcards are not allowed anywhere in the file path.
    assert!(!pattern("file:///f*o/bar/file.html").is_valid());
    assert!(!pattern("file:///*/bar/file.html").is_valid());
    assert!(!pattern("file:///foo/*").is_valid());
    assert!(!pattern("file:///foo/bar/*").is_valid());
    assert!(!pattern("file:///foo/*/file.html").is_valid());
    assert!(!pattern("file:///foo/bar/*.html").is_valid());
    assert!(!pattern("file:///foo/bar/file.*").is_valid());

    // File patterns match URLs with the same path on any host.
    assert!(
        pattern("file:///foo/bar/file.html").matches(&gurl("file://localhost/foo/bar/file.html"))
    );
    assert!(
        pattern("file:///foo/bar/file.html").matches(&gurl("file://example.com/foo/bar/file.html"))
    );
    assert!(
        !pattern("file:///foo/bar/file.html").matches(&gurl("file://localhost/foo/bar/other.html"))
    );
    assert!(!pattern("file:///foo/bar/file.html")
        .matches(&gurl("file://example.com/foo/bar/other.html")));

    let pattern1 = ContentSettingsPattern::from_url(&gurl("file:///tmp/test.html"));
    assert!(pattern1.is_valid());
    assert_eq!("file:///tmp/test.html", pattern1.to_string());
    assert!(pattern1.matches(&gurl("file:///tmp/test.html")));
    assert!(!pattern1.matches(&gurl("file:///tmp/other.html")));
    assert!(!pattern1.matches(&gurl("http://example.org/")));

    let pattern2 = ContentSettingsPattern::from_string("file:///tmp/test.html");
    let pattern3 = ContentSettingsPattern::from_string("file:///tmp/other.html");
    assert_eq!(Relation::Identity, pattern1.compare(&pattern1));
    assert_eq!(Relation::Identity, pattern1.compare(&pattern2));
    assert_eq!(Relation::DisjointOrderPre, pattern1.compare(&pattern3));
    assert_eq!(Relation::DisjointOrderPost, pattern3.compare(&pattern1));
    assert_eq!(Relation::Successor, file_wildcard.compare(&pattern1));
    assert_eq!(Relation::Predecessor, pattern1.compare(&file_wildcard));
}

#[test]
fn from_string_extension_patterns() {
    let _registry = setup();
    assert!(pattern("chrome-extension://peoadpeiejnhkmpaakpnompolbglelel/").is_valid());
    assert_eq!(
        "chrome-extension://peoadpeiejnhkmpaakpnompolbglelel/",
        pattern("chrome-extension://peoadpeiejnhkmpaakpnompolbglelel/").to_string()
    );
    assert!(
        pattern("chrome-extension://peoadpeiejnhkmpaakpnompolbglelel/").matches(&gurl(
            "chrome-extension://peoadpeiejnhkmpaakpnompolbglelel/"
        ))
    );
}

#[test]
fn from_string_isolated_app_patterns() {
    let _registry = setup();
    let spec = "isolated-app://pt2jysa7yu326m2cbu5mce4rrajvguagronrsqwn5dhbaris6eaaaaic/";
    assert!(pattern(spec).is_valid());
    assert_eq!(spec, pattern(spec).to_string());
    assert!(pattern(spec).matches(&gurl(spec)));
}

#[test]
fn from_string_search_patterns() {
    let _registry = setup();
    assert!(pattern("chrome-search://local-ntp/").is_valid());
    assert_eq!(
        "chrome-search://local-ntp/",
        pattern("chrome-search://local-ntp/").to_string()
    );
    assert!(pattern("chrome-search://local-ntp/").matches(&gurl("chrome-search://local-ntp/")));
}

/// Sets up the schemes that `components_test_suite.cc` registers: the standard
/// schemes without a port, and the non-domain wildcard, non-port schemes. The
/// scheme registry is kept per thread, so each test sets it up again.
fn setup() -> ScopedSchemeRegistryForTests {
    let registry = ScopedSchemeRegistryForTests::new();
    for scheme in NON_WILDCARD_DOMAIN_NON_PORT_SCHEMES {
        assert!(add_standard_scheme(scheme, RegistrySchemeType::WithHost).is_ok());
    }
    ContentSettingsPattern::set_non_wildcard_domain_non_port_schemes(
        &NON_WILDCARD_DOMAIN_NON_PORT_SCHEMES,
    );
    registry
}

#[test]
fn from_string_with_ip_addresses() {
    let _registry = setup();
    // IPv4
    assert!(pattern("192.168.0.1").is_valid());
    assert_eq!("192.168.1.1", pattern("192.168.1.1").to_string());
    assert!(pattern("https://192.168.0.1:8080").is_valid());
    assert_eq!(
        "https://192.168.0.1:8080",
        pattern("https://192.168.0.1:8080").to_string()
    );
    // Subdomain wildcards should be only valid for hosts, not for IP addresses.
    assert!(!pattern("[*.]127.0.0.1").is_valid());
    // IPv6
    assert!(pattern("[::1]").is_valid());
    assert_eq!("[::1]", pattern("[::1]").to_string());
    assert!(pattern("https://[::1]:8080").is_valid());
    assert_eq!(
        "https://[::1]:8080",
        pattern("https://[::1]:8080").to_string()
    );
}

#[test]
fn from_string_with_wildcards() {
    let _registry = setup();
    // Creating content settings patterns from strings completes pattern parts
    // that are omitted in pattern specifications (strings) with a wildcard.
    // The wildcard pattern.
    assert!(pattern("*").is_valid());
    assert_eq!("*", pattern("*").to_string());
    assert_eq!(
        Relation::Identity,
        pattern("*").compare(&ContentSettingsPattern::wildcard())
    );

    // Patterns with port wildcard.
    assert!(pattern("http://example.com:*").is_valid());
    assert_eq!(
        "http://example.com",
        pattern("http://example.com:*").to_string()
    );
    assert!(pattern("https://example.com").is_valid());
    assert_eq!(
        "https://example.com",
        pattern("https://example.com").to_string()
    );
    assert!(pattern("*://www.google.com.com:8080").is_valid());
    assert_eq!(
        "www.google.com:8080",
        pattern("*://www.google.com:8080").to_string()
    );
    assert!(pattern("*://www.google.com:8080").matches(&gurl("http://www.google.com:8080")));
    assert!(pattern("*://www.google.com:8080").matches(&gurl("https://www.google.com:8080")));
    assert!(!pattern("*://www.google.com").matches(&gurl("file:///foo/bar.html")));
    assert!(pattern("www.example.com:8080").is_valid());

    // Patterns with port and scheme wildcard.
    assert!(pattern("*://www.example.com:*").is_valid());
    assert_eq!(
        "www.example.com",
        pattern("*://www.example.com:*").to_string()
    );
    assert!(pattern("*://www.example.com").is_valid());
    assert_eq!(
        "www.example.com",
        pattern("*://www.example.com").to_string()
    );
    assert!(pattern("www.example.com:*").is_valid());
    assert_eq!("www.example.com", pattern("www.example.com:*").to_string());
    assert!(pattern("www.example.com").is_valid());
    assert_eq!("www.example.com", pattern("www.example.com").to_string());
    assert!(pattern("www.example.com").matches(&gurl("http://www.example.com/")));
    assert!(!pattern("example.com").matches(&gurl("http://example.org/")));

    // Patterns with domain wildcard.
    assert!(pattern("[*.]example.com").is_valid());
    assert_eq!("[*.]example.com", pattern("[*.]example.com").to_string());
    assert!(pattern("[*.]example.com").matches(&gurl("http://example.com/")));
    assert!(pattern("[*.]example.com").matches(&gurl("http://foo.example.com/")));
    assert!(!pattern("[*.]example.com").matches(&gurl("http://example.org/")));
    assert!(pattern("[*.]google.com:80").matches(&gurl("http://mail.google.com:80")));
    assert!(!pattern("[*.]google.com:80").matches(&gurl("http://mail.google.com:81")));
    assert!(pattern("[*.]google.com:80").matches(&gurl("http://www.google.com")));
    assert!(pattern("[*.]google.com:8080").matches(&gurl("http://mail.google.com:8080")));
    assert!(pattern("[*.]google.com:443").matches(&gurl("https://mail.google.com:443")));
    assert!(pattern("[*.]google.com:443").matches(&gurl("https://www.google.com")));
    assert!(pattern("[*.]google.com:4321").matches(&gurl("https://mail.google.com:4321")));
    assert!(pattern("[*.]example.com").matches(&gurl("http://example.com/")));
    assert!(pattern("[*.]example.com").matches(&gurl("http://www.example.com/")));

    // Patterns with host wildcard
    assert!(pattern("[*.]").is_valid());
    assert!(pattern("http://*").is_valid());
    assert!(pattern("http://[*.]").is_valid());
    assert_eq!("http://*", pattern("http://[*.]").to_string());
    assert!(pattern("http://*:8080").is_valid());
    assert!(pattern("*://*").is_valid());
    assert_eq!("*", pattern("*://*").to_string());
    assert!(!pattern("chrome-extension://*").is_valid());
    assert!(!pattern("isolated-app://*").is_valid());
}

/// The lines with non-ASCII host names are left out: punycode and the
/// UTS 46 mapping of ICU are not ported (see lib.rs).
#[test]
fn from_string_canonicalized() {
    let _registry = setup();
    // File path normalization.
    assert!(pattern("file:///tmp/bar/../test.html").is_valid());
    assert_eq!(
        "file:///tmp/test.html",
        pattern("file:///tmp/bar/../test.html").to_string()
    );
    // Non-ASCII path characters are percent-encoded.
    assert!(pattern("file:///\u{107}ira.html").is_valid());
    assert_eq!(
        "file:///%C4%87ira.html",
        pattern("file:///\u{107}ira.html").to_string()
    );
}

#[test]
fn from_string_web_ui_schemes() {
    let _registry = setup();
    for pattern_str in [
        "chrome://test/",
        "chrome-untrusted://test/",
        "devtools://devtools/",
    ] {
        let pattern = pattern(pattern_str);
        assert!(pattern.is_valid());
        assert_eq!(pattern_str, pattern.to_string());
        assert!(pattern.matches(&gurl(pattern_str)));
    }
}

#[test]
fn to_domain_wildcard_pattern() {
    let _registry = setup();
    let graph = suffixes();
    let domain_wildcard =
        |p: &ContentSettingsPattern| ContentSettingsPattern::to_domain_wildcard_pattern(p, &graph);

    // Patterns with scheme, port and path.
    let mut p = pattern("https://www.google.com:81/temporary/");
    let mut result = domain_wildcard(&p);
    assert!(result.is_valid());
    assert_eq!("[*.]google.com", result.to_string());

    // Pattern with host only.
    p = pattern("www.example.com");
    result = domain_wildcard(&p);
    assert!(result.is_valid());
    assert_eq!("[*.]example.com", result.to_string());

    // Pattern with domain wildcard.
    p = pattern("https://[*.]example.com");
    result = domain_wildcard(&p);
    assert!(result.is_valid());
    assert_eq!("[*.]example.com", result.to_string());

    // Pattern is an ip address.
    p = pattern("1.2.3.4");
    result = domain_wildcard(&p);
    assert!(!result.is_valid());
}

#[test]
fn to_host_only_pattern() {
    let _registry = setup();
    // Patterns with scheme, port and path.
    let mut p = pattern("https://www.google.com:81/temporary/");
    let mut result = ContentSettingsPattern::to_host_only_pattern(&p);
    assert!(result.is_valid());
    assert_eq!("www.google.com", result.to_string());

    // Pattern with host only.
    p = pattern("www.example.com");
    result = ContentSettingsPattern::to_host_only_pattern(&p);
    assert!(result.is_valid());
    assert_eq!("www.example.com", result.to_string());

    // Pattern with domain wildcard.
    p = pattern("https://[*.]example.com");
    result = ContentSettingsPattern::to_host_only_pattern(&p);
    assert!(result.is_valid());
    assert_eq!("[*.]example.com", result.to_string());

    // Pattern is an ip address.
    p = pattern("1.2.3.4");
    result = ContentSettingsPattern::to_host_only_pattern(&p);
    assert!(result.is_valid());
    assert_eq!("1.2.3.4", result.to_string());
}

#[test]
fn has_domain_wildcard() {
    let _registry = setup();
    // Pattern with domain wildcard.
    let mut p = pattern("[*.]example.com");
    assert!(p.has_domain_wildcard());

    // Pattern with host wildcard.
    p = pattern("*");
    assert!(!p.has_domain_wildcard());

    // Patterns with scheme, port and path.
    p = pattern("https://www.google.com:81/temporary/");
    assert!(!p.has_domain_wildcard());
}

#[test]
fn invalid_patterns() {
    let _registry = setup();
    // An empty pattern is returned as an empty string.
    assert!(!ContentSettingsPattern::new().is_valid());
    assert_eq!("", ContentSettingsPattern::new().to_string());

    // Empty pattern string
    assert!(!pattern("").is_valid());
    assert_eq!("", pattern("").to_string());

    // Pattern strings with invalid scheme part.
    assert!(!pattern("ftp://myhost.org").is_valid());
    assert_eq!("", pattern("ftp://myhost.org").to_string());

    // Pattern strings with invalid host part.
    assert!(!pattern("*example.com").is_valid());
    assert_eq!("", pattern("*example.com").to_string());
    assert!(!pattern("example.*").is_valid());
    assert_eq!("", pattern("example.*").to_string());

    assert!(!pattern("*\u{107}ira.com").is_valid());
    assert_eq!("", pattern("*\u{107}ira.com").to_string());
    assert!(!pattern("\u{107}ira.*").is_valid());
    assert_eq!("", pattern("\u{107}ira.*").to_string());

    // Pattern strings with invalid port parts.
    assert!(!pattern("example.com:abc").is_valid());
    assert_eq!("", pattern("example.com:abc").to_string());

    // Invalid file pattern strings.
    assert!(!pattern("file://").is_valid());
    assert_eq!("", pattern("file://").to_string());
}

#[test]
fn unequal_operator() {
    let _registry = setup();
    assert!(pattern("http://www.foo.com") != pattern("http://www.foo.com*"));
    assert!(pattern("http://www.foo.com*") != ContentSettingsPattern::wildcard());
    assert!(pattern("http://www.foo.com") != ContentSettingsPattern::wildcard());
    assert!(pattern("http://www.foo.com") != pattern("www.foo.com"));
    assert!(pattern("http://www.foo.com") != pattern("http://www.foo.com:80"));
    assert!(!(pattern("http://www.foo.com") != pattern("http://www.foo.com")));
    assert!(pattern("http://www.foo.com") == pattern("http://www.foo.com"));
}

#[test]
fn compare() {
    let _registry = setup();
    // Test identical patterns patterns.
    let pattern1 = pattern("http://www.google.com");
    assert_eq!(Relation::Identity, pattern1.compare(&pattern1));
    assert_eq!(
        Relation::Identity,
        pattern("http://www.google.com:80").compare(&pattern("http://www.google.com:80"))
    );
    assert_eq!(
        Relation::Identity,
        pattern("*://[*.]google.com:*").compare(&pattern("*://[*.]google.com:*"))
    );

    let invalid_pattern1 = ContentSettingsPattern::new();
    let invalid_pattern2 = ContentSettingsPattern::from_string("google.com*");

    // Compare invalid patterns.
    assert!(!invalid_pattern1.is_valid());
    assert!(!invalid_pattern2.is_valid());
    assert_eq!(
        Relation::Identity,
        invalid_pattern1.compare(&invalid_pattern2)
    );
    assert!(invalid_pattern1 == invalid_pattern2);

    // Compare a pattern with an IPv4 addresse to a pattern with a domain name.
    assert_eq!(
        Relation::DisjointOrderPost,
        pattern("http://www.google.com").compare(&pattern("127.0.0.1"))
    );
    assert_eq!(
        Relation::DisjointOrderPre,
        pattern("127.0.0.1").compare(&pattern("http://www.google.com"))
    );
    assert!(pattern("127.0.0.1") > pattern("http://www.google.com"));
    assert!(pattern("http://www.google.com") < pattern("127.0.0.1"));

    // Compare a pattern with an IPv6 address to a patterns with a domain name.
    assert_eq!(
        Relation::DisjointOrderPost,
        pattern("http://www.google.com").compare(&pattern("[::1]"))
    );
    assert_eq!(
        Relation::DisjointOrderPre,
        pattern("[::1]").compare(&pattern("http://www.google.com"))
    );
    assert!(pattern("[::1]") > pattern("http://www.google.com"));
    assert!(pattern("http://www.google.com") < pattern("[::1]"));

    // Compare a pattern with an IPv6 addresse to a pattern with an IPv4 addresse.
    assert_eq!(
        Relation::DisjointOrderPre,
        pattern("127.0.0.1").compare(&pattern("[::1]"))
    );
    assert_eq!(
        Relation::DisjointOrderPost,
        pattern("[::1]").compare(&pattern("127.0.0.1"))
    );
    assert!(pattern("[::1]") < pattern("127.0.0.1"));
    assert!(pattern("127.0.0.1") > pattern("[::1]"));

    assert_eq!(
        Relation::DisjointOrderPre,
        pattern("http://www.google.com").compare(&pattern("http://www.youtube.com"))
    );
    assert_eq!(
        Relation::DisjointOrderPre,
        pattern("http://[*.]google.com").compare(&pattern("http://[*.]youtube.com"))
    );
    assert_eq!(
        Relation::DisjointOrderPost,
        pattern("http://[*.]host.com").compare(&pattern("http://[*.]evilhost.com"))
    );
    assert_eq!(
        Relation::DisjointOrderPost,
        pattern("*://www.google.com:80").compare(&pattern("*://www.google.com:8080"))
    );
    assert_eq!(
        Relation::DisjointOrderPre,
        pattern("https://www.google.com:80").compare(&pattern("http://www.google.com:80"))
    );

    // Disjoint patterns preserve the precedence order of the first differing
    // component (host > port > scheme) so that `compare()` defines a strict weak
    // ordering.
    assert_eq!(
        Relation::DisjointOrderPost,
        pattern("http://[*.]google.com:90").compare(&pattern("http://mail.google.com:80"))
    );
    assert_eq!(
        Relation::DisjointOrderPre,
        pattern("http://mail.google.com:80").compare(&pattern("http://[*.]google.com:90"))
    );
    assert_eq!(
        Relation::DisjointOrderPost,
        pattern("https://[*.]google.com:80").compare(&pattern("http://mail.google.com:80"))
    );
    assert_eq!(
        Relation::DisjointOrderPre,
        pattern("http://mail.google.com:80").compare(&pattern("https://[*.]google.com:80"))
    );
    assert_eq!(
        Relation::DisjointOrderPost,
        pattern("https://mail.google.com:*").compare(&pattern("http://mail.google.com:80"))
    );
    assert_eq!(
        Relation::DisjointOrderPre,
        pattern("http://mail.google.com:80").compare(&pattern("https://mail.google.com:*"))
    );

    // Test patterns with different precedences.
    assert_eq!(
        Relation::Predecessor,
        pattern("mail.google.com").compare(&pattern("[*.]google.com"))
    );
    assert_eq!(
        Relation::Successor,
        pattern("[*.]google.com").compare(&pattern("mail.google.com"))
    );
    assert!(pattern("mail.google.com") > pattern("[*.]google.com"));
    assert_eq!(
        Relation::Predecessor,
        pattern("[*.]mail.google.com").compare(&pattern("[*.]google.com"))
    );
    assert_eq!(
        Relation::Successor,
        pattern("[*.]google.com").compare(&pattern("[*.]mail.google.com"))
    );
    assert!(pattern("[*.]mail.google.com") > pattern("[*.]google.com"));
    assert_eq!(
        Relation::Predecessor,
        pattern("mail.google.com:80").compare(&pattern("mail.google.com:*"))
    );
    assert_eq!(
        Relation::Successor,
        pattern("mail.google.com:*").compare(&pattern("mail.google.com:80"))
    );
    assert!(pattern("mail.google.com:80") > pattern("mail.google.com:*"));
    assert_eq!(
        Relation::Predecessor,
        pattern("https://mail.google.com:*").compare(&pattern("*://mail.google.com:*"))
    );
    assert_eq!(
        Relation::Successor,
        pattern("*://mail.google.com:*").compare(&pattern("https://mail.google.com:*"))
    );
    assert_eq!(
        Relation::Predecessor,
        pattern("*://mail.google.com:80").compare(&pattern("https://mail.google.com:*"))
    );
    assert_eq!(
        Relation::Successor,
        pattern("https://mail.google.com:*").compare(&pattern("*://mail.google.com:80"))
    );
}

#[test]
fn compare_strict_weak_ordering() {
    let _registry = setup();
    // Regression checks for triples that previously formed cycles
    // (`a > b > c > a`) because disjoint lower-precedence components overrode
    // the order of higher-precedence components.

    // Host vs port.
    {
        let a = pattern("http://mail.google.com:80");
        let b = pattern("http://mail.google.com:*");
        let c = pattern("http://[*.]google.com:90");
        assert!(a > b);
        assert!(b > c);
        assert!(a > c);
        assert_eq!(Relation::DisjointOrderPre, a.compare(&c));
        assert_eq!(Relation::DisjointOrderPost, c.compare(&a));
    }
    // Host vs scheme.
    {
        let a = pattern("http://mail.google.com:80");
        let b = pattern("*://mail.google.com:80");
        let c = pattern("https://[*.]google.com:80");
        assert!(a > b);
        assert!(b > c);
        assert!(a > c);
        assert_eq!(Relation::DisjointOrderPre, a.compare(&c));
        assert_eq!(Relation::DisjointOrderPost, c.compare(&a));
    }
    // Port vs scheme on the same host.
    {
        let a = pattern("http://mail.google.com:80");
        let b = pattern("*://mail.google.com:80");
        let c = pattern("https://mail.google.com:*");
        assert!(a > b);
        assert!(b > c);
        assert!(a > c);
        assert_eq!(Relation::DisjointOrderPre, a.compare(&c));
        assert_eq!(Relation::DisjointOrderPost, c.compare(&a));
    }
    // Same host bucket with wildcard vs exact host and disjoint ports.
    {
        let a = pattern("http://google.com:80");
        let b = pattern("http://google.com:*");
        let c = pattern("http://[*.]google.com:90");
        assert!(a > b);
        assert!(b > c);
        assert!(a > c);
        assert_eq!(Relation::DisjointOrderPre, a.compare(&c));
        assert_eq!(Relation::DisjointOrderPost, c.compare(&a));
    }
    // File scheme vs wildcard host with specific port.
    {
        let a = pattern("file:///tmp/test.html");
        let b = pattern("http://example.com:*");
        let c = pattern("*://*:80");
        assert!(a > b);
        assert!(b > c);
        assert!(a > c);
        assert_eq!(Relation::DisjointOrderPre, a.compare(&c));
        assert_eq!(Relation::DisjointOrderPost, c.compare(&a));
    }

    // Verify reflexivity, antisymmetry, transitivity, and equivalence
    // substitutivity across a broad corpus of patterns.
    let mut patterns = vec![
        ContentSettingsPattern::new(),
        pattern("invalid://example.com"),
        ContentSettingsPattern::wildcard(),
        pattern("*"),
        pattern("http://*"),
        pattern("https://*"),
        pattern("*:80"),
        pattern("*:90"),
        pattern("http://*:80"),
        pattern("https://*:90"),
        pattern("file:///*"),
        pattern("file:///tmp/a.html"),
        pattern("file:///tmp/b.html"),
        pattern("chrome://test/"),
        pattern("devtools://devtools/"),
        pattern("chrome-extension://peoadpeiejnhkmpaakpnompolbglelel/"),
        pattern("127.0.0.1"),
        pattern("http://127.0.0.1:80"),
        pattern("[::1]"),
        pattern("https://[::1]:443"),
        pattern("http://."),
        pattern("http://a..b"),
        pattern("youtube.com"),
        pattern("[*.]youtube.com"),
        pattern("a.mail.google.com"),
    ];
    for scheme in ["*", "http", "https"] {
        for host in [
            "google.com",
            "[*.]google.com",
            "mail.google.com",
            "[*.]mail.google.com",
        ] {
            for port in ["*", "80", "90"] {
                patterns.push(pattern(&format!("{scheme}://{host}:{port}")));
            }
        }
    }

    let inverse_relation = |r: Relation| match r {
        Relation::DisjointOrderPost => Relation::DisjointOrderPre,
        Relation::Successor => Relation::Predecessor,
        Relation::Identity => Relation::Identity,
        Relation::Predecessor => Relation::Successor,
        Relation::DisjointOrderPre => Relation::DisjointOrderPost,
    };
    for (i, pattern_i) in patterns.iter().enumerate() {
        // Reflexivity / irreflexivity.
        assert_eq!(
            Relation::Identity,
            pattern_i.compare(pattern_i),
            "{pattern_i}"
        );
        assert!(!(pattern_i < pattern_i), "{pattern_i}");
        for pattern_j in &patterns {
            let rij = pattern_i.compare(pattern_j);
            let rji = pattern_j.compare(pattern_i);
            // Antisymmetry.
            assert_eq!(inverse_relation(rij), rji, "{pattern_i} vs {pattern_j}");
            for pattern_k in &patterns {
                let rjk = pattern_j.compare(pattern_k);
                let rik = pattern_i.compare(pattern_k);
                // Transitivity of strict ordering.
                if pattern_i < pattern_j && pattern_j < pattern_k {
                    assert!(
                        pattern_i < pattern_k,
                        "{pattern_i} < {pattern_j} < {pattern_k}"
                    );
                }
                // Equivalence substitutivity.
                if rij == Relation::Identity {
                    assert_eq!(rjk, rik, "{pattern_i} == {pattern_j} vs {pattern_k}");
                }
            }
        }
        let _ = i;
    }

    // Verify ordered associative container integrity in both insertion orders.
    let forward_set: std::collections::BTreeSet<ContentSettingsPattern> =
        patterns.iter().cloned().collect();
    let reverse_set: std::collections::BTreeSet<ContentSettingsPattern> =
        patterns.iter().rev().cloned().collect();
    assert_eq!(forward_set.len(), reverse_set.len());
    for pattern in &patterns {
        assert!(forward_set.contains(pattern), "{pattern}");
        assert!(reverse_set.contains(pattern), "{pattern}");
    }
}

#[test]
fn compare_subdomains() {
    let _registry = setup();
    assert_eq!(
        Relation::Identity,
        pattern("https://[*.]a.b").compare(&pattern("https://[*.]a.b"))
    );
    assert_eq!(
        Relation::Predecessor,
        pattern("https://[*.]b.a.a.a").compare(&pattern("https://[*.]a.a"))
    );
    assert_eq!(
        Relation::Successor,
        pattern("https://[*.]a.a").compare(&pattern("https://[*.]b.a.a.a"))
    );
    assert_eq!(
        Relation::Predecessor,
        pattern("https://[*.]a.b.a.b").compare(&pattern("https://[*.]a.b"))
    );
    assert_eq!(
        Relation::Successor,
        pattern("https://[*.]a.b").compare(&pattern("https://[*.]a.b.a.b"))
    );
    assert_eq!(
        Relation::DisjointOrderPre,
        pattern("https://[*.]a.a").compare(&pattern("https://[*.]b.a.a.b"))
    );
    assert_eq!(
        Relation::DisjointOrderPost,
        pattern("https://[*.]b.a.a.b").compare(&pattern("https://[*.]a.a"))
    );
    assert_eq!(
        Relation::DisjointOrderPre,
        pattern("https://[*.]a.b").compare(&pattern("https://[*.]aa.b"))
    );
    assert_eq!(
        Relation::DisjointOrderPost,
        pattern("https://[*.]aa.b").compare(&pattern("https://[*.]a.b"))
    );
}

#[test]
fn compare_with_wildcard() {
    let _registry = setup();
    assert_eq!(
        Relation::Identity,
        ContentSettingsPattern::wildcard().compare(&ContentSettingsPattern::wildcard())
    );
    assert_eq!(
        Relation::Identity,
        ContentSettingsPattern::wildcard().compare(&pattern("*"))
    );
    assert_eq!(
        Relation::Predecessor,
        pattern("[*.]google.com").compare(&ContentSettingsPattern::wildcard())
    );
    assert_eq!(
        Relation::Predecessor,
        pattern("[*.]google.com").compare(&pattern("*"))
    );
    assert_eq!(
        Relation::Successor,
        ContentSettingsPattern::wildcard().compare(&pattern("[*.]google.com"))
    );
    assert_eq!(
        Relation::Successor,
        pattern("*").compare(&pattern("[*.]google.com"))
    );
    assert_eq!(
        Relation::Predecessor,
        pattern("mail.google.com").compare(&ContentSettingsPattern::wildcard())
    );
    assert_eq!(
        Relation::Predecessor,
        pattern("mail.google.com").compare(&pattern("*"))
    );
    assert_eq!(
        Relation::Successor,
        ContentSettingsPattern::wildcard().compare(&pattern("mail.google.com"))
    );
    assert_eq!(
        Relation::Successor,
        pattern("*").compare(&pattern("mail.google.com"))
    );
}

/// Checks that two URLs are the same, since `GURL` has no equality.
fn assert_gurl_eq(actual: &GURL, expected: &GURL) {
    assert_eq!(actual.is_valid(), expected.is_valid());
    assert_eq!(actual.spec(), expected.spec());
}

#[test]
fn legacy_pattern_support() {
    let _registry = setup();
    assert!(pattern("[*.]example.com").is_valid());
    assert!(pattern("example.com").is_valid());
    assert!(pattern("192.168.0.1").is_valid());
    assert!(pattern("[::1]").is_valid());
    assert!(pattern("file:///tmp/test.html").is_valid());
    assert!(!pattern("*example.com").is_valid());
    assert!(!pattern("example.*").is_valid());
    assert!(pattern("http://example.com").is_valid());
    assert!(pattern("https://example.com").is_valid());
    assert!(pattern("[*.]example.com").matches(&gurl("http://example.com/")));
    assert!(pattern("[*.]example.com").matches(&gurl("http://www.example.com/")));
    assert!(pattern("www.example.com").matches(&gurl("http://www.example.com/")));
    assert!(pattern("file:///tmp/test.html").matches(&gurl("file:///tmp/test.html")));
    assert!(!pattern("").matches(&gurl("http://www.example.com/")));
    assert!(!pattern("[*.]example.com").matches(&gurl("http://example.org/")));
    assert!(!pattern("example.com").matches(&gurl("http://example.org/")));
    assert!(!pattern("file:///tmp/test.html").matches(&gurl("file:///tmp/other.html")));
    assert!(!pattern("file:///tmp/test.html").matches(&gurl("http://example.org/")));
}

/// The lines with non-ASCII host names are left out: punycode and the UTS 46
/// mapping of ICU are not ported (see lib.rs).
#[test]
fn canonicalize_pattern_legacy() {
    let _registry = setup();
    // Basic patterns.
    assert_eq!("[*.]ikea.com", pattern("[*.]ikea.com").to_string());
    assert_eq!("example.com", pattern("example.com").to_string());
    assert_eq!("192.168.1.1", pattern("192.168.1.1").to_string());
    assert_eq!("[::1]", pattern("[::1]").to_string());
    assert_eq!(
        "file:///tmp/file.html",
        pattern("file:///tmp/file.html").to_string()
    );

    // file:/// normalization.
    assert_eq!(
        "file:///tmp/test.html",
        pattern("file:///tmp/bar/../test.html").to_string()
    );

    // Invalid patterns.
    assert_eq!("", pattern("*example.com").to_string());
    assert_eq!("", pattern("example.*").to_string());
    assert_eq!("", pattern("*\u{107}ira.com").to_string());
    assert_eq!("", pattern("\u{107}ira.*").to_string());
}

#[test]
fn schemes() {
    let _registry = setup();
    assert_eq!(
        SchemeType::Http,
        pattern("http://www.example.com").get_scheme_type()
    );
    assert_eq!(
        SchemeType::Https,
        pattern("https://www.example.com").get_scheme_type()
    );
    assert_eq!(
        SchemeType::File,
        pattern("file:///tmp/file.html").get_scheme_type()
    );
    assert_eq!(
        SchemeType::ChromeExtension,
        pattern("chrome-extension://peoadpeiejnhkmpaakpnompolbglelel/").get_scheme_type()
    );
    assert_eq!(
        SchemeType::ChromeSearch,
        pattern("chrome-search://local-ntp/").get_scheme_type()
    );
    assert_eq!(
        SchemeType::Wildcard,
        pattern("192.168.0.1").get_scheme_type()
    );
    assert_eq!(
        SchemeType::Wildcard,
        pattern("www.example.com").get_scheme_type()
    );
    assert_eq!(
        SchemeType::Other,
        pattern("filesystem:http://www.google.com/temporary/").get_scheme_type()
    );
    assert_eq!(
        SchemeType::Chrome,
        pattern("chrome://sample/").get_scheme_type()
    );
    assert_eq!(
        SchemeType::ChromeUntrusted,
        pattern("chrome-untrusted://sample/").get_scheme_type()
    );
    assert_eq!(
        SchemeType::Devtools,
        pattern("devtools://devtools/").get_scheme_type()
    );
    assert_eq!(
        SchemeType::IsolatedApp,
        pattern("isolated-app://pt2jysa7yu326m2cbu5mce4rrajvguagronrsqwn5dhbaris6eaaaaic/")
            .get_scheme_type()
    );
}

#[test]
fn get_scheme() {
    let _registry = setup();
    assert_eq!("https", pattern("https://www.example.com").get_scheme());
    assert_eq!("http", pattern("http://www.example.com").get_scheme());
    assert_eq!("file", pattern("file:///tmp/file.html").get_scheme());
    // A pattern with a scheme wildcard should return an empty string.
    assert_eq!("", pattern("www.example.com").get_scheme());
}

#[test]
fn matches_single_origin() {
    let _registry = setup();
    assert!(!pattern("*").matches_single_origin());
    assert!(!pattern("*://example.com:443").matches_single_origin());
    assert!(!pattern("https://[*.]example.com:443").matches_single_origin());
    assert!(!pattern("https://example.com:*").matches_single_origin());
    assert!(!pattern("*://[*.]example.com:*").matches_single_origin());
    assert!(!pattern("https://*").matches_single_origin());
    assert!(!pattern("file:///*").matches_single_origin());
    assert!(pattern("https://example.com:443").matches_single_origin());
    assert!(pattern("file:///foo/bar/example.txt").matches_single_origin());

    // URL conversion.
    assert!(
        !ContentSettingsPattern::from_url(&gurl("https://example.com")).matches_single_origin()
    );
    assert!(
        ContentSettingsPattern::from_url_no_wildcard(&gurl("https://example.com"))
            .matches_single_origin()
    );
    assert!(
        ContentSettingsPattern::from_url(&gurl("file:///foo/bar/example.txt"))
            .matches_single_origin()
    );
}

#[test]
fn is_wildcard() {
    let _registry = setup();
    assert!(ContentSettingsPattern::wildcard().is_wildcard());
    assert!(pattern("*").is_wildcard());
    assert!(pattern("*://*/*").is_wildcard());
    assert!(!ContentSettingsPattern::new().is_wildcard());
    assert!(!pattern("https://*/*").is_wildcard());
    assert!(!pattern("http://*/*").is_wildcard());
    assert!(!pattern("*:8080").is_wildcard());
    assert!(!pattern("[*.]example.com").is_wildcard());
    assert!(!pattern("https://example.com").is_wildcard());
    assert!(!pattern("file:///*").is_wildcard());
}

#[test]
fn to_representative_url() {
    let _registry = setup();
    assert_gurl_eq(&pattern("*").to_representative_url(), &GURL::default());
    assert_gurl_eq(
        &pattern("https://*").to_representative_url(),
        &GURL::default(),
    );
    assert_gurl_eq(
        &pattern("https://example.com:443").to_representative_url(),
        &gurl("https://example.com"),
    );
    assert_gurl_eq(
        &pattern("https://foo.com:*").to_representative_url(),
        &gurl("https://foo.com"),
    );
    assert_gurl_eq(
        &pattern("*://example.com:443").to_representative_url(),
        &gurl("https://example.com"),
    );
    assert_gurl_eq(
        &pattern("*://example.com:4443").to_representative_url(),
        &gurl("https://example.com:4443"),
    );
    assert_gurl_eq(
        &pattern("https://[*.]example.com:443").to_representative_url(),
        &gurl("https://example.com"),
    );
    assert_gurl_eq(
        &pattern("*://[*.]example.com:*").to_representative_url(),
        &gurl("https://example.com"),
    );
    assert_gurl_eq(
        &pattern("http://example.com").to_representative_url(),
        &gurl("http://example.com"),
    );
    assert_gurl_eq(
        &pattern("http://example.com:8080").to_representative_url(),
        &gurl("http://example.com:8080"),
    );
    assert_gurl_eq(
        &pattern("chrome://settings").to_representative_url(),
        &gurl("chrome://settings"),
    );
    assert_gurl_eq(
        &pattern("file:///*").to_representative_url(),
        &GURL::default(),
    );
    assert_gurl_eq(
        &pattern("file:///foo/bar/example.txt").to_representative_url(),
        &gurl("file:///foo/bar/example.txt"),
    );
}

#[test]
fn compare_domains() {
    let _registry = setup();
    let less = CompareDomains;
    assert!(less.call("a", "b"));
    assert!(!less.call("b", "a"));
    assert!(less.call("a.b", "b"));
    assert!(!less.call("b", "a.b"));
    assert!(less.call("c.b", "b"));
    assert!(!less.call("b", "c.b"));
    assert!(!less.call("c.b", "a.b"));

    // Equal-length domains that are not subdomains of each other: should compare
    // alphabetically (exercises the equal-length fast path).
    assert!(less.call("a.b", "c.d"));
    assert!(!less.call("c.d", "a.b"));
    assert!(!less.call("a.b", "a.b"));

    // Different-length non-subdomain pairs (exercises the single-direction
    // IsSubdomainOf check). "a.c" vs "b" compares rightmost labels "c" > "b".
    assert!(!less.call("a.c", "b"));
    assert!(less.call("b", "a.c"));

    let mut domains = vec!["b", "a", "c.b", "a.b"];
    domains.sort_by(|a, b| {
        if less.call(a, b) {
            std::cmp::Ordering::Less
        } else if less.call(b, a) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    assert_eq!(vec!["a", "a.b", "c.b", "b"], domains);
}

#[test]
fn scope_type() {
    let _registry = setup();
    assert_eq!(
        Scope::OriginScoped,
        pattern("https://www.example.com:443").get_scope()
    );
    assert_eq!(
        Scope::OriginScoped,
        pattern("https://192.168.0.1:8080").get_scope()
    );
    assert_eq!(
        Scope::OriginScoped,
        pattern("https://[::1]:8080").get_scope()
    );
    assert_eq!(
        Scope::WithDomainWildcard,
        pattern("https://[*.]example.com:443").get_scope()
    );
    assert_eq!(
        Scope::WithPortWildcard,
        pattern("https://www.example.com").get_scope()
    );
    assert_eq!(
        Scope::WithPortWildcard,
        pattern("https://192.168.0.1").get_scope()
    );
    assert_eq!(
        Scope::WithPortWildcard,
        pattern("https://[::1]").get_scope()
    );
    assert_eq!(
        Scope::WithSchemeWildcard,
        pattern("www.example.com:443").get_scope()
    );
    assert_eq!(
        Scope::WithSchemeWildcard,
        pattern("192.168.0.1:8080").get_scope()
    );
    assert_eq!(Scope::WithSchemeWildcard, pattern("[::1]:8080").get_scope());
    assert_eq!(
        Scope::WithSchemeAndPortWildcard,
        pattern("www.example.com").get_scope()
    );
    assert_eq!(
        Scope::WithSchemeAndPortWildcard,
        pattern("192.168.0.1").get_scope()
    );
    assert_eq!(
        Scope::WithSchemeAndPortWildcard,
        pattern("[::1]").get_scope()
    );
    assert_eq!(
        Scope::WithDomainAndPortWildcard,
        pattern("https://[*.]example.com").get_scope()
    );
    assert_eq!(
        Scope::WithDomainAndSchemeWildcard,
        pattern("[*.]example.com:443").get_scope()
    );
    assert_eq!(
        Scope::WithDomainAndSchemeAndPortWildcard,
        pattern("[*.]example.com").get_scope()
    );
    assert_eq!(Scope::FullWildcard, pattern("*").get_scope());
    assert_eq!(
        Scope::FullWildcard,
        ContentSettingsPattern::wildcard().get_scope()
    );
    assert_eq!(Scope::CustomScope, pattern("https://*").get_scope());
    assert_eq!(Scope::CustomScope, pattern("*:443").get_scope());
    assert_eq!(Scope::CustomScope, pattern("https://*:443").get_scope());
    assert_eq!(
        Scope::FilePath,
        pattern("file:///tmp/file.html").get_scope()
    );
}
