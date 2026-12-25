// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `net/base/url_util.cc` and `net/base/url_util.h`: host text, host
//! canonicalization, localhost and Google host checks, and GURL rewrites.
//!
//! The C++ uses the URL parser and the IDNA library through globals. Here the
//! caller passes a [`UrlFunctions`] value as `deps` where a URL is parsed or
//! rewritten, an [`Idna`] where the host is canonicalized, and a
//! [`SuffixSet`] where the registry is read.
//!
//! Not ported, because they need `url::ParseAuthority` or the `base` escaping
//! helpers, which are not in a crate: `AppendQueryParameter`,
//! `AppendOrReplaceQueryParameter`, `QueryIterator`, `GetValueForKeyInQuery`,
//! `ParseHostAndPort`, `GetIdentityFromURL` and the helper
//! `UnescapeIdentityString`.

use third_party_api::icu::Idna;
use url_4::component::Component;
use url_4::scheme_registry::{get_standard_scheme_type, SchemeType};
use url_4::url_constants::{FILE_SCHEME, HTTPS_SCHEME, HTTP_SCHEME, WSS_SCHEME};
use url_4::url_util::{decode_url_escape_sequences, DecodeUrlMode};
use url_s1::parsed::Parsed;
use url_s1::url_canon::{CanonHostInfo, CanonOutput, Family, Replacements};
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;
use url_s3::scheme_host_port::SchemeHostPort;
use url_s3::url_canon_host::{canonicalize_file_host_verbose, canonicalize_special_host_verbose};
use url_s3::url_canon_stdurl::default_port_for_scheme;

use crate::ip_address::IPAddress;
use crate::registry_controlled_domain::{
    host_has_registry_controlled_domain, host_is_registry_identifier, PrivateRegistryFilter,
    SuffixSet, UnknownRegistryFilter,
};
use crate::schemeful_site::SchemefulSite;

/// Returns true if `text` ends with `suffix`, ignoring ASCII case.
/// `base::EndsWith` with `INSENSITIVE_ASCII`.
fn ends_with_ignore_ascii_case(text: &str, suffix: &str) -> bool {
    let Some(start) = text.len().checked_sub(suffix.len()) else {
        return false;
    };
    text.as_bytes()
        .get(start..)
        .is_some_and(|tail| tail.eq_ignore_ascii_case(suffix.as_bytes()))
}

/// The bytes of `text` from `start` for `len` bytes, or empty if out of range.
fn sub_str(text: &str, start: usize, len: usize) -> &str {
    start
        .checked_add(len)
        .and_then(|end| text.get(start..end))
        .unwrap_or("")
}

/// `IsHostCharAlphanumeric`: a lowercase letter or a digit.
fn is_host_char_alphanumeric(c: u8) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit()
}

/// `IsNormalizedLocalhostTLD`: true if the host ends with `.localhost`.
fn is_normalized_localhost_tld(host: &str) -> bool {
    ends_with_ignore_ascii_case(host, ".localhost")
}

/// `AppendOrReplaceRef`: the URL with its fragment set to `reference`.
pub fn append_or_replace_ref<D: UrlFunctions>(deps: &D, url: &GURL, reference: &str) -> GURL {
    let mut replacements = new_replacements();
    replacements.set_ref_str(reference.as_bytes());
    url.replace_components(deps, &replacements)
}

/// `GetHostAndPort`: the host and the effective port, such as `example.com:443`.
pub fn get_host_and_port<D: UrlFunctions>(deps: &D, url: &GURL) -> String {
    format!(
        "{}:{}",
        String::from_utf8_lossy(&url.get_host()),
        url.effective_int_port(deps)
    )
}

/// `GetHostAndOptionalPort`: the host with the port if the URL has one.
pub fn get_host_and_optional_port(url: &GURL) -> String {
    if url.has_port() {
        return format!(
            "{}:{}",
            String::from_utf8_lossy(&url.get_host()),
            String::from_utf8_lossy(&url.get_port())
        );
    }
    String::from_utf8_lossy(&url.get_host()).into_owned()
}

/// `GetHostAndOptionalPort` for a scheme, host and port tuple. The port is
/// shown only if it is not the default for the scheme.
pub fn get_host_and_optional_port_for_tuple(scheme_host_port: &SchemeHostPort) -> String {
    let host = String::from_utf8_lossy(scheme_host_port.host()).into_owned();
    let default_port = default_port_for_scheme(scheme_host_port.scheme());
    if default_port != i32::from(scheme_host_port.port()) {
        return format!("{}:{}", host, scheme_host_port.port());
    }
    host
}

/// `TrimEndingDot`: removes one trailing dot, if the host is longer than one
/// byte.
pub fn trim_ending_dot(host: &str) -> String {
    if host.len() > 1 {
        if let Some(trimmed) = host.strip_suffix('.') {
            return trimmed.to_string();
        }
    }
    host.to_string()
}

/// `GetHostOrSpecFromURL`: the host without its trailing dot, or the whole
/// spec if the URL has no host.
pub fn get_host_or_spec_from_url(url: &GURL) -> String {
    if url.has_host() {
        return trim_ending_dot(&String::from_utf8_lossy(url.host()));
    }
    String::from_utf8_lossy(url.spec()).into_owned()
}

/// `GetSuperdomain`: the domain without its first label, such as `b.c` for
/// `a.b.c`. Empty if there is no dot.
pub fn get_superdomain(domain: &str) -> String {
    match domain.find('.') {
        Some(dot_pos) => domain.get(dot_pos + 1..).unwrap_or("").to_string(),
        None => String::new(),
    }
}

/// `IsSubdomainOf`: true if `subdomain` is `superdomain` or a subdomain of it.
pub fn is_subdomain_of(subdomain: &str, superdomain: &str) -> bool {
    if subdomain.len() <= superdomain.len() {
        return subdomain == superdomain;
    }
    if !subdomain.ends_with(superdomain) {
        return false;
    }
    let prefix_len = subdomain.len() - superdomain.len();
    subdomain.as_bytes().get(prefix_len - 1) == Some(&b'.')
}

/// `CanonicalizeHost` for both the normal and the file scheme.
fn canonicalize_host_impl(
    idna: &dyn Idna,
    host: &str,
    is_file_scheme: bool,
    host_info: &mut CanonHostInfo,
) -> String {
    let raw_host_component = Component::new(0, host.len() as i32);
    let mut canon_host_output = CanonOutput::new();
    if is_file_scheme {
        canonicalize_file_host_verbose(
            idna,
            host.as_bytes(),
            &raw_host_component,
            &mut canon_host_output,
            host_info,
        );
    } else {
        canonicalize_special_host_verbose(
            idna,
            host.as_bytes(),
            &raw_host_component,
            &mut canon_host_output,
            host_info,
        );
    }
    if host_info.out_host.is_nonempty() && host_info.family != Family::Broken {
        let text = canon_host_output
            .data()
            .get(..canon_host_output.length())
            .unwrap_or(&[]);
        debug_assert_eq!(host_info.out_host.len as usize, text.len());
        return String::from_utf8_lossy(text).into_owned();
    }
    String::new()
}

/// `CanonicalizeHostSupportsBareIPV6`: canonicalizes a host, and an IPv6
/// address without brackets too.
pub fn canonicalize_host_supports_bare_ipv6(
    idna: &dyn Idna,
    host: &str,
    host_info: &mut CanonHostInfo,
) -> String {
    let host_or_ip = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    canonicalize_host_impl(idna, &host_or_ip, false, host_info)
}

/// `CanonicalizeHost`: the canonical text of a host, or the empty string if it
/// is not a valid host.
pub fn canonicalize_host(idna: &dyn Idna, host: &str, host_info: &mut CanonHostInfo) -> String {
    canonicalize_host_impl(idna, host, false, host_info)
}

/// `CanonicalizeFileHost`: like [`canonicalize_host`], for file URLs.
pub fn canonicalize_file_host(
    idna: &dyn Idna,
    host: &str,
    host_info: &mut CanonHostInfo,
) -> String {
    canonicalize_host_impl(idna, host, true, host_info)
}

/// `IsCanonicalizedHostCompliant`: true if a canonical host follows the label
/// rules: at most 254 bytes, labels of 1 to 63 bytes, and no characters other
/// than letters, digits, `-` and `_`.
pub fn is_canonicalized_host_compliant(host: &str) -> bool {
    let bytes = host.as_bytes();
    if bytes.is_empty() || bytes.len() > 254 || (bytes.last() != Some(&b'.') && bytes.len() == 254)
    {
        return false;
    }
    let mut in_component = false;
    let mut most_recent_component_started_alphanumeric = false;
    let mut label_size = 0usize;
    for &c in bytes {
        label_size += 1;
        if !in_component {
            most_recent_component_started_alphanumeric = is_host_char_alphanumeric(c);
            if !most_recent_component_started_alphanumeric && c != b'-' && c != b'_' {
                return false;
            }
            in_component = true;
        } else if c == b'.' {
            in_component = false;
            if label_size > 64 || label_size == 1 {
                return false;
            } else {
                label_size = 0;
            }
        } else if !is_host_char_alphanumeric(c) && c != b'-' && c != b'_' {
            return false;
        }
    }
    if label_size > 63 {
        return false;
    }
    most_recent_component_started_alphanumeric
}

/// `IsHostnameNonUnique`: true if the hostname is an IP address that is not
/// publicly routable, or a host that has no registry-controlled domain.
pub fn is_hostname_non_unique(idna: &dyn Idna, graph: &dyn SuffixSet, hostname: &str) -> bool {
    let host_or_ip = if hostname.contains(':') {
        format!("[{hostname}]")
    } else {
        hostname.to_string()
    };
    let mut host_info = CanonHostInfo::default();
    let canonical_name = canonicalize_host(idna, &host_or_ip, &mut host_info);
    if canonical_name.is_empty() {
        return false;
    }
    if host_info.is_ip_address() {
        let mut host_addr = IPAddress::default();
        let literal = sub_str(
            hostname,
            usize::try_from(host_info.out_host.begin).unwrap_or(0),
            usize::try_from(host_info.out_host.len).unwrap_or(0),
        );
        if !host_addr.assign_from_ip_literal(literal) {
            return false;
        }
        return match host_info.family {
            Family::Ipv4 | Family::Ipv6 => !host_addr.is_publicly_routable(),
            Family::Neutral | Family::Broken => false,
        };
    }
    !host_has_registry_controlled_domain(
        idna,
        graph,
        &canonical_name,
        UnknownRegistryFilter::ExcludeUnknownRegistries,
        PrivateRegistryFilter::ExcludePrivateRegistries,
    ) && !host_is_registry_identifier(
        idna,
        graph,
        &canonical_name,
        PrivateRegistryFilter::ExcludePrivateRegistries,
    )
}

/// `IsLocalhost`: true if the URL's host, without brackets, is localhost.
pub fn is_localhost(url: &GURL) -> bool {
    host_string_is_localhost(&String::from_utf8_lossy(url.host_no_brackets_piece()))
}

/// `HostStringIsLocalhost`: true if the host is a loopback address or
/// `localhost`.
pub fn host_string_is_localhost(host: &str) -> bool {
    let mut ip_address = IPAddress::default();
    if ip_address.assign_from_ip_literal(host) {
        return ip_address.is_loopback();
    }
    is_local_hostname(host)
}

/// `SimplifyUrlForRequest`: the URL without its username, password and
/// fragment. It is returned as it is if it has none of them.
pub fn simplify_url_for_request<D: UrlFunctions>(deps: &D, url: &GURL) -> GURL {
    debug_assert!(url.is_valid());
    if !url.has_username() && !url.has_password() && !url.has_ref() {
        return url.clone();
    }
    let mut replacements = new_replacements();
    replacements.clear_username();
    replacements.clear_password();
    replacements.clear_ref();
    url.replace_components(deps, &replacements)
}

/// `RemoveCredentialsFromUrl`: the URL without its username and password.
pub fn remove_credentials_from_url<D: UrlFunctions>(deps: &D, url: &GURL) -> GURL {
    debug_assert!(url.is_valid());
    if !url.has_username() && !url.has_password() {
        return url.clone();
    }
    let mut replacements = new_replacements();
    replacements.clear_username();
    replacements.clear_password();
    url.replace_components(deps, &replacements)
}

/// `ChangeWebSocketSchemeToHttpScheme`: `ws` becomes `http`, and `wss` becomes
/// `https`.
pub fn change_web_socket_scheme_to_http_scheme<D: UrlFunctions>(deps: &D, url: &GURL) -> GURL {
    debug_assert!(url.scheme_is_ws_or_wss());
    let mut replace_scheme = new_replacements();
    let new_scheme = if url.scheme_is(WSS_SCHEME.as_bytes()) {
        HTTPS_SCHEME
    } else {
        HTTP_SCHEME
    };
    replace_scheme.set_scheme_str(new_scheme.as_bytes());
    url.replace_components(deps, &replace_scheme)
}

/// `IsStandardSchemeWithNetworkHost`: true for `file`, and for the standard
/// schemes that have a host, such as `http` and `https`.
pub fn is_standard_scheme_with_network_host(scheme: &str) -> bool {
    if scheme == FILE_SCHEME {
        return true;
    }
    let Some(scheme_type) = get_standard_scheme_type(Some(scheme)) else {
        return false;
    };
    matches!(
        scheme_type,
        SchemeType::WithHostPortAndUserInformation | SchemeType::WithHostAndPort
    )
}

/// How two origins are related.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OriginRelation {
    /// The origins are equal.
    SameOrigin,
    /// The origins are not equal, but their sites are the same.
    SameSite,
    /// The origins are in different sites.
    CrossSite,
}

/// `GetOriginRelation`: how `target_origin` relates to `related_origin`.
pub fn get_origin_relation<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    target_origin: &Origin,
    related_origin: &Origin,
) -> OriginRelation {
    if target_origin == related_origin {
        return OriginRelation::SameOrigin;
    }
    if SchemefulSite::is_same_site_origins(deps, graph, target_origin, related_origin) {
        OriginRelation::SameSite
    } else {
        OriginRelation::CrossSite
    }
}

/// `GetOriginRelation` for a URL target: the origin of `target_url` is
/// compared with `related_origin`.
pub fn get_origin_relation_for_url<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    target_url: &GURL,
    related_origin: &Origin,
) -> OriginRelation {
    get_origin_relation(
        deps,
        graph,
        &Origin::create(deps, target_url),
        related_origin,
    )
}

/// `HasGoogleHost`: true if the URL's host is a Google host.
pub fn has_google_host(url: &GURL) -> bool {
    is_google_host(&String::from_utf8_lossy(url.host()))
}

/// `IsGoogleHost`: true if the host is in one of the Google domains.
pub fn is_google_host(host: &str) -> bool {
    const GOOGLE_HOST_SUFFIXES: [&str; 12] = [
        ".google.com",
        ".youtube.com",
        ".gmail.com",
        ".doubleclick.net",
        ".gstatic.com",
        ".googlevideo.com",
        ".googleusercontent.com",
        ".googlesyndication.com",
        ".google-analytics.com",
        ".googleadservices.com",
        ".googleapis.com",
        ".ytimg.com",
    ];
    GOOGLE_HOST_SUFFIXES
        .iter()
        .any(|suffix| host.ends_with(suffix))
}

/// `IsGoogleHostWithAlpnH3`: true for `google.com` and `www.google.com`.
pub fn is_google_host_with_alpn_h3(host: &str) -> bool {
    host.eq_ignore_ascii_case("google.com") || host.eq_ignore_ascii_case("www.google.com")
}

/// `IsLocalHostname`: true for `localhost`, with an optional trailing dot, and
/// for names under `.localhost`.
pub fn is_local_hostname(host: &str) -> bool {
    let host = host.strip_suffix('.').unwrap_or(host);
    host.eq_ignore_ascii_case("localhost") || is_normalized_localhost_tld(host)
}

/// `UnescapePercentEncodedUrl`: replaces `+` with a space, then decodes the
/// percent escapes as UTF-8.
pub fn unescape_percent_encoded_url(input: &str) -> String {
    let replaced: String = input
        .chars()
        .map(|c| if c == '+' { ' ' } else { c })
        .collect();
    decode_url_escape_sequences(&replaced, DecodeUrlMode::Utf8)
}

/// A `Replacements` with nothing set, as `GURL::Replacements` starts out.
fn new_replacements() -> Replacements<'static, u8> {
    Replacements::new(&[], &Parsed::default())
}
