// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `services/network/public/cpp/cors/origin_access_entry.h` and `.cc`.
//!
//! The C++ code reads the public suffix list and the IDNA tables from global
//! state. Here they come in through [`CorsDeps`], together with the
//! `UrlFunctions` value that the URL code needs.

use chromium_mojom::services::network::public::mojom::cors_origin_pattern::{
    CorsDomainMatchMode, CorsOriginAccessMatchPriority, CorsOriginPattern, CorsPortMatchMode,
};
use net_base_s1::registry_controlled_domain::{
    permissive_get_host_registry, PrivateRegistryFilter, SuffixSet, UnknownRegistryFilter,
};
use third_party_api::icu::Idna;
use url_s2::url_util::{host_is_ip_address, UrlFunctions};
use url_s3::origin::Origin;

/// What the origin code of C++ takes from global state: the URL functions,
/// the IDNA mapping, and the public suffix list.
pub struct CorsDeps<'a, D: UrlFunctions> {
    /// The URL functions, such as `Url::default()`.
    pub url: &'a D,
    /// The IDNA mapping of `url::IDNToASCII`.
    pub idna: &'a dyn Idna,
    /// The public suffix list, with private registries included.
    pub suffixes: &'a dyn SuffixSet,
}

// Manual impls, so that a `CorsDeps` can be copied whatever `D` is.
impl<D: UrlFunctions> Clone for CorsDeps<'_, D> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<D: UrlFunctions> Copy for CorsDeps<'_, D> {}

/// Returns true if the host and subdomain are the same, or if subdomain is a
/// subdomain of host. (e.g., bar.foo.com is a subdomain of foo.com).
pub fn is_subdomain_of_host(subdomain: &str, host: &str) -> bool {
    let subdomain = subdomain.as_bytes();
    let host = host.as_bytes();
    if subdomain.len() <= host.len() {
        return false;
    }
    if subdomain.get(subdomain.len() - host.len() - 1) != Some(&b'.') {
        return false;
    }
    subdomain.ends_with(host)
}

/// `IsPublicSuffixSubdomainOfHost`: whether the public suffix of `subdomain`
/// is a subdomain of `host`.
fn is_public_suffix_subdomain_of_host<D: UrlFunctions>(
    deps: &CorsDeps<'_, D>,
    subdomain: &str,
    host: &str,
) -> bool {
    let public_suffix = permissive_get_host_registry(
        deps.idna,
        deps.suffixes,
        subdomain,
        UnknownRegistryFilter::IncludeUnknownRegistries,
        PrivateRegistryFilter::IncludePrivateRegistries,
    );
    public_suffix.is_some_and(|suffix| !suffix.is_empty() && is_subdomain_of_host(suffix, host))
}

/// A protocol, a domain, a port and the match modes. It says whether an origin
/// or a domain matches. The mode `kAllowRegistrableDomains` also matches the
/// registrable domain of the host.
#[derive(Debug)]
pub struct OriginAccessEntry {
    protocol: String,
    host: String,
    port: u16,
    domain_match_mode: CorsDomainMatchMode,
    port_match_mode: CorsPortMatchMode,
    priority: CorsOriginAccessMatchPriority,
    host_is_ip_address: bool,
    registrable_domain: String,
    host_is_public_suffix: bool,
}

/// `OriginAccessEntry::MatchResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchResult {
    /// `kMatchesOrigin`.
    MatchesOrigin,
    /// `kMatchesOriginButIsPublicSuffix`.
    MatchesOriginButIsPublicSuffix,
    /// `kDoesNotMatchOrigin`.
    DoesNotMatchOrigin,
}

impl OriginAccessEntry {
    /// If `host` is empty and the domain match mode is not
    /// `kDisallowSubdomains`, the entry matches all domains in the specified
    /// protocol. IPv6 addresses must include brackets. `priority` breaks ties
    /// when several entries match. The C++ default is
    /// `kDefaultPriority`, which callers pass explicitly here.
    #[allow(clippy::too_many_arguments)]
    pub fn new<D: UrlFunctions>(
        deps: &CorsDeps<'_, D>,
        protocol: &str,
        host: &str,
        port: u16,
        domain_match_mode: CorsDomainMatchMode,
        port_match_mode: CorsPortMatchMode,
        priority: CorsOriginAccessMatchPriority,
    ) -> Self {
        let host_is_ip_address = host_is_ip_address(deps.url, host.as_bytes());
        let mut entry = Self {
            protocol: protocol.to_owned(),
            host: host.to_owned(),
            port,
            domain_match_mode,
            port_match_mode,
            priority,
            host_is_ip_address,
            registrable_domain: String::new(),
            host_is_public_suffix: false,
        };
        if host_is_ip_address {
            return entry;
        }
        // Look for top-level domains, either with or without an additional
        // dot. Blink passes some things that are not hosts, such as "*.foo",
        // so this uses the permissive variant.
        let mut public_suffix_length = permissive_get_host_registry(
            deps.idna,
            deps.suffixes,
            host,
            UnknownRegistryFilter::IncludeUnknownRegistries,
            PrivateRegistryFilter::IncludePrivateRegistries,
        )
        .map_or(0, str::len);
        if public_suffix_length == 0 {
            public_suffix_length = host.len();
        }
        if host.len() <= public_suffix_length + 1 {
            entry.host_is_public_suffix = true;
        } else if domain_match_mode == CorsDomainMatchMode::kAllowRegistrableDomains {
            debug_assert!(public_suffix_length != 0);
            // The "2" is 1 for the '.', plus a 1-char minimum label length.
            // The length of the host is at least public_suffix_length + 2 here.
            let search_end = host.len() - public_suffix_length - 2;
            let dot = host.get(..=search_end).and_then(|h| h.rfind('.'));
            entry.registrable_domain = match dot {
                None => host.to_owned(),
                Some(dot) => host.get(dot + 1..).unwrap_or("").to_owned(),
            };
        }
        entry
    }

    /// Whether the host is an IP address.
    pub fn host_is_ip_address(&self) -> bool {
        self.host_is_ip_address
    }

    /// The priority that breaks ties between matching entries.
    pub fn priority(&self) -> CorsOriginAccessMatchPriority {
        self.priority
    }

    /// The registrable domain, or the empty string if there is none.
    pub fn registrable_domain(&self) -> &str {
        &self.registrable_domain
    }

    /// `MatchesOrigin`. Requires a protocol match, and a port match if
    /// `kAllowOnlySpecifiedPort` is set. `MatchesDomain` relaxes these.
    pub fn matches_origin<D: UrlFunctions>(
        &self,
        deps: &CorsDeps<'_, D>,
        origin: &Origin,
    ) -> MatchResult {
        if self.protocol.as_bytes() != origin.scheme() {
            return MatchResult::DoesNotMatchOrigin;
        }
        if self.port_match_mode == CorsPortMatchMode::kAllowOnlySpecifiedPort
            && self.port != origin.port()
        {
            return MatchResult::DoesNotMatchOrigin;
        }
        // Canonical hosts are ASCII. A host that is not UTF-8 matches nothing.
        match std::str::from_utf8(origin.host()) {
            Ok(host) => self.matches_domain(deps, host),
            Err(_) => MatchResult::DoesNotMatchOrigin,
        }
    }

    /// `MatchesDomain`.
    pub fn matches_domain<D: UrlFunctions>(
        &self,
        deps: &CorsDeps<'_, D>,
        domain: &str,
    ) -> MatchResult {
        // Special case: subdomains are included and the host is empty. That
        // means all hosts, including IP addresses.
        if self.domain_match_mode != CorsDomainMatchMode::kDisallowSubdomains
            && self.host.is_empty()
        {
            return MatchResult::MatchesOrigin;
        }
        // Exact match.
        if self.host == domain {
            return MatchResult::MatchesOrigin;
        }
        // Subdomain matching is not done for IP addresses.
        if self.host_is_ip_address {
            return MatchResult::DoesNotMatchOrigin;
        }
        // Match subdomains.
        match self.domain_match_mode {
            CorsDomainMatchMode::kDisallowSubdomains => return MatchResult::DoesNotMatchOrigin,
            CorsDomainMatchMode::kAllowSubdomains => {
                if !is_subdomain_of_host(domain, &self.host) {
                    return MatchResult::DoesNotMatchOrigin;
                }
            }
            CorsDomainMatchMode::kAllowRegistrableDomains => {
                // Falls back to a plain subdomain check if no registrable
                // domain was found.
                if self.registrable_domain.is_empty() {
                    if !is_subdomain_of_host(domain, &self.host) {
                        return MatchResult::DoesNotMatchOrigin;
                    }
                } else if self.registrable_domain != domain
                    && !is_subdomain_of_host(domain, &self.registrable_domain)
                {
                    return MatchResult::DoesNotMatchOrigin;
                }
            }
        }
        if self.host_is_public_suffix {
            return MatchResult::MatchesOriginButIsPublicSuffix;
        }
        // Whether host matches the public suffix of domain.
        if is_public_suffix_subdomain_of_host(deps, domain, &self.host) {
            return MatchResult::MatchesOriginButIsPublicSuffix;
        }
        MatchResult::MatchesOrigin
    }

    /// `CreateCorsOriginPattern`: the pattern that represents this entry.
    pub fn create_cors_origin_pattern(&self) -> CorsOriginPattern {
        CorsOriginPattern {
            protocol: self.protocol.clone(),
            domain: self.host.clone(),
            port: self.port,
            domain_match_mode: self.domain_match_mode,
            port_match_mode: self.port_match_mode,
            priority: self.priority,
        }
    }
}

#[cfg(test)]
mod tests {
    use chromium_mojom::services::network::public::mojom::cors_origin_pattern::{
        CorsDomainMatchMode as Dm, CorsOriginAccessMatchPriority as Prio, CorsPortMatchMode as Pm,
    };
    use url_parse_s1::gurl;
    use url_s3::origin::Origin;

    use super::MatchResult::{
        self, DoesNotMatchOrigin, MatchesOrigin, MatchesOriginButIsPublicSuffix,
    };
    use super::*;
    use crate::test_util::with_deps;

    fn str_of(bytes: &[u8]) -> &str {
        std::str::from_utf8(bytes).unwrap_or("")
    }

    fn origin_of(deps: &CorsDeps<'_, url_parse_s1::Url<'_>>, spec: &str) -> Origin {
        Origin::create(deps.url, &gurl(spec))
    }

    fn entry(
        deps: &CorsDeps<'_, url_parse_s1::Url<'_>>,
        protocol: &str,
        host: &str,
        port: u16,
        dm: Dm,
        pm: Pm,
    ) -> OriginAccessEntry {
        OriginAccessEntry::new(deps, protocol, host, port, dm, pm, Prio::kDefaultPriority)
    }

    /// From `IsSubdomainOfHost` in `origin_access_entry_unittest.cc`.
    #[test]
    fn is_subdomain_of_host_test() {
        let inputs = [
            ("foo.example.com", "example.com", true),
            ("bar.foo.example.com", "example.com", true),
            ("example.com", "com", true),
            ("example.com", "example.com", false),
            ("badexample.com", "example.com", false),
            ("", "", false),
            ("bar.Example.com", "example.com", false),
        ];
        for (subdomain, host, expected) in inputs {
            assert_eq!(
                expected,
                is_subdomain_of_host(subdomain, host),
                "{subdomain} {host}"
            );
        }
    }

    /// From `PublicSuffixListTest`.
    #[test]
    fn public_suffix_list_test() {
        with_deps(|deps| {
            let origin = origin_of(deps, "http://www.google.com");
            assert_eq!(80, origin.port());
            let inputs = [
                ("google.com", MatchesOrigin),
                ("hamster.com", DoesNotMatchOrigin),
                ("com", MatchesOriginButIsPublicSuffix),
            ];
            for (host, expected) in inputs {
                let e = OriginAccessEntry::new(
                    deps,
                    str_of(origin.scheme()),
                    host,
                    0,
                    Dm::kAllowSubdomains,
                    Pm::kAllowAnyPort,
                    Prio::kDefaultPriority,
                );
                assert_eq!(expected, e.matches_origin(deps, &origin), "{host}");
            }
        });
    }

    /// From `AllowSubdomainsTest`.
    #[test]
    fn allow_subdomains_test() {
        use MatchResult::*;
        let inputs = [
            (
                "http",
                "example.com",
                "http://example.com/",
                MatchesOrigin,
                MatchesOrigin,
            ),
            (
                "http",
                "example.com",
                "http://www.example.com/",
                MatchesOrigin,
                MatchesOrigin,
            ),
            (
                "http",
                "example.com",
                "http://www.www.example.com/",
                MatchesOrigin,
                MatchesOrigin,
            ),
            (
                "http",
                "www.example.com",
                "http://example.com/",
                DoesNotMatchOrigin,
                DoesNotMatchOrigin,
            ),
            (
                "http",
                "www.example.com",
                "http://www.example.com/",
                MatchesOrigin,
                MatchesOrigin,
            ),
            (
                "http",
                "www.example.com",
                "http://www.www.example.com/",
                MatchesOrigin,
                MatchesOrigin,
            ),
            (
                "http",
                "com",
                "http://example.com/",
                MatchesOriginButIsPublicSuffix,
                MatchesOriginButIsPublicSuffix,
            ),
            (
                "http",
                "com",
                "http://www.example.com/",
                MatchesOriginButIsPublicSuffix,
                MatchesOriginButIsPublicSuffix,
            ),
            (
                "http",
                "com",
                "http://www.www.example.com/",
                MatchesOriginButIsPublicSuffix,
                MatchesOriginButIsPublicSuffix,
            ),
            (
                "https",
                "example.com",
                "http://example.com/",
                DoesNotMatchOrigin,
                MatchesOrigin,
            ),
            (
                "https",
                "example.com",
                "http://www.example.com/",
                DoesNotMatchOrigin,
                MatchesOrigin,
            ),
            (
                "https",
                "example.com",
                "http://www.www.example.com/",
                DoesNotMatchOrigin,
                MatchesOrigin,
            ),
            (
                "http",
                "example.com",
                "http://beispiel.de/",
                DoesNotMatchOrigin,
                DoesNotMatchOrigin,
            ),
            (
                "http",
                "example.com",
                "https://beispiel.de/",
                DoesNotMatchOrigin,
                DoesNotMatchOrigin,
            ),
            (
                "http",
                "",
                "http://example.com/",
                MatchesOrigin,
                MatchesOrigin,
            ),
            (
                "http",
                "",
                "http://beispiel.de/",
                MatchesOrigin,
                MatchesOrigin,
            ),
            (
                "https",
                "",
                "http://beispiel.de/",
                DoesNotMatchOrigin,
                MatchesOrigin,
            ),
        ];
        with_deps(|deps| {
            for (protocol, host, spec, expected_origin, expected_domain) in inputs {
                let origin = origin_of(deps, spec);
                let e = entry(
                    deps,
                    protocol,
                    host,
                    0,
                    Dm::kAllowSubdomains,
                    Pm::kAllowAnyPort,
                );
                assert_eq!(
                    expected_origin,
                    e.matches_origin(deps, &origin),
                    "{host} {spec}"
                );
                assert_eq!(
                    expected_domain,
                    e.matches_domain(deps, str_of(origin.host())),
                    "{host} {spec}"
                );
            }
        });
    }

    /// Checks each `(protocol, host, origin, expected)` input.
    fn check_allow_registrable_domains<const N: usize>(
        inputs: [(&str, &str, &str, MatchResult); N],
    ) {
        with_deps(|deps| {
            for (protocol, host, spec, expected) in inputs {
                let origin = origin_of(deps, spec);
                let e = entry(
                    deps,
                    protocol,
                    host,
                    0,
                    Dm::kAllowRegistrableDomains,
                    Pm::kAllowAnyPort,
                );
                assert_eq!(
                    expected,
                    e.matches_origin(deps, &origin),
                    "{host} {spec} {}",
                    e.registrable_domain()
                );
            }
        });
    }

    /// From `AllowRegistrableDomainsTest`.
    #[test]
    fn allow_registrable_domains_test() {
        use MatchResult::*;
        check_allow_registrable_domains([
            ("http", "example.com", "http://example.com/", MatchesOrigin),
            (
                "http",
                "example.com",
                "http://www.example.com/",
                MatchesOrigin,
            ),
            (
                "http",
                "example.com",
                "http://www.www.example.com/",
                MatchesOrigin,
            ),
            (
                "http",
                "www.example.com",
                "http://example.com/",
                MatchesOrigin,
            ),
            (
                "http",
                "www.example.com",
                "http://www.example.com/",
                MatchesOrigin,
            ),
            (
                "http",
                "www.example.com",
                "http://www.www.example.com/",
                MatchesOrigin,
            ),
            (
                "http",
                "com",
                "http://example.com/",
                MatchesOriginButIsPublicSuffix,
            ),
            (
                "http",
                "com",
                "http://www.example.com/",
                MatchesOriginButIsPublicSuffix,
            ),
            (
                "http",
                "com",
                "http://www.www.example.com/",
                MatchesOriginButIsPublicSuffix,
            ),
            (
                "https",
                "example.com",
                "http://example.com/",
                DoesNotMatchOrigin,
            ),
            (
                "https",
                "example.com",
                "http://www.example.com/",
                DoesNotMatchOrigin,
            ),
            (
                "https",
                "example.com",
                "http://www.www.example.com/",
                DoesNotMatchOrigin,
            ),
            (
                "http",
                "example.com",
                "http://beispiel.de/",
                DoesNotMatchOrigin,
            ),
            ("http", "", "http://example.com/", MatchesOrigin),
            ("http", "", "http://beispiel.de/", MatchesOrigin),
            ("https", "", "http://beispiel.de/", DoesNotMatchOrigin),
            // Examples from the HTML spec, except those based on IP addresses.
            ("http", "0.0.0.0", "http://0.0.0.0", MatchesOrigin),
            ("http", "example.com", "http://example.com", MatchesOrigin),
            (
                "http",
                "example.com",
                "http://example.com.",
                DoesNotMatchOrigin,
            ),
            (
                "http",
                "example.com.",
                "http://example.com",
                DoesNotMatchOrigin,
            ),
            (
                "http",
                "example.com",
                "http://www.example.com",
                MatchesOrigin,
            ),
            (
                "http",
                "com",
                "http://example.com",
                MatchesOriginButIsPublicSuffix,
            ),
            ("http", "example", "http://example", MatchesOrigin),
            (
                "http",
                "compute.amazonaws.com",
                "http://example.compute.amazonaws.com",
                MatchesOriginButIsPublicSuffix,
            ),
            (
                "http",
                "example.compute.amazonaws.com",
                "http://www.example.compute.amazonaws.com",
                MatchesOriginButIsPublicSuffix,
            ),
            (
                "http",
                "amazonaws.com",
                "http://www.example.compute.amazonaws.com",
                MatchesOriginButIsPublicSuffix,
            ),
            (
                "http",
                "amazonaws.com",
                "http://test.amazonaws.com",
                MatchesOrigin,
            ),
        ]);
    }

    /// From `AllowRegistrableDomainsTestWithDottedSuffix`.
    #[test]
    fn allow_registrable_domains_test_with_dotted_suffix() {
        use MatchResult::*;
        check_allow_registrable_domains([
            (
                "http",
                "example.appspot.com",
                "http://example.appspot.com/",
                MatchesOrigin,
            ),
            (
                "http",
                "example.appspot.com",
                "http://www.example.appspot.com/",
                MatchesOrigin,
            ),
            (
                "http",
                "example.appspot.com",
                "http://www.www.example.appspot.com/",
                MatchesOrigin,
            ),
            (
                "http",
                "www.example.appspot.com",
                "http://example.appspot.com/",
                MatchesOrigin,
            ),
            (
                "http",
                "www.example.appspot.com",
                "http://www.example.appspot.com/",
                MatchesOrigin,
            ),
            (
                "http",
                "www.example.appspot.com",
                "http://www.www.example.appspot.com/",
                MatchesOrigin,
            ),
            (
                "http",
                "appspot.com",
                "http://example.appspot.com/",
                MatchesOriginButIsPublicSuffix,
            ),
            (
                "http",
                "appspot.com",
                "http://www.example.appspot.com/",
                MatchesOriginButIsPublicSuffix,
            ),
            (
                "http",
                "appspot.com",
                "http://www.www.example.appspot.com/",
                MatchesOriginButIsPublicSuffix,
            ),
            (
                "https",
                "example.appspot.com",
                "http://example.appspot.com/",
                DoesNotMatchOrigin,
            ),
            (
                "https",
                "example.appspot.com",
                "http://www.example.appspot.com/",
                DoesNotMatchOrigin,
            ),
            (
                "https",
                "example.appspot.com",
                "http://www.www.example.appspot.com/",
                DoesNotMatchOrigin,
            ),
            (
                "http",
                "example.appspot.com",
                "http://beispiel.de/",
                DoesNotMatchOrigin,
            ),
            ("http", "", "http://example.appspot.com/", MatchesOrigin),
            ("http", "", "http://beispiel.de/", MatchesOrigin),
            ("https", "", "http://beispiel.de/", DoesNotMatchOrigin),
        ]);
    }

    /// From `DisallowSubdomainsTest`.
    #[test]
    fn disallow_subdomains_test() {
        use MatchResult::*;
        let inputs = [
            ("http", "example.com", "http://example.com/", MatchesOrigin),
            (
                "http",
                "example.com",
                "http://www.example.com/",
                DoesNotMatchOrigin,
            ),
            (
                "http",
                "example.com",
                "http://www.www.example.com/",
                DoesNotMatchOrigin,
            ),
            ("http", "com", "http://example.com/", DoesNotMatchOrigin),
            ("http", "com", "http://www.example.com/", DoesNotMatchOrigin),
            (
                "http",
                "com",
                "http://www.www.example.com/",
                DoesNotMatchOrigin,
            ),
            (
                "https",
                "example.com",
                "http://example.com/",
                DoesNotMatchOrigin,
            ),
            (
                "https",
                "example.com",
                "http://www.example.com/",
                DoesNotMatchOrigin,
            ),
            (
                "https",
                "example.com",
                "http://www.www.example.com/",
                DoesNotMatchOrigin,
            ),
            (
                "http",
                "example.com",
                "http://beispiel.de/",
                DoesNotMatchOrigin,
            ),
            ("http", "", "http://example.com/", DoesNotMatchOrigin),
            ("http", "", "http://beispiel.de/", DoesNotMatchOrigin),
            ("https", "", "http://beispiel.de/", DoesNotMatchOrigin),
        ];
        with_deps(|deps| {
            for (protocol, host, spec, expected) in inputs {
                let origin = origin_of(deps, spec);
                let e = entry(
                    deps,
                    protocol,
                    host,
                    0,
                    Dm::kDisallowSubdomains,
                    Pm::kAllowAnyPort,
                );
                assert_eq!(expected, e.matches_origin(deps, &origin), "{host} {spec}");
            }
        });
    }

    /// From `IPAddressTest`.
    #[test]
    fn ip_address_test() {
        let inputs = [
            ("http", "1.1.1.1", true),
            ("http", "1.1.1.1.1", false),
            ("http", "example.com", false),
            ("http", "hostname.that.ends.with.a.number1", false),
            ("http", "2001:db8::1", false),
            ("http", "[2001:db8::1]", true),
            ("http", "2001:db8::a", false),
            ("http", "[2001:db8::a]", true),
            ("http", "", false),
        ];
        with_deps(|deps| {
            for (protocol, host, expected) in inputs {
                let e = entry(
                    deps,
                    protocol,
                    host,
                    0,
                    Dm::kDisallowSubdomains,
                    Pm::kAllowAnyPort,
                );
                assert_eq!(expected, e.host_is_ip_address(), "{host}");
            }
        });
    }

    /// From `IPAddressMatchingTest`.
    #[test]
    fn ip_address_matching_test() {
        use MatchResult::*;
        let inputs = [
            ("http", "192.0.0.123", "http://192.0.0.123/", MatchesOrigin),
            ("http", "0.0.123", "http://192.0.0.123/", DoesNotMatchOrigin),
            ("http", "0.123", "http://192.0.0.123/", DoesNotMatchOrigin),
            ("http", "1.123", "http://192.0.0.123/", DoesNotMatchOrigin),
        ];
        with_deps(|deps| {
            for (protocol, host, spec, expected) in inputs {
                let origin = origin_of(deps, spec);
                let allow = entry(
                    deps,
                    protocol,
                    host,
                    0,
                    Dm::kAllowSubdomains,
                    Pm::kAllowAnyPort,
                );
                assert_eq!(expected, allow.matches_origin(deps, &origin), "{host}");
                let disallow = entry(
                    deps,
                    protocol,
                    host,
                    0,
                    Dm::kDisallowSubdomains,
                    Pm::kAllowAnyPort,
                );
                assert_eq!(expected, disallow.matches_origin(deps, &origin), "{host}");
            }
        });
    }

    /// From `PortMatchingTest`.
    #[test]
    fn port_matching_test() {
        use MatchResult::*;
        let inputs = [
            ("http://example.com/", 0, Pm::kAllowAnyPort, MatchesOrigin),
            (
                "http://example.com:8080/",
                0,
                Pm::kAllowAnyPort,
                MatchesOrigin,
            ),
            (
                "http://example.com/",
                80,
                Pm::kAllowOnlySpecifiedPort,
                MatchesOrigin,
            ),
            (
                "http://example.com/",
                8080,
                Pm::kAllowOnlySpecifiedPort,
                DoesNotMatchOrigin,
            ),
            (
                "http://example.com:8080/",
                80,
                Pm::kAllowOnlySpecifiedPort,
                DoesNotMatchOrigin,
            ),
        ];
        with_deps(|deps| {
            for (spec, port, mode, expected) in inputs {
                let origin = origin_of(deps, spec);
                let e = OriginAccessEntry::new(
                    deps,
                    str_of(origin.scheme()),
                    str_of(origin.host()),
                    port,
                    Dm::kAllowSubdomains,
                    mode,
                    Prio::kDefaultPriority,
                );
                assert_eq!(expected, e.matches_origin(deps, &origin), "{spec} {port}");
            }
        });
    }

    /// From `CreateCorsOriginPattern`.
    #[test]
    fn create_cors_origin_pattern_test() {
        with_deps(|deps| {
            let e = OriginAccessEntry::new(
                deps,
                "https",
                "google.com",
                443,
                Dm::kAllowSubdomains,
                Pm::kAllowOnlySpecifiedPort,
                Prio::kDefaultPriority,
            );
            let pattern = e.create_cors_origin_pattern();
            assert_eq!("https", pattern.protocol);
            assert_eq!("google.com", pattern.domain);
            assert_eq!(443, pattern.port);
            assert_eq!(Dm::kAllowSubdomains, pattern.domain_match_mode);
            assert_eq!(Pm::kAllowOnlySpecifiedPort, pattern.port_match_mode);
            assert_eq!(Prio::kDefaultPriority, pattern.priority);
        });
    }
}
