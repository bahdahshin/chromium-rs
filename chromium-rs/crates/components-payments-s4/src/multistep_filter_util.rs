// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/multistep_filter/core/multistep_filter_util.{h,cc}`.
//!
//! The C++ looks up the registry of a host in the public suffix list that
//! Chromium has built in. Here the caller passes that list as `graph`, and
//! `deps` is the URL parser that the lookup uses to recognise IP addresses.

use std::collections::BTreeMap;

use net_base_s1::registry_controlled_domain::{
    get_domain_and_registry_as_string_piece, PrivateRegistryFilter, SuffixSet,
};
use net_base_s1::url_util::QueryIterator;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

/// The host of `url` as text. Canonical hosts are ASCII, so the empty string
/// is returned only for a URL without a host.
fn host_of(url: &GURL) -> &str {
    std::str::from_utf8(url.host()).unwrap_or("")
}

/// `multistep_filter::GetEtldPlusOneForHost`: the eTLD+1 of `host`. If there is
/// none, the host itself.
pub fn get_etld_plus_one_for_host<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    host: &str,
) -> String {
    let domain = get_domain_and_registry_as_string_piece(
        deps,
        graph,
        host,
        PrivateRegistryFilter::IncludePrivateRegistries,
    );
    if domain.is_empty() {
        return host.to_string();
    }
    domain.to_string()
}

/// `multistep_filter::GetEtldPlusOne`: the eTLD+1 of the host of `url`.
pub fn get_etld_plus_one<D: UrlFunctions>(deps: &D, graph: &dyn SuffixSet, url: &GURL) -> String {
    get_etld_plus_one_for_host(deps, graph, host_of(url))
}

/// `multistep_filter::IsSameDomainOrHost`: true if `url` and `other` have the
/// same eTLD+1, or the same host if there is none.
pub fn is_same_domain_or_host<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    url: &GURL,
    other: &GURL,
) -> bool {
    get_etld_plus_one(deps, graph, url) == get_etld_plus_one(deps, graph, other)
}

/// The URL without its query and its fragment. For a canonical URL, the first
/// `?` or `#` starts the query or the fragment, as `ReplaceComponents` with
/// `ClearQuery` and `ClearRef` removes them.
fn base_spec(url: &GURL) -> &[u8] {
    let spec = url.spec();
    let end = spec
        .iter()
        .position(|&byte| byte == b'?' || byte == b'#')
        .unwrap_or(spec.len());
    &spec[..end]
}

/// `multistep_filter::IsUrlSubsumedBy`: true if `candidate_url` is redundant
/// given `reference_url`. It has the same base URL, and its query parameters
/// are a subset of the parameters of the reference, counted with their
/// multiplicity.
pub fn is_url_subsumed_by(candidate_url: &GURL, reference_url: &GURL) -> bool {
    if !candidate_url.is_valid() || !reference_url.is_valid() {
        return false;
    }
    if candidate_url == reference_url {
        return true;
    }
    // If base URLs (everything except query and ref) are different, it's not
    // redundant.
    if base_spec(candidate_url) != base_spec(reference_url) {
        return false;
    }

    // The parameters of the reference, with the number of each.
    let mut reference_params: BTreeMap<(Vec<u8>, Vec<u8>), usize> = BTreeMap::new();
    let mut iterator = QueryIterator::new(reference_url);
    while !iterator.is_at_end() {
        let key = iterator.get_key().to_vec();
        let value = iterator.get_unescaped_value().to_vec();
        *reference_params.entry((key, value)).or_insert(0) += 1;
        iterator.advance();
    }

    // If the candidate parameters are a subset of (or identical to) the
    // reference URL parameters, the candidate is redundant. Each match uses up
    // one of the reference parameters.
    let mut iterator = QueryIterator::new(candidate_url);
    while !iterator.is_at_end() {
        let key = iterator.get_key().to_vec();
        let value = iterator.get_unescaped_value().to_vec();
        match reference_params.get_mut(&(key, value)) {
            Some(count) if *count > 0 => *count -= 1,
            _ => return false,
        }
        iterator.advance();
    }
    true
}

#[cfg(test)]
#[path = "multistep_filter_util_tests.rs"]
mod tests;
