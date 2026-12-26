// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `components/google/core/common/google_util_unittest.cc`.
//! The `LanguageTag` overloads are not ported, so the tests that use
//! `base::i18n::GetKnownLanguageTag` pass the tag string instead. The
//! `base::test::ScopedFeatureList` is replaced by a change to the
//! `FeatureList` of the fixture.

use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use crate::google_util::{
    append_google_locale_param, append_to_async_query_param,
    command_line_google_base_suggestion_url, command_line_google_base_url, get_google_locale,
    google_search_mode_from_url, is_google_associated_domain_url, is_google_domain_url,
    is_google_home_page_url, is_google_hostname, is_google_search_prewarm_url,
    is_google_search_url, is_youtube_domain_url, starts_with_command_line_google_base_url,
    GoogleSearchMode, PortPermission, SubdomainPermission, GOOGLE_HOMEPAGE_URL,
    IS_VIEWER_GOOGLE_SEARCH_URL, SWITCH_GOOGLE_BASE_SUGGESTION_URL, SWITCH_GOOGLE_BASE_URL,
};
use crate::test_support::GoogleFixture;

const VALID_SEARCH_SCHEMES: [&str; 2] = ["http", "https"];
/// `as_q` is the advanced search query parameter.
const VALID_SEARCH_QUERY_PARAMS: [&str; 2] = ["q", "as_q"];

const ALLOW: SubdomainPermission = SubdomainPermission::AllowSubdomain;
const DISALLOW: SubdomainPermission = SubdomainPermission::DisallowSubdomain;
const DISALLOW_PORTS: PortPermission = PortPermission::DisallowNonStandardPorts;
const ALLOW_PORTS: PortPermission = PortPermission::AllowNonStandardPorts;

fn is_home_page(fixture: &GoogleFixture, url: &str) -> bool {
    is_google_home_page_url(&fixture.env(), &gurl(url))
}

fn is_search(fixture: &GoogleFixture, url: &str) -> bool {
    is_google_search_url(&fixture.env(), &gurl(url))
}

fn starts_with_base_url(fixture: &GoogleFixture, url: &str) -> bool {
    starts_with_command_line_google_base_url(&fixture.env(), &gurl(url))
}

fn google_domain(
    fixture: &GoogleFixture,
    url: &str,
    sub: SubdomainPermission,
    port: PortPermission,
) -> bool {
    is_google_domain_url(&fixture.env(), &gurl(url), sub, port)
}

fn youtube_domain(
    fixture: &GoogleFixture,
    url: &str,
    sub: SubdomainPermission,
    port: PortPermission,
) -> bool {
    is_youtube_domain_url(&fixture.env(), &gurl(url), sub, port)
}

fn spec_of(url: &GURL) -> &[u8] {
    url.spec()
}

#[test]
fn good_home_pages_non_secure() {
    let f = GoogleFixture::new();
    // Valid home page hosts.
    assert!(is_home_page(&f, GOOGLE_HOMEPAGE_URL));
    assert!(is_home_page(&f, "http://google.com"));
    assert!(is_home_page(&f, "http://www.google.com"));
    assert!(is_home_page(&f, "http://www.google.ca"));
    assert!(is_home_page(&f, "http://www.google.co.uk"));
    assert!(is_home_page(&f, "http://www.google.com:80/"));
    // Only the paths /, /webhp, and /ig.* are valid. Query parameters are
    // ignored.
    assert!(is_home_page(&f, "http://www.google.com/"));
    assert!(is_home_page(&f, "http://www.google.com/webhp"));
    assert!(is_home_page(&f, "http://www.google.com/webhp?rlz=TEST"));
    assert!(is_home_page(&f, "http://www.google.com/ig"));
    assert!(is_home_page(&f, "http://www.google.com/ig/foo"));
    assert!(is_home_page(&f, "http://www.google.com/ig?rlz=TEST"));
    assert!(is_home_page(&f, "http://www.google.com/ig/foo?rlz=TEST"));
    // Accepted subdomains.
    assert!(is_home_page(&f, "http://ipv4.google.com/"));
    assert!(is_home_page(&f, "http://ipv6.google.com/"));
    // Trailing dots.
    assert!(is_home_page(&f, "http://ipv4.google.com./"));
    assert!(is_home_page(&f, "http://google.com./"));
}

#[test]
fn good_home_pages_secure() {
    let f = GoogleFixture::new();
    // Valid home page hosts.
    assert!(is_home_page(&f, "https://google.com"));
    assert!(is_home_page(&f, "https://www.google.com"));
    assert!(is_home_page(&f, "https://www.google.ca"));
    assert!(is_home_page(&f, "https://www.google.co.uk"));
    assert!(is_home_page(&f, "https://www.google.com:443/"));
    // Only the paths /, /webhp, and /ig.* are valid. Query parameters are
    // ignored.
    assert!(is_home_page(&f, "https://www.google.com/"));
    assert!(is_home_page(&f, "https://www.google.com/webhp"));
    assert!(is_home_page(&f, "https://www.google.com/webhp?rlz=TEST"));
    assert!(is_home_page(&f, "https://www.google.com/ig"));
    assert!(is_home_page(&f, "https://www.google.com/ig/foo"));
    assert!(is_home_page(&f, "https://www.google.com/ig?rlz=TEST"));
    assert!(is_home_page(&f, "https://www.google.com/ig/foo?rlz=TEST"));
}

#[test]
fn bad_home_pages() {
    let f = GoogleFixture::new();
    assert!(!is_home_page(&f, ""));
    // If specified, only the "www" subdomain is OK.
    assert!(!is_home_page(&f, "http://maps.google.com"));
    assert!(!is_home_page(&f, "http://foo.google.com"));
    // No non-standard port numbers.
    assert!(!is_home_page(&f, "http://www.google.com:1234"));
    assert!(!is_home_page(&f, "https://www.google.com:5678"));
    // Invalid TLDs.
    assert!(!is_home_page(&f, "http://www.google.example"));
    assert!(!is_home_page(&f, "http://www.google.com.example"));
    assert!(!is_home_page(&f, "http://www.google.example.com"));
    assert!(!is_home_page(&f, "http://www.google.ab.cd"));
    assert!(!is_home_page(&f, "http://www.google.uk.qq"));
    // Must be http or https.
    assert!(!is_home_page(&f, "ftp://www.google.com"));
    assert!(!is_home_page(&f, "file://does/not/exist"));
    assert!(!is_home_page(&f, "bad://www.google.com"));
    assert!(!is_home_page(&f, "www.google.com"));
    // Only the paths /, /webhp, and /ig.* are valid.
    assert!(!is_home_page(&f, "http://www.google.com/abc"));
    assert!(!is_home_page(&f, "http://www.google.com/webhpabc"));
    assert!(!is_home_page(&f, "http://www.google.com/webhp/abc"));
    assert!(!is_home_page(&f, "http://www.google.com/abcig"));
    assert!(!is_home_page(&f, "http://www.google.com/webhp/ig"));
    // A search URL should not be identified as a home page URL.
    assert!(!is_home_page(
        &f,
        "http://www.google.com/search?q=something"
    ));
    // Path is case sensitive.
    assert!(!is_home_page(&f, "https://www.google.com/WEBHP"));
    // Only .com subdomain and no www.
    assert!(!is_home_page(&f, "http://ipv4.google.co.uk"));
    assert!(!is_home_page(&f, "http://www.ipv4.google.com"));
}

#[test]
fn good_searches() {
    // The viewer feature is on by default.
    let f = GoogleFixture::new();
    let patterns: &[(&str, &str)] = &[
        // Queries with path "/search" need to have the query parameter in either
        // the url parameter or the hash fragment.
        ("www.google.com/search?", "=something"),
        ("www.google.com/search#", "=something"),
        ("www.google.com/search?name=bob&", "=something"),
        ("www.google.com/search?name=bob#", "=something"),
        ("www.google.com/search?name=bob#age=24&", "=thng"),
        ("www.google.co.uk/search?", "=something"),
        // It's actually valid for both to have the query parameter.
        ("www.google.com/search?", "=something#q=other"),
        // Also valid to have an empty query parameter.
        ("www.google.com/search?", "="),
        // Queries with path "/webhp", "/" or "" need to have the query parameter
        // in the hash fragment.
        ("www.google.com/webhp#", "=something"),
        ("www.google.com/webhp#name=bob&", "=something"),
        ("www.google.com/webhp?name=bob#", "=something"),
        ("www.google.com/webhp?name=bob#age=24&", "=thing"),
        // Viewing a google search card is still considered a search.
        ("www.google.com/viewer/places?", "=something"),
        ("www.google.com/#", "=something"),
        ("www.google.com/#name=bob&", "=something"),
        ("www.google.com/?name=bob#", "=something"),
        ("www.google.com/?name=bob#age=24&", "=something"),
        ("www.google.com#", "=something"),
        ("www.google.com#name=bob&", "=something"),
        ("www.google.com?name=bob#", "=something"),
        ("www.google.com?name=bob#age=24&", "=something"),
        // Google subdomain queries.
        ("ipv4.google.com/search?", "=something"),
        ("ipv4.google.com#name=bob&", "=something"),
        ("ipv6.google.com?name=bob#", "=something"),
        ("ipv6.google.com?name=bob#age=24&", "=something"),
        // Trailing dots in the hosts.
        ("www.google.com./#", "=something"),
        ("www.google.de./#", "=something"),
        ("ipv4.google.com./#", "=something"),
        ("ipv6.google.com./#", "=something"),
    ];
    for &(before, after) in patterns {
        for scheme in VALID_SEARCH_SCHEMES {
            for query_param in VALID_SEARCH_QUERY_PARAMS {
                let url = format!("{scheme}://{before}{query_param}{after}");
                assert!(is_search(&f, &url), "URL = {url}");
            }
        }
    }
}

#[test]
fn good_searches_with_escaped_query_param() {
    let f = GoogleFixture::new();
    let escaped_query_params = [
        "%71",      // 'q' percent-encoded
        "%51",      // 'Q' percent-encoded
        "Q",        // uppercase 'Q'
        "as%5Fq",   // 'as_q' percent-encoded ('_' = %5F)
        "as%5fq",   // 'as_q' percent-encoded lowercase hex
        "AS_Q",     // uppercase 'AS_Q'
        "img%75rl", // 'imgurl' percent-encoded ('u' = %75)
        "%69mgurl", // 'imgurl' percent-encoded ('i' = %69)
        "IMGURL",   // uppercase 'IMGURL'
    ];
    for query_param in escaped_query_params {
        assert!(is_search(
            &f,
            &format!("https://www.google.com/search?{query_param}=term")
        ));
        assert!(is_search(
            &f,
            &format!("https://www.google.com/webhp#{query_param}=term")
        ));
        assert!(is_search(
            &f,
            &format!("https://www.google.com/#{query_param}=term")
        ));
    }
}

#[test]
fn bad_searches() {
    let f = GoogleFixture::new();
    // A home page URL should not be identified as a search URL.
    assert!(!is_search(&f, GOOGLE_HOMEPAGE_URL));
    // Must be http or https.
    assert!(!is_search(&f, "ftp://www.google.com/search?q=something"));
    assert!(!is_search(&f, "file://does/not/exist/search?q=something"));
    assert!(!is_search(&f, "bad://www.google.com/search?q=something"));
    assert!(!is_search(&f, "www.google.com/search?q=something"));
    // Empty URL is invalid.
    assert!(!is_search(&f, ""));
    let patterns = [
        "google.com",
        "www.google.com",
        "www.google.com/search",
        "www.google.com/search?",
    ];
    for pattern in patterns {
        for scheme in VALID_SEARCH_SCHEMES {
            assert!(!is_search(&f, &format!("{scheme}://{pattern}")));
        }
    }
    let patterns_q: &[(&str, &str)] = &[
        // Home page searches without a hash fragment query parameter are invalid.
        ("www.google.com/webhp?", "=something"),
        ("www.google.com/webhp?", "=something#no=good"),
        ("www.google.com/webhp?name=bob&", "=something"),
        ("www.google.com/?", "=something"),
        ("www.google.com?", "=something"),
        // Some paths are outright invalid as searches.
        ("www.google.com/notreal?", "=something"),
        ("www.google.com/chrome?", "=something"),
        ("www.google.com/search/nogood?", "=something"),
        ("www.google.com/webhp/nogood#", "=something"),
        // Case sensitive paths.
        ("www.google.com/SEARCH?", "=something"),
        ("www.google.com/WEBHP#", "=something"),
    ];
    for &(before, after) in patterns_q {
        for scheme in VALID_SEARCH_SCHEMES {
            for query_param in VALID_SEARCH_QUERY_PARAMS {
                let url = format!("{scheme}://{before}{query_param}{after}");
                assert!(!is_search(&f, &url), "URL = {url}");
            }
        }
    }
}

#[test]
fn good_searches_without_viewer() {
    let mut f = GoogleFixture::new();
    f.features.set_enabled(&IS_VIEWER_GOOGLE_SEARCH_URL, false);
    assert!(!is_search(
        &f,
        "https://www.google.com/viewer/places?q=something"
    ));
    assert!(is_search(&f, "https://www.google.com/search?q=something"));
}

#[test]
fn google_domains() {
    let f = GoogleFixture::new();
    // Test some good Google domains (valid TLDs).
    assert!(google_domain(
        &f,
        "http://www.google.com",
        ALLOW,
        DISALLOW_PORTS
    ));
    assert!(google_domain(
        &f,
        "http://google.com",
        ALLOW,
        DISALLOW_PORTS
    ));
    assert!(google_domain(
        &f,
        "http://www.google.ca",
        ALLOW,
        DISALLOW_PORTS
    ));
    assert!(google_domain(
        &f,
        "http://www.google.off.ai",
        ALLOW,
        DISALLOW_PORTS
    ));
    assert!(google_domain(
        &f,
        "http://www.google.com/search?q=thing",
        ALLOW,
        DISALLOW_PORTS
    ));
    assert!(google_domain(
        &f,
        "http://www.google.com/webhp",
        ALLOW,
        DISALLOW_PORTS
    ));
    // Test some bad Google domains (invalid/non-Google TLDs).
    assert!(!google_domain(
        &f,
        "http://www.google.notrealtld",
        ALLOW,
        DISALLOW_PORTS
    ));
    assert!(!google_domain(
        &f,
        "http://www.google.sd",
        ALLOW,
        DISALLOW_PORTS
    ));
    assert!(!google_domain(
        &f,
        "http://www.google.faketld/search?q=q",
        ALLOW,
        DISALLOW_PORTS
    ));
    assert!(!google_domain(
        &f,
        "http://www.yahoo.com",
        ALLOW,
        DISALLOW_PORTS
    ));
    assert!(!google_domain(
        &f,
        "http://www.google.biz.tj",
        ALLOW,
        DISALLOW_PORTS
    ));
    // Test subdomain checks.
    assert!(google_domain(
        &f,
        "http://images.google.com",
        ALLOW,
        DISALLOW_PORTS
    ));
    assert!(!google_domain(
        &f,
        "http://images.google.com",
        DISALLOW,
        DISALLOW_PORTS
    ));
    assert!(google_domain(
        &f,
        "http://google.com",
        DISALLOW,
        DISALLOW_PORTS
    ));
    assert!(google_domain(
        &f,
        "http://www.google.com",
        DISALLOW,
        DISALLOW_PORTS
    ));
    // Port and scheme checks.
    assert!(google_domain(
        &f,
        "http://www.google.com:80",
        DISALLOW,
        DISALLOW_PORTS
    ));
    assert!(!google_domain(
        &f,
        "http://www.google.com:123",
        DISALLOW,
        DISALLOW_PORTS
    ));
    assert!(google_domain(
        &f,
        "https://www.google.com:443",
        DISALLOW,
        DISALLOW_PORTS
    ));
    assert!(!google_domain(
        &f,
        "http://www.google.com:123",
        DISALLOW,
        DISALLOW_PORTS
    ));
    assert!(google_domain(
        &f,
        "http://www.google.com:123",
        DISALLOW,
        ALLOW_PORTS
    ));
    assert!(google_domain(
        &f,
        "https://www.google.com:123",
        DISALLOW,
        ALLOW_PORTS
    ));
    assert!(google_domain(
        &f,
        "http://www.google.com:80",
        DISALLOW,
        ALLOW_PORTS
    ));
    assert!(google_domain(
        &f,
        "https://www.google.com:443",
        DISALLOW,
        ALLOW_PORTS
    ));
    assert!(!google_domain(
        &f,
        "file://www.google.com",
        DISALLOW,
        DISALLOW_PORTS
    ));
    assert!(!google_domain(
        &f,
        "doesnotexist://www.google.com",
        DISALLOW,
        DISALLOW_PORTS
    ));
}

#[test]
fn google_base_url_not_specified() {
    let mut f = GoogleFixture::new();
    // When no command-line flag is specified, no input to
    // starts_with_command_line_google_base_url() should return true.
    assert!(!starts_with_base_url(&f, ""));
    assert!(!starts_with_base_url(&f, "http://www.foo.com/"));
    assert!(!starts_with_base_url(&f, "http://www.google.com/"));
    // By default, none of the is_google_xxx functions should return true for a
    // "foo.com" URL.
    assert!(!is_google_hostname(&f.env(), "www.foo.com", DISALLOW));
    assert!(!google_domain(
        &f,
        "http://www.foo.com/xyz",
        DISALLOW,
        DISALLOW_PORTS
    ));
    assert!(!google_domain(
        &f,
        "https://www.foo.com/",
        DISALLOW,
        DISALLOW_PORTS
    ));
    assert!(!is_home_page(&f, "https://www.foo.com/webhp"));
    assert!(!is_search(&f, "http://www.foo.com/search?q=a"));

    // Override the Google base URL on the command line.
    f.command_line
        .append_switch(SWITCH_GOOGLE_BASE_URL, "http://www.foo.com/");

    // Only URLs which start with exactly the string on the command line should
    // cause starts_with_command_line_google_base_url() to return true.
    assert!(!starts_with_base_url(&f, ""));
    assert!(starts_with_base_url(&f, "http://www.foo.com/"));
    assert!(starts_with_base_url(&f, "http://www.foo.com/abc"));
    assert!(!starts_with_base_url(&f, "https://www.foo.com/"));
    assert!(!starts_with_base_url(&f, "http://www.google.com/"));

    // The various is_google_xxx functions should respect the command-line flag.
    assert!(is_google_hostname(&f.env(), "www.foo.com", DISALLOW));
    assert!(!is_google_hostname(&f.env(), "foo.com", ALLOW));
    assert!(google_domain(
        &f,
        "http://www.foo.com/xyz",
        DISALLOW,
        DISALLOW_PORTS
    ));
    assert!(google_domain(
        &f,
        "https://www.foo.com/",
        DISALLOW,
        DISALLOW_PORTS
    ));
    assert!(is_home_page(&f, "https://www.foo.com/webhp"));
    assert!(!is_home_page(&f, "http://www.foo.com/xyz"));
    assert!(is_search(&f, "http://www.foo.com/search?q=a"));
}

#[test]
fn google_base_url_disallow_query() {
    let mut f = GoogleFixture::new();
    f.command_line
        .append_switch(SWITCH_GOOGLE_BASE_URL, "http://www.foo.com/?q=");
    assert!(!command_line_google_base_url(&f.env()).is_valid());
}

#[test]
fn google_base_url_disallow_ref() {
    let mut f = GoogleFixture::new();
    f.command_line
        .append_switch(SWITCH_GOOGLE_BASE_URL, "http://www.foo.com/#q=");
    assert!(!command_line_google_base_url(&f.env()).is_valid());
}

#[test]
fn google_base_url_fixup() {
    let mut f = GoogleFixture::new();
    f.command_line
        .append_switch(SWITCH_GOOGLE_BASE_URL, "www.foo.com");
    let url = command_line_google_base_url(&f.env());
    assert!(url.is_valid());
    assert_eq!(b"http://www.foo.com/", spec_of(&url));
}

#[test]
fn google_base_suggestion_url_not_specified() {
    let mut f = GoogleFixture::new();
    // By default, none of the is_google_xxx functions should return true for a
    // "foo.com" URL.
    assert!(!command_line_google_base_suggestion_url(&f.env()).is_valid());
    assert!(!is_google_hostname(&f.env(), "www.foo.com", DISALLOW));
    assert!(!google_domain(
        &f,
        "http://www.foo.com/xyz",
        DISALLOW,
        DISALLOW_PORTS
    ));
    assert!(!google_domain(
        &f,
        "https://www.foo.com/",
        DISALLOW,
        DISALLOW_PORTS
    ));
    assert!(!is_home_page(&f, "https://www.foo.com/webhp"));
    assert!(!is_search(&f, "http://www.foo.com/search?q=a"));

    // Override the Google base suggestion URL on the command line.
    f.command_line
        .append_switch(SWITCH_GOOGLE_BASE_SUGGESTION_URL, "http://www.foo.com/");

    // The various is_google_xxx functions should respect the command-line flag.
    assert!(is_google_hostname(&f.env(), "www.foo.com", DISALLOW));
    assert!(!is_google_hostname(&f.env(), "foo.com", ALLOW));
    assert!(google_domain(
        &f,
        "http://www.foo.com/xyz",
        DISALLOW,
        DISALLOW_PORTS
    ));
    assert!(google_domain(
        &f,
        "https://www.foo.com/",
        DISALLOW,
        DISALLOW_PORTS
    ));
    assert!(is_home_page(&f, "https://www.foo.com/webhp"));
    assert!(!is_home_page(&f, "http://www.foo.com/xyz"));
    assert!(is_search(&f, "http://www.foo.com/search?q=a"));
}

#[test]
fn google_base_suggestion_url_disallow_query() {
    let mut f = GoogleFixture::new();
    f.command_line
        .append_switch(SWITCH_GOOGLE_BASE_SUGGESTION_URL, "http://www.foo.com/?q=");
    assert!(!command_line_google_base_suggestion_url(&f.env()).is_valid());
}

#[test]
fn google_base_suggestion_url_disallow_ref() {
    let mut f = GoogleFixture::new();
    f.command_line
        .append_switch(SWITCH_GOOGLE_BASE_SUGGESTION_URL, "http://www.foo.com/#q=");
    assert!(!command_line_google_base_suggestion_url(&f.env()).is_valid());
}

#[test]
fn google_base_suggestion_url_fixup() {
    let mut f = GoogleFixture::new();
    f.command_line
        .append_switch(SWITCH_GOOGLE_BASE_SUGGESTION_URL, "www.foo.com");
    let url = command_line_google_base_suggestion_url(&f.env());
    assert!(url.is_valid());
    assert_eq!(b"http://www.foo.com/", spec_of(&url));
}

#[test]
fn youtube_domains() {
    let f = GoogleFixture::new();
    assert!(youtube_domain(
        &f,
        "http://www.youtube.com",
        ALLOW,
        DISALLOW_PORTS
    ));
    assert!(youtube_domain(
        &f,
        "http://youtube.com",
        ALLOW,
        DISALLOW_PORTS
    ));
    assert!(youtube_domain(
        &f,
        "http://youtube.com/path/main.html",
        ALLOW,
        DISALLOW_PORTS
    ));
    assert!(!youtube_domain(
        &f,
        "http://notyoutube.com",
        ALLOW,
        DISALLOW_PORTS
    ));
    // YouTube Kids is not a youtube domain as it does not use the standard Google
    // auth stack.
    //
    // Regression test for b/247647476
    assert!(!youtube_domain(
        &f,
        "http://www.youtubekids.com",
        ALLOW,
        DISALLOW_PORTS
    ));
    // TLD checks.
    assert!(youtube_domain(
        &f,
        "http://www.youtube.ca",
        ALLOW,
        DISALLOW_PORTS
    ));
    assert!(youtube_domain(
        &f,
        "http://www.youtube.co.uk",
        ALLOW,
        DISALLOW_PORTS
    ));
    assert!(!youtube_domain(
        &f,
        "http://www.youtube.notrealtld",
        ALLOW,
        DISALLOW_PORTS
    ));
    // Non-YouTube TLD.
    assert!(!youtube_domain(
        &f,
        "http://www.youtube.biz.tj",
        ALLOW,
        DISALLOW_PORTS
    ));
    // Subdomain checks.
    assert!(youtube_domain(
        &f,
        "http://images.youtube.com",
        ALLOW,
        DISALLOW_PORTS
    ));
    assert!(!youtube_domain(
        &f,
        "http://images.youtube.com",
        DISALLOW,
        DISALLOW_PORTS
    ));
    // Port and scheme checks.
    assert!(youtube_domain(
        &f,
        "http://www.youtube.com:80",
        DISALLOW,
        DISALLOW_PORTS
    ));
    assert!(youtube_domain(
        &f,
        "https://www.youtube.com:443",
        DISALLOW,
        DISALLOW_PORTS
    ));
    assert!(!youtube_domain(
        &f,
        "http://www.youtube.com:123",
        DISALLOW,
        DISALLOW_PORTS
    ));
    assert!(youtube_domain(
        &f,
        "http://www.youtube.com:123",
        DISALLOW,
        ALLOW_PORTS
    ));
    assert!(!youtube_domain(
        &f,
        "file://www.youtube.com",
        DISALLOW,
        DISALLOW_PORTS
    ));
}

#[test]
fn google_associated_domains() {
    let f = GoogleFixture::new();
    let env = f.env();
    assert!(!is_google_associated_domain_url(&env, &GURL::default()));
    assert!(!is_google_associated_domain_url(&env, &gurl("invalid")));
    assert!(!is_google_associated_domain_url(
        &env,
        &gurl("https://myblog.com.au")
    ));
    // A typical URL for a Google production API.
    assert!(is_google_associated_domain_url(
        &env,
        &gurl("https://myapi-pa.googleapis.com/v1/myservice")
    ));
    // A typical URL for a test instance of a Google API.
    assert!(is_google_associated_domain_url(
        &env,
        &gurl("https://daily0-myapi-pa.sandbox.googleapis.com/v1/myservice")
    ));
    // A Google production API with parameters.
    assert!(is_google_associated_domain_url(
        &env,
        &gurl("https://myapi-pa.googleapis.com/v1/myservice?k1=v1&k2=v2")
    ));
    // A Google test API with parameters.
    assert!(is_google_associated_domain_url(
        &env,
        &gurl("https://daily0-myapi-pa.sandbox.googleapis.com/v1/myservice?k1=v1&k2=v2")
    ));
}

#[test]
fn append_to_async_query_param_test() {
    let f = GoogleFixture::new();
    let env = f.env();
    // Append to plain URL.
    assert_eq!(
        spec_of(&gurl("https://foo.com?async=bar:baz")),
        spec_of(&append_to_async_query_param(
            &env,
            &gurl("https://foo.com"),
            b"bar",
            b"baz"
        ))
    );
    // Append to async param.
    assert_eq!(
        spec_of(&gurl("https://foo.com?async=bar:baz,hello:world")),
        spec_of(&append_to_async_query_param(
            &env,
            &gurl("https://foo.com?async=bar:baz"),
            b"hello",
            b"world"
        ))
    );
    // Append to same async param.
    assert_eq!(
        spec_of(&gurl("https://foo.com?async=bar:baz,bar:buz")),
        spec_of(&append_to_async_query_param(
            &env,
            &gurl("https://foo.com?async=bar:baz"),
            b"bar",
            b"buz"
        ))
    );
}

#[test]
fn google_search_mode() {
    let cases = [
        ("https://www.google.com/", GoogleSearchMode::Web),
        ("https://www.google.com/search?q=foo", GoogleSearchMode::Web),
        (
            "https://www.google.com/search?q=foo&tbm=web",
            GoogleSearchMode::Web,
        ),
        (
            "https://www.google.com/search?q=foo&tbm=isch",
            GoogleSearchMode::Images,
        ),
        (
            "https://www.google.com/search?q=foo&tbm=vid",
            GoogleSearchMode::Videos,
        ),
        (
            "https://www.google.com/search?q=foo&tbm=shop",
            GoogleSearchMode::Shopping,
        ),
        (
            "https://www.google.com/search?q=foo&tbm=flm",
            GoogleSearchMode::Flights,
        ),
        (
            "https://www.google.com/search?q=foo&tbm=bks",
            GoogleSearchMode::Books,
        ),
        (
            "https://www.google.com/search?q=foo&tbm=nws",
            GoogleSearchMode::News,
        ),
        (
            "https://www.google.com/search?q=foo&tbm=lcl",
            GoogleSearchMode::Local,
        ),
        (
            "https://www.google.com/search?q=foo&tbm=invalid",
            GoogleSearchMode::Unknown,
        ),
        (
            "https://www.google.com/search?q=foo&tbm=lcl&tbm=nws",
            GoogleSearchMode::Unknown,
        ),
    ];
    for (url, mode) in cases {
        assert_eq!(google_search_mode_from_url(&gurl(url)), mode, "URL = {url}");
    }
}

#[test]
fn is_google_search_prewarm_url_test() {
    let f = GoogleFixture::new();
    let env = f.env();
    assert!(is_google_search_prewarm_url(
        &env,
        &gurl("https://www.google.com/search/warmup.html")
    ));
    assert!(is_google_search_prewarm_url(
        &env,
        &gurl("https://google.com/search/warmup.html")
    ));
    assert!(is_google_search_prewarm_url(
        &env,
        &gurl("https://www.google.co.uk/search/warmup.html")
    ));
    assert!(is_google_search_prewarm_url(
        &env,
        &gurl("https://www.google.co.jp/search/warmup.html")
    ));
    assert!(is_google_search_prewarm_url(
        &env,
        &gurl("http://www.google.com/search/warmup.html")
    ));
    assert!(!is_google_search_prewarm_url(
        &env,
        &gurl("https://www.google.com/search")
    ));
    assert!(!is_google_search_prewarm_url(
        &env,
        &gurl("https://www.google.com/search?q=test")
    ));
    assert!(!is_google_search_prewarm_url(
        &env,
        &gurl("https://www.google.com/")
    ));
    assert!(!is_google_search_prewarm_url(
        &env,
        &gurl("https://www.example.com/search/warmup.html")
    ));
    assert!(!is_google_search_prewarm_url(
        &env,
        &gurl("https://subdomain.google.com/search/warmup.html")
    ));
}

#[test]
fn get_google_locale_from_language_tag() {
    // Google uses "no" instead of "nb" for Norwegian Bokmal.
    assert_eq!("no", get_google_locale("nb"));
    // Other language tags are returned unchanged.
    assert_eq!("no", get_google_locale("no"));
    assert_eq!("en-US", get_google_locale("en-US"));
}

#[test]
fn append_google_locale_param_from_language_tag() {
    let f = GoogleFixture::new();
    let env = f.env();
    assert_eq!(
        spec_of(&gurl("http://www.google.com/?hl=no")),
        spec_of(&append_google_locale_param(
            &env,
            &gurl("http://www.google.com"),
            "nb"
        ))
    );
    assert_eq!(
        spec_of(&gurl("http://www.google.com/?foo=bar&hl=en-US")),
        spec_of(&append_google_locale_param(
            &env,
            &gurl("http://www.google.com/?foo=bar"),
            "en-US"
        ))
    );
}
