// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `multistep_filter_util`. The suffix list holds only the public
//! suffixes that these tests need. The C++ tests use the list of Chromium.

use net_base_s1::registry_controlled_domain::RuleList;
use url_parse_s1::{gurl, Url};

use super::*;

/// The suffixes of the tests. `localhost` and the other hosts of the tests
/// have no registry in this list, as in the C++ list.
fn suffixes() -> RuleList {
    RuleList::new(&["com", "org", "uk", "co.uk"], &[])
}

#[test]
fn etld_plus_one_of_urls() {
    let deps = Url::default();
    let graph = suffixes();
    let check = |url: &str| get_etld_plus_one(&deps, &graph, &gurl(url));
    assert_eq!(check("https://www.example.com"), "example.com");
    assert_eq!(check("https://sub.example.co.uk"), "example.co.uk");
    assert_eq!(check("http://localhost:8080"), "localhost");
    assert_eq!(check("http://127.0.0.1"), "127.0.0.1");
    assert_eq!(check("http://[::1]"), "[::1]");
    assert_eq!(check("http://myintranethost"), "myintranethost");
    assert_eq!(check(""), "");
}

#[test]
fn same_domain_or_host_of_urls() {
    let deps = Url::default();
    let graph = suffixes();
    let same = |a: &str, b: &str| is_same_domain_or_host(&deps, &graph, &gurl(a), &gurl(b));
    assert!(same(
        "https://www.example.com",
        "https://example.com/search"
    ));
    assert!(same("https://a.example.com", "https://b.example.com"));
    assert!(same("http://localhost:8080", "http://localhost:9000"));
    assert!(same("http://127.0.0.1", "http://127.0.0.1"));
    assert!(!same("https://example.com", "https://test.org"));
    assert!(!same("https://example.com", "http://127.0.0.1"));
}

#[test]
fn url_subsumed_by_reference() {
    let reference_url = gurl("https://example.com/search?q=foo&filter=bar");
    let check = |candidate: &str| is_url_subsumed_by(&gurl(candidate), &reference_url);

    // Identical URL.
    assert!(is_url_subsumed_by(&reference_url, &reference_url));
    // Subset of parameters.
    assert!(check("https://example.com/search?q=foo"));
    // Different base URL (different path).
    assert!(!check("https://example.com/other?q=foo"));
    // Additional parameters.
    assert!(!check(
        "https://example.com/search?q=foo&filter=bar&sort=new"
    ));
    // Different parameter values.
    assert!(!check("https://example.com/search?q=baz"));
    // Invalid URLs.
    assert!(!is_url_subsumed_by(&GURL::default(), &reference_url));
    assert!(!is_url_subsumed_by(&reference_url, &GURL::default()));
}

#[test]
fn url_subsumed_by_counts_duplicate_keys() {
    let reference_url = gurl("https://example.com/search?q=foo&q=foo");
    assert!(is_url_subsumed_by(
        &gurl("https://example.com/search?q=foo"),
        &reference_url
    ));
    assert!(!is_url_subsumed_by(
        &gurl("https://example.com/search?q=foo&q=foo&q=foo"),
        &reference_url
    ));
}
