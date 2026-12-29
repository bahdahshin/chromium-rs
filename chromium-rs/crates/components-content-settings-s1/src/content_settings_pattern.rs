// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_settings/core/common/content_settings_pattern.h`
//! and `content_settings_pattern.cc`.
//!
//! The patterns used in content setting rules, their parsing and their
//! comparison.

use std::cell::Cell;
use std::cmp::Ordering;
use std::fmt;

use net_base_s1::registry_controlled_domain::{
    get_domain_and_registry_as_string_piece, get_domain_and_registry_for_url,
    PrivateRegistryFilter, SuffixSet,
};
use net_base_s1::url_util::{canonicalize_file_host, canonicalize_host, is_subdomain_of};
use third_party_api::icu::Idna;
use url_4::url_constants::{FILE_SCHEME, HTTPS_SCHEME, HTTP_SCHEME};
use url_parse_s1::Url;
use url_s1::url_canon::{CanonHostInfo, Family};
use url_s2::gurl::GURL;

use crate::content_settings_pattern_parser::PatternParser;

/// The version of the pattern format implemented. Version 1 includes the
/// following patterns:
///   - [*.]domain.tld (matches domain.tld and all sub-domains)
///   - host (matches an exact hostname)
///   - a.b.c.d (matches an exact IPv4 ip)
///   - [a:b:c:d:e:f:g:h] (matches an exact IPv6 ip)
///   - file:///tmp/test.html (a complete URL without a host)
pub const CONTENT_SETTINGS_PATTERN_VERSION: i32 = 1;

/// The `Idna` used for host names. Non-ASCII host names are invalid, as in
/// `url_parse_s1::Url::default()`, since ICU is not ported.
struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

const NO_IDNA: NoIdna = NoIdna;

/// The functions of `url` that the canonicalizers take as `deps`.
fn url_deps() -> Url<'static> {
    Url::default()
}

thread_local! {
    /// `g_non_domain_wildcard_non_port_schemes`. It is kept per thread, so
    /// that tests running on several threads do not share it.
    static NON_DOMAIN_WILDCARD_NON_PORT_SCHEMES: Cell<&'static [&'static str]> =
        const { Cell::new(&[]) };
}

/// Names of the schemes, indexed by `SchemeType`. Keep it consistent with
/// `SchemeType`.
const SCHEME_NAMES: [&str; 11] = [
    "wildcard",
    "other",
    HTTP_SCHEME,
    HTTPS_SCHEME,
    FILE_SCHEME,
    "chrome-extension",
    "chrome-search",
    "chrome",
    "chrome-untrusted",
    "devtools",
    "isolated-app",
];

/// The `ContentSettingsPattern::Relation` of two patterns A and B. See the
/// C++ header for the meaning of each value.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    /// Disjoint, and A sorts after B.
    DisjointOrderPost = -2,
    /// A is a successor of B.
    Successor = -1,
    /// The patterns are identical.
    Identity = 0,
    /// A is a predecessor of B.
    Predecessor = 1,
    /// Disjoint, and A sorts before B.
    DisjointOrderPre = 2,
}

/// The scheme type of a pattern. The values back an UMA histogram, so they
/// should not change. New values are appended before `SchemeMax`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemeType {
    /// The scheme is a wildcard.
    Wildcard = 0,
    /// Any other scheme.
    Other = 1,
    /// `http`.
    Http = 2,
    /// `https`.
    Https = 3,
    /// `file`.
    File = 4,
    /// `chrome-extension`.
    ChromeExtension = 5,
    /// `chrome-search`.
    ChromeSearch = 6,
    /// `chrome`.
    Chrome = 7,
    /// `chrome-untrusted`.
    ChromeUntrusted = 8,
    /// `devtools`.
    Devtools = 9,
    /// `isolated-app`.
    IsolatedApp = 10,
    /// The number of scheme types.
    SchemeMax = 11,
}

/// The scope of a pattern, from the wildcards it has. The values are logged,
/// so they should not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// `https://example.com:443`
    OriginScoped = 0,
    /// `https://[*.]example.com:443`
    WithDomainWildcard = 1,
    /// `https://example.com`
    WithPortWildcard = 2,
    /// `example.com:443`
    WithSchemeWildcard = 3,
    /// `example.com`
    WithSchemeAndPortWildcard = 4,
    /// `https://[*.]example.com`
    WithDomainAndPortWildcard = 5,
    /// `[*.]example.com:443`
    WithDomainAndSchemeWildcard = 6,
    /// `[*.]example.com`
    WithDomainAndSchemeAndPortWildcard = 7,
    /// `*` (default values)
    FullWildcard = 8,
    /// `file:///tmp/index.html`
    FilePath = 9,
    /// Everything else: `https://*`, `*:443` etc.
    CustomScope = 10,
}

impl Scope {
    /// `kMaxValue`.
    pub const MAX_VALUE: Scope = Scope::CustomScope;
}

/// The parts of a pattern, in their canonical form.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PatternParts {
    /// Lowercase string of the URL scheme to match. Empty if
    /// `is_scheme_wildcard` is set.
    pub scheme: String,
    /// True if the scheme wildcard is set.
    pub is_scheme_wildcard: bool,
    /// Normalized IPv4, IPv6, hostname or domain. Empty if the host wildcard
    /// is set.
    pub host: String,
    /// True if the domain wildcard is set.
    pub has_domain_wildcard: bool,
    /// The port to match. Empty if `is_port_wildcard` is set.
    pub port: String,
    /// True if the port wildcard is set.
    pub is_port_wildcard: bool,
    /// Path specification. Only used for patterns with a `file` scheme.
    pub path: String,
    /// True if the path wildcard is set.
    pub is_path_wildcard: bool,
}

/// The interface of the builder that `ContentSettingsPattern::create_builder`
/// returns. Each method returns the builder, so that calls can be chained.
pub trait BuilderInterface {
    /// Sets the port.
    fn with_port(&mut self, port: &str) -> &mut dyn BuilderInterface;
    /// Sets the port wildcard.
    fn with_port_wildcard(&mut self) -> &mut dyn BuilderInterface;
    /// Sets the host.
    fn with_host(&mut self, host: &str) -> &mut dyn BuilderInterface;
    /// Sets the domain wildcard.
    fn with_domain_wildcard(&mut self) -> &mut dyn BuilderInterface;
    /// Sets the scheme.
    fn with_scheme(&mut self, scheme: &str) -> &mut dyn BuilderInterface;
    /// Sets the scheme wildcard.
    fn with_scheme_wildcard(&mut self) -> &mut dyn BuilderInterface;
    /// Sets the path.
    fn with_path(&mut self, path: &str) -> &mut dyn BuilderInterface;
    /// Sets the path wildcard.
    fn with_path_wildcard(&mut self) -> &mut dyn BuilderInterface;
    /// Makes the pattern invalid.
    fn invalid(&mut self) -> &mut dyn BuilderInterface;
    /// Returns a content settings pattern according to the current
    /// configuration of the builder.
    fn build(&mut self) -> ContentSettingsPattern;
}

/// `ContentSettingsPattern::Builder`.
struct Builder {
    is_valid: bool,
    parts: PatternParts,
}

impl Builder {
    fn new() -> Self {
        Builder {
            is_valid: true,
            parts: PatternParts::default(),
        }
    }

    /// Canonicalizes the pattern parts so that they are ASCII only, either in
    /// original (if it was already ASCII) or punycode form. Returns true if the
    /// canonicalization was successful.
    fn canonicalize(parts: &mut PatternParts) -> bool {
        // Canonicalize the scheme part.
        parts.scheme = parts.scheme.to_ascii_lowercase();

        if parts.scheme == FILE_SCHEME && !parts.is_path_wildcard {
            // Open item (crbug.com/40150835): Remove this loop once GURL
            // canonicalization is idempotent (see crbug.com/1128999).
            loop {
                let url_spec = format!("{FILE_SCHEME}://{}", parts.path);
                let url = url_parse_s1::gurl(&url_spec);
                if !url.is_valid() {
                    return false;
                }
                if parts.path.as_bytes() == url.path() {
                    break;
                }
                parts.path = lossy(&url.get_path());
            }
        }

        Self::canonicalize_host(parts)
    }

    /// Canonicalizes the host part. Repeating the process ensures that hosts
    /// with trailing dots that were not visible before canonicalization (e.g.
    /// because UTS#46 / IDNA stripped ignorable characters after trailing dots,
    /// or mapped Unicode fullwidth dots) are trimmed and re-canonicalized
    /// consistently.
    fn canonicalize_host(parts: &mut PatternParts) -> bool {
        loop {
            while parts.host.len() > 1 && parts.host.ends_with('.') {
                parts.host.pop();
            }

            let mut host_info = CanonHostInfo::default();
            let mut canonicalized_host = if parts.scheme == FILE_SCHEME {
                canonicalize_file_host(&NO_IDNA, &parts.host, &mut host_info)
            } else {
                canonicalize_host(&NO_IDNA, &parts.host, &mut host_info)
            };

            if host_info.family == Family::Broken {
                return false;
            }

            if host_info.is_ip_address() && parts.has_domain_wildcard {
                return false;
            }

            // A domain wildcard pattern involves exactly one separating dot,
            // inside the square brackets. This is a common misunderstanding of
            // that pattern that we want to check for. See: https://crbug.com/823706.
            if parts.has_domain_wildcard && canonicalized_host.starts_with('.') {
                return false;
            }

            while canonicalized_host.len() > 1 && canonicalized_host.ends_with('.') {
                canonicalized_host.pop();
            }

            if parts.host.contains('*') || canonicalized_host.is_empty() {
                parts.host.clear();
                break;
            }

            if parts.host == canonicalized_host {
                break;
            }
            parts.host = canonicalized_host;
        }

        true
    }

    /// Returns true when the pattern `parts` represent a valid pattern.
    fn validate(parts: &PatternParts) -> bool {
        // Sanity checks first: {scheme, port, path} wildcards imply empty
        // {scheme, port, path}. The builder methods keep this true.
        debug_assert!(
            !((parts.is_scheme_wildcard && !parts.scheme.is_empty())
                || (parts.is_port_wildcard && !parts.port.is_empty())
                || (parts.is_path_wildcard && !parts.path.is_empty()))
        );

        // file:// URL patterns have an empty host and port.
        if parts.scheme == FILE_SCHEME {
            if parts.has_domain_wildcard || !parts.host.is_empty() || !parts.port.is_empty() {
                return false;
            }
            if parts.is_path_wildcard {
                return parts.path.is_empty();
            }
            return !parts.path.is_empty() && parts.path != "/" && !parts.path.contains('*');
        }

        // If the pattern is for a URL with a non-wildcard domain without a
        // port, test if it is valid.
        if ContentSettingsPattern::is_non_wildcard_domain_non_port_scheme(&parts.scheme)
            && parts.port.is_empty()
            && !parts.is_port_wildcard
        {
            return true;
        }

        // Non-file patterns are invalid if either the scheme, host or port part
        // is empty.
        if (parts.scheme.is_empty() && !parts.is_scheme_wildcard)
            || (parts.host.is_empty() && !parts.has_domain_wildcard)
            || (parts.port.is_empty() && !parts.is_port_wildcard)
        {
            return false;
        }

        if parts.host.contains('*') {
            return false;
        }

        // Test if the scheme is supported or a wildcard.
        if !parts.is_scheme_wildcard && parts.scheme != HTTP_SCHEME && parts.scheme != HTTPS_SCHEME
        {
            return false;
        }
        true
    }
}

impl BuilderInterface for Builder {
    fn with_port(&mut self, port: &str) -> &mut dyn BuilderInterface {
        self.parts.port = port.to_string();
        self.parts.is_port_wildcard = false;
        self
    }

    fn with_port_wildcard(&mut self) -> &mut dyn BuilderInterface {
        self.parts.port.clear();
        self.parts.is_port_wildcard = true;
        self
    }

    fn with_host(&mut self, host: &str) -> &mut dyn BuilderInterface {
        self.parts.host = host.to_string();
        self
    }

    fn with_domain_wildcard(&mut self) -> &mut dyn BuilderInterface {
        self.parts.has_domain_wildcard = true;
        self
    }

    fn with_scheme(&mut self, scheme: &str) -> &mut dyn BuilderInterface {
        self.parts.scheme = scheme.to_string();
        self.parts.is_scheme_wildcard = false;
        self
    }

    fn with_scheme_wildcard(&mut self) -> &mut dyn BuilderInterface {
        self.parts.scheme.clear();
        self.parts.is_scheme_wildcard = true;
        self
    }

    fn with_path(&mut self, path: &str) -> &mut dyn BuilderInterface {
        self.parts.path = path.to_string();
        self.parts.is_path_wildcard = false;
        self
    }

    fn with_path_wildcard(&mut self) -> &mut dyn BuilderInterface {
        self.parts.path.clear();
        self.parts.is_path_wildcard = true;
        self
    }

    fn invalid(&mut self) -> &mut dyn BuilderInterface {
        self.is_valid = false;
        self
    }

    fn build(&mut self) -> ContentSettingsPattern {
        if !self.is_valid {
            return ContentSettingsPattern::new();
        }
        if !Self::canonicalize(&mut self.parts) {
            return ContentSettingsPattern::new();
        }
        self.is_valid = Self::validate(&self.parts);
        if !self.is_valid {
            return ContentSettingsPattern::new();
        }

        // Check that canonicalization is idempotent.
        debug_assert!({
            let mut twice_canonicalized_parts = self.parts.clone();
            Self::canonicalize(&mut twice_canonicalized_parts)
                && ContentSettingsPattern::from_parts(twice_canonicalized_parts, true)
                    == ContentSettingsPattern::from_parts(self.parts.clone(), true)
        });

        ContentSettingsPattern::from_parts(self.parts.clone(), true)
    }
}

/// A pattern used in content setting rules. See [`ContentSettingsPattern::is_valid`]
/// for a description of possible patterns.
#[derive(Clone, Debug, Default)]
pub struct ContentSettingsPattern {
    parts: PatternParts,
    is_valid: bool,
}

/// Returns the bytes of `bytes` as a string. The canonical forms of URL parts
/// are ASCII, so no bytes are lost.
fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Returns the default port of `scheme`, or the empty string.
fn get_default_port(scheme: &[u8]) -> &'static [u8] {
    if scheme == HTTP_SCHEME.as_bytes() {
        return b"80";
    }
    if scheme == HTTPS_SCHEME.as_bytes() {
        return b"443";
    }
    b""
}

/// Returns true if `sub_domain` is a sub domain or equals `domain`. E.g.
/// "mail.google.com" is a sub domain of "google.com" but "evilhost.com" is not
/// a subdomain of "host.com".
fn is_sub_domain_or_equal(sub_domain: &[u8], domain: &[u8]) -> bool {
    // The empty string serves as wildcard. Each domain is a subdomain of the
    // wildcard.
    if domain.is_empty() {
        return true;
    }

    // The two domains are identical.
    if domain == sub_domain {
        return true;
    }

    // The |domain| is a proper domain-suffix of the |sub_domain|.
    sub_domain.len() > domain.len()
        && sub_domain.get(sub_domain.len() - domain.len() - 1) == Some(&b'.')
        && sub_domain.ends_with(domain)
}

/// Splits a `domain` name on the last dot. The first element is a prefix of
/// the `domain` name such that the right-most domain label and its separating
/// dot is removed, or `None` if `domain` consisted only of a single label. The
/// second element is the right-most label.
fn split_domain_on_last_dot(domain: &str) -> (Option<&str>, &str) {
    match domain.rsplit_once('.') {
        None => (None, domain),
        Some((rest, label)) => (Some(rest), label),
    }
}

/// Compares two domain names label by label, from the right.
fn compare_domain_names(domain_a: &str, domain_b: &str) -> Ordering {
    let mut rest_of_a = Some(domain_a);
    let mut rest_of_b = Some(domain_b);

    while let (Some(a), Some(b)) = (rest_of_a, rest_of_b) {
        let (next_a, rightmost_label_a) = split_domain_on_last_dot(a);
        let (next_b, rightmost_label_b) = split_domain_on_last_dot(b);
        rest_of_a = next_a;
        rest_of_b = next_b;

        // Domain names are stored in puny code. So it's fine to use the
        // compare method.
        let order = rightmost_label_a.cmp(rightmost_label_b);
        if order != Ordering::Equal {
            return order;
        }
    }

    match (rest_of_a, rest_of_b) {
        (Some(_), None) => Ordering::Greater,
        (None, Some(_)) => Ordering::Less,
        _ => Ordering::Equal,
    }
}

/// Expose a comparator to sort domains by precedence. Highest precedence
/// first. Returns true if `domain_a` has a higher precedence than `domain_b`.
/// If there is no difference in precedence, then the domains are compared
/// alphabetically.
#[derive(Clone, Copy, Debug, Default)]
pub struct CompareDomains;

impl CompareDomains {
    /// Returns true if `domain_a` sorts before `domain_b`.
    pub fn call(&self, domain_a: &str, domain_b: &str) -> bool {
        if domain_a == domain_b {
            return false;
        }

        // A subdomain is always strictly longer than its parent (it has at
        // least one extra label plus a dot). Use this to skip IsSubdomainOf
        // calls: when lengths are equal neither can be a subdomain, and when
        // they differ only the longer one can be.
        if domain_a.len() != domain_b.len() {
            if domain_a.len() > domain_b.len() {
                if is_subdomain_of(domain_a, domain_b) {
                    return true;
                }
            } else if is_subdomain_of(domain_b, domain_a) {
                return false;
            }
        }
        compare_domain_names(domain_a, domain_b) == Ordering::Less
    }
}

/// Returns the URL whose scheme and host a pattern describes: the inner URL of
/// a `filesystem:` URL, or the URL itself.
fn local_url(url: &GURL) -> &GURL {
    if url.scheme_is_file_system() {
        if let Some(inner) = url.inner_url() {
            return inner;
        }
    }
    url
}

impl ContentSettingsPattern {
    /// Returns a builder for a pattern.
    pub fn create_builder() -> Box<dyn BuilderInterface> {
        Box::new(Builder::new())
    }

    /// Returns a wildcard content settings pattern that matches all possible
    /// valid origins.
    pub fn wildcard() -> Self {
        let parts = PatternParts {
            is_scheme_wildcard: true,
            has_domain_wildcard: true,
            is_port_wildcard: true,
            is_path_wildcard: true,
            ..PatternParts::default()
        };
        Self::from_parts(parts, true)
    }

    /// Returns a pattern that matches the scheme and host of this URL, as well
    /// as all subdomains and ports.
    pub fn from_url(url: &GURL) -> Self {
        let deps = url_deps();
        let mut builder = Builder::new();
        let local = local_url(url);
        if local.scheme_is_file() {
            builder
                .with_scheme(&lossy(&local.get_scheme()))
                .with_path(&lossy(&local.get_path()));
        } else {
            // Please keep the order of the ifs below as URLs with an IP as host
            // can also have a "http" scheme.
            let scheme = lossy(&local.get_scheme());
            let host = lossy(&local.get_host());
            let is_non_wildcard_portless_scheme =
                Self::is_non_wildcard_domain_non_port_scheme(&scheme);
            if local.host_is_ip_address(&deps) {
                builder.with_scheme(&scheme).with_host(&host);
            } else if local.scheme_is(HTTP_SCHEME.as_bytes()) {
                builder
                    .with_scheme_wildcard()
                    .with_domain_wildcard()
                    .with_host(&host);
            } else if local.scheme_is(HTTPS_SCHEME.as_bytes()) {
                builder
                    .with_scheme(&scheme)
                    .with_domain_wildcard()
                    .with_host(&host);
            } else if is_non_wildcard_portless_scheme {
                builder.with_scheme(&scheme).with_host(&host);
            } else {
                // Unsupported scheme.
            }
            if local.port().is_empty() {
                if local.scheme_is(HTTPS_SCHEME.as_bytes()) {
                    builder.with_port("443");
                } else if !is_non_wildcard_portless_scheme {
                    builder.with_port_wildcard();
                }
            } else {
                builder.with_port(&lossy(local.port()));
            }
        }
        builder.build()
    }

    /// Returns a pattern that matches exactly this URL. (Paths are ignored for
    /// non-"file://" URLs.)
    pub fn from_url_no_wildcard(url: &GURL) -> Self {
        let mut builder = Builder::new();
        let local = local_url(url);
        if local.scheme_is_file() {
            builder
                .with_scheme(&lossy(&local.get_scheme()))
                .with_path(&lossy(&local.get_path()));
        } else {
            builder
                .with_scheme(&lossy(&local.get_scheme()))
                .with_host(&lossy(&local.get_host()));
            if local.port().is_empty() {
                let default_port = get_default_port(local.scheme());
                builder.with_port(&lossy(default_port));
            } else {
                builder.with_port(&lossy(local.port()));
            }
        }
        builder.build()
    }

    /// Converts a given url to a `ContentSettingsPattern` that represents a
    /// site, i.e. with domain, path, and port wildcards. The registrable domain
    /// is looked up in `graph`, the list of public suffixes.
    pub fn from_url_to_schemeful_site_pattern(url: &GURL, graph: &dyn SuffixSet) -> Self {
        let deps = url_deps();
        let mut registrable_domain = get_domain_and_registry_for_url(
            &deps,
            graph,
            url,
            PrivateRegistryFilter::IncludePrivateRegistries,
        );

        let mut builder = Builder::new();
        if registrable_domain.is_empty() {
            registrable_domain = lossy(&url.get_host());
        } else {
            builder.with_domain_wildcard();
        }

        builder
            .with_scheme(&lossy(&url.get_scheme()))
            .with_host(&registrable_domain)
            .with_path_wildcard()
            .with_port_wildcard();
        builder.build()
    }

    /// Returns a pattern that matches the given pattern specification. Valid
    /// patterns specifications are:
    ///   - [*.]domain.tld (matches domain.tld and all sub-domains)
    ///   - host (matches an exact hostname)
    ///   - scheme://host:port (supported schemes: http,https)
    ///   - scheme://[*.]domain.tld:port (supported schemes: http,https)
    ///   - file://path (The path has to be an absolute path and start with a '/')
    ///   - a.b.c.d (matches an exact IPv4 ip)
    ///   - [a:b:c:d:e:f:g:h] (matches an exact IPv6 ip)
    pub fn from_string(pattern_spec: &str) -> Self {
        let mut builder = Builder::new();
        PatternParser::parse(pattern_spec, &mut builder);
        builder.build()
    }

    /// Sets schemes that do not support domain wildcards and ports. Needs to be
    /// called by the embedder before using `ContentSettingsPattern`. The method
    /// should only be called once. If called again, the parameters must have
    /// values equal to the parameter values of the first call.
    pub fn set_non_wildcard_domain_non_port_schemes(schemes: &'static [&'static str]) {
        NON_DOMAIN_WILDCARD_NON_PORT_SCHEMES.with(|cell| {
            let previous = cell.get();
            debug_assert!(previous.is_empty() || previous == schemes);
            cell.set(schemes);
        });
    }

    /// Compares `scheme` against the schemes set by the embedder.
    pub fn is_non_wildcard_domain_non_port_scheme(scheme: &str) -> bool {
        NON_DOMAIN_WILDCARD_NON_PORT_SCHEMES.with(|cell| cell.get().contains(&scheme))
    }

    /// Converts `pattern` to a domain wildcard pattern. If the domain cannot be
    /// extracted from the pattern, returns an invalid pattern.
    pub fn to_domain_wildcard_pattern(pattern: &Self, graph: &dyn SuffixSet) -> Self {
        debug_assert!(pattern.is_valid());
        let deps = url_deps();
        let registrable_domain = get_domain_and_registry_as_string_piece(
            &deps,
            graph,
            pattern.get_host(),
            PrivateRegistryFilter::IncludePrivateRegistries,
        );

        if registrable_domain.is_empty() {
            let mut builder = Self::create_builder();
            builder.invalid();
            return builder.build();
        }

        let mut builder = Self::create_builder();
        builder
            .with_host(registrable_domain)
            .with_domain_wildcard()
            .with_scheme_wildcard()
            .with_port_wildcard()
            .with_path_wildcard();
        builder.build()
    }

    /// Converts `pattern` to a host only pattern.
    pub fn to_host_only_pattern(pattern: &Self) -> Self {
        debug_assert!(pattern.is_valid());
        let mut builder = Self::create_builder();
        builder.with_host(pattern.get_host());
        builder.with_scheme_wildcard();
        builder.with_port_wildcard();
        builder.with_path_wildcard();
        if pattern.has_domain_wildcard() {
            builder.with_domain_wildcard();
        }
        builder.build()
    }

    /// Constructs an empty pattern. Empty patterns are invalid patterns. Invalid
    /// patterns match nothing.
    pub fn new() -> Self {
        Self::from_parts(PatternParts::default(), false)
    }

    /// `ContentSettingsPattern(PatternParts, bool)`. Private in the C++, where
    /// the parser and the mojom traits are friends. Other code uses
    /// [`Self::from_string`] or a builder.
    pub fn from_parts(parts: PatternParts, valid: bool) -> Self {
        ContentSettingsPattern {
            parts,
            is_valid: valid,
        }
    }

    /// The parts of the pattern, for the mojom traits.
    pub fn parts(&self) -> &PatternParts {
        &self.parts
    }

    /// True if this is a valid pattern.
    pub fn is_valid(&self) -> bool {
        self.is_valid
    }

    /// True if `url` matches this pattern.
    pub fn matches(&self, url: &GURL) -> bool {
        // An invalid pattern matches nothing.
        if !self.is_valid {
            return false;
        }

        let local = local_url(url);

        // Match the scheme part.
        if !self.parts.is_scheme_wildcard && self.parts.scheme.as_bytes() != local.scheme() {
            return false;
        }

        // File URLs have no host. Matches if the pattern has the path wildcard
        // set, or if the path in the URL is identical to the one in the pattern.
        // For filesystem:file URLs, the path used is the filesystem type, so all
        // filesystem:file:///temporary/... are equivalent.
        if !self.parts.is_scheme_wildcard && local.scheme() == FILE_SCHEME.as_bytes() {
            return self.parts.is_path_wildcard || self.parts.path.as_bytes() == local.path();
        }

        // Match the host part, removing all trailing dots.
        let mut trimmed_host = local.host();
        while trimmed_host.len() > 1 && trimmed_host.ends_with(b".") {
            trimmed_host = trimmed_host
                .get(..trimmed_host.len() - 1)
                .unwrap_or(trimmed_host);
        }

        if !self.parts.has_domain_wildcard {
            if self.parts.host.as_bytes() != trimmed_host {
                return false;
            }
        } else if !is_sub_domain_or_equal(trimmed_host, self.parts.host.as_bytes()) {
            return false;
        }

        // Ignore the port if the scheme doesn't support it.
        if Self::is_non_wildcard_domain_non_port_scheme(&self.parts.scheme) {
            return true;
        }

        // Match the port part. Use the default port if the port string is
        // empty. GURL returns an empty string if no port at all was specified or
        // if the default port was specified.
        let port = if local.port().is_empty() {
            get_default_port(local.scheme())
        } else {
            local.port()
        };
        if !self.parts.is_port_wildcard && self.parts.port.as_bytes() != port {
            return false;
        }

        true
    }

    /// True if this pattern matches all hosts (i.e. it has a host wildcard).
    pub fn matches_all_hosts(&self) -> bool {
        self.parts.has_domain_wildcard && self.parts.host.is_empty()
    }

    /// True if this pattern matches a single origin (i.e. it's the narrowest
    /// kind of a pattern, with no wildcards).
    pub fn matches_single_origin(&self) -> bool {
        !self.parts.is_scheme_wildcard
            && !self.parts.has_domain_wildcard
            && !self.parts.is_port_wildcard
            && !self.parts.is_path_wildcard
    }

    /// True if this is a valid universal wildcard pattern (matches all URLs).
    pub fn is_wildcard(&self) -> bool {
        self.is_valid
            && self.parts.is_scheme_wildcard
            && self.matches_all_hosts()
            && self.parts.is_port_wildcard
    }

    /// True if this pattern has domain wildcard.
    pub fn has_domain_wildcard(&self) -> bool {
        self.parts.has_domain_wildcard && !self.parts.host.is_empty()
    }

    /// Returns a valid URL that matches the pattern if a host part is specified.
    /// If the pattern matches a file:// scheme, the path needs to be specified.
    /// Returns an empty `GURL` otherwise.
    pub fn to_representative_url(&self) -> GURL {
        if self.is_valid {
            let url = PatternParser::to_representative_url(&self.parts);
            debug_assert!(
                !url.is_valid() || self.matches(&url),
                "Invalid conversion: {} to {}",
                self,
                lossy(url.spec())
            );
            return url;
        }
        GURL::default()
    }

    /// Returns scheme type of pattern.
    pub fn get_scheme_type(&self) -> SchemeType {
        if self.parts.is_scheme_wildcard {
            return SchemeType::Wildcard;
        }

        const SCHEME_TYPES: [SchemeType; 11] = [
            SchemeType::Wildcard,
            SchemeType::Other,
            SchemeType::Http,
            SchemeType::Https,
            SchemeType::File,
            SchemeType::ChromeExtension,
            SchemeType::ChromeSearch,
            SchemeType::Chrome,
            SchemeType::ChromeUntrusted,
            SchemeType::Devtools,
            SchemeType::IsolatedApp,
        ];
        for (index, name) in SCHEME_NAMES.iter().enumerate().skip(2) {
            if self.parts.scheme == *name {
                return SCHEME_TYPES
                    .get(index)
                    .copied()
                    .unwrap_or(SchemeType::Other);
            }
        }
        SchemeType::Other
    }

    /// Returns the scheme of the pattern as a string.
    pub fn get_scheme(&self) -> &str {
        &self.parts.scheme
    }

    /// Returns the host of a pattern.
    pub fn get_host(&self) -> &str {
        &self.parts.host
    }

    /// Returns the scope of the pattern (based on the wildcards in the pattern).
    pub fn get_scope(&self) -> Scope {
        if self.parts.host.is_empty()
            && self.parts.has_domain_wildcard
            && self.parts.is_port_wildcard
            && self.parts.is_scheme_wildcard
        {
            return Scope::FullWildcard;
        }

        if self.parts.scheme == FILE_SCHEME && !self.parts.is_path_wildcard {
            return Scope::FilePath;
        }

        if self.parts.host.is_empty() {
            return Scope::CustomScope;
        }

        if self.parts.has_domain_wildcard {
            if self.parts.is_port_wildcard && self.parts.is_scheme_wildcard {
                return Scope::WithDomainAndSchemeAndPortWildcard;
            }
            if self.parts.is_port_wildcard {
                return Scope::WithDomainAndPortWildcard;
            }
            if self.parts.is_scheme_wildcard {
                return Scope::WithDomainAndSchemeWildcard;
            }
            return Scope::WithDomainWildcard;
        }

        // Origin is set and there is no domain wildcard.
        if self.parts.is_port_wildcard && self.parts.is_scheme_wildcard {
            return Scope::WithSchemeAndPortWildcard;
        }
        if self.parts.is_port_wildcard {
            return Scope::WithPortWildcard;
        }
        if self.parts.is_scheme_wildcard {
            return Scope::WithSchemeWildcard;
        }

        debug_assert!(
            !self.parts.host.is_empty()
                && !self.parts.has_domain_wildcard
                && !self.parts.is_port_wildcard
                && !self.parts.is_scheme_wildcard
        );
        Scope::OriginScoped
    }

    /// Compares the pattern with a given `other` pattern and returns the
    /// `Relation` of the two patterns.
    pub fn compare(&self, other: &Self) -> Relation {
        // Two invalid patterns are identical in the way they behave. They don't
        // match anything and are represented as an empty string. So it's fair
        // to treat them as identical.
        if std::ptr::eq(self, other) || (!self.is_valid && !other.is_valid) {
            return Relation::Identity;
        }

        if !self.is_valid && other.is_valid {
            return Relation::DisjointOrderPost;
        }
        if self.is_valid && !other.is_valid {
            return Relation::DisjointOrderPre;
        }

        // Compare the 4 parts in a fixed precedence order (host, port, scheme,
        // path). `order` records the first non-`IDENTITY` relation so that
        // `compare` places patterns into consistent left/right subtrees (strict
        // weak ordering). Disjointness is tracked separately: if any part is
        // disjoint, the two patterns have no overlap and must return
        // `DisjointOrderPre` or `DisjointOrderPost` rather than `Predecessor` or
        // `Successor`, while still taking the direction from `order` (the first
        // differing part) instead of the disjoint part so transitivity is
        // preserved.
        let comparators: [fn(&PatternParts, &PatternParts) -> Relation; 4] =
            [compare_host, compare_port, compare_scheme, compare_path];

        let mut order = Relation::Identity;
        let mut is_disjoint = false;
        for comparator in comparators {
            let relation = comparator(&self.parts, &other.parts);
            if order == Relation::Identity {
                order = relation;
            }
            if relation == Relation::DisjointOrderPre || relation == Relation::DisjointOrderPost {
                is_disjoint = true;
                break;
            }
        }

        if is_disjoint {
            return if (order as i32) > 0 {
                Relation::DisjointOrderPre
            } else {
                Relation::DisjointOrderPost
            };
        }
        order
    }
}

fn compare_scheme(parts: &PatternParts, other_parts: &PatternParts) -> Relation {
    if parts.is_scheme_wildcard && !other_parts.is_scheme_wildcard {
        return Relation::Successor;
    }
    if !parts.is_scheme_wildcard && other_parts.is_scheme_wildcard {
        return Relation::Predecessor;
    }

    match parts.scheme.cmp(&other_parts.scheme) {
        Ordering::Equal => Relation::Identity,
        Ordering::Greater => Relation::DisjointOrderPre,
        Ordering::Less => Relation::DisjointOrderPost,
    }
}

fn compare_host(parts: &PatternParts, other_parts: &PatternParts) -> Relation {
    match (parts.has_domain_wildcard, other_parts.has_domain_wildcard) {
        // Case 1: No host starts with a wild card.
        (false, false) => match compare_domain_names(&parts.host, &other_parts.host) {
            Ordering::Equal => Relation::Identity,
            Ordering::Less => Relation::DisjointOrderPre,
            Ordering::Greater => Relation::DisjointOrderPost,
        },
        // Case 2: |host| starts with a domain wildcard and |other_host| does
        // not start with a domain wildcard. Examples:
        // "this" host:   [*.]google.com
        // "other" host:  google.com
        //
        // [*.]google.com
        // mail.google.com
        //
        // [*.]mail.google.com
        // google.com
        //
        // [*.]youtube.com
        // google.de
        //
        // [*.]youtube.com
        // mail.google.com
        //
        // *
        // google.de
        (true, false) => {
            if is_sub_domain_or_equal(other_parts.host.as_bytes(), parts.host.as_bytes()) {
                return Relation::Successor;
            }
            if compare_domain_names(&parts.host, &other_parts.host) == Ordering::Less {
                return Relation::DisjointOrderPre;
            }
            Relation::DisjointOrderPost
        }
        // Case 3: |host| starts NOT with a domain wildcard and |other_host|
        // starts with a domain wildcard.
        (false, true) => {
            if is_sub_domain_or_equal(parts.host.as_bytes(), other_parts.host.as_bytes()) {
                return Relation::Predecessor;
            }
            if compare_domain_names(&parts.host, &other_parts.host) == Ordering::Less {
                return Relation::DisjointOrderPre;
            }
            Relation::DisjointOrderPost
        }
        // Case 4: |host| and |other_host| both start with a domain wildcard.
        // Examples:
        // [*.]google.com
        // [*.]google.com
        //
        // [*.]google.com
        // [*.]mail.google.com
        //
        // [*.]youtube.com
        // [*.]google.de
        //
        // [*.]youtube.com
        // [*.]mail.google.com
        //
        // [*.]youtube.com
        // *
        //
        // *
        // [*.]youtube.com
        (true, true) => {
            if parts.host == other_parts.host {
                return Relation::Identity;
            }
            if is_sub_domain_or_equal(other_parts.host.as_bytes(), parts.host.as_bytes()) {
                return Relation::Successor;
            }
            if is_sub_domain_or_equal(parts.host.as_bytes(), other_parts.host.as_bytes()) {
                return Relation::Predecessor;
            }
            if compare_domain_names(&parts.host, &other_parts.host) == Ordering::Less {
                return Relation::DisjointOrderPre;
            }
            Relation::DisjointOrderPost
        }
    }
}

fn compare_port(parts: &PatternParts, other_parts: &PatternParts) -> Relation {
    if parts.is_port_wildcard && !other_parts.is_port_wildcard {
        return Relation::Successor;
    }
    if !parts.is_port_wildcard && other_parts.is_port_wildcard {
        return Relation::Predecessor;
    }

    match parts.port.cmp(&other_parts.port) {
        Ordering::Equal => Relation::Identity,
        Ordering::Greater => Relation::DisjointOrderPre,
        Ordering::Less => Relation::DisjointOrderPost,
    }
}

fn compare_path(parts: &PatternParts, other_parts: &PatternParts) -> Relation {
    // Path is only set (in builder methods) and checked (in `matches`) for
    // file:// URLs. For all other schemes, path is completely disregarded, and
    // thus the result of this comparison is identity.
    if parts.scheme != FILE_SCHEME || other_parts.scheme != FILE_SCHEME {
        return Relation::Identity;
    }

    if parts.is_path_wildcard && !other_parts.is_path_wildcard {
        return Relation::Successor;
    }
    if !parts.is_path_wildcard && other_parts.is_path_wildcard {
        return Relation::Predecessor;
    }

    match parts.path.cmp(&other_parts.path) {
        Ordering::Equal => Relation::Identity,
        Ordering::Greater => Relation::DisjointOrderPre,
        Ordering::Less => Relation::DisjointOrderPost,
    }
}

impl PartialEq for ContentSettingsPattern {
    fn eq(&self, other: &Self) -> bool {
        self.compare(other) == Relation::Identity
    }
}

impl Eq for ContentSettingsPattern {}

impl PartialOrd for ContentSettingsPattern {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ContentSettingsPattern {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.compare(other) as i32).cmp(&0)
    }
}

/// The string form of a pattern, for the `Display` and `PrintTo` formats.
impl fmt::Display for ContentSettingsPattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_valid {
            return f.write_str(&PatternParser::to_string(&self.parts));
        }
        Ok(())
    }
}
