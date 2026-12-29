// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/url_formatter/spoof_checks/top_domains/top_domain_util.h`
//! and `.cc`: the hostname helpers that the spoof checks use.
//!
//! The C++ code reads the registry from a graph that is built into Chromium.
//! Here the caller passes the IDNA converter and the suffix graph.

use net_base_s1::registry_controlled_domain::{
    permissive_get_host_registry, PrivateRegistryFilter, SuffixSet, UnknownRegistryFilter,
};
use third_party_api::icu::Idna;

/// `kMinLengthForEditDistance`.
const MIN_LENGTH_FOR_EDIT_DISTANCE: usize = 5;

/// `IsEditDistanceCandidate(hostname)`: whether the hostname, without its
/// registry, is long enough for an edit distance check.
pub fn is_edit_distance_candidate(idna: &dyn Idna, graph: &dyn SuffixSet, hostname: &str) -> bool {
    !hostname.is_empty()
        && hostname_without_registry(idna, graph, hostname).len() >= MIN_LENGTH_FOR_EDIT_DISTANCE
}

/// `HostnameWithoutRegistry(hostname)`: the hostname without its registry
/// (for example "google" for "google.com.tr"), with leading and trailing dots
/// removed. A hostname without a known registry is returned whole.
///
/// The C++ `DCHECK` on an empty hostname is a `debug_assert`.
pub fn hostname_without_registry(idna: &dyn Idna, graph: &dyn SuffixSet, hostname: &str) -> String {
    debug_assert!(!hostname.is_empty());
    let registry_size = permissive_get_host_registry(
        idna,
        graph,
        hostname,
        UnknownRegistryFilter::ExcludeUnknownRegistries,
        PrivateRegistryFilter::ExcludePrivateRegistries,
    )
    .map_or(0, str::len);
    // The C++ `npos` wraps around, so that `substr` keeps the whole string.
    let kept = hostname.len().saturating_sub(registry_size);
    // The registry is a suffix of `hostname`, so `kept` is a char boundary.
    let out = hostname.get(..kept).unwrap_or(hostname);
    out.trim_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s1::registry_controlled_domain::RuleList;

    /// A suffix graph with the public and private rules that the tests need.
    /// It is a small subset of the public suffix list, not the whole list.
    fn graph() -> RuleList {
        RuleList::new(&["com", "tr", "com.tr"], &["blogspot.com"])
    }

    /// A converter for ASCII hosts. The C++ tests run ICU, which is not ported,
    /// and every test host here is ASCII.
    struct AsciiIdna;

    impl Idna for AsciiIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            host.iter().all(|&c| c < 0x80).then(|| host.to_vec())
        }
    }

    #[test]
    fn is_edit_distance_candidate_test() {
        let idna = AsciiIdna;
        let graph = graph();
        assert!(!is_edit_distance_candidate(&idna, &graph, ""));
        assert!(is_edit_distance_candidate(&idna, &graph, "google.com"));
        // Domain label ("abc") is too short, even though the whole string is long
        // enough.
        assert!(!is_edit_distance_candidate(&idna, &graph, "abc.com.tr"));
        // Also too short.
        assert!(!is_edit_distance_candidate(&idna, &graph, "abcd.com.tr"));
        // Label has 5 characters, which is sufficient.
        assert!(is_edit_distance_candidate(&idna, &graph, "abcde.com.tr"));
    }

    #[test]
    fn hostname_without_registry_test() {
        let idna = AsciiIdna;
        let graph = graph();
        assert_eq!("google", hostname_without_registry(&idna, &graph, "google"));
        assert_eq!(
            "google",
            hostname_without_registry(&idna, &graph, "google.")
        );
        assert_eq!(
            "google",
            hostname_without_registry(&idna, &graph, "google..")
        );
        assert_eq!(
            "google",
            hostname_without_registry(&idna, &graph, "google.com")
        );
        assert_eq!(
            "google",
            hostname_without_registry(&idna, &graph, "google.com.tr")
        );
        // blogspot.com is a private registry.
        assert_eq!(
            "blogspot",
            hostname_without_registry(&idna, &graph, "blogspot.com")
        );
    }
}
