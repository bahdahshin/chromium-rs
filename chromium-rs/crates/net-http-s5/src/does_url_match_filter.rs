// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/does_url_match_filter.{h,cc}`.

use std::collections::BTreeSet;

use net_base_s1::registry_controlled_domain::{
    get_domain_and_registry_as_string_piece_for_origin, PrivateRegistryFilter, SuffixSet,
};
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `net::UrlFilterType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UrlFilterType {
    /// The filter matches the URLs that match the origins or domains.
    TrueIfMatches,
    /// The filter matches the URLs that do not match the origins or domains.
    FalseIfMatches,
}

/// `MatchesOriginOrDomain`. The origin matches if it is in `origins`, or if
/// its registrable domain (including private registries) is in `domains`.
/// The domain is the host when there is no registrable domain.
// `Origin` orders by its scheme, host and port, and its nonce does not take
// part in the ordering, so the set's keys do not change.
#[allow(clippy::mutable_key_type)]
fn matches_origin_or_domain(
    origins: &BTreeSet<Origin>,
    domains: &BTreeSet<String>,
    origin: &Origin,
    graph: &dyn SuffixSet,
) -> bool {
    if origins.contains(origin) {
        return true;
    }
    if domains.is_empty() {
        return false;
    }
    let deps = Url::default();
    let url_registerable_domain = get_domain_and_registry_as_string_piece_for_origin(
        &deps,
        graph,
        origin,
        PrivateRegistryFilter::IncludePrivateRegistries,
    );
    // The host of an origin is canonical ASCII, so it is always UTF-8. A host
    // that is not UTF-8 cannot be in `domains`, which holds `String`s.
    let domain = if url_registerable_domain.is_empty() {
        std::str::from_utf8(origin.host()).unwrap_or("")
    } else {
        url_registerable_domain
    };
    domains.contains(domain)
}

/// `net::DoesUrlMatchFilter`. `graph` is the public suffix list that the C++
/// code reads from the registry-controlled-domain global.
// `Origin` orders by its scheme, host and port, and its nonce does not take
// part in the ordering, so the set's keys do not change.
#[allow(clippy::mutable_key_type)]
pub fn does_url_match_filter(
    filter_type: UrlFilterType,
    origins: &BTreeSet<Origin>,
    domains: &BTreeSet<String>,
    url: &GURL,
    graph: &dyn SuffixSet,
) -> bool {
    let origin = Origin::create(&Url::default(), url);
    matches_origin_or_domain(origins, domains, &origin, graph)
        == (filter_type == UrlFilterType::TrueIfMatches)
}
