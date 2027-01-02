// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/affiliations/core/browser/lookup_affiliation_response_parser.h`
//! and `.cc`.
//!
//! The C++ `FacetURI::FromPotentiallyInvalidSpec` and `GURL(spec)` read the
//! URL parser from global state. Here they take the [`UrlEnv`] that the caller
//! passes in.

use std::collections::{BTreeMap, BTreeSet};

use chromium_proto::components::affiliations::core::browser::affiliation_api as affiliation_pb;
use components_enterprise_s2::affiliations_affiliation_fetcher_interface::ParsedFetchResponse;
use components_regional_capabilities_s1::affiliation_utils::{
    AffiliatedFacets, ChangePasswordPattern, Facet, FacetBrandingInfo, FacetUri, GroupedFacets,
};
use components_regional_capabilities_s1::url_env::UrlEnv;
use url_s2::gurl::GURL;

/// `GetValidCryptographicUrl`: the URL if it is valid and its scheme is
/// cryptographic (HTTPS), otherwise an empty URL.
fn get_valid_cryptographic_url(env: &UrlEnv, url_spec: &str) -> GURL {
    let url = env.gurl(url_spec.as_bytes());
    if url.is_valid() && url.scheme_is_cryptographic() {
        return url;
    }
    GURL::default()
}

/// `ParseFacets`, for a message with `facet` and the `change_password_info` of
/// its facets. The C++ template takes `affiliation_pb::Affiliation` or
/// `affiliation_pb::FacetGroup`; both have the same `facet` field.
fn parse_facets(env: &UrlEnv, facets_in: &[affiliation_pb::Facet]) -> Vec<Facet> {
    let mut facets = Vec::with_capacity(facets_in.len());
    for facet in facets_in {
        let uri = FacetUri::from_potentially_invalid_spec(env, facet.id().as_bytes());
        // Ignore potential future kinds of facet URIs (e.g. for new platforms).
        if !uri.is_valid() {
            continue;
        }
        let mut new_facet = Facet {
            uri,
            ..Default::default()
        };
        if facet.has_branding_info() {
            let branding = facet.branding_info();
            new_facet.branding_info = FacetBrandingInfo {
                name: branding.name().to_string(),
                icon_url: get_valid_cryptographic_url(env, branding.icon_url()),
            };
        }
        if facet.has_change_password_info() {
            let info = facet.change_password_info();
            let url = get_valid_cryptographic_url(env, info.change_password_url());
            if !url.is_empty() {
                new_facet.change_password_url = url;
            }
            for pattern in &info.patterns {
                let pattern_url = get_valid_cryptographic_url(env, pattern.change_password_url());
                if !pattern_url.is_empty() {
                    new_facet
                        .change_password_patterns
                        .push(ChangePasswordPattern {
                            url_pattern_re2: pattern.url_pattern_re2().to_string(),
                            change_password_url: pattern_url,
                        });
                }
            }
        }
        if facet.has_main_domain() {
            new_facet.main_domain = facet.main_domain().as_bytes().to_vec();
        }
        facets.push(new_facet);
    }
    facets
}

/// `ParseEqClass(const affiliation_pb::Affiliation&)`.
fn parse_eq_class(env: &UrlEnv, affiliation: &affiliation_pb::Affiliation) -> AffiliatedFacets {
    parse_facets(env, &affiliation.facet)
}

/// `ParseEqClass(const affiliation_pb::FacetGroup&)`.
fn parse_eq_class_group(env: &UrlEnv, grouping: &affiliation_pb::FacetGroup) -> GroupedFacets {
    let mut group = GroupedFacets {
        facets: parse_facets(env, &grouping.facet),
        ..Default::default()
    };
    if grouping.has_group_branding_info() {
        let branding = grouping.group_branding_info();
        group.branding_info = FacetBrandingInfo {
            name: branding.name().to_string(),
            icon_url: get_valid_cryptographic_url(env, branding.icon_url()),
        };
    }
    group
}

/// `AddSingleFacet(std::vector<AffiliatedFacets>&, Facet)`.
fn add_single_facet_affiliation(affiliations: &mut Vec<AffiliatedFacets>, mut facet: Facet) {
    facet.is_facet_synthesized = true;
    affiliations.push(vec![facet]);
}

/// `AddSingleFacet(std::vector<GroupedFacets>&, Facet)`.
fn add_single_facet_group(groups: &mut Vec<GroupedFacets>, mut facet: Facet) {
    facet.is_facet_synthesized = true;
    groups.push(GroupedFacets {
        facets: vec![facet],
        ..Default::default()
    });
}

/// The `ResultT` of `ParseResponse`: the list of equivalence classes that is
/// filled, with the operations that differ between affiliations and groupings.
trait EqClassList {
    /// `result.size()`.
    fn len(&self) -> usize;
    /// `result.push_back(ParseEqClass(...))` for the message.
    fn push_parsed(&mut self, env: &UrlEnv, message: &Self::Message);
    /// `AddSingleFacet(result, Facet(uri))`.
    fn add_single(&mut self, facet: Facet);
    /// The message type of one equivalence class.
    type Message;
    /// The `facet()` list of one equivalence class.
    fn facets_of(message: &Self::Message) -> &[affiliation_pb::Facet];
}

impl EqClassList for Vec<AffiliatedFacets> {
    type Message = affiliation_pb::Affiliation;

    fn facets_of(message: &Self::Message) -> &[affiliation_pb::Facet] {
        &message.facet
    }

    fn len(&self) -> usize {
        Vec::len(self)
    }

    fn push_parsed(&mut self, env: &UrlEnv, message: &Self::Message) {
        self.push(parse_eq_class(env, message));
    }

    fn add_single(&mut self, facet: Facet) {
        add_single_facet_affiliation(self, facet);
    }
}

impl EqClassList for Vec<GroupedFacets> {
    type Message = affiliation_pb::FacetGroup;

    fn facets_of(message: &Self::Message) -> &[affiliation_pb::Facet] {
        &message.facet
    }

    fn len(&self) -> usize {
        Vec::len(self)
    }

    fn push_parsed(&mut self, env: &UrlEnv, message: &Self::Message) {
        self.push(parse_eq_class_group(env, message));
    }

    fn add_single(&mut self, facet: Facet) {
        add_single_facet_group(self, facet);
    }
}

/// `ParseResponse`: validates the equivalence classes of `response` and
/// appends the ones that are requested and new to `result`. Returns false on a
/// partial overlap of two classes.
fn parse_response<R: EqClassList>(
    env: &UrlEnv,
    requested_facet_uris: &[FacetUri],
    response: &[R::Message],
    result: &mut R,
) -> bool {
    // `std::map<std::string, size_t>`: the class index of each facet id.
    let mut facet_uri_to_class_index: BTreeMap<&[u8], usize> = BTreeMap::new();
    let requested_facets: BTreeSet<&[u8]> = requested_facet_uris
        .iter()
        .map(|uri| uri.potentially_invalid_spec())
        .collect();

    // Validate and de-duplicate data.
    for equivalence_class in response {
        let facets = R::facets_of(equivalence_class);
        // Be lenient and ignore empty (after filtering) equivalence classes.
        if facets.is_empty() {
            continue;
        }

        // Ignore equivalence classes that are duplicates of earlier ones. However,
        // fail in the case of a partial overlap, which violates the invariant that
        // affiliations must form an equivalence relation. Also check, if the class
        // was requested.
        let mut is_class_requested = false;
        // facets[0] establishes the class index that every other facet in this
        // equivalence class must match.
        let mut first_facet_class_index: Option<usize> = None;
        for facet in facets {
            let id = facet.id().as_bytes();
            if requested_facets.contains(id) {
                is_class_requested = true;
            }

            let class_index = *facet_uri_to_class_index.entry(id).or_insert(result.len());

            let first = *first_facet_class_index.get_or_insert(class_index);
            if class_index != first {
                return false;
            }
        }

        // Filter out duplicate or unrequested equivalence classes in the response.
        if is_class_requested && first_facet_class_index == Some(result.len()) {
            result.push_parsed(env, equivalence_class);
        }
    }

    // Synthesize an equivalence class (of size one) for each facet that did not
    // appear in the server response due to not being affiliated with any others.
    for uri in requested_facet_uris {
        if !facet_uri_to_class_index.contains_key(uri.potentially_invalid_spec()) {
            result.add_single(Facet {
                uri: uri.clone(),
                ..Default::default()
            });
        }
    }

    true
}

/// `ParseLookupAffiliationResponse`: parses `response` for the facets in
/// `requested_facet_uris` into `result`. Returns false if the response is
/// self-inconsistent.
pub fn parse_lookup_affiliation_response(
    env: &UrlEnv,
    requested_facet_uris: &[FacetUri],
    response: &affiliation_pb::LookupAffiliationByHashPrefixResponse,
    result: &mut ParsedFetchResponse,
) -> bool {
    for domain in &response.psl_extensions {
        result.psl_extensions.push(domain.as_bytes().to_vec());
    }
    parse_response(
        env,
        requested_facet_uris,
        &response.affiliations,
        &mut result.affiliations,
    ) && parse_response(
        env,
        requested_facet_uris,
        &response.groups,
        &mut result.groupings,
    )
}
