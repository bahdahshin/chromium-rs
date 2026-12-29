// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `services/network/public/cpp/cors/origin_access_list.h` and `.cc`.
//!
//! The lists are keyed by the serialized source origin. The C++ `std::map`
//! iterates in byte order of that key, which a `BTreeMap<Vec<u8>, _>` does too.

use std::collections::BTreeMap;

use chromium_mojom::services::network::public::mojom::cors_origin_pattern::{
    CorsDomainMatchMode, CorsOriginAccessMatchPriority, CorsOriginAccessPatterns,
    CorsOriginPattern, CorsPortMatchMode,
};
use services_network_s6::resource_request::ResourceRequest;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

use crate::origin_access_entry::{CorsDeps, MatchResult, OriginAccessEntry};

/// `OriginAccessList::AccessState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessState {
    /// The destination is allowed.
    Allowed,
    /// The destination is blocked.
    Blocked,
    /// The destination is not in the list.
    NotListed,
}

/// The allow and block entries for one source origin. The C++ `flat_map` from
/// `MapType` to `Patterns` has the same two keys, so a missing key is an
/// empty list here.
#[derive(Debug, Default)]
struct PatternsMap {
    allow: Vec<OriginAccessEntry>,
    block: Vec<OriginAccessEntry>,
}

impl PatternsMap {
    fn entries(&self, block: bool) -> &[OriginAccessEntry] {
        if block {
            &self.block
        } else {
            &self.allow
        }
    }

    fn entries_mut(&mut self, block: bool) -> &mut Vec<OriginAccessEntry> {
        if block {
            &mut self.block
        } else {
            &mut self.allow
        }
    }
}

/// The highest priority of the entries of one list that match
/// `destination_origin`. `kNoMatchingOrigin` if none match.
fn get_highest_priority_of_rule_for_origin<D: UrlFunctions>(
    deps: &CorsDeps<'_, D>,
    destination_origin: &Origin,
    patterns_map: &PatternsMap,
    block: bool,
) -> CorsOriginAccessMatchPriority {
    let mut highest_priority = CorsOriginAccessMatchPriority::kNoMatchingOrigin;
    for entry in patterns_map.entries(block) {
        if entry.matches_origin(deps, destination_origin) != MatchResult::DoesNotMatchOrigin {
            highest_priority = highest_priority.max(entry.priority());
        }
    }
    highest_priority
}

/// Builds the entries for `patterns`, replacing the list of one type.
fn set_for_origin<D: UrlFunctions>(
    deps: &CorsDeps<'_, D>,
    source_origin: &Origin,
    patterns: &[CorsOriginPattern],
    map: &mut BTreeMap<Vec<u8>, PatternsMap>,
    block: bool,
) {
    debug_assert!(!source_origin.opaque());
    let source = source_origin.serialize();
    let patterns_map = map.entry(source.clone()).or_default();
    let patterns_for_type = patterns_map.entries_mut(block);
    patterns_for_type.clear();
    for pattern in patterns {
        patterns_for_type.push(new_entry(deps, pattern));
    }
    if patterns_map.allow.is_empty() && patterns_map.block.is_empty() {
        map.remove(&source);
    }
}

/// Appends one entry to the list of one type.
fn add_for_origin<D: UrlFunctions>(
    deps: &CorsDeps<'_, D>,
    source_origin: &Origin,
    pattern: &CorsOriginPattern,
    map: &mut BTreeMap<Vec<u8>, PatternsMap>,
    block: bool,
) {
    debug_assert!(!source_origin.opaque());
    let entry = new_entry(deps, pattern);
    map.entry(source_origin.serialize())
        .or_default()
        .entries_mut(block)
        .push(entry);
}

fn new_entry<D: UrlFunctions>(
    deps: &CorsDeps<'_, D>,
    pattern: &CorsOriginPattern,
) -> OriginAccessEntry {
    OriginAccessEntry::new(
        deps,
        &pattern.protocol,
        &pattern.domain,
        pattern.port,
        pattern.domain_match_mode,
        pattern.port_match_mode,
        pattern.priority,
    )
}

/// `url::Origin` as the mojom `url.mojom.Origin`. The keys of the lists are
/// serialized non-opaque origins, so no nonce is sent. The nonce of an
/// opaque origin is not reachable from this crate.
pub(crate) fn to_mojom_origin(origin: &Origin) -> chromium_mojom::url::mojom::origin::Origin {
    chromium_mojom::url::mojom::origin::Origin {
        scheme: String::from_utf8_lossy(origin.scheme()).into_owned(),
        host: String::from_utf8_lossy(origin.host()).into_owned(),
        port: origin.port(),
        nonce_if_opaque: None,
    }
}

/// Access rules that allow or block a destination for each source origin.
/// Only the origins that have at least one rule are in the list.
#[derive(Debug, Default)]
pub struct OriginAccessList {
    map: BTreeMap<Vec<u8>, PatternsMap>,
}

impl OriginAccessList {
    /// Creates an empty list.
    pub fn new() -> Self {
        Self::default()
    }

    /// Clears the allow list for `source_origin`, and sets it to `patterns`.
    /// When two or more patterns match, the higher `priority` wins.
    pub fn set_allow_list_for_origin<D: UrlFunctions>(
        &mut self,
        deps: &CorsDeps<'_, D>,
        source_origin: &Origin,
        patterns: &[CorsOriginPattern],
    ) {
        set_for_origin(deps, source_origin, patterns, &mut self.map, false);
    }

    /// Adds an access pattern to the allow list for `source_origin`.
    #[allow(clippy::too_many_arguments)]
    pub fn add_allow_list_entry_for_origin<D: UrlFunctions>(
        &mut self,
        deps: &CorsDeps<'_, D>,
        source_origin: &Origin,
        protocol: &str,
        domain: &str,
        port: u16,
        domain_match_mode: CorsDomainMatchMode,
        port_match_mode: CorsPortMatchMode,
        priority: CorsOriginAccessMatchPriority,
    ) {
        let pattern = CorsOriginPattern {
            protocol: protocol.to_owned(),
            domain: domain.to_owned(),
            port,
            domain_match_mode,
            port_match_mode,
            priority,
        };
        add_for_origin(deps, source_origin, &pattern, &mut self.map, false);
    }

    /// Clears the block list for `source_origin`, and sets it to `patterns`.
    pub fn set_block_list_for_origin<D: UrlFunctions>(
        &mut self,
        deps: &CorsDeps<'_, D>,
        source_origin: &Origin,
        patterns: &[CorsOriginPattern],
    ) {
        set_for_origin(deps, source_origin, patterns, &mut self.map, true);
    }

    /// Adds an access pattern to the block list for `source_origin`.
    #[allow(clippy::too_many_arguments)]
    pub fn add_block_list_entry_for_origin<D: UrlFunctions>(
        &mut self,
        deps: &CorsDeps<'_, D>,
        source_origin: &Origin,
        protocol: &str,
        domain: &str,
        port: u16,
        domain_match_mode: CorsDomainMatchMode,
        port_match_mode: CorsPortMatchMode,
        priority: CorsOriginAccessMatchPriority,
    ) {
        let pattern = CorsOriginPattern {
            protocol: protocol.to_owned(),
            domain: domain.to_owned(),
            port,
            domain_match_mode,
            port_match_mode,
            priority,
        };
        add_for_origin(deps, source_origin, &pattern, &mut self.map, true);
    }

    /// Clears the allow and block lists for `source_origin`.
    pub fn clear_for_origin(&mut self, source_origin: &Origin) {
        debug_assert!(!source_origin.opaque());
        self.map.remove(&source_origin.serialize());
    }

    /// Clears the allow and block lists of all origins.
    pub fn clear(&mut self) {
        self.map.clear();
    }

    /// Returns the access state of `destination` in the list for
    /// `source_origin`. An opaque source origin is blocked.
    pub fn check_access_state<D: UrlFunctions>(
        &self,
        deps: &CorsDeps<'_, D>,
        source_origin: &Origin,
        destination: &GURL,
    ) -> AccessState {
        if source_origin.opaque() {
            return AccessState::Blocked;
        }
        let destination_origin = Origin::create(deps.url, destination);
        let Some(patterns_map) = self.map.get(&source_origin.serialize()) else {
            return AccessState::NotListed;
        };
        let allow_list_priority =
            get_highest_priority_of_rule_for_origin(deps, &destination_origin, patterns_map, false);
        let block_list_priority =
            get_highest_priority_of_rule_for_origin(deps, &destination_origin, patterns_map, true);
        let none = CorsOriginAccessMatchPriority::kNoMatchingOrigin;
        if block_list_priority == none {
            if allow_list_priority == none {
                AccessState::NotListed
            } else {
                AccessState::Allowed
            }
        } else if allow_list_priority > block_list_priority {
            AccessState::Allowed
        } else {
            AccessState::Blocked
        }
    }

    /// Returns the access state of `request.url`, for the origin of
    /// the request. The isolated world origin is used if there is one, and
    /// otherwise the request initiator.
    ///
    /// The C++ requires a request initiator (`DCHECK`). Here a request without any origin is not listed.
    pub fn check_access_state_for_request<D: UrlFunctions>(
        &self,
        deps: &CorsDeps<'_, D>,
        request: &ResourceRequest,
    ) -> AccessState {
        debug_assert!(request.request_initiator.is_some());
        let source_origin = request
            .isolated_world_origin
            .as_ref()
            .or(request.request_initiator.as_ref());
        match source_origin {
            Some(source_origin) => self.check_access_state(deps, source_origin, &request.url),
            None => AccessState::NotListed,
        }
    }

    /// Creates the mojom values that represent the lists, one per source
    /// origin, in the order of the serialized origins.
    pub fn create_cors_origin_access_patterns_list<D: UrlFunctions>(
        &self,
        deps: &CorsDeps<'_, D>,
    ) -> Vec<CorsOriginAccessPatterns> {
        self.map
            .iter()
            .map(|(source, patterns_map)| {
                let source_origin = Origin::create(deps.url, &GURL::from_bytes(deps.url, source));
                CorsOriginAccessPatterns {
                    source_origin: to_mojom_origin(&source_origin),
                    allow_patterns: patterns_map
                        .allow
                        .iter()
                        .map(OriginAccessEntry::create_cors_origin_pattern)
                        .collect(),
                    block_patterns: patterns_map
                        .block
                        .iter()
                        .map(OriginAccessEntry::create_cors_origin_pattern)
                        .collect(),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use chromium_mojom::services::network::public::mojom::cors_origin_pattern::{
        CorsDomainMatchMode as Dm, CorsOriginAccessMatchPriority as Prio, CorsPortMatchMode as Pm,
    };
    use services_network_s6::resource_request::ResourceRequest;
    use url_parse_s1::gurl;

    use super::AccessState::{Allowed, NotListed};
    use super::*;
    use crate::test_util::with_deps;

    const ANY_PORT: u16 = 0;
    const HTTPS_PORT: u16 = 443;

    fn origin(spec: &str) -> Origin {
        with_deps(|deps| Origin::create(deps.url, &gurl(spec)))
    }

    /// The `OriginAccessListTest` fixture. Each test builds its own list.
    struct Fixture {
        list: OriginAccessList,
        source: Origin,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                list: OriginAccessList::new(),
                source: origin("https://chromium.org"),
            }
        }

        fn is_allowed(&self, destination: &Origin) -> bool {
            with_deps(|deps| {
                let url = destination.get_url(deps.url);
                self.list.check_access_state(deps, &self.source, &url) == Allowed
            })
        }

        fn check_access(
            &self,
            initiator: &Origin,
            isolated: Option<&Origin>,
            url: &str,
        ) -> AccessState {
            with_deps(|deps| {
                let request = ResourceRequest {
                    url: gurl(url),
                    request_initiator: Some(initiator.clone()),
                    isolated_world_origin: isolated.cloned(),
                    ..Default::default()
                };
                self.list.check_access_state_for_request(deps, &request)
            })
        }

        fn set_allow(&mut self, protocol: &str, host: &str, port: u16, dm: Dm, pm: Pm) {
            let pattern = CorsOriginPattern {
                protocol: protocol.into(),
                domain: host.into(),
                port,
                domain_match_mode: dm,
                port_match_mode: pm,
                priority: Prio::kDefaultPriority,
            };
            with_deps(|deps| {
                self.list.set_allow_list_for_origin(
                    deps,
                    &self.source,
                    std::slice::from_ref(&pattern),
                )
            });
        }

        fn set_block(&mut self, protocol: &str, host: &str, port: u16, dm: Dm, pm: Pm) {
            let pattern = CorsOriginPattern {
                protocol: protocol.into(),
                domain: host.into(),
                port,
                domain_match_mode: dm,
                port_match_mode: pm,
                priority: Prio::kDefaultPriority,
            };
            with_deps(|deps| {
                self.list.set_block_list_for_origin(
                    deps,
                    &self.source,
                    std::slice::from_ref(&pattern),
                )
            });
        }

        fn add_allow(&mut self, protocol: &str, host: &str, port: u16, dm: Dm, pm: Pm, prio: Prio) {
            with_deps(|deps| {
                self.list.add_allow_list_entry_for_origin(
                    deps,
                    &self.source,
                    protocol,
                    host,
                    port,
                    dm,
                    pm,
                    prio,
                )
            });
        }

        fn add_block(&mut self, protocol: &str, host: &str, port: u16, dm: Dm, pm: Pm, prio: Prio) {
            with_deps(|deps| {
                self.list.add_block_list_entry_for_origin(
                    deps,
                    &self.source,
                    protocol,
                    host,
                    port,
                    dm,
                    pm,
                    prio,
                )
            });
        }
    }

    fn example() -> Origin {
        origin("https://example.com")
    }

    /// From `IsAccessAllowedWithPort`.
    #[test]
    fn is_access_allowed_with_port() {
        let mut f = Fixture::new();
        let example = example();
        let other_port = origin("https://example.com:10443");
        assert!(!f.is_allowed(&example));
        f.set_allow(
            "https",
            "example.com",
            HTTPS_PORT,
            Dm::kDisallowSubdomains,
            Pm::kAllowOnlySpecifiedPort,
        );
        assert!(f.is_allowed(&example));
        assert!(!f.is_allowed(&other_port));
        f.set_allow(
            "https",
            "example.com",
            ANY_PORT,
            Dm::kDisallowSubdomains,
            Pm::kAllowAnyPort,
        );
        assert!(f.is_allowed(&example));
        assert!(f.is_allowed(&other_port));
    }

    /// From `IsAccessAllowedForIsolatedWorldOrigin`.
    #[test]
    fn is_access_allowed_for_isolated_world_origin() {
        let mut f = Fixture::new();
        let target = "https://example.com";
        let another_port = origin("https://example.com:10443");
        let source = f.source.clone();
        f.set_allow(
            "https",
            "example.com",
            HTTPS_PORT,
            Dm::kDisallowSubdomains,
            Pm::kAllowOnlySpecifiedPort,
        );
        assert_eq!(Allowed, f.check_access(&source, None, target));
        assert_eq!(
            Allowed,
            f.check_access(&another_port, Some(&source), target)
        );
        assert_eq!(
            NotListed,
            f.check_access(&source, Some(&another_port), target)
        );
    }

    /// From `IsAccessAllowed`.
    #[test]
    fn is_access_allowed() {
        let mut f = Fixture::new();
        let example = example();
        let sub = origin("https://sub.example.com");
        let http = origin("http://example.com");
        assert!(!f.is_allowed(&example) && !f.is_allowed(&sub) && !f.is_allowed(&http));
        f.set_allow(
            "https",
            "example.com",
            ANY_PORT,
            Dm::kDisallowSubdomains,
            Pm::kAllowAnyPort,
        );
        assert!(f.is_allowed(&example));
        assert!(!f.is_allowed(&sub));
        assert!(!f.is_allowed(&http));
        f.list.clear();
        assert!(!f.is_allowed(&example) && !f.is_allowed(&sub) && !f.is_allowed(&http));
        f.add_allow(
            "https",
            "example.com",
            ANY_PORT,
            Dm::kAllowSubdomains,
            Pm::kAllowAnyPort,
            Prio::kDefaultPriority,
        );
        assert!(f.is_allowed(&example));
        assert!(f.is_allowed(&sub));
        assert!(!f.is_allowed(&http));
    }

    /// From `IsAccessAllowedWildCard`.
    #[test]
    fn is_access_allowed_wild_card() {
        let mut f = Fixture::new();
        f.set_allow(
            "https",
            "",
            ANY_PORT,
            Dm::kAllowSubdomains,
            Pm::kAllowAnyPort,
        );
        assert!(f.is_allowed(&example()));
        assert!(f.is_allowed(&origin("https://google.com")));
        assert!(!f.is_allowed(&origin("http://example.com")));
    }

    /// From `IsAccessAllowedWithBlockListEntry`.
    #[test]
    fn is_access_allowed_with_block_list_entry() {
        let mut f = Fixture::new();
        f.set_allow(
            "https",
            "example.com",
            ANY_PORT,
            Dm::kAllowSubdomains,
            Pm::kAllowAnyPort,
        );
        f.set_block(
            "https",
            "example.com",
            ANY_PORT,
            Dm::kDisallowSubdomains,
            Pm::kAllowAnyPort,
        );
        assert!(!f.is_allowed(&example()));
        assert!(f.is_allowed(&origin("https://sub.example.com")));
    }

    /// From `IsAccessAllowedWildcardWithBlockListEntry`.
    #[test]
    fn is_access_allowed_wildcard_with_block_list_entry() {
        let mut f = Fixture::new();
        f.set_allow(
            "https",
            "",
            ANY_PORT,
            Dm::kAllowSubdomains,
            Pm::kAllowAnyPort,
        );
        f.add_block(
            "https",
            "google.com",
            ANY_PORT,
            Dm::kDisallowSubdomains,
            Pm::kAllowAnyPort,
            Prio::kDefaultPriority,
        );
        assert!(f.is_allowed(&example()));
        assert!(!f.is_allowed(&origin("https://google.com")));
    }

    /// From `IsPriorityRespected`.
    #[test]
    fn is_priority_respected() {
        let mut f = Fixture::new();
        let example = example();
        let sub = origin("https://sub.example.com");
        f.set_allow(
            "https",
            "example.com",
            ANY_PORT,
            Dm::kAllowSubdomains,
            Pm::kAllowAnyPort,
        );
        assert!(f.is_allowed(&example) && f.is_allowed(&sub));
        f.add_block(
            "https",
            "example.com",
            ANY_PORT,
            Dm::kAllowSubdomains,
            Pm::kAllowAnyPort,
            Prio::kLowPriority,
        );
        assert!(!f.is_allowed(&example) && !f.is_allowed(&sub));
        f.add_allow(
            "https",
            "example.com",
            ANY_PORT,
            Dm::kDisallowSubdomains,
            Pm::kAllowAnyPort,
            Prio::kMediumPriority,
        );
        assert!(f.is_allowed(&example));
        assert!(!f.is_allowed(&sub));
    }

    /// From `BlockWhenAllowAndBlockHaveSamePriority`.
    #[test]
    fn block_when_allow_and_block_have_same_priority() {
        let mut f = Fixture::new();
        f.add_allow(
            "https",
            "example.com",
            ANY_PORT,
            Dm::kAllowSubdomains,
            Pm::kAllowAnyPort,
            Prio::kLowPriority,
        );
        assert!(f.is_allowed(&example()));
        f.add_block(
            "https",
            "example.com",
            ANY_PORT,
            Dm::kAllowSubdomains,
            Pm::kAllowAnyPort,
            Prio::kLowPriority,
        );
        assert!(!f.is_allowed(&example()));
    }

    /// From `IsPriorityRespectedReverse`.
    #[test]
    fn is_priority_respected_reverse() {
        let mut f = Fixture::new();
        let example = example();
        let sub = origin("https://sub.example.com");
        f.add_allow(
            "https",
            "example.com",
            ANY_PORT,
            Dm::kDisallowSubdomains,
            Pm::kAllowAnyPort,
            Prio::kMediumPriority,
        );
        assert!(f.is_allowed(&example));
        assert!(!f.is_allowed(&sub));
        f.add_block(
            "https",
            "example.com",
            ANY_PORT,
            Dm::kAllowSubdomains,
            Pm::kAllowAnyPort,
            Prio::kLowPriority,
        );
        assert!(f.is_allowed(&example));
        assert!(!f.is_allowed(&sub));
        f.add_allow(
            "https",
            "example.com",
            ANY_PORT,
            Dm::kAllowSubdomains,
            Pm::kAllowAnyPort,
            Prio::kDefaultPriority,
        );
        assert!(f.is_allowed(&example));
        assert!(!f.is_allowed(&sub));
    }

    /// From `CreateCorsOriginAccessPatternsList`.
    #[test]
    fn create_cors_origin_access_patterns_list() {
        let origin1 = origin("https://foo.google.com");
        let origin2 = origin("https://bar.google.com");
        let mut list = OriginAccessList::new();
        with_deps(|deps| {
            list.add_allow_list_entry_for_origin(
                deps,
                &origin1,
                "https",
                "foo.example.com",
                ANY_PORT,
                Dm::kAllowSubdomains,
                Pm::kAllowAnyPort,
                Prio::kMediumPriority,
            );
            list.add_block_list_entry_for_origin(
                deps,
                &origin2,
                "https",
                "bar.example.com",
                HTTPS_PORT,
                Dm::kDisallowSubdomains,
                Pm::kAllowOnlySpecifiedPort,
                Prio::kDefaultPriority,
            );
        });
        let patterns = with_deps(|deps| list.create_cors_origin_access_patterns_list(deps));
        assert_eq!(2, patterns.len());
        let mojo1 = to_mojom_origin(&origin1);
        let mojo2 = to_mojom_origin(&origin2);
        let first = patterns
            .iter()
            .find(|p| p.source_origin == mojo1)
            .expect("origin1");
        assert!(first.block_patterns.is_empty());
        assert_eq!(1, first.allow_patterns.len());
        let allow = &first.allow_patterns[0];
        assert_eq!(
            ("https", "foo.example.com", ANY_PORT),
            (allow.protocol.as_str(), allow.domain.as_str(), allow.port)
        );
        assert_eq!(Dm::kAllowSubdomains, allow.domain_match_mode);
        assert_eq!(Pm::kAllowAnyPort, allow.port_match_mode);
        assert_eq!(Prio::kMediumPriority, allow.priority);
        let second = patterns
            .iter()
            .find(|p| p.source_origin == mojo2)
            .expect("origin2");
        assert!(second.allow_patterns.is_empty());
        assert_eq!(1, second.block_patterns.len());
        let block = &second.block_patterns[0];
        assert_eq!(
            ("https", "bar.example.com", HTTPS_PORT),
            (block.protocol.as_str(), block.domain.as_str(), block.port)
        );
        assert_eq!(Dm::kDisallowSubdomains, block.domain_match_mode);
        assert_eq!(Pm::kAllowOnlySpecifiedPort, block.port_match_mode);
        assert_eq!(Prio::kDefaultPriority, block.priority);
    }
}
