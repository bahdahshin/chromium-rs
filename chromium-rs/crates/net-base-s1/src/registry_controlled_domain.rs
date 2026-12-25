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
//! implementation of [`SuffixSet`] instead. The C++ global graph and the
//! `ScopedFindDomainGraphForTesting` swap are not ported.
//!
//! The C++ keeps a small cache of the last lookups. It is not kept here. The
//! answers are the same without it.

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
    match host.get(..=search_end).and_then(|h| h.rfind('.')) {
        None => host,
        Some(dot) => host.get(dot + 1..).unwrap_or(""),
    }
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
