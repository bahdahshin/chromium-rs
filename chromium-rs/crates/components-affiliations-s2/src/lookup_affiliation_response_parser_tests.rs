// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `lookup_affiliation_response_parser`, with the inputs and expected
//! values of `lookup_affiliation_response_parser_unittest.cc`.

use chromium_proto::components::affiliations::core::browser::affiliation_api as affiliation_pb;
use components_enterprise_s2::affiliations_affiliation_fetcher_interface::ParsedFetchResponse;
use components_regional_capabilities_s1::affiliation_utils::FacetUri;
use components_regional_capabilities_s1::url_env::UrlEnv;
use net_base_s1::registry_controlled_domain::RuleList;
use third_party_api::icu::Idna;

use crate::lookup_affiliation_response_parser::parse_lookup_affiliation_response;

/// The IDNA support of these tests: a name that is not ASCII is not valid.
struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

/// The URL environment of these tests.
fn with_env<R>(f: impl FnOnce(&UrlEnv) -> R) -> R {
    let idna = NoIdna;
    let suffixes = RuleList::new(&["com"], &[]);
    let env = UrlEnv::new(&idna, &suffixes);
    f(&env)
}

fn canonical(spec: &str) -> FacetUri {
    FacetUri::from_canonical_spec(spec.as_bytes())
}

fn facet(id: &str) -> affiliation_pb::Facet {
    affiliation_pb::Facet {
        id: Some(id.to_string()),
        ..Default::default()
    }
}

fn affiliation_with(facet: affiliation_pb::Facet) -> affiliation_pb::Affiliation {
    affiliation_pb::Affiliation {
        facet: vec![facet],
        ..Default::default()
    }
}

/// Parses `response` for `requested` and returns the result and the success.
fn parse(
    requested: &[FacetUri],
    response: &affiliation_pb::LookupAffiliationByHashPrefixResponse,
) -> (bool, ParsedFetchResponse) {
    with_env(|env| {
        let mut result = ParsedFetchResponse::default();
        let success = parse_lookup_affiliation_response(env, requested, response, &mut result);
        (success, result)
    })
}

/// A response with one affiliation that holds one facet, `https://example.com`.
fn one_facet_response(
    customize: impl FnOnce(&mut affiliation_pb::Facet),
) -> affiliation_pb::LookupAffiliationByHashPrefixResponse {
    let mut f = facet("https://example.com");
    customize(&mut f);
    affiliation_pb::LookupAffiliationByHashPrefixResponse {
        affiliations: vec![affiliation_with(f)],
        ..Default::default()
    }
}

fn requested_example() -> Vec<FacetUri> {
    vec![canonical("https://example.com")]
}

#[test]
fn parse_change_password_url() {
    let response = one_facet_response(|f| {
        f.change_password_info = Some(affiliation_pb::ChangePasswordInfo {
            change_password_url: Some("https://example.com/change".to_string()),
            ..Default::default()
        });
    });
    let (success, result) = parse(&requested_example(), &response);
    assert!(success);
    assert_eq!(result.affiliations.len(), 1);
    assert_eq!(result.affiliations[0].len(), 1);
    assert_eq!(
        result.affiliations[0][0].change_password_url.spec(),
        b"https://example.com/change"
    );
}

#[test]
fn ignore_invalid_change_password_url() {
    let response = one_facet_response(|f| {
        f.change_password_info = Some(affiliation_pb::ChangePasswordInfo {
            change_password_url: Some("invalid_url".to_string()),
            ..Default::default()
        });
    });
    let (success, result) = parse(&requested_example(), &response);
    assert!(success);
    assert_eq!(result.affiliations.len(), 1);
    assert_eq!(result.affiliations[0].len(), 1);
    assert!(result.affiliations[0][0].change_password_url.is_empty());
}

#[test]
fn ignore_non_https_change_password_url() {
    let response = one_facet_response(|f| {
        f.change_password_info = Some(affiliation_pb::ChangePasswordInfo {
            change_password_url: Some("http://example.com/change".to_string()),
            ..Default::default()
        });
    });
    let (success, result) = parse(&requested_example(), &response);
    assert!(success);
    assert_eq!(result.affiliations.len(), 1);
    assert_eq!(result.affiliations[0].len(), 1);
    assert!(result.affiliations[0][0].change_password_url.is_empty());
}

#[test]
fn parse_change_password_patterns() {
    let response = one_facet_response(|f| {
        f.change_password_info = Some(affiliation_pb::ChangePasswordInfo {
            patterns: vec![
                affiliation_pb::ChangePasswordInfo_ChangePasswordPattern {
                    url_pattern_re2: Some("https://example.com/foo/.*".to_string()),
                    change_password_url: Some("https://example.com/change_foo".to_string()),
                    ..Default::default()
                },
                affiliation_pb::ChangePasswordInfo_ChangePasswordPattern {
                    url_pattern_re2: Some("https://example.com/bar/.*".to_string()),
                    change_password_url: Some("https://example.com/change_bar".to_string()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
    });
    let (success, result) = parse(&requested_example(), &response);
    assert!(success);
    assert_eq!(result.affiliations.len(), 1);
    assert_eq!(result.affiliations[0].len(), 1);
    let patterns = &result.affiliations[0][0].change_password_patterns;
    assert_eq!(patterns.len(), 2);
    assert_eq!(patterns[0].url_pattern_re2, "https://example.com/foo/.*");
    assert_eq!(
        patterns[0].change_password_url.spec(),
        b"https://example.com/change_foo"
    );
    assert_eq!(patterns[1].url_pattern_re2, "https://example.com/bar/.*");
    assert_eq!(
        patterns[1].change_password_url.spec(),
        b"https://example.com/change_bar"
    );
}

#[test]
fn parse_valid_icon_url() {
    let response = one_facet_response(|f| {
        f.branding_info = Some(affiliation_pb::BrandingInfo {
            icon_url: Some("https://example.com/icon.png".to_string()),
            ..Default::default()
        });
    });
    let (success, result) = parse(&requested_example(), &response);
    assert!(success);
    assert_eq!(result.affiliations.len(), 1);
    assert_eq!(result.affiliations[0].len(), 1);
    assert_eq!(
        result.affiliations[0][0].branding_info.icon_url.spec(),
        b"https://example.com/icon.png"
    );
}

#[test]
fn ignore_non_cryptographic_icon_url() {
    let invalid_urls = [
        "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==",
        "chrome://settings/clearBrowserData",
        "javascript:alert(1)",
        "http://example.com/icon.png",
    ];
    for url in invalid_urls {
        let response = one_facet_response(|f| {
            f.branding_info = Some(affiliation_pb::BrandingInfo {
                icon_url: Some(url.to_string()),
                ..Default::default()
            });
        });
        let (success, result) = parse(&requested_example(), &response);
        assert!(success, "Failed for URL: {url}");
        assert_eq!(result.affiliations.len(), 1, "Failed for URL: {url}");
        assert_eq!(result.affiliations[0].len(), 1, "Failed for URL: {url}");
        assert!(
            result.affiliations[0][0].branding_info.icon_url.is_empty(),
            "Failed for URL: {url}"
        );
    }
}

#[test]
fn parse_valid_group_icon_url() {
    let response = affiliation_pb::LookupAffiliationByHashPrefixResponse {
        groups: vec![affiliation_pb::FacetGroup {
            facet: vec![facet("https://example.com")],
            group_branding_info: Some(affiliation_pb::GroupBrandingInfo {
                icon_url: Some("https://example.com/icon.png".to_string()),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let (success, result) = parse(&requested_example(), &response);
    assert!(success);
    assert_eq!(result.groupings.len(), 1);
    assert_eq!(
        result.groupings[0].branding_info.icon_url.spec(),
        b"https://example.com/icon.png"
    );
}

#[test]
fn parse_multiple_equivalence_classes_with_multiple_facets() {
    let requested = vec![
        canonical("https://example.com"),
        canonical("https://other.example.com"),
    ];
    let response = affiliation_pb::LookupAffiliationByHashPrefixResponse {
        affiliations: vec![
            affiliation_pb::Affiliation {
                facet: vec![
                    facet("https://example.com"),
                    facet("https://example2.com"),
                    facet("https://example3.com"),
                ],
                ..Default::default()
            },
            affiliation_pb::Affiliation {
                facet: vec![
                    facet("https://other.example.com"),
                    facet("https://other2.example.com"),
                ],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let (success, result) = parse(&requested, &response);
    assert!(success);
    assert_eq!(result.affiliations.len(), 2);
    assert_eq!(result.affiliations[0].len(), 3);
    assert_eq!(result.affiliations[1].len(), 2);
}

#[test]
fn reject_partially_overlapping_equivalence_classes() {
    let response = affiliation_pb::LookupAffiliationByHashPrefixResponse {
        affiliations: vec![
            affiliation_pb::Affiliation {
                facet: vec![
                    facet("https://example.com"),
                    facet("https://shared.example.com"),
                ],
                ..Default::default()
            },
            affiliation_pb::Affiliation {
                facet: vec![
                    facet("https://shared.example.com"),
                    facet("https://other.example.com"),
                ],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let (success, _result) = parse(&requested_example(), &response);
    assert!(!success);
}

#[test]
fn ignore_duplicate_equivalence_classes() {
    let response = affiliation_pb::LookupAffiliationByHashPrefixResponse {
        affiliations: vec![
            affiliation_pb::Affiliation {
                facet: vec![facet("https://example.com"), facet("https://example2.com")],
                ..Default::default()
            },
            // Duplicate equivalence class in the same response.
            affiliation_pb::Affiliation {
                facet: vec![facet("https://example.com"), facet("https://example2.com")],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let (success, result) = parse(&requested_example(), &response);
    assert!(success);
    assert_eq!(result.affiliations.len(), 1);
}

#[test]
fn ignore_unrequested_equivalence_classes() {
    // Nothing is requested, so the equivalence class below should be excluded
    // and nothing should be synthesized either.
    let requested: Vec<FacetUri> = Vec::new();
    let response = affiliation_pb::LookupAffiliationByHashPrefixResponse {
        affiliations: vec![affiliation_pb::Affiliation {
            facet: vec![
                facet("https://unrequested.example.com"),
                facet("https://unrequested2.example.com"),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let (success, result) = parse(&requested, &response);
    assert!(success);
    assert!(result.affiliations.is_empty());
}
