// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `components/affiliations/core/browser/affiliation_utils_unittest.cc`.
//! The test case with a non-ASCII host needs ICU IDNA, which no crate has, so
//! it is not here.

use std::collections::BTreeSet;

use url_parse_s1::gurl;

use crate::affiliation_utils::{
    are_equivalence_classes_equal, get_extended_top_level_domain, merge_related_groups, Facet,
    FacetBrandingInfo, FacetUri, GroupedFacets, PslExtensions,
};
use crate::test_support::{test_suffixes, NO_IDNA};
use crate::url_env::UrlEnv;

const TEST_FACET_URI1: &str = "https://alpha.example.com/";
const TEST_FACET_URI2: &str = "https://beta.example.com/";
const TEST_FACET_URI3: &str = "https://gamma.example.com/";

fn env_with<'a>(suffixes: &'a net_base_s1::registry_controlled_domain::RuleList) -> UrlEnv<'a> {
    UrlEnv::new(&NO_IDNA, suffixes)
}

fn facet_from_spec(env: &UrlEnv, spec: &str) -> Facet {
    Facet::new(
        FacetUri::from_potentially_invalid_spec(env, spec.as_bytes()),
        FacetBrandingInfo::default(),
        Default::default(),
        Vec::new(),
    )
}

fn facet_from_canonical(spec: &str) -> Facet {
    Facet::new(
        FacetUri::from_canonical_spec(spec.as_bytes()),
        FacetBrandingInfo::default(),
        Default::default(),
        Vec::new(),
    )
}

#[test]
fn facet_branding_info_operator_eq() {
    let facet_1 = FacetBrandingInfo {
        name: "First Facet".to_owned(),
        icon_url: Default::default(),
    };
    let facet_1_with_icon = FacetBrandingInfo {
        name: "First Facet".to_owned(),
        icon_url: gurl("https://example.com/icon_1.png"),
    };
    let facet_2 = FacetBrandingInfo {
        name: "Second Facet".to_owned(),
        icon_url: Default::default(),
    };
    let facet_2_with_icon = FacetBrandingInfo {
        name: "Second Facet".to_owned(),
        icon_url: gurl("https://example.com/icon_2.png"),
    };
    assert_eq!(facet_1, facet_1);
    assert_ne!(facet_1, facet_1_with_icon);
    assert_ne!(facet_1, facet_2);
    assert_ne!(facet_1, facet_2_with_icon);
    assert_ne!(facet_1_with_icon, facet_1);
    assert_eq!(facet_1_with_icon, facet_1_with_icon);
    assert_ne!(facet_1_with_icon, facet_2);
    assert_ne!(facet_1_with_icon, facet_2_with_icon);
    assert_ne!(facet_2, facet_1);
    assert_ne!(facet_2, facet_1_with_icon);
    assert_eq!(facet_2, facet_2);
    assert_ne!(facet_2, facet_2_with_icon);
    assert_ne!(facet_2_with_icon, facet_1);
    assert_ne!(facet_2_with_icon, facet_1_with_icon);
    assert_ne!(facet_2_with_icon, facet_2);
    assert_eq!(facet_2_with_icon, facet_2_with_icon);
}

#[test]
fn facet_operator_eq() {
    let suffixes = test_suffixes();
    let env = env_with(&suffixes);
    let facet_1 = facet_from_spec(&env, TEST_FACET_URI1);
    let facet_2 = facet_from_spec(&env, TEST_FACET_URI2);
    assert_eq!(facet_1, facet_1);
    assert_ne!(facet_1, facet_2);
    assert_ne!(facet_2, facet_1);
    assert_eq!(facet_2, facet_2);
}

#[test]
fn valid_web_facet_uris() {
    // The case with a non-ASCII host is not here: it needs ICU IDNA.
    let cases = [
        ("https://www.example.com", "https://www.example.com"),
        ("HTTPS://www.EXAMPLE.com", "https://www.example.com"),
        ("https://0321.0x86.161.0043", "https://209.134.161.35"),
        ("https://www.%65xample.com", "https://www.example.com"),
        ("https://www.example.com/", "https://www.example.com"),
        ("https://www.example.com:", "https://www.example.com"),
        ("https://@www.example.com", "https://www.example.com"),
        ("https://:@www.example.com", "https://www.example.com"),
        (
            "https://www.example.com:8080",
            "https://www.example.com:8080",
        ),
        ("https://new-gtld", "https://new-gtld"),
    ];
    let suffixes = test_suffixes();
    let env = env_with(&suffixes);
    for (valid_facet_uri, expected_canonical_facet_uri) in cases {
        let facet_uri = FacetUri::from_potentially_invalid_spec(&env, valid_facet_uri.as_bytes());
        assert!(
            facet_uri.is_valid_web_facet_uri(),
            "URI = {valid_facet_uri}"
        );
        assert_eq!(
            expected_canonical_facet_uri.as_bytes(),
            facet_uri.canonical_spec(),
            "URI = {valid_facet_uri}"
        );
        assert_eq!(b"https", facet_uri.scheme());
        assert_eq!(b"", facet_uri.android_package_name());
    }
}

#[test]
fn invalid_web_facet_uris() {
    let invalid_facet_uris = [
        // Invalid URL (actually, will be treated as having only a host part).
        "Does not look like a valid URL.",
        // Path is more than just the root path ('/').
        "https://www.example.com/path",
        // Empty scheme and not HTTPS scheme.
        "://www.example.com",
        "http://www.example.com/",
        // Forbidden non-empty components.
        "https://user@www.example.com/",
        "https://:password@www.example.com/",
        "https://www.example.com/?",
        "https://www.example.com/?query",
        "https://www.example.com/#",
        "https://www.example.com/#ref",
        // Valid Android facet URI.
        "android://hash@com.example.android",
    ];
    let suffixes = test_suffixes();
    let env = env_with(&suffixes);
    for uri in invalid_facet_uris {
        let facet_uri = FacetUri::from_potentially_invalid_spec(&env, uri.as_bytes());
        assert!(!facet_uri.is_valid_web_facet_uri(), "URI = {uri}");
    }
}

#[test]
fn valid_android_facet_uris() {
    let cases = [
        (
            "android://abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_@com.example.android",
            "android://abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_@com.example.android",
            "com.example.android",
        ),
        (
            "ANDROID://hash@abcdefghijklmnopqrstuvwxyz_0123456789.ABCDEFGHIJKLMNOPQRSTUVWXYZ",
            "android://hash@abcdefghijklmnopqrstuvwxyz_0123456789.ABCDEFGHIJKLMNOPQRSTUVWXYZ",
            "abcdefghijklmnopqrstuvwxyz_0123456789.ABCDEFGHIJKLMNOPQRSTUVWXYZ",
        ),
        (
            "android://needpadding@com.example.android",
            "android://needpadding=@com.example.android",
            "com.example.android",
        ),
        (
            "android://needtounescape%3D%3D@com.%65xample.android",
            "android://needtounescape==@com.example.android",
            "com.example.android",
        ),
        (
            "ANDROID://hash@com.example.android",
            "android://hash@com.example.android",
            "com.example.android",
        ),
        (
            "android://hash@com.example.android/",
            "android://hash@com.example.android",
            "com.example.android",
        ),
        (
            "android://hash:@com.example.android",
            "android://hash@com.example.android",
            "com.example.android",
        ),
    ];
    let suffixes = test_suffixes();
    let env = env_with(&suffixes);
    for (valid_facet_uri, expected_canonical_facet_uri, expected_package_name) in cases {
        let facet_uri = FacetUri::from_potentially_invalid_spec(&env, valid_facet_uri.as_bytes());
        assert!(
            facet_uri.is_valid_android_facet_uri(),
            "URI = {valid_facet_uri}"
        );
        assert_eq!(
            expected_canonical_facet_uri.as_bytes(),
            facet_uri.canonical_spec()
        );
        assert_eq!(b"android", facet_uri.scheme());
        assert_eq!(
            expected_package_name.as_bytes(),
            facet_uri.android_package_name()
        );
    }
}

#[test]
fn invalid_android_facet_uris() {
    let invalid_facet_uris: &[&[u8]] = &[
        // Invalid URL (actually, will be treated as having only a host part).
        b"Does not look like a valid URL.",
        // Path is more than just the root path ('/').
        b"android://hash@com.example.android/path",
        // Empty scheme or not "android" scheme.
        b"://hash@com.example.android",
        b"http://hash@com.example.android",
        // Package name with illegal characters.
        b"android://hash@com.$example.android",
        b"android://hash@com-example-android",
        b"android://hash@com%2Dexample.android", // Escaped '-'.
        b"android://hash@com.example.sz\xc3\xb3t\xc3\xa1r", // UTF-8 o' and a'.
        // Empty, non-existent and malformed hash part.
        b"android://@com.example.android",
        b"android://com.example.android",
        b"android://badpadding=a@com.example.android",
        b"android://toolongpaddin===@com.example.android",
        b"android://invalid+characters@com.example.android",
        b"android://invalid%2Fcharacters@com.example.android", // Escaped '/'.
        // Forbidden non-empty components.
        b"android://hash:password@com.example.android",
        b"android://hash@com.example.android:port",
        b"android://hash@com.example.android/?",
        b"android://hash@com.example.android/?query",
        b"android://hash@com.example.android/#",
        b"android://hash@com.example.android/#ref",
        // Valid Web facet URI.
        b"https://www.example.com/",
    ];
    let suffixes = test_suffixes();
    let env = env_with(&suffixes);
    for uri in invalid_facet_uris {
        let facet_uri = FacetUri::from_potentially_invalid_spec(&env, uri);
        assert!(!facet_uri.is_valid_android_facet_uri(), "URI = {uri:?}");
        assert_eq!(b"", facet_uri.android_package_name());
    }
}

#[test]
fn equal_equivalence_classes() {
    let a = vec![
        facet_from_canonical(TEST_FACET_URI1),
        facet_from_canonical(TEST_FACET_URI2),
        facet_from_canonical(TEST_FACET_URI3),
    ];
    let b = vec![
        facet_from_canonical(TEST_FACET_URI3),
        facet_from_canonical(TEST_FACET_URI1),
        facet_from_canonical(TEST_FACET_URI2),
    ];
    assert!(are_equivalence_classes_equal(&a, &a));
    assert!(are_equivalence_classes_equal(&b, &b));
    assert!(are_equivalence_classes_equal(&b, &a));
    assert!(are_equivalence_classes_equal(&a, &b));
}

#[test]
fn not_equal_equivalence_classes() {
    let a = vec![
        facet_from_canonical(TEST_FACET_URI1),
        facet_from_canonical(TEST_FACET_URI2),
        facet_from_canonical(TEST_FACET_URI2),
        facet_from_canonical(TEST_FACET_URI1),
        facet_from_canonical(TEST_FACET_URI2),
    ];
    let b = vec![
        facet_from_canonical(TEST_FACET_URI3),
        facet_from_canonical(TEST_FACET_URI3),
    ];
    let c: Vec<Facet> = Vec::new();
    assert!(!are_equivalence_classes_equal(&a, &b));
    assert!(!are_equivalence_classes_equal(&a, &c));
    assert!(!are_equivalence_classes_equal(&b, &a));
    assert!(!are_equivalence_classes_equal(&b, &c));
    assert!(!are_equivalence_classes_equal(&c, &a));
    assert!(!are_equivalence_classes_equal(&c, &b));
}

#[test]
fn get_android_package_display_name() {
    let cases = [
        ("android://hash@com.example.android", "android.example.com"),
        ("android://hash@com.example.mobile", "mobile.example.com"),
        (
            "android://hash@net.example.subdomain",
            "subdomain.example.net",
        ),
    ];
    let suffixes = test_suffixes();
    let env = env_with(&suffixes);
    for (input, output) in cases {
        assert_eq!(
            output.as_bytes(),
            FacetUri::from_potentially_invalid_spec(&env, input.as_bytes())
                .get_android_package_display_name()
        );
    }
}

/// The public suffix extensions of the main domain tests.
fn main_domain_psl() -> PslExtensions {
    [
        "app.link",
        "bttn.io",
        "test-app.link",
        "smart.link",
        "page.link",
        "onelink.me",
        "goo.gl",
        "app.goo.gl",
        "more.app.goo.gl",
        // Missing domain.goo.gl on purpose to show all levels need to be included
        // for multi-level extended main domain.
        "included.domain.goo.gl",
    ]
    .into_iter()
    .map(|domain| domain.as_bytes().to_vec())
    .collect()
}

#[test]
fn main_domain_param_test() {
    let cases: &[(&str, &str)] = &[
        // error cases
        ("", ""),                      // empty string
        ("some arbitrary string", ""), // not parsable
        ("amazon.com", ""),            // no schema
        ("https://", ""),              // empty host
        ("https://.com", ""),          // Not under psl, too short
        ("https://192.168.100.1", ""), // ip as hostname
        // In PSL list or unknown domain
        ("https://main.unknown", "main.unknown"), // unknown domain
        // Blogspot.com, special case which is in PSL
        ("https://foo.blogspot.com", "foo.blogspot.com"),
        // different url depths
        ("https://f.com", "f.com"),
        ("https://facebook.com", "facebook.com"),
        ("https://www.facebook.com", "facebook.com"),
        ("https://many.many.many.facebook.com", "facebook.com"),
        // different url schemas and non tld parts
        ("http://www.twitter.com", "twitter.com"),
        ("https://mobile.twitter.com", "twitter.com"),
        ("android://blabla@com.twitter.android", ""),
        // additional URI components
        ("https://facebook.com/", "facebook.com"),
        ("https://facebook.com/path/", "facebook.com"),
        ("https://facebook.com?queryparam=value", "facebook.com"),
        ("https://facebook.com#fragment", "facebook.com"),
        ("https://userinfo@facebook.com", "facebook.com"),
        // public suffix with more than one component
        ("https://facebook.co.uk", "facebook.co.uk"),
        (
            "https://www.some.trentinosuedtirol.it",
            "some.trentinosuedtirol.it",
        ),
        ("https://www.some.ac.gov.br", "some.ac.gov.br"),
        // extended top level domains
        ("https://app.link", "app.link"),
        ("https://user1.app.link", "user1.app.link"),
        ("https://user1.test-app.link", "user1.test-app.link"),
        ("https://many.many.many.user1.app.link", "user1.app.link"),
        // multi level extended top level domains
        ("https://goo.gl", "goo.gl"),
        ("https://app.goo.gl", "app.goo.gl"),
        ("https://user1.app.goo.gl", "user1.app.goo.gl"),
        (
            "https://many.many.many.user1.app.goo.gl",
            "user1.app.goo.gl",
        ),
        ("https://one.more.app.goo.gl", "one.more.app.goo.gl"),
        // The PSL extension list contains included.domain.goo.gl but not
        // domain.goo.gl, so this multi level extension does not extend beyond
        // domain.goo.gl.
        ("https://levels.not.included.domain.goo.gl", "domain.goo.gl"),
        // Http schema
        ("http://f.com", "f.com"),
        ("http://facebook.com", "facebook.com"),
        ("http://www.facebook.com", "facebook.com"),
        ("http://many.many.many.facebook.com", "facebook.com"),
    ];
    let suffixes = test_suffixes();
    let env = env_with(&suffixes);
    let psl = main_domain_psl();
    for &(url, expected_result) in cases {
        assert_eq!(
            expected_result.as_bytes(),
            get_extended_top_level_domain(&env, &gurl(url), &psl),
            "URL = {url}"
        );
    }
}

/// The groups of facets for the merge tests, with each facet from `https://`.
fn get_groups(env: &UrlEnv, groups: &[Vec<&str>]) -> Vec<GroupedFacets> {
    groups
        .iter()
        .map(|group| GroupedFacets {
            facets: group
                .iter()
                .map(|facet| {
                    Facet::new(
                        FacetUri::from_potentially_invalid_spec(
                            env,
                            format!("https://{facet}").as_bytes(),
                        ),
                        FacetBrandingInfo::default(),
                        Default::default(),
                        Vec::new(),
                    )
                })
                .collect(),
            branding_info: FacetBrandingInfo::default(),
        })
        .collect()
}

/// One case of the merge test: the input groups, the expected groups and the
/// public suffix extensions.
type MergeCase = (
    Vec<Vec<&'static str>>,
    Vec<Vec<&'static str>>,
    Vec<&'static str>,
);

/// Sorts the facets of each group by their URI, ignoring ASCII case.
fn sort_facets(groups: &mut [GroupedFacets]) {
    for group in groups {
        group.facets.sort_by(|lhs, rhs| {
            lhs.uri
                .potentially_invalid_spec()
                .to_ascii_lowercase()
                .cmp(&rhs.uri.potentially_invalid_spec().to_ascii_lowercase())
        });
    }
}

/// Checks that `actual` and `expected` hold the same groups, in any order.
fn assert_unordered_groups_eq(actual: &[GroupedFacets], expected: &[GroupedFacets]) {
    assert_eq!(actual.len(), expected.len(), "{actual:?} != {expected:?}");
    let mut unmatched: Vec<&GroupedFacets> = expected.iter().collect();
    for group in actual {
        let position = unmatched.iter().position(|candidate| *candidate == group);
        match position {
            Some(position) => {
                unmatched.swap_remove(position);
            }
            None => panic!("unexpected group {group:?} in {actual:?}, expected {expected:?}"),
        }
    }
}

#[test]
fn merge_related_groups_param_test() {
    let cases: Vec<MergeCase> = vec![
        (
            vec![vec!["a.com"], vec!["b.com"], vec!["c.com"]],
            vec![vec!["a.com"], vec!["b.com"], vec!["c.com"]],
            vec![],
        ),
        (
            vec![vec!["a.com"], vec!["test1.a.com"], vec!["test2.a.com"]],
            vec![vec!["a.com", "test1.a.com", "test2.a.com"]],
            vec![],
        ),
        // When a.com is extended to be a public suffix the groups no longer
        // merge together.
        (
            vec![vec!["a.com"], vec!["test1.a.com"], vec!["test2.a.com"]],
            vec![vec!["a.com"], vec!["test1.a.com"], vec!["test2.a.com"]],
            vec!["a.com"],
        ),
        (
            vec![vec!["a.com", "b.com"], vec!["www.b.com", "c.com"]],
            vec![vec!["a.com", "b.com", "www.b.com", "c.com"]],
            vec![],
        ),
        (
            vec![
                vec!["a.com", "b.com"],
                vec!["www.b.com", "c.com"],
                vec!["d.org"],
            ],
            vec![vec!["a.com", "b.com", "www.b.com", "c.com"], vec!["d.org"]],
            vec![],
        ),
        (
            vec![
                vec!["a.com", "b.com", "c.com"],
                vec!["www.b.com"],
                vec!["d.org", "www.c.com"],
            ],
            vec![vec![
                "a.com",
                "b.com",
                "c.com",
                "www.b.com",
                "d.org",
                "www.c.com",
            ]],
            vec![],
        ),
    ];
    let suffixes = test_suffixes();
    let env = env_with(&suffixes);
    for (input_groups, output_groups, psl_extensions) in cases {
        let psl: PslExtensions = psl_extensions
            .iter()
            .map(|domain| domain.as_bytes().to_vec())
            .collect::<BTreeSet<_>>();
        let mut expected_groups = get_groups(&env, &output_groups);
        let mut actual_groups = merge_related_groups(&env, &psl, &get_groups(&env, &input_groups));
        // The order of the facets does not matter.
        sort_facets(&mut expected_groups);
        sort_facets(&mut actual_groups);
        assert_unordered_groups_eq(&actual_groups, &expected_groups);
    }
}
