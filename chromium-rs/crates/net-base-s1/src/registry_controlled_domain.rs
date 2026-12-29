// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `net/base/registry_controlled_domains/registry_controlled_domain.h`
//! and `.cc`: the registry of a host, and the domain that a registry
//! controls, such as `example.co.uk` for `www.example.co.uk`.
//!
//! The C++ looks the host up in a graph built from the public suffix list
//! (`effective_tld_names-reversed-inc.cc`, generated from
//! `effective_tld_names.dat`). That graph and its lookup
//! (`LookupSuffixInReversedSet`) are not in a crate. The caller passes an
//! implementation of [`SuffixSet`] instead.
//!
//! The C++ graph is a global, and a process-wide cache keeps the last lookups.
//! Here [`CachedSuffixSet`] holds a graph with its cache. The functions use the
//! cache of the graph that they get, if it has one.

use std::cell::RefCell;
use std::rc::Rc;

use third_party_api::icu::Idna;
use url_s1::url_canon::{CanonHostInfo, CanonOutput, Family};
use url_s2::gurl::GURL;
use url_s2::url_util::{host_is_ip_address, UrlFunctions};
use url_s3::origin::Origin;
use url_s3::url_canon_host::{canonicalize_host_substring, HostUnit};

use crate::url_util::canonicalize_host;

/// Whether private registries, such as `blogspot.com`, are part of the
/// registries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrivateRegistryFilter {
    /// Private registries are not registries.
    ExcludePrivateRegistries,
    /// Private registries are registries.
    IncludePrivateRegistries,
}

/// Whether a host with an unknown suffix has a registry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnknownRegistryFilter {
    /// An unknown suffix is not a registry.
    ExcludeUnknownRegistries,
    /// The last label of an unknown suffix is the registry.
    IncludeUnknownRegistries,
}

/// The rule that matched a host. These are the tags of `DomainRuleTag`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SuffixMatch<'h> {
    /// The matched suffix, which is the tail of the host.
    pub suffix: &'h str,
    /// The rule is a wildcard, such as `*.ck`.
    pub is_wildcard: bool,
    /// The rule is an exception, such as `!www.ck`.
    pub is_exception: bool,
}

/// The public suffix graph. `LookupSuffixInReversedSet` in C++.
pub trait SuffixSet {
    /// Returns the longest suffix of `host` that is a rule, or `None` if no
    /// rule matches. `include_private` says whether private rules count. The
    /// suffix is always the tail of `host`.
    fn lookup_suffix_in_reversed_set<'h>(
        &self,
        include_private: bool,
        host: &'h str,
    ) -> Option<SuffixMatch<'h>>;

    /// `GetLookupCache`: the cache of the last lookups in this graph, if it has
    /// one.
    fn get_lookup_cache(&self) -> Option<&RegistryLookupCache> {
        None
    }
}

/// `RegistryLookupCache::CachedRegistryLookup`: the input of a lookup, and the
/// offset of its result in the host.
#[derive(Clone, Debug)]
struct CachedRegistryLookup {
    host: String,
    private_filter: PrivateRegistryFilter,
    offset: usize,
}

impl CachedRegistryLookup {
    fn new(host: &str, private_filter: PrivateRegistryFilter, offset: usize) -> Self {
        Self {
            host: host.to_owned(),
            private_filter,
            offset,
        }
    }
}

const MAX_CACHE_SIZE: usize = 5;

/// `RegistryLookupCache`: the results of the last five lookups. C++ also counts
/// one in 100,000 hits and misses in the histogram
/// `Net.RegistryControlledDomains.GetDomainAndRegistry.CacheHit.Sampled`. The
/// random choice and the histogram are for the caller, in `on_lookup`.
#[derive(Default)]
pub struct RegistryLookupCache {
    entries: RefCell<([Option<CachedRegistryLookup>; MAX_CACHE_SIZE], usize)>,
    on_lookup: Option<Box<dyn Fn(bool)>>,
}

impl RegistryLookupCache {
    /// `Get`: the part of `host` that was stored for it.
    fn get<'h>(&self, host: &'h str, private_filter: PrivateRegistryFilter) -> Option<&'h str> {
        let result = self
            .entries
            .borrow()
            .0
            .iter()
            .flatten()
            .find(|c| c.host == host && c.private_filter == private_filter)
            .and_then(|c| host.get(c.offset..));
        if let Some(on_lookup) = &self.on_lookup {
            on_lookup(result.is_some());
        }
        result
    }

    /// `Set`: stores a result in place of the oldest one.
    fn set(&self, host: &str, private_filter: PrivateRegistryFilter, offset: usize) {
        let (cache, write_index) = &mut *self.entries.borrow_mut();
        if let Some(entry) = cache.get_mut(*write_index) {
            *entry = Some(CachedRegistryLookup::new(host, private_filter, offset));
        }
        *write_index = (*write_index + 1) % MAX_CACHE_SIZE;
    }
}

/// A graph with a cache of the last lookups: `g_graph` and the
/// `RegistryLookupCache` of C++.
pub struct CachedSuffixSet {
    graph: RefCell<Rc<dyn SuffixSet>>,
    cache: RegistryLookupCache,
}

impl CachedSuffixSet {
    /// `on_lookup` is called after each lookup in the cache, with true for a hit.
    pub fn new(graph: Rc<dyn SuffixSet>, on_lookup: Option<Box<dyn Fn(bool)>>) -> Self {
        Self {
            graph: RefCell::new(graph),
            cache: RegistryLookupCache {
                entries: RefCell::default(),
                on_lookup,
            },
        }
    }

    /// `RegistryLookupCache::SetGraphForTesting`: replaces the graph and clears
    /// the cache.
    pub fn set_graph_for_testing(&self, graph: Rc<dyn SuffixSet>) {
        self.graph.replace(graph);
        self.cache.entries.take();
    }
}

impl SuffixSet for CachedSuffixSet {
    fn lookup_suffix_in_reversed_set<'h>(
        &self,
        include_private: bool,
        host: &'h str,
    ) -> Option<SuffixMatch<'h>> {
        let graph = Rc::clone(&self.graph.borrow());
        graph.lookup_suffix_in_reversed_set(include_private, host)
    }

    fn get_lookup_cache(&self) -> Option<&RegistryLookupCache> {
        Some(&self.cache)
    }
}

/// `ScopedFindDomainGraphForTesting`: uses another graph until it is dropped.
pub struct ScopedFindDomainGraphForTesting<'a> {
    set: &'a CachedSuffixSet,
    previous_graph: Rc<dyn SuffixSet>,
}

impl<'a> ScopedFindDomainGraphForTesting<'a> {
    pub fn new(set: &'a CachedSuffixSet, graph: Rc<dyn SuffixSet>) -> Self {
        let previous_graph = Rc::clone(&set.graph.borrow());
        set.set_graph_for_testing(graph);
        Self {
            set,
            previous_graph,
        }
    }
}

impl Drop for ScopedFindDomainGraphForTesting<'_> {
    fn drop(&mut self) {
        self.set
            .set_graph_for_testing(Rc::clone(&self.previous_graph));
    }
}

/// A [`SuffixSet`] from a list of rules in the format of
/// `effective_tld_names.dat`: `com`, `*.ck` or `!www.ck`. C++ uses a graph that
/// is made when Chromium is built; this finds the same with a plain search.
#[derive(Clone, Debug, Default)]
pub struct RuleList {
    /// The suffix without its mark, whether the rule is a wildcard, an exception,
    /// and private.
    rules: Vec<(String, bool, bool, bool)>,
}

impl RuleList {
    pub fn new(rules: &[&str], private_rules: &[&str]) -> Self {
        let entry = |rule: &str, private| {
            let wildcard = rule.strip_prefix("*.");
            let exception = rule.strip_prefix('!');
            let suffix = wildcard.or(exception).unwrap_or(rule).to_owned();
            (suffix, wildcard.is_some(), exception.is_some(), private)
        };
        let public = rules.iter().map(|rule| entry(rule, false));
        let private = private_rules.iter().map(|rule| entry(rule, true));
        Self {
            rules: public.chain(private).collect(),
        }
    }
}

impl SuffixSet for RuleList {
    fn lookup_suffix_in_reversed_set<'h>(
        &self,
        include_private: bool,
        host: &'h str,
    ) -> Option<SuffixMatch<'h>> {
        let rules = self.rules.iter().filter(|rule| include_private || !rule.3);
        let matches = rules.filter_map(|(rule, is_wildcard, is_exception, _)| {
            let rest = host.strip_suffix(rule.as_str())?;
            (rest.is_empty() || rest.ends_with('.')).then(|| SuffixMatch {
                suffix: host.get(rest.len()..).unwrap_or(""),
                is_wildcard: *is_wildcard,
                is_exception: *is_exception,
            })
        });
        matches.max_by_key(|found| found.suffix.len())
    }
}

/// The registry found for a host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RegistryResult<'h> {
    /// The registry, which is the tail of the host.
    registry: &'h str,
    /// True if the host is the registry itself, such as `co.uk`.
    is_registry_identifier: bool,
}

/// The registry of a host without leading or trailing dots. The C++ is
/// `GetRegistryInTrimmedHost`.
fn get_registry_in_trimmed_host<'h>(
    graph: &dyn SuffixSet,
    host: &'h str,
    unknown_filter: UnknownRegistryFilter,
    private_filter: PrivateRegistryFilter,
) -> RegistryResult<'h> {
    let include_private = private_filter == PrivateRegistryFilter::IncludePrivateRegistries;
    let Some(found) = graph.lookup_suffix_in_reversed_set(include_private, host) else {
        if unknown_filter == UnknownRegistryFilter::IncludeUnknownRegistries {
            if let Some(last_dot) = host.rfind('.') {
                return RegistryResult {
                    registry: host.get(last_dot + 1..).unwrap_or(""),
                    is_registry_identifier: false,
                };
            }
        }
        return RegistryResult {
            registry: "",
            is_registry_identifier: false,
        };
    };
    let length = found.suffix.len();
    let empty = RegistryResult {
        registry: "",
        is_registry_identifier: false,
    };
    // The C++ CHECKs the suffix and the dot before it. A match that breaks
    // them is not a valid match, so there is no registry.
    if length > host.len() {
        return empty;
    }
    if found.is_wildcard {
        if length == host.len() {
            return RegistryResult {
                registry: "",
                is_registry_identifier: true,
            };
        }
        // The dot before the suffix, and one more label before it.
        if length + 2 > host.len() || host.as_bytes().get(host.len() - length - 1) != Some(&b'.') {
            return empty;
        }
        let search_end = host.len() - length - 2;
        return match host.get(..=search_end).and_then(|h| h.rfind('.')) {
            None => RegistryResult {
                registry: "",
                is_registry_identifier: true,
            },
            Some(preceding_dot) => RegistryResult {
                registry: host.get(preceding_dot + 1..).unwrap_or(""),
                is_registry_identifier: false,
            },
        };
    }
    if found.is_exception {
        // The first label of an exception is not part of the registry.
        let Some(first_dot) = found.suffix.find('.') else {
            return empty;
        };
        return RegistryResult {
            registry: found.suffix.get(first_dot + 1..).unwrap_or(""),
            is_registry_identifier: false,
        };
    }
    if length == host.len() {
        return RegistryResult {
            registry: "",
            is_registry_identifier: true,
        };
    }
    RegistryResult {
        registry: found.suffix,
        is_registry_identifier: false,
    }
}

/// The registry of a host, which may have leading or trailing dots. Returns
/// `None` for an empty host. The registry is the tail of `host`, with any
/// trailing dot. The C++ is `GetRegistryImpl`.
fn get_registry_impl<'h>(
    graph: &dyn SuffixSet,
    host: &'h str,
    unknown_filter: UnknownRegistryFilter,
    private_filter: PrivateRegistryFilter,
) -> Option<RegistryResult<'h>> {
    if host.is_empty() {
        return None;
    }
    // Strip the leading dots.
    let Some(start) = host.find(|c| c != '.') else {
        // The host is only dots.
        return Some(RegistryResult {
            registry: "",
            is_registry_identifier: false,
        });
    };
    let mut end = host.len();
    let mut trimmed = host.get(start..end).unwrap_or("");
    // Strip one trailing dot.
    if trimmed.ends_with('.') {
        end -= 1;
        trimmed = host.get(start..end).unwrap_or("");
    }
    let output = get_registry_in_trimmed_host(graph, trimmed, unknown_filter, private_filter);
    if output.registry.is_empty() {
        return Some(output);
    }
    // The registry ends where the trimmed host ends, and it reaches to the
    // end of the host, with the dot if there is one.
    let registry_start = end - output.registry.len();
    Some(RegistryResult {
        registry: host.get(registry_start..).unwrap_or(""),
        is_registry_identifier: output.is_registry_identifier,
    })
}

/// The domain and registry of a host that is not empty and not an IP address.
/// Returns the empty string if the host has no registry. The C++ is
/// `GetDomainAndRegistryImpl`.
fn get_domain_and_registry_impl<'h>(
    graph: &dyn SuffixSet,
    host: &'h str,
    private_filter: PrivateRegistryFilter,
) -> &'h str {
    let cache = graph.get_lookup_cache();
    if let Some(cached_result) = cache.and_then(|c| c.get(host, private_filter)) {
        return cached_result;
    }
    let registry_length = get_registry_impl(
        graph,
        host,
        UnknownRegistryFilter::IncludeUnknownRegistries,
        private_filter,
    )
    .map_or(0, |result| result.registry.len());
    if registry_length == 0 {
        // No registry.
        return "";
    }
    // The host needs one label before the registry.
    if host.len() < 2 || registry_length > host.len() - 2 {
        return "";
    }
    let search_end = host.len() - registry_length - 2;
    // Move past the dot before the domain, if there is one.
    let offset = host
        .get(..=search_end)
        .and_then(|h| h.rfind('.'))
        .map_or(0, |dot| dot + 1);
    if let Some(cache) = cache {
        cache.set(host, private_filter, offset);
    }
    host.get(offset..).unwrap_or("")
}

/// `GetDomainAndRegistryAsStringPiece` for a host. Returns the empty string
/// for an empty host or an IP address.
pub fn get_domain_and_registry_as_string_piece<'h, D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    host: &'h str,
    filter: PrivateRegistryFilter,
) -> &'h str {
    if host.is_empty() || host_is_ip_address(deps, host.as_bytes()) {
        return "";
    }
    get_domain_and_registry_impl(graph, host, filter)
}

/// Returns true if `a` and `b` have the same domain and registry, or are the
/// same host. The C++ is `SameDomainOrHost` for two hosts.
fn same_domain_or_host_impl<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    host1: &str,
    host2: &str,
    filter: PrivateRegistryFilter,
) -> bool {
    if host1.is_empty() || host2.is_empty() {
        return false;
    }
    if host1 == host2 {
        return true;
    }
    let domain1 = get_domain_and_registry_as_string_piece(deps, graph, host1, filter);
    !domain1.is_empty()
        && domain1 == get_domain_and_registry_as_string_piece(deps, graph, host2, filter)
}

/// `GetDomainAndRegistry` for a host. Canonicalizes the host first. Returns the
/// empty string for an invalid host or an IP address.
pub fn get_domain_and_registry_for_host(
    idna: &dyn Idna,
    graph: &dyn SuffixSet,
    host: &str,
    filter: PrivateRegistryFilter,
) -> String {
    let mut host_info = CanonHostInfo::default();
    let canon_host = canonicalize_host(idna, host, &mut host_info);
    if canon_host.is_empty() || host_info.is_ip_address() {
        return String::new();
    }
    get_domain_and_registry_impl(graph, &canon_host, filter).to_string()
}

/// `GetDomainAndRegistry` for the host of a URL.
pub fn get_domain_and_registry_for_url<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    url: &GURL,
    filter: PrivateRegistryFilter,
) -> String {
    let host = String::from_utf8_lossy(url.host());
    get_domain_and_registry_as_string_piece(deps, graph, &host, filter).to_string()
}

/// `GetDomainAndRegistry` for the host of an origin.
pub fn get_domain_and_registry_for_origin<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    origin: &Origin,
    filter: PrivateRegistryFilter,
) -> String {
    let host = String::from_utf8_lossy(origin.host());
    get_domain_and_registry_as_string_piece(deps, graph, &host, filter).to_string()
}

/// `GetDomainAndRegistryAsStringPiece` for the host of an origin.
pub fn get_domain_and_registry_as_string_piece_for_origin<'o, D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    origin: &'o Origin,
    filter: PrivateRegistryFilter,
) -> &'o str {
    let host = std::str::from_utf8(origin.host()).unwrap_or("");
    get_domain_and_registry_as_string_piece(deps, graph, host, filter)
}

/// `SameDomainOrHost` for the hosts of two URLs.
pub fn same_domain_or_host_for_urls<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    gurl1: &GURL,
    gurl2: &GURL,
    filter: PrivateRegistryFilter,
) -> bool {
    same_domain_or_host_impl(
        deps,
        graph,
        &String::from_utf8_lossy(gurl1.host()),
        &String::from_utf8_lossy(gurl2.host()),
        filter,
    )
}

/// `SameDomainOrHost` for the hosts of two origins.
pub fn same_domain_or_host_for_origins<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    origin1: &Origin,
    origin2: &Origin,
    filter: PrivateRegistryFilter,
) -> bool {
    same_domain_or_host_impl(
        deps,
        graph,
        &String::from_utf8_lossy(origin1.host()),
        &String::from_utf8_lossy(origin2.host()),
        filter,
    )
}

/// `SameDomainOrHost` for the host of a URL and the host of an origin.
pub fn same_domain_or_host_for_url_and_origin<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    gurl: &GURL,
    origin: &Origin,
    filter: PrivateRegistryFilter,
) -> bool {
    same_domain_or_host_impl(
        deps,
        graph,
        &String::from_utf8_lossy(gurl.host()),
        &String::from_utf8_lossy(origin.host()),
        filter,
    )
}

/// `GetRegistry` for the host of a URL. Returns `None` if the host is empty.
pub fn get_registry<'u>(
    graph: &dyn SuffixSet,
    url: &'u GURL,
    unknown_filter: UnknownRegistryFilter,
    private_filter: PrivateRegistryFilter,
) -> Option<&'u str> {
    let host = std::str::from_utf8(url.host()).unwrap_or("");
    get_registry_impl(graph, host, unknown_filter, private_filter).map(|r| r.registry)
}

/// `HostHasRegistryControlledDomain`: true if a host has a registry, and a
/// domain under it. IP addresses have no registry.
pub fn host_has_registry_controlled_domain(
    idna: &dyn Idna,
    graph: &dyn SuffixSet,
    host: &str,
    unknown_filter: UnknownRegistryFilter,
    private_filter: PrivateRegistryFilter,
) -> bool {
    let mut host_info = CanonHostInfo::default();
    let canon_host = canonicalize_host(idna, host, &mut host_info);
    let rcd: Option<&str> = match host_info.family {
        Family::Ipv4 | Family::Ipv6 => return false,
        Family::Broken => {
            permissive_get_host_registry(idna, graph, host, unknown_filter, private_filter)
        }
        Family::Neutral => get_registry_impl(graph, &canon_host, unknown_filter, private_filter)
            .map(|r| r.registry),
    };
    rcd.is_some_and(|registry| !registry.is_empty())
}

/// `HostIsRegistryIdentifier`: true if the canonical host is itself a registry,
/// such as `co.uk`. An invalid or non-canonical host gives false, where the C++
/// CHECKs.
pub fn host_is_registry_identifier(
    idna: &dyn Idna,
    graph: &dyn SuffixSet,
    canon_host: &str,
    private_filter: PrivateRegistryFilter,
) -> bool {
    if canon_host.is_empty() {
        return false;
    }
    let mut host_info = CanonHostInfo::default();
    let canonicalized = canonicalize_host(idna, canon_host, &mut host_info);
    if canonicalized != canon_host || host_info.family != Family::Neutral {
        return false;
    }
    get_registry_impl(
        graph,
        canon_host,
        UnknownRegistryFilter::ExcludeUnknownRegistries,
        private_filter,
    )
    .is_some_and(|result| result.is_registry_identifier)
}

/// `GetCanonicalHostRegistry`: the registry of a canonical host. The C++
/// `DCHECK`s that the host is canonical, and this does too.
pub fn get_canonical_host_registry<'h>(
    idna: &dyn Idna,
    graph: &dyn SuffixSet,
    canon_host: &'h str,
    unknown_filter: UnknownRegistryFilter,
    private_filter: PrivateRegistryFilter,
) -> Option<&'h str> {
    #[cfg(debug_assertions)]
    {
        let mut host_info = CanonHostInfo::default();
        debug_assert_eq!(
            canonicalize_host(idna, canon_host, &mut host_info),
            canon_host
        );
    }
    let _ = idna;
    get_registry_impl(graph, canon_host, unknown_filter, private_filter).map(|r| r.registry)
}

/// A unit that a host can be made of, for the permissive lookup. Text that
/// cannot be canonicalized is kept as UTF-8.
pub trait PermissiveUnit: HostUnit {
    /// `AppendInvalidString`: appends the text, as UTF-8.
    fn append_invalid(text: &[Self], output: &mut CanonOutput);
}

impl PermissiveUnit for u8 {
    fn append_invalid(text: &[u8], output: &mut CanonOutput) {
        output.append(text);
    }
}

impl PermissiveUnit for u16 {
    fn append_invalid(text: &[u16], output: &mut CanonOutput) {
        output.append(String::from_utf16_lossy(text).as_bytes());
    }
}

/// One dot-separated part of a host, and where it is in the canonical output.
#[derive(Clone, Copy, Debug)]
struct MappedHostComponent {
    /// The start of the part in the original host.
    original_begin: usize,
    /// The end of the part in the original host.
    original_end: usize,
    /// The start of the part in the canonical host.
    canonical_begin: usize,
    /// The end of the part in the canonical host.
    canonical_end: usize,
    /// True if the part canonicalized.
    is_canonical: bool,
}

/// The registry of a host that may not be canonical, with the registry taken
/// from the original host. Returns `None` if there is no registry lookup at
/// all. The C++ is `DoPermissiveGetHostRegistry`.
fn do_permissive_get_host_registry<'h, T: PermissiveUnit>(
    idna: &dyn Idna,
    graph: &dyn SuffixSet,
    host: &'h [T],
    unknown_filter: UnknownRegistryFilter,
    private_filter: PrivateRegistryFilter,
) -> Option<&'h [T]> {
    let mut canon_output = CanonOutput::new();
    let mut components: Vec<MappedHostComponent> = Vec::new();
    let mut current = 0usize;
    while current < host.len() {
        let begin = current;
        current = host
            .get(begin..)
            .and_then(|rest| rest.iter().position(|unit| unit.code() == u32::from(b'.')))
            .map_or(host.len(), |offset| begin + offset);
        let host_view = host.get(begin..current).unwrap_or(&[]);
        let mut mapping = MappedHostComponent {
            original_begin: begin,
            original_end: current,
            canonical_begin: canon_output.length(),
            canonical_end: 0,
            is_canonical: true,
        };
        if !canonicalize_host_substring(idna, host_view, &mut canon_output) {
            T::append_invalid(host_view, &mut canon_output);
            mapping.is_canonical = false;
        }
        mapping.canonical_end = canon_output.length();
        components.push(mapping);
        if current < host.len() {
            canon_output.push_back(b'.');
        }
        // Skip the dot itself.
        current += usize::from(current < host.len());
    }
    let canonical_bytes = canon_output
        .data()
        .get(..canon_output.length())
        .unwrap_or(&[]);
    let canonical_host = String::from_utf8_lossy(canonical_bytes).into_owned();
    let canonical_rcd =
        get_registry_impl(graph, &canonical_host, unknown_filter, private_filter)?.registry;
    if canonical_rcd.is_empty() {
        return Some(&[]);
    }
    let canonical_rcd_begin = canonical_host.len() - canonical_rcd.len();
    for mapping in &components {
        if canonical_rcd_begin == mapping.canonical_begin {
            return host.get(mapping.original_begin..);
        }
        if canonical_rcd_begin >= mapping.canonical_end {
            continue;
        }
        if !mapping.is_canonical {
            continue;
        }
        // Try each suffix of the part that starts at a character of the host.
        let mut current_try = mapping.original_end;
        while current_try > mapping.original_begin {
            current_try -= 1;
            let Some(candidate) = host.get(current_try..mapping.original_end) else {
                continue;
            };
            let mut try_output = CanonOutput::new();
            if !canonicalize_host_substring(idna, candidate, &mut try_output) {
                // Invalid substring, skip.
                continue;
            }
            let try_bytes = try_output.data().get(..try_output.length()).unwrap_or(&[]);
            if try_bytes == canonical_rcd.as_bytes() {
                return host.get(current_try..);
            }
        }
    }
    Some(&[])
}

/// `PermissiveGetHostRegistry` for a host given as text. Returns `None` if the
/// registry lookup of the canonical host has no answer.
pub fn permissive_get_host_registry<'h>(
    idna: &dyn Idna,
    graph: &dyn SuffixSet,
    host: &'h str,
    unknown_filter: UnknownRegistryFilter,
    private_filter: PrivateRegistryFilter,
) -> Option<&'h str> {
    do_permissive_get_host_registry(idna, graph, host.as_bytes(), unknown_filter, private_filter)
        .map(|bytes| std::str::from_utf8(bytes).unwrap_or(""))
}

/// `PermissiveGetHostRegistry` for a host given as UTF-16.
pub fn permissive_get_host_registry_utf16<'h>(
    idna: &dyn Idna,
    graph: &dyn SuffixSet,
    host: &'h [u16],
    unknown_filter: UnknownRegistryFilter,
    private_filter: PrivateRegistryFilter,
) -> Option<&'h [u16]> {
    do_permissive_get_host_registry(idna, graph, host, unknown_filter, private_filter)
}

#[cfg(test)]
mod tests {
    use third_party_api::icu::Idna;
    use url_parse_s1::Url;

    use super::*;
    use crate::lookup_string_in_fixed_set::test_dafsa::{
        build_graph, TEST1_WORDS, TEST5_WORDS, TEST6_WORDS,
    };
    use crate::lookup_string_in_fixed_set::DafsaSuffixSet;

    /// An IDNA mapping that accepts nothing. The ASCII tests do not need it.
    struct NoIdna;

    impl Idna for NoIdna {
        fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    const EXCLUDE_UNKNOWN: UnknownRegistryFilter = UnknownRegistryFilter::ExcludeUnknownRegistries;
    const INCLUDE_UNKNOWN: UnknownRegistryFilter = UnknownRegistryFilter::IncludeUnknownRegistries;
    const EXCLUDE_PRIVATE: PrivateRegistryFilter = PrivateRegistryFilter::ExcludePrivateRegistries;
    const INCLUDE_PRIVATE: PrivateRegistryFilter = PrivateRegistryFilter::IncludePrivateRegistries;

    /// The graph of the reversed words, as `make_dafsa.py` makes them from the
    /// public suffix list. `words` are the forward strings of the C++ test
    /// lists, so each is stored reversed.
    fn graph_bytes(words: &[(&str, i32)]) -> Vec<u8> {
        let reversed: Vec<(String, i32)> = words
            .iter()
            .map(|(word, value)| (word.chars().rev().collect(), *value))
            .collect();
        let refs: Vec<(&str, i32)> = reversed
            .iter()
            .map(|(word, value)| (word.as_str(), *value))
            .collect();
        build_graph(&refs)
    }

    fn gurl(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    fn deps() -> Url<'static> {
        Url::default()
    }

    /// `GetDomainAndRegistry(host, EXCLUDE_PRIVATE_REGISTRIES)`.
    fn domain_of_host(graph: &dyn SuffixSet, host: &str) -> String {
        get_domain_and_registry_for_host(&NoIdna, graph, host, EXCLUDE_PRIVATE)
    }

    /// `GetRegistry(GURL(url), unknown_filter, EXCLUDE_PRIVATE_REGISTRIES)`.
    fn registry_of_url(
        graph: &dyn SuffixSet,
        url: &str,
        unknown: UnknownRegistryFilter,
    ) -> Option<String> {
        let url = gurl(url);
        get_registry(graph, &url, unknown, EXCLUDE_PRIVATE).map(str::to_string)
    }

    fn registry_of_url_including_private(
        graph: &dyn SuffixSet,
        url: &str,
        unknown: UnknownRegistryFilter,
    ) -> Option<String> {
        let url = gurl(url);
        get_registry(graph, &url, unknown, INCLUDE_PRIVATE).map(str::to_string)
    }

    fn canonical_registry(
        graph: &dyn SuffixSet,
        host: &str,
        unknown: UnknownRegistryFilter,
    ) -> Option<String> {
        get_canonical_host_registry(&NoIdna, graph, host, unknown, EXCLUDE_PRIVATE)
            .map(str::to_string)
    }

    fn canonical_registry_including_private(graph: &dyn SuffixSet, host: &str) -> Option<String> {
        get_canonical_host_registry(&NoIdna, graph, host, EXCLUDE_UNKNOWN, INCLUDE_PRIVATE)
            .map(str::to_string)
    }

    #[test]
    fn host_is_registry_identifier_cases() {
        let bytes = graph_bytes(&TEST1_WORDS);
        let graph = DafsaSuffixSet::new(&bytes);
        let is_identifier =
            |host: &str, private| host_is_registry_identifier(&NoIdna, &graph, host, private);
        // A label above the eTLD.
        assert!(!is_identifier("blah.jp", EXCLUDE_PRIVATE));
        assert!(!is_identifier(".blah.jp", INCLUDE_PRIVATE));
        assert!(!is_identifier(".blah.jp.", INCLUDE_PRIVATE));
        // A private TLD.
        assert!(!is_identifier("priv.no", EXCLUDE_PRIVATE));
        assert!(is_identifier("priv.no", INCLUDE_PRIVATE));
        assert!(is_identifier(".priv.no.", INCLUDE_PRIVATE));
        // A hostname that is a TLD.
        assert!(is_identifier("jp", EXCLUDE_PRIVATE));
        assert!(is_identifier("jp", INCLUDE_PRIVATE));
        assert!(is_identifier(".jp", EXCLUDE_PRIVATE));
        assert!(is_identifier(".jp", INCLUDE_PRIVATE));
        assert!(is_identifier(".jp.", EXCLUDE_PRIVATE));
        assert!(is_identifier(".jp.", INCLUDE_PRIVATE));
        // A hostname that is a TLD specified by a wildcard rule.
        assert!(is_identifier("blah.bar.jp", INCLUDE_PRIVATE));
        assert!(!is_identifier("blah.blah.bar.jp", EXCLUDE_PRIVATE));
    }

    #[test]
    fn get_domain_and_registry_cases() {
        let bytes = graph_bytes(&TEST1_WORDS);
        let graph = DafsaSuffixSet::new(&bytes);
        let cases = [
            ("http://a.baz.jp/file.html", "baz.jp"),
            ("http://a.baz.jp./file.html", "baz.jp."),
            ("http://ac.jp", ""),
            ("http://a.bar.jp", ""),
            ("http://bar.jp", ""),
            ("http://baz.bar.jp", ""),
            ("http://a.b.baz.bar.jp", "a.b.baz.bar.jp"),
            ("http://baz.pref.bar.jp", "pref.bar.jp"),
            ("http://a.b.bar.baz.com.", "b.bar.baz.com."),
            ("http://a.d.c", "a.d.c"),
            ("http://.a.d.c", "a.d.c"),
            ("http://..a.d.c", "a.d.c"),
            ("http://a.b.c", "b.c"),
            ("http://baz.com", "baz.com"),
            ("http://baz.com.", "baz.com."),
            ("", ""),
            ("http://", ""),
            ("file:///C:/file.html", ""),
            ("http://foo.com..", ""),
            ("http://...", ""),
            ("http://192.168.0.1", ""),
            ("http://[2001:0db8:85a3:0000:0000:8a2e:0370:7334]/", ""),
            ("http://localhost", ""),
            ("http://localhost.", ""),
            ("http:////Comment", ""),
        ];
        for (url, expected) in cases {
            let parsed = gurl(url);
            assert_eq!(
                expected,
                get_domain_and_registry_for_url(&deps(), &graph, &parsed, EXCLUDE_PRIVATE),
                "url {url:?}"
            );
            let origin = Origin::create(&deps(), &parsed);
            assert_eq!(
                expected,
                get_domain_and_registry_for_origin(&deps(), &graph, &origin, EXCLUDE_PRIVATE),
                "origin of {url:?}"
            );
        }
        let host_cases = [
            ("a.baz.jp", "baz.jp"),
            ("a.baz.jp.", "baz.jp."),
            ("ac.jp", ""),
            ("a.bar.jp", ""),
            ("bar.jp", ""),
            ("baz.bar.jp", ""),
            ("a.b.baz.bar.jp", "a.b.baz.bar.jp"),
            ("baz.pref.bar.jp", "pref.bar.jp"),
            ("a.b.bar.baz.com.", "b.bar.baz.com."),
            ("a.d.c", "a.d.c"),
            (".a.d.c", "a.d.c"),
            ("..a.d.c", "a.d.c"),
            ("a.b.c", "b.c"),
            ("baz.com", "baz.com"),
            ("baz.com.", "baz.com."),
            ("", ""),
            ("foo.com..", ""),
            ("...", ""),
            ("192.168.0.1", ""),
            ("[2001:0db8:85a3:0000:0000:8a2e:0370:7334]", ""),
            ("localhost.", ""),
            (".localhost.", ""),
        ];
        for (host, expected) in host_cases {
            assert_eq!(expected, domain_of_host(&graph, host), "host {host:?}");
        }
    }

    #[test]
    fn get_domain_and_registry_caching() {
        let bytes = graph_bytes(&TEST1_WORDS);
        let graph = DafsaSuffixSet::new(&bytes);
        // The same question twice gives the same answer.
        assert_eq!("baz.jp", domain_of_host(&graph, "a.baz.jp"));
        assert_eq!("baz.jp", domain_of_host(&graph, "a.baz.jp"));
        for i in 0..100 {
            assert_eq!("baz.jp", domain_of_host(&graph, &format!("{i}.baz.jp")));
        }
        for _ in 0..3 {
            assert_eq!("baz.jp", domain_of_host(&graph, "a.baz.jp"));
            assert_eq!("baz.jp.", domain_of_host(&graph, "a.baz.jp."));
            assert_eq!("", domain_of_host(&graph, "ac.jp"));
            assert_eq!("a.b.baz.bar.jp", domain_of_host(&graph, "a.b.baz.bar.jp"));
            assert_eq!("pref.bar.jp", domain_of_host(&graph, "baz.pref.bar.jp"));
            assert_eq!("b.bar.baz.com.", domain_of_host(&graph, "a.b.bar.baz.com."));
        }
    }

    #[test]
    fn lookup_cache() {
        use std::cell::RefCell;
        use std::rc::Rc;
        let hits = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&hits);
        let set = CachedSuffixSet::new(
            Rc::new(RuleList::new(&["com"], &["b.com"])),
            Some(Box::new(move |hit| log.borrow_mut().push(hit))),
        );
        assert_eq!("b.com", domain_of_host(&set, "a.b.com"));
        assert_eq!("b.com", domain_of_host(&set, "a.b.com"));
        // The filter is part of the key.
        let private = |host| {
            get_domain_and_registry_impl(
                &set,
                host,
                PrivateRegistryFilter::IncludePrivateRegistries,
            )
        };
        assert_eq!("a.b.com", private("a.b.com"));
        assert_eq!("a.b.com", private("a.b.com"));
        // A host without a registry is not kept.
        assert_eq!("", domain_of_host(&set, "com"));
        assert_eq!("", domain_of_host(&set, "com"));
        assert_eq!(vec![false, true, false, true, false, false], hits.take());
        // The sixth result replaces the first.
        for host in ["1.com", "2.com", "3.com", "4.com"] {
            assert_eq!(host, domain_of_host(&set, host));
        }
        hits.take();
        domain_of_host(&set, "4.com");
        domain_of_host(&set, "a.b.com");
        assert_eq!(vec![true, false], hits.take());
        {
            let _scoped =
                ScopedFindDomainGraphForTesting::new(&set, Rc::new(RuleList::new(&["b.com"], &[])));
            assert_eq!("a.b.com", domain_of_host(&set, "a.b.com"));
        }
        assert_eq!("b.com", domain_of_host(&set, "a.b.com"));
    }

    #[test]
    fn get_registry_cases() {
        let bytes = graph_bytes(&TEST1_WORDS);
        let graph = DafsaSuffixSet::new(&bytes);
        let exclude = EXCLUDE_UNKNOWN;
        let s = |text: &str| Some(text.to_string());
        let cases: Vec<(&str, Option<String>)> = vec![
            ("http://a.baz.jp/file.html", s("jp")),
            ("http://a.baz.jp./file.html", s("jp.")),
            ("http://ac.jp", s("")),
            ("http://a.bar.jp", s("")),
            ("http://bar.jp", s("")),
            ("http://xbar.jp", s("jp")),
            ("http://baz.bar.jp", s("")),
            ("http://.baz.bar.jp", s("")),
            ("http://..baz.bar.jp", s("")),
            ("http://foo..baz.bar.jp", s(".baz.bar.jp")),
            ("http://xbaz.bar.jp", s("")),
            ("http://x.xbaz.bar.jp", s("xbaz.bar.jp")),
            ("http://a.b.baz.bar.jp", s("b.baz.bar.jp")),
            ("http://baz.pref.bar.jp", s("bar.jp")),
            ("http://z.baz.pref.bar.jp", s("bar.jp")),
            ("http://p.ref.bar.jp", s("ref.bar.jp")),
            ("http://xpref.bar.jp", s("")),
            ("http://baz.xpref.bar.jp", s("xpref.bar.jp")),
            ("http://baz..pref.bar.jp", s("bar.jp")),
            ("http://a.b.bar.baz.com", s("bar.baz.com")),
            ("http://a.d.c", s("d.c")),
            ("http://.a.d.c", s("d.c")),
            ("http://..a.d.c", s("d.c")),
            ("http://a.b.c", s("c")),
            ("http://baz.com", s("")),
            ("http://baz.com.", s("")),
            ("", None),
            ("http://", None),
            ("file:///C:/file.html", None),
            ("http://foo.com..", s("")),
            ("http://...", s("")),
            ("http://192.168.0.1", s("")),
            ("http://localhost", s("")),
            ("http://localhost.", s("")),
            ("http:////Comment", s("")),
        ];
        for (url, expected) in cases {
            assert_eq!(
                expected,
                registry_of_url(&graph, url, exclude),
                "url {url:?}"
            );
        }
        assert_eq!(
            s("com"),
            registry_of_url(&graph, "http://baz.com", INCLUDE_UNKNOWN)
        );
        assert_eq!(
            s("com."),
            registry_of_url(&graph, "http://baz.com.", INCLUDE_UNKNOWN)
        );
        assert_eq!(
            s(""),
            registry_of_url(&graph, "http://localhost", INCLUDE_UNKNOWN)
        );
        assert_eq!(
            s(""),
            registry_of_url(&graph, "http://localhost.", INCLUDE_UNKNOWN)
        );

        let host_cases: Vec<(&str, Option<&str>)> = vec![
            ("a.baz.jp", Some("jp")),
            ("a.baz.jp.", Some("jp.")),
            ("ac.jp", Some("")),
            ("a.bar.jp", Some("")),
            ("bar.jp", Some("")),
            ("baz.bar.jp", Some("")),
            ("a.b.baz.bar.jp", Some("b.baz.bar.jp")),
            ("baz.pref.bar.jp", Some("bar.jp")),
            ("a.b.bar.baz.com", Some("bar.baz.com")),
            ("a.d.c", Some("d.c")),
            (".a.d.c", Some("d.c")),
            ("..a.d.c", Some("d.c")),
            ("a.b.c", Some("c")),
            ("baz.com", Some("")),
            ("baz.com.", Some("")),
            ("", None),
            ("foo.com..", Some("")),
            ("..", Some("")),
            ("192.168.0.1", Some("")),
            ("localhost", Some("")),
            ("localhost.", Some("")),
            ("foo.xn--fiqs8s", Some("xn--fiqs8s")),
        ];
        for (host, expected) in host_cases {
            assert_eq!(
                expected.map(str::to_string),
                canonical_registry(&graph, host, exclude),
                "host {host:?}"
            );
        }
        assert_eq!(
            s("com"),
            canonical_registry(&graph, "baz.com", INCLUDE_UNKNOWN)
        );
        assert_eq!(
            s("com."),
            canonical_registry(&graph, "baz.com.", INCLUDE_UNKNOWN)
        );
        assert_eq!(
            s(""),
            canonical_registry(&graph, "localhost", INCLUDE_UNKNOWN)
        );
        assert_eq!(
            s(""),
            canonical_registry(&graph, "localhost.", INCLUDE_UNKNOWN)
        );
    }

    #[test]
    fn host_has_registry_controlled_domain_cases() {
        let bytes = graph_bytes(&TEST1_WORDS);
        let graph = DafsaSuffixSet::new(&bytes);
        let has = |host: &str| {
            host_has_registry_controlled_domain(
                &NoIdna,
                &graph,
                host,
                EXCLUDE_UNKNOWN,
                EXCLUDE_PRIVATE,
            )
        };
        assert!(!has(""));
        assert!(!has("%00asdf"));
        assert!(has("%00foo.jp"));
        assert!(has("%00foo.Google%2EjP"));
        assert!(!has("bar.notatld"));
        assert!(has("www.Google.Jp"));
    }

    #[test]
    fn private_registry_handling() {
        let bytes = graph_bytes(&TEST1_WORDS);
        let graph = DafsaSuffixSet::new(&bytes);
        let s = |text: &str| Some(text.to_string());
        assert_eq!(
            s("no"),
            registry_of_url(&graph, "http://priv.no", EXCLUDE_UNKNOWN)
        );
        assert_eq!(
            s("no"),
            registry_of_url(&graph, "http://foo.priv.no", EXCLUDE_UNKNOWN)
        );
        assert_eq!(
            s("jp"),
            registry_of_url(&graph, "http://foo.jp", EXCLUDE_UNKNOWN)
        );
        assert_eq!(
            s("jp"),
            registry_of_url(&graph, "http://www.foo.jp", EXCLUDE_UNKNOWN)
        );
        assert_eq!(
            s(""),
            registry_of_url(&graph, "http://private", EXCLUDE_UNKNOWN)
        );
        assert_eq!(
            s(""),
            registry_of_url(&graph, "http://foo.private", EXCLUDE_UNKNOWN)
        );
        assert_eq!(
            s(""),
            registry_of_url(&graph, "http://private", INCLUDE_UNKNOWN)
        );
        assert_eq!(
            s("private"),
            registry_of_url(&graph, "http://foo.private", INCLUDE_UNKNOWN)
        );

        let inc = EXCLUDE_UNKNOWN;
        assert_eq!(
            s(""),
            registry_of_url_including_private(&graph, "http://priv.no", inc)
        );
        assert_eq!(
            s("priv.no"),
            registry_of_url_including_private(&graph, "http://foo.priv.no", inc)
        );
        assert_eq!(
            s("jp"),
            registry_of_url_including_private(&graph, "http://foo.jp", inc)
        );
        assert_eq!(
            s("jp"),
            registry_of_url_including_private(&graph, "http://www.foo.jp", inc)
        );
        assert_eq!(
            s(""),
            registry_of_url_including_private(&graph, "http://private", inc)
        );
        assert_eq!(
            s("private"),
            registry_of_url_including_private(&graph, "http://foo.private", inc)
        );
        assert_eq!(
            s(""),
            registry_of_url_including_private(&graph, "http://private", INCLUDE_UNKNOWN)
        );
        assert_eq!(
            s("private"),
            registry_of_url_including_private(&graph, "http://foo.private", INCLUDE_UNKNOWN)
        );
    }

    fn permissive<'h>(graph: &dyn SuffixSet, host: &'h str) -> Option<&'h str> {
        permissive_get_host_registry(&NoIdna, graph, host, EXCLUDE_UNKNOWN, EXCLUDE_PRIVATE)
    }

    #[test]
    fn permissive_ascii_cases() {
        let bytes = graph_bytes(&TEST1_WORDS);
        let graph = DafsaSuffixSet::new(&bytes);
        let graph_ref: &dyn SuffixSet = &graph;
        assert_eq!(None, permissive(graph_ref, ""));
        assert_eq!(Some("Jp"), permissive(graph_ref, "Www.Google.Jp"));
        assert_eq!(Some("Jp."), permissive(graph_ref, "Www.Google.Jp."));
        assert_eq!(Some(""), permissive(graph_ref, "Www.Google.Jp "));
        assert_eq!(Some("Jp"), permissive(graph_ref, "*%00#?.Jp"));
        assert_eq!(Some("%4Ap"), permissive(graph_ref, "Www.Googl%45%2e%4Ap"));
        assert_eq!(Some(""), permissive(graph_ref, "Www.Googl%45%2e%25p"));
        assert_eq!(Some(""), permissive(graph_ref, "Www.Google.%25p"));
        assert_eq!(
            Some("Googl%45%2eEr"),
            permissive(graph_ref, "Www.Googl%45%2eEr")
        );
        assert_eq!(Some(""), permissive(graph_ref, "%EF%2E%FF%FE.er"));
        assert_eq!(
            Some("test.er"),
            permissive(graph_ref, "%EF%2E%FF%FE.test.er")
        );
    }

    #[test]
    fn dafsa_joined_prefixes() {
        let bytes = graph_bytes(&TEST5_WORDS);
        let graph = DafsaSuffixSet::new(&bytes);
        let s = |text: &str| Some(text.to_string());
        assert_eq!(
            s("ai"),
            canonical_registry(&graph, "a.b.ai", EXCLUDE_UNKNOWN)
        );
        assert_eq!(s(""), canonical_registry(&graph, "a.b.bj", EXCLUDE_UNKNOWN));
        assert_eq!(
            s("bj"),
            canonical_registry_including_private(&graph, "a.b.bj")
        );
        assert_eq!(
            s("aak"),
            canonical_registry(&graph, "a.b.aak", EXCLUDE_UNKNOWN)
        );
        assert_eq!(
            s(""),
            canonical_registry(&graph, "a.b.bbl", EXCLUDE_UNKNOWN)
        );
        assert_eq!(
            s("bbl"),
            canonical_registry_including_private(&graph, "a.b.bbl")
        );
        assert_eq!(
            s(""),
            canonical_registry_including_private(&graph, "a.b.aaa")
        );
        assert_eq!(
            s(""),
            canonical_registry_including_private(&graph, "a.b.bbb")
        );
        assert_eq!(
            s("aaaam"),
            canonical_registry(&graph, "a.b.aaaam", EXCLUDE_UNKNOWN)
        );
        assert_eq!(
            s("bbbbn"),
            canonical_registry(&graph, "a.b.bbbbn", EXCLUDE_UNKNOWN)
        );
    }

    #[test]
    fn dafsa_joined_suffixes() {
        let bytes = graph_bytes(&TEST6_WORDS);
        let graph = DafsaSuffixSet::new(&bytes);
        let s = |text: &str| Some(text.to_string());
        assert_eq!(
            s("ia"),
            canonical_registry(&graph, "a.b.ia", EXCLUDE_UNKNOWN)
        );
        assert_eq!(s(""), canonical_registry(&graph, "a.b.jb", EXCLUDE_UNKNOWN));
        assert_eq!(
            s("jb"),
            canonical_registry_including_private(&graph, "a.b.jb")
        );
        assert_eq!(
            s("kaa"),
            canonical_registry(&graph, "a.b.kaa", EXCLUDE_UNKNOWN)
        );
        assert_eq!(
            s(""),
            canonical_registry(&graph, "a.b.lbb", EXCLUDE_UNKNOWN)
        );
        assert_eq!(
            s("lbb"),
            canonical_registry_including_private(&graph, "a.b.lbb")
        );
        assert_eq!(
            s(""),
            canonical_registry_including_private(&graph, "a.b.aaa")
        );
        assert_eq!(
            s(""),
            canonical_registry_including_private(&graph, "a.b.bbb")
        );
        assert_eq!(
            s("maaaa"),
            canonical_registry(&graph, "a.b.maaaa", EXCLUDE_UNKNOWN)
        );
        assert_eq!(
            s("nbbbb"),
            canonical_registry(&graph, "a.b.nbbbb", EXCLUDE_UNKNOWN)
        );
    }
}
