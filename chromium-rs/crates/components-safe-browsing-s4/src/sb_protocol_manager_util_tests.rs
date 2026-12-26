// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `sb_protocol_manager_util`, from
//! `sb_protocol_manager_util_unittest.cc`.

use super::*;
use std::cell::Cell;

use chromium_base::token::TestRandom;
use components_safe_browsing_s1::sb_protocol_config::SbProtocolConfig;
use crypto_s1::reference::ReferencePrimitives;
use net_base_s1::registry_controlled_domain::RuleList;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use url_parse_s1::gurl;

const CLIENT: &str = "unittest";
const APP_VER: &str = "1.0";
const KEY_PARAM: &str = "test_key_param";

/// `GetTestSBProtocolConfig()`.
fn test_config(disable_auto_update: bool) -> SbProtocolConfig {
    SbProtocolConfig::new(CLIENT, disable_auto_update, KEY_PARAM, APP_VER)
}

/// The public suffixes that the tests need. `appspot.com` is a private
/// registry, so it is not a suffix when private registries are excluded.
fn registry() -> RuleList {
    RuleList::new(
        &["com", "net", "org", "edu", "uk", "co.uk", "ca"],
        &["appspot.com"],
    )
}

/// The feature list with or without `LOCAL_LISTS_USE_S_BV5`.
fn features(v5: bool) -> FeatureList {
    let mut list = FeatureList::default();
    list.set_enabled(&LOCAL_LISTS_USE_S_BV5, v5);
    list
}

/// Converts the byte vectors to strings, for readable comparisons.
fn strs(values: &[Vec<u8>]) -> Vec<String> {
    values
        .iter()
        .map(|v| String::from_utf8_lossy(v).into_owned())
        .collect()
}

fn sha256_of(text: &str) -> Vec<u8> {
    sha256(&ReferencePrimitives, text.as_bytes()).to_vec()
}

#[test]
fn test_back_off_logic() {
    let random = TestRandom(Cell::new(0x0123_4567_89ab_cdef));
    let mut error_count = 0usize;
    let mut back_off_multiplier = 1usize;

    // 1 error.
    let mut next = SbProtocolManagerUtil::get_next_back_off_interval(
        &mut error_count,
        &mut back_off_multiplier,
        &random,
    );
    assert_eq!(1, error_count);
    assert_eq!(1, back_off_multiplier);
    assert!(TimeDelta::from_minutes(15) <= next);
    assert!(TimeDelta::from_minutes(30) >= next);

    // 2 errors.
    next = SbProtocolManagerUtil::get_next_back_off_interval(
        &mut error_count,
        &mut back_off_multiplier,
        &random,
    );
    assert_eq!(2, error_count);
    assert_eq!(2, back_off_multiplier);
    assert!(TimeDelta::from_minutes(30) <= next);
    assert!(TimeDelta::from_minutes(60) >= next);

    // 3 errors.
    next = SbProtocolManagerUtil::get_next_back_off_interval(
        &mut error_count,
        &mut back_off_multiplier,
        &random,
    );
    assert_eq!(3, error_count);
    assert_eq!(4, back_off_multiplier);
    assert!(TimeDelta::from_minutes(60) <= next);
    assert!(TimeDelta::from_minutes(120) >= next);

    // 4 errors.
    next = SbProtocolManagerUtil::get_next_back_off_interval(
        &mut error_count,
        &mut back_off_multiplier,
        &random,
    );
    assert_eq!(4, error_count);
    assert_eq!(8, back_off_multiplier);
    assert!(TimeDelta::from_minutes(120) <= next);
    assert!(TimeDelta::from_minutes(240) >= next);

    // 5 errors.
    next = SbProtocolManagerUtil::get_next_back_off_interval(
        &mut error_count,
        &mut back_off_multiplier,
        &random,
    );
    assert_eq!(5, error_count);
    assert_eq!(16, back_off_multiplier);
    assert!(TimeDelta::from_minutes(240) <= next);
    assert!(TimeDelta::from_minutes(480) >= next);

    // 6 errors.
    next = SbProtocolManagerUtil::get_next_back_off_interval(
        &mut error_count,
        &mut back_off_multiplier,
        &random,
    );
    assert_eq!(6, error_count);
    assert_eq!(32, back_off_multiplier);
    assert!(TimeDelta::from_minutes(480) <= next);
    assert!(TimeDelta::from_minutes(960) >= next);

    // 7 errors.
    next = SbProtocolManagerUtil::get_next_back_off_interval(
        &mut error_count,
        &mut back_off_multiplier,
        &random,
    );
    assert_eq!(7, error_count);
    assert_eq!(64, back_off_multiplier);
    assert!(TimeDelta::from_minutes(960) <= next);
    assert!(TimeDelta::from_minutes(1920) >= next);

    // 8 errors, reached max backoff.
    next = SbProtocolManagerUtil::get_next_back_off_interval(
        &mut error_count,
        &mut back_off_multiplier,
        &random,
    );
    assert_eq!(8, error_count);
    assert_eq!(128, back_off_multiplier);
    assert_eq!(TimeDelta::from_hours(24), next);

    // 9 errors, reached max backoff and multiplier capped.
    next = SbProtocolManagerUtil::get_next_back_off_interval(
        &mut error_count,
        &mut back_off_multiplier,
        &random,
    );
    assert_eq!(9, error_count);
    assert_eq!(128, back_off_multiplier);
    assert_eq!(TimeDelta::from_hours(24), next);
}

#[test]
fn test_get_request_url_and_update_headers() {
    let mut headers = HttpRequestHeaders::new();
    let gurl_value = SbProtocolManagerUtil::get_request_url_and_headers(
        b"request_base64",
        b"someMethod",
        &test_config(false),
        &mut headers,
    );
    let expected_url = "https://safebrowsing.googleapis.com/v4/someMethod?\
        $req=request_base64&$ct=application/x-protobuf&key=test_key_param";
    assert_eq!(expected_url.as_bytes(), gurl_value.spec());
    assert_eq!(
        Some(b"POST".to_vec()),
        headers.get_header(b"X-HTTP-Method-Override")
    );
}

#[test]
fn url_parsing_v4() {
    url_parsing(false);
}

#[test]
fn url_parsing_v5() {
    url_parsing(true);
}

/// `UrlParsing`, with `LOCAL_LISTS_USE_S_BV5` set to `v5`.
fn url_parsing(v5: bool) {
    let features = features(v5);
    let registry = registry();
    let mut hosts = Vec::new();
    let mut paths = Vec::new();

    let mut url = gurl("http://a.b.c/1/2.html?param=1");
    SbProtocolManagerUtil::generate_hosts_to_check(&features, &url, &mut hosts, &registry);
    SbProtocolManagerUtil::generate_paths_to_check(&url, &mut paths);
    assert_eq!(hosts.len(), 2);
    assert_eq!(paths.len(), 4);
    assert_eq!(strs(&hosts), ["b.c", "a.b.c"]);
    let paths_s = strs(&paths);
    assert!(paths_s.contains(&"/1/2.html?param=1".to_string()));
    assert!(paths_s.contains(&"/1/2.html".to_string()));
    assert!(paths_s.contains(&"/1/".to_string()));
    assert!(paths_s.contains(&"/".to_string()));

    url = gurl("http://a.b.c.d.e.f.g/1.html");
    SbProtocolManagerUtil::generate_hosts_to_check(&features, &url, &mut hosts, &registry);
    SbProtocolManagerUtil::generate_paths_to_check(&url, &mut paths);
    assert_eq!(hosts.len(), 5);
    assert_eq!(paths.len(), 2);
    assert_eq!(
        strs(&hosts),
        ["f.g", "e.f.g", "d.e.f.g", "c.d.e.f.g", "a.b.c.d.e.f.g"]
    );
    let paths_s = strs(&paths);
    assert!(paths_s.contains(&"/1.html".to_string()));
    assert!(paths_s.contains(&"/".to_string()));

    url = gurl("http://a.b/saw-cgi/eBayISAPI.dll/");
    SbProtocolManagerUtil::generate_paths_to_check(&url, &mut paths);
    assert_eq!(paths.len(), 3);
    let paths_s = strs(&paths);
    assert!(paths_s.contains(&"/saw-cgi/eBayISAPI.dll/".to_string()));
    assert!(paths_s.contains(&"/saw-cgi/".to_string()));
    assert!(paths_s.contains(&"/".to_string()));

    url = gurl("http://maps.google.example.com/1");
    SbProtocolManagerUtil::generate_hosts_to_check(&features, &url, &mut hosts, &registry);
    assert_eq!(hosts.len(), 3);
    assert_eq!(
        strs(&hosts),
        [
            "example.com",
            "google.example.com",
            "maps.google.example.com"
        ]
    );

    url = gurl("http://some.example.co.uk/1");
    SbProtocolManagerUtil::generate_hosts_to_check(&features, &url, &mut hosts, &registry);
    if v5 {
        assert_eq!(hosts.len(), 2);
        assert_eq!(strs(&hosts), ["example.co.uk", "some.example.co.uk"]);
    } else {
        assert_eq!(hosts.len(), 3);
        assert_eq!(
            strs(&hosts),
            ["co.uk", "example.co.uk", "some.example.co.uk"]
        );
    }

    url = gurl("http://a.b.c.d.e.f.co.uk/1");
    SbProtocolManagerUtil::generate_hosts_to_check(&features, &url, &mut hosts, &registry);
    assert_eq!(hosts.len(), 5);
    if v5 {
        assert_eq!(
            strs(&hosts),
            [
                "f.co.uk",
                "e.f.co.uk",
                "d.e.f.co.uk",
                "c.d.e.f.co.uk",
                "a.b.c.d.e.f.co.uk"
            ]
        );
    } else {
        assert_eq!(
            strs(&hosts),
            [
                "co.uk",
                "f.co.uk",
                "e.f.co.uk",
                "d.e.f.co.uk",
                "a.b.c.d.e.f.co.uk"
            ]
        );
    }

    url = gurl("http://example.com/1");
    SbProtocolManagerUtil::generate_hosts_to_check(&features, &url, &mut hosts, &registry);
    assert_eq!(strs(&hosts), ["example.com"]);

    url = gurl("http://localhost/1");
    SbProtocolManagerUtil::generate_hosts_to_check(&features, &url, &mut hosts, &registry);
    assert_eq!(strs(&hosts), ["localhost"]);

    // An internal registry does not count as the eTLD, so appspot.com is the
    // eTLD+1 for v5.
    url = gurl("http://a.foo.appspot.com/1");
    SbProtocolManagerUtil::generate_hosts_to_check(&features, &url, &mut hosts, &registry);
    assert_eq!(hosts.len(), 3);
    assert_eq!(
        strs(&hosts),
        ["appspot.com", "foo.appspot.com", "a.foo.appspot.com"]
    );

    // A case where it is not in the registry at all, so v5 falls back to the
    // TLD+1.
    url = gurl("http://a.b.c.domain.test/1");
    SbProtocolManagerUtil::generate_hosts_to_check(&features, &url, &mut hosts, &registry);
    assert_eq!(hosts.len(), 4);
    assert_eq!(
        strs(&hosts),
        [
            "domain.test",
            "c.domain.test",
            "b.c.domain.test",
            "a.b.c.domain.test"
        ]
    );

    url = gurl("http://co.uk/1");
    SbProtocolManagerUtil::generate_hosts_to_check(&features, &url, &mut hosts, &registry);
    assert_eq!(strs(&hosts), ["co.uk"]);

    // Case that is not canonicalized initially.
    url = gurl("http://a.b.example.com./1");
    SbProtocolManagerUtil::generate_hosts_to_check(&features, &url, &mut hosts, &registry);
    assert_eq!(hosts.len(), 3);
    assert_eq!(
        strs(&hosts),
        ["example.com", "b.example.com", "a.b.example.com"]
    );

    // Another case that is not canonicalized initially.
    url = gurl("http://.a.co.uk/1");
    SbProtocolManagerUtil::generate_hosts_to_check(&features, &url, &mut hosts, &registry);
    if v5 {
        assert_eq!(strs(&hosts), ["a.co.uk"]);
    } else {
        assert_eq!(strs(&hosts), ["co.uk", "a.co.uk"]);
    }

    // Host containing '*' (which GURL escapes to "%2A", while Safe Browsing
    // canonicalization unescapes it back to '*') and '%20' (which Safe Browsing
    // canonicalization keeps escaped as "%20").
    url = gurl("http://a.%20b*c.co.uk/1");
    SbProtocolManagerUtil::generate_hosts_to_check(&features, &url, &mut hosts, &registry);
    if v5 {
        assert_eq!(strs(&hosts), ["%20b*c.co.uk", "a.%20b*c.co.uk"]);
    } else {
        assert_eq!(strs(&hosts), ["co.uk", "%20b*c.co.uk", "a.%20b*c.co.uk"]);
    }
}

#[test]
fn non_canonicalizable_urls_v4() {
    non_canonicalizable_urls(false);
}

#[test]
fn non_canonicalizable_urls_v5() {
    non_canonicalizable_urls(true);
}

/// `NonCanonicalizableUrls`, with `LOCAL_LISTS_USE_S_BV5` set to `v5`.
fn non_canonicalizable_urls(v5: bool) {
    struct TestCase {
        url: &'static str,
        expected_is_standard: bool,
        expected_has_host: bool,
    }
    let tests = [
        TestCase {
            url: "https://./",
            expected_is_standard: true,
            expected_has_host: true,
        },
        TestCase {
            url: "https://./Foo.Bar/baz",
            expected_is_standard: true,
            expected_has_host: true,
        },
        TestCase {
            url: "http://.../Foo.Bar/baz?q=1",
            expected_is_standard: true,
            expected_has_host: true,
        },
        TestCase {
            url: "https://.:8080/Foo.Bar",
            expected_is_standard: true,
            expected_has_host: true,
        },
        TestCase {
            url: "file:///Foo.Bar/baz",
            expected_is_standard: true,
            expected_has_host: false,
        },
        TestCase {
            url: "file://example.com/Foo.Bar/baz",
            expected_is_standard: true,
            expected_has_host: true,
        },
        TestCase {
            url: "file://1.2.3.4/Foo.Bar",
            expected_is_standard: true,
            expected_has_host: true,
        },
        TestCase {
            url: "file://..localhost../C:/Foo.Bar",
            expected_is_standard: true,
            expected_has_host: true,
        },
        TestCase {
            url: "filesystem:https://example.com/temporary/Foo.Bar",
            expected_is_standard: true,
            expected_has_host: false,
        },
        TestCase {
            url: "git://Example.Com/Foo.Bar",
            expected_is_standard: false,
            expected_has_host: true,
        },
    ];
    let registry = registry();
    let features = features(v5);
    for test in &tests {
        let url = gurl(test.url);
        assert!(url.is_valid(), "{}", test.url);
        assert_eq!(url.is_standard(), test.expected_is_standard, "{}", test.url);
        assert_eq!(url.has_host(), test.expected_has_host, "{}", test.url);

        // Pre-populate outputs to verify they are left unchanged.
        let mut canonicalized_hostname = b"existing_host".to_vec();
        let mut canonicalized_path = b"/existing_path".to_vec();
        let mut canonicalized_query = b"existing_query".to_vec();
        SbProtocolManagerUtil::canonicalize_url(
            &url,
            Some(&mut canonicalized_hostname),
            Some(&mut canonicalized_path),
            Some(&mut canonicalized_query),
        );
        assert_eq!(canonicalized_hostname, b"existing_host");
        assert_eq!(canonicalized_path, b"/existing_path");
        assert_eq!(canonicalized_query, b"existing_query");

        let mut full_hashes: Vec<FullHashStr> = vec![b"existing_hash".to_vec()];
        SbProtocolManagerUtil::url_to_full_hashes(
            &features,
            &ReferencePrimitives,
            &url,
            &mut full_hashes,
            &registry,
        );
        assert_eq!(full_hashes, vec![b"existing_hash".to_vec()], "{}", test.url);
    }
}

#[test]
fn url_to_full_hashes_canonicalizable_edge_cases_v4() {
    url_to_full_hashes_canonicalizable_edge_cases(false);
}

#[test]
fn url_to_full_hashes_canonicalizable_edge_cases_v5() {
    url_to_full_hashes_canonicalizable_edge_cases(true);
}

/// `UrlToFullHashes_CanonicalizableEdgeCases`, with `LOCAL_LISTS_USE_S_BV5` set
/// to `v5`.
fn url_to_full_hashes_canonicalizable_edge_cases(v5: bool) {
    let features = features(v5);
    let registry = registry();
    let mut ip_hashes = Vec::new();
    SbProtocolManagerUtil::url_to_full_hashes(
        &features,
        &ReferencePrimitives,
        &gurl("http://1.2.3.4/Foo.Bar"),
        &mut ip_hashes,
        &registry,
    );
    ip_hashes.sort();
    let mut expected_ip = vec![sha256_of("1.2.3.4/"), sha256_of("1.2.3.4/Foo.Bar")];
    expected_ip.sort();
    assert_eq!(ip_hashes, expected_ip);

    let mut dotted_host_hashes = Vec::new();
    SbProtocolManagerUtil::url_to_full_hashes(
        &features,
        &ReferencePrimitives,
        &gurl("https://..example.com../Foo.Bar"),
        &mut dotted_host_hashes,
        &registry,
    );
    dotted_host_hashes.sort();
    let mut expected_dotted = vec![sha256_of("example.com/"), sha256_of("example.com/Foo.Bar")];
    expected_dotted.sort();
    assert_eq!(dotted_host_hashes, expected_dotted);
}

/// `CanonicalizeUrl`: the canonical host, path and query of each URL.
#[test]
fn canonicalize_url() {
    struct TestCase {
        input_url: &'static str,
        expected_hostname: &'static str,
        expected_path: &'static str,
        expected_query: &'static str,
    }
    let tests = [
        TestCase { input_url: "http://host/%25%32%35", expected_hostname: "host", expected_path: "/%25", expected_query: "" },
        TestCase { input_url: "http://host/%25%32%35%25%32%35", expected_hostname: "host", expected_path: "/%25%25", expected_query: "" },
        TestCase { input_url: "http://host/%2525252525252525", expected_hostname: "host", expected_path: "/%25", expected_query: "" },
        TestCase { input_url: "http://host/asdf%25%32%35asd", expected_hostname: "host", expected_path: "/asdf%25asd", expected_query: "" },
        TestCase { input_url: "http://host/%%%25%32%35asd%%", expected_hostname: "host", expected_path: "/%25%25%25asd%25%25", expected_query: "" },
        TestCase { input_url: "http://host/%%%25%32%35asd%%", expected_hostname: "host", expected_path: "/%25%25%25asd%25%25", expected_query: "" },
        TestCase { input_url: "http://www.google.com/", expected_hostname: "www.google.com", expected_path: "/", expected_query: "" },
        TestCase {
            input_url: "http://%31%36%38%2e%31%38%38%2e%39%39%2e%32%36/%2E%73%65%63%75%72%65/%77%77%77%2E%65%62%61%79%2E%63%6F%6D/",
            expected_hostname: "168.188.99.26",
            expected_path: "/.secure/www.ebay.com/",
            expected_query: "",
        },
        TestCase {
            input_url: "http://195.127.0.11/uploads/%20%20%20%20/.verify/.eBaysecure=updateuserdataxplimnbqmn-xplmvalidateinfoswqpcmlx=hgplmcx/",
            expected_hostname: "195.127.0.11",
            expected_path: "/uploads/%20%20%20%20/.verify/.eBaysecure=updateuserdataxplimnbqmn-xplmvalidateinfoswqpcmlx=hgplmcx/",
            expected_query: "",
        },
        TestCase {
            input_url: "http://host.com/%257Ea%2521b%2540c%2523d%2524e%25f%255E00%252611%252A22%252833%252944_55%252B",
            expected_hostname: "host.com",
            expected_path: "/~a!b@c%23d$e%25f^00&11*22(33)44_55+",
            expected_query: "",
        },
        TestCase { input_url: "http://3279880203/blah", expected_hostname: "195.127.0.11", expected_path: "/blah", expected_query: "" },
        TestCase { input_url: "http://www.google.com/blah/..", expected_hostname: "www.google.com", expected_path: "/", expected_query: "" },
        TestCase { input_url: "http://www.google.com/blah#fraq", expected_hostname: "www.google.com", expected_path: "/blah", expected_query: "" },
        TestCase { input_url: "http://www.GOOgle.com/", expected_hostname: "www.google.com", expected_path: "/", expected_query: "" },
        TestCase { input_url: "http://www.google.com.../", expected_hostname: "www.google.com", expected_path: "/", expected_query: "" },
        TestCase { input_url: "http://www.google.com/q?", expected_hostname: "www.google.com", expected_path: "/q", expected_query: "" },
        TestCase { input_url: "http://www.google.com/q?r?", expected_hostname: "www.google.com", expected_path: "/q", expected_query: "r?" },
        TestCase { input_url: "http://www.google.com/q?r?s", expected_hostname: "www.google.com", expected_path: "/q", expected_query: "r?s" },
        TestCase { input_url: "http://evil.com/foo#bar#baz", expected_hostname: "evil.com", expected_path: "/foo", expected_query: "" },
        TestCase { input_url: "http://evil.com/foo;", expected_hostname: "evil.com", expected_path: "/foo;", expected_query: "" },
        TestCase { input_url: "http://evil.com/foo?bar;", expected_hostname: "evil.com", expected_path: "/foo", expected_query: "bar;" },
        TestCase { input_url: "http://notrailingslash.com", expected_hostname: "notrailingslash.com", expected_path: "/", expected_query: "" },
        TestCase { input_url: "http://www.gotaport.com:1234/", expected_hostname: "www.gotaport.com", expected_path: "/", expected_query: "" },
        TestCase { input_url: "  http://www.google.com/  ", expected_hostname: "www.google.com", expected_path: "/", expected_query: "" },
        TestCase { input_url: "http:// leadingspace.com/", expected_hostname: "%20leadingspace.com", expected_path: "/", expected_query: "" },
        TestCase { input_url: "http://%20leadingspace.com/", expected_hostname: "%20leadingspace.com", expected_path: "/", expected_query: "" },
        TestCase { input_url: "https://www.securesite.com/", expected_hostname: "www.securesite.com", expected_path: "/", expected_query: "" },
        TestCase { input_url: "http://host.com/ab%23cd", expected_hostname: "host.com", expected_path: "/ab%23cd", expected_query: "" },
        TestCase { input_url: "http://host%7d.com//twoslashes?more//slashes", expected_hostname: "host}.com", expected_path: "/twoslashes", expected_query: "more//slashes" },
        TestCase { input_url: "http://host.com/abc?val=xyz#anything", expected_hostname: "host.com", expected_path: "/abc", expected_query: "val=xyz" },
        TestCase { input_url: "http://abc:def@host.com/xyz", expected_hostname: "host.com", expected_path: "/xyz", expected_query: "" },
        TestCase { input_url: "http://host%7d.com/abc/%2e%2e%2fdef", expected_hostname: "host}.com", expected_path: "/def", expected_query: "" },
        TestCase { input_url: "http://.......host...com.....//abc/////def%2F%2F%2Fxyz", expected_hostname: "host.com", expected_path: "/abc/def/xyz", expected_query: "" },
        TestCase { input_url: "ftp://host.com/foo?bar", expected_hostname: "host.com", expected_path: "/foo", expected_query: "bar" },
        TestCase { input_url: "data:text/html;charset=utf-8,%0D%0A", expected_hostname: "", expected_path: "", expected_query: "" },
        TestCase { input_url: "javascript:alert()", expected_hostname: "", expected_path: "", expected_query: "" },
        TestCase { input_url: "mailto:abc@example.com", expected_hostname: "", expected_path: "", expected_query: "" },
    ];
    for test in &tests {
        let url = gurl(test.input_url);
        let mut hostname = Vec::new();
        let mut path = Vec::new();
        let mut query = Vec::new();
        SbProtocolManagerUtil::canonicalize_url(
            &url,
            Some(&mut hostname),
            Some(&mut path),
            Some(&mut query),
        );
        assert_eq!(
            test.expected_hostname.as_bytes(),
            hostname.as_slice(),
            "{}",
            test.input_url
        );
        assert_eq!(
            test.expected_path.as_bytes(),
            path.as_slice(),
            "{}",
            test.input_url
        );
        assert_eq!(
            test.expected_query.as_bytes(),
            query.as_slice(),
            "{}",
            test.input_url
        );
    }
}

#[test]
fn full_hash_to_hash_prefix() {
    let full_hash = b"abcdefgh".to_vec();
    // (success, expected prefix, prefix size, input full hash).
    let test_cases: [(bool, &[u8], PrefixSize, &[u8]); 5] = [
        (true, b"", 0, b""),
        (false, b"", MIN_HASH_PREFIX_LENGTH, b""),
        (true, b"a", 1, &full_hash),
        (true, b"abcd", MIN_HASH_PREFIX_LENGTH, &full_hash),
        (true, b"abcde", MIN_HASH_PREFIX_LENGTH + 1, &full_hash),
    ];
    for (i, (success, expected_prefix, prefix_size, input)) in test_cases.iter().enumerate() {
        let mut prefix = Vec::new();
        let result =
            SbProtocolManagerUtil::full_hash_to_hash_prefix(input, *prefix_size, &mut prefix);
        assert_eq!(*success, result, "case {i}");
        if *success {
            assert_eq!(*expected_prefix, prefix.as_slice(), "case {i}");
        }
    }
}

#[test]
fn get_hash_prefix() {
    assert_eq!(
        SbProtocolManagerUtil::get_hash_prefix(b"abcd1111111111111111111111111111"),
        b"abcd".to_vec()
    );
    assert_eq!(
        SbProtocolManagerUtil::get_hash_prefix(b"dcba1111111111111111111111111111"),
        b"dcba".to_vec()
    );
}

#[test]
fn set_v5_user_agent_header() {
    let config = SbProtocolConfig::new("client", false, "", "1.0");
    let mut headers = HttpRequestHeaders::new();
    SbProtocolManagerUtil::set_v5_user_agent_header(&mut headers, &config);
    let user_agent = headers.get_header(b"User-Agent");
    assert_eq!(user_agent, Some(b"client 1.0".to_vec()));
}

#[test]
fn canonicalize_url_drops_userinfo_before_unescaping() {
    // The escaped slash in the username must not end the host early: the
    // username and password are removed before unescaping, as in C++.
    let url = gurl("https://a%2Fb:c@evil.com/path?q=1#frag");
    let mut host = Vec::new();
    let mut path = Vec::new();
    let mut query = Vec::new();
    SbProtocolManagerUtil::canonicalize_url(
        &url,
        Some(&mut host),
        Some(&mut path),
        Some(&mut query),
    );
    assert_eq!(host, b"evil.com".to_vec());
    assert_eq!(path, b"/path".to_vec());
    assert_eq!(query, b"q=1".to_vec());
}

/// `operator<<` of a v4 `ListIdentifier`: the C++ text with the hash, the
/// platform type, the threat entry type and the threat type. The enum values
/// are printed as numbers.
#[test]
fn list_identifier_display_v4() {
    let id = ListIdentifier::new_v4(
        &features(false),
        PlatformType::LINUX_PLATFORM,
        ThreatEntryType::URL,
        ThreatType::MALWARE_THREAT,
    );
    assert_eq!(
        id.to_string(),
        format!(
            "{{hash: {}; platform_type: {}; threat_entry_type: {}; threat_type: {}}}",
            id.hash_value(),
            PlatformType::LINUX_PLATFORM.0,
            ThreatEntryType::URL.0,
            ThreatType::MALWARE_THREAT.0
        )
    );
}

/// `operator<<` of a v5 `ListIdentifier`: the hash and the SBThreatType number.
#[test]
fn list_identifier_display_v5() {
    let id = ListIdentifier::new_v5(&features(true), SbThreatType::UrlMalware);
    assert_eq!(
        id.to_string(),
        format!("{{hash: {}; sb_threat_type: 3}}", id.hash_value())
    );
}
