// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `net/base/url_util.cc` and `net/base/url_util.h`: host text, host
//! canonicalization, localhost and Google host checks, query parameters and
//! GURL rewrites.
//!
//! The C++ uses the URL parser and the IDNA library through globals. Here the
//! caller passes a [`UrlFunctions`] value as `deps` where a URL is parsed or
//! rewritten, an [`Idna`] where the host is canonicalized, and a
//! [`SuffixSet`] where the registry is read.
//!
//! ## Differences from the C++
//!
//! - `QueryIterator` borrows the URL instead of copying it, and
//!   `GetValueForKeyInQuery` returns the value, or `None`, instead of writing
//!   to an `out_value` pointer.
//! - `ParseHostAndPort` returns the host and port, or `None`, instead of
//!   writing to pointers.
//! - `GetIdentityFromURL` returns the username and password.
//! - The UTF-16 results are `Vec<u16>`.

use chromium_base::escape::{
    escape_query_param_value, unescape_binary_url_component_safe, unescape_rule,
    unescape_url_component,
};
use third_party_api::icu::Idna;
use url_4::component::Component;
use url_4::scheme_registry::{get_standard_scheme_type, SchemeType};
use url_4::url_constants::{FILE_SCHEME, HTTPS_SCHEME, HTTP_SCHEME, WSS_SCHEME};
use url_4::url_util::{decode_url_escape_sequences, DecodeUrlMode};
use url_parse_s1::url_parse::{extract_query_key_value, parse_authority, ParserMode};
use url_s1::parsed::parse_port;
use url_s1::url_canon::{CanonHostInfo, CanonOutput, Family, Replacements};
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;
use url_s3::scheme_host_port::SchemeHostPort;
use url_s3::url_canon_host::{canonicalize_file_host_verbose, canonicalize_special_host_verbose};
use url_s3::url_canon_ip::ipv6_address_to_number;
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

/// `std::string_view::substr(start, len)`: the text from `start`, with at most
/// `len` bytes. The length is cut at the end of the text, and an empty text is
/// returned if `start` is past it.
fn sub_str(text: &str, start: usize, len: usize) -> &str {
    let end = start.saturating_add(len).min(text.len());
    text.get(start.min(end)..end).unwrap_or("")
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
    Replacements::default()
}

/// The bytes of `bytes` from `begin` to `end`, or empty if they are out of range.
fn component_bytes(bytes: &[u8], begin: i32, end: i32) -> &[u8] {
    match (usize::try_from(begin), usize::try_from(end)) {
        (Ok(begin), Ok(end)) => bytes.get(begin..end).unwrap_or(&[]),
        _ => &[],
    }
}

/// `UnescapeIdentityString`: the username or password as UTF-16. The text is
/// unescaped if that is safe and valid UTF-8, and is converted as it is
/// otherwise.
fn unescape_identity_string(escaped_text: &[u8]) -> Vec<u16> {
    if let Some(unescaped) = unescape_binary_url_component_safe(escaped_text, false) {
        if let Ok(text) = String::from_utf8(unescaped) {
            return text.encode_utf16().collect();
        }
    }
    String::from_utf8_lossy(escaped_text)
        .encode_utf16()
        .collect()
}

/// `GetIdentityFromURL`: the username and password of `url`, unescaped, as
/// UTF-16.
pub fn get_identity_from_url(url: &GURL) -> (Vec<u16>, Vec<u16>) {
    (
        unescape_identity_string(&url.get_username()),
        unescape_identity_string(&url.get_password()),
    )
}

/// `AppendQueryParameter`: `url` with `name=value` added to its query.
pub fn append_query_parameter<D: UrlFunctions>(
    deps: &D,
    url: &GURL,
    name: &str,
    value: &str,
) -> GURL {
    let mut query = url.get_query();
    if !query.is_empty() {
        query.push(b'&');
    }
    query.extend_from_slice(escape_query_param_value(name.as_bytes(), true).as_bytes());
    query.push(b'=');
    query.extend_from_slice(escape_query_param_value(value.as_bytes(), true).as_bytes());
    let mut replacements = new_replacements();
    replacements.set_query_str(&query);
    url.replace_components(deps, &replacements)
}

/// `AppendOrReplaceQueryParameter`: sets the first `name` in the query of `url`
/// to `value`, or appends it if there is none. With `None` the parameter is
/// removed: the first one is dropped and the others are kept.
pub fn append_or_replace_query_parameter<D: UrlFunctions>(
    deps: &D,
    url: &GURL,
    name: &str,
    value: Option<&str>,
) -> GURL {
    let mut replaced = false;
    let param_name = escape_query_param_value(name.as_bytes(), true);
    let should_keep_param = value.is_some();
    let param_value = value.map_or_else(String::new, |v| {
        escape_query_param_value(v.as_bytes(), true)
    });
    let input = url.query();
    let mut cursor = Component::new(0, i32::try_from(input.len()).unwrap_or(i32::MAX));
    let mut output: Vec<u8> = Vec::new();
    while let Some((key_range, value_range)) = extract_query_key_value(input, &mut cursor) {
        let key = component_bytes(input, key_range.begin, key_range.end());
        let mut key_value_pair = Vec::new();
        // Only the first pair is replaced.
        if !replaced && key == param_name.as_bytes() {
            replaced = true;
            if !should_keep_param {
                continue;
            }
            key_value_pair.extend_from_slice(param_name.as_bytes());
            key_value_pair.push(b'=');
            key_value_pair.extend_from_slice(param_value.as_bytes());
        } else {
            key_value_pair.extend_from_slice(component_bytes(
                input,
                key_range.begin,
                value_range.end(),
            ));
        }
        if !output.is_empty() {
            output.push(b'&');
        }
        output.extend_from_slice(&key_value_pair);
    }
    if !replaced && should_keep_param {
        if !output.is_empty() {
            output.push(b'&');
        }
        output.extend_from_slice(param_name.as_bytes());
        output.push(b'=');
        output.extend_from_slice(param_value.as_bytes());
    }
    let mut replacements = new_replacements();
    replacements.set_query_str(&output);
    url.replace_components(deps, &replacements)
}

/// `QueryIterator`: each key and value of the query of a URL, in turn.
#[derive(Debug)]
pub struct QueryIterator<'u> {
    url: &'u GURL,
    at_end: bool,
    query: Component,
    key: Component,
    value: Component,
    unescaped_value: Vec<u8>,
}

impl<'u> QueryIterator<'u> {
    /// Starts at the first pair of the query. The iterator is at the end if
    /// `url` is not valid, or if it has no pairs.
    pub fn new(url: &'u GURL) -> Self {
        let mut iterator = Self {
            url,
            at_end: !url.is_valid(),
            query: Component::default(),
            key: Component::default(),
            value: Component::default(),
            unescaped_value: Vec::new(),
        };
        if !iterator.at_end {
            iterator.query = url.parsed_for_possibly_invalid_spec().query;
            iterator.advance();
        }
        iterator
    }

    /// `GetKey`: the key of the current pair, or empty if it has none.
    pub fn get_key(&self) -> &'u [u8] {
        debug_assert!(!self.at_end);
        if self.key.is_nonempty() {
            component_bytes(self.url.spec(), self.key.begin, self.key.end())
        } else {
            &[]
        }
    }

    /// `GetValue`: the value of the current pair, as it is in the URL.
    pub fn get_value(&self) -> &'u [u8] {
        debug_assert!(!self.at_end);
        if self.value.is_nonempty() {
            component_bytes(self.url.spec(), self.value.begin, self.value.end())
        } else {
            &[]
        }
    }

    /// `GetUnescapedValue`: the value with the escapes of the query undone.
    pub fn get_unescaped_value(&mut self) -> &[u8] {
        debug_assert!(!self.at_end);
        if self.value.is_nonempty() && self.unescaped_value.is_empty() {
            let rules = unescape_rule::SPACES
                | unescape_rule::PATH_SEPARATORS
                | unescape_rule::URL_SPECIAL_CHARS_EXCEPT_PATH_SEPARATORS
                | unescape_rule::REPLACE_PLUS_WITH_SPACE;
            self.unescaped_value = unescape_url_component(self.get_value(), rules);
        }
        &self.unescaped_value
    }

    /// `IsAtEnd`.
    pub fn is_at_end(&self) -> bool {
        self.at_end
    }

    /// `Advance`: moves to the next pair.
    pub fn advance(&mut self) {
        debug_assert!(!self.at_end);
        self.key = Component::default();
        self.value = Component::default();
        self.unescaped_value.clear();
        match extract_query_key_value(self.url.spec(), &mut self.query) {
            Some((key, value)) => {
                self.key = key;
                self.value = value;
                self.at_end = false;
            }
            None => self.at_end = true,
        }
    }
}

/// `GetValueForKeyInQuery`: the unescaped value of the first pair with
/// `search_key`, or `None` if there is no such pair.
pub fn get_value_for_key_in_query(url: &GURL, search_key: &str) -> Option<Vec<u8>> {
    let mut iterator = QueryIterator::new(url);
    while !iterator.is_at_end() {
        if iterator.get_key() == search_key.as_bytes() {
            return Some(iterator.get_unescaped_value().to_vec());
        }
        iterator.advance();
    }
    None
}

/// `ParseHostAndPort`: splits `input`, such as `example.com:8080` or
/// `[::1]:80`, into the host and the port. The port is -1 if there is none.
/// `None` if the input has a username or password, no host, an invalid port
/// or a bad IPv6 literal.
pub fn parse_host_and_port(input: &str) -> Option<(String, i32)> {
    let input_bytes = input.as_bytes();
    if input_bytes.is_empty() {
        return None;
    }
    let auth_component = Component::new(0, i32::try_from(input_bytes.len()).ok()?);
    let [username_component, password_component, mut hostname_component, port_component] =
        parse_authority(input_bytes, &auth_component, ParserMode::SpecialUrl);
    // There shouldn't be a username or password.
    if username_component.is_valid() || password_component.is_valid() {
        return None;
    }
    if hostname_component.is_empty() {
        // Failed parsing.
        return None;
    }
    let mut parsed_port_number = -1;
    if port_component.is_nonempty() {
        parsed_port_number = parse_port(input_bytes, &port_component);
        // A failed parse is negative.
        if parsed_port_number < 0 {
            return None;
        }
    }
    // Reject inputs like "foo:".
    if port_component.len == 0 {
        return None;
    }
    // If the host starts with a bracket, it is an IPv6 literal, and the
    // brackets are stripped.
    if hostname_component.len > 0
        && input_bytes.get(usize::try_from(hostname_component.begin).ok()?) == Some(&b'[')
    {
        let last = input_bytes.get(usize::try_from(hostname_component.end() - 1).ok()?);
        let literal = component_bytes(
            input_bytes,
            hostname_component.begin,
            hostname_component.end(),
        );
        let mut tmp_ipv6_addr = [0u8; 16];
        if last == Some(&b']') && ipv6_address_to_number(literal, &mut tmp_ipv6_addr) {
            hostname_component.begin += 1;
            hostname_component.len -= 2;
        } else {
            return None;
        }
    }
    let host = input
        .get(
            usize::try_from(hostname_component.begin).ok()?
                ..usize::try_from(hostname_component.end()).ok()?,
        )?
        .to_string();
    Some((host, parsed_port_number))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry_controlled_domain::RuleList;
    use url_parse_s1::Url;
    use url_s3::scheme_host_port::SchemeHostPort;

    /// An IDNA mapping that accepts nothing. The test hosts are ASCII.
    struct NoIdna;

    impl Idna for NoIdna {
        fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    fn deps() -> Url<'static> {
        Url::default()
    }

    fn gurl(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    fn spec(url: &GURL) -> String {
        String::from_utf8_lossy(url.spec()).into_owned()
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// The public suffix rules that the tests below need, from the list.
    fn graph() -> RuleList {
        RuleList::new(&["com", "uk", "co.uk", "test"], &["appspot.com"])
    }

    #[test]
    fn append_query_parameter_cases() {
        let _serial = crate::test_serial();
        let deps = deps();
        assert_eq!(
            "http://example.com/path?name=value",
            spec(&append_query_parameter(
                &deps,
                &gurl("http://example.com/path"),
                "name",
                "value"
            ))
        );
        assert_eq!(
            "http://example.com/path?existing=one&name=value",
            spec(&append_query_parameter(
                &deps,
                &gurl("http://example.com/path?existing=one"),
                "name",
                "value"
            ))
        );
        assert_eq!(
            "http://example.com/path?existing=one&na+me=v.alue%3D",
            spec(&append_query_parameter(
                &deps,
                &gurl("http://example.com/path?existing=one"),
                "na me",
                "v.alue="
            ))
        );
    }

    #[test]
    fn append_or_replace_query_parameter_cases() {
        let _serial = crate::test_serial();
        let deps = deps();
        let set = |url: &str, name: &str, value: &str| {
            spec(&append_or_replace_query_parameter(
                &deps,
                &gurl(url),
                name,
                Some(value),
            ))
        };
        assert_eq!(
            "http://example.com/path?name=value",
            set("http://example.com/path", "name", "value")
        );
        assert_eq!(
            "http://example.com/path?existing=one&name=value",
            set("http://example.com/path?existing=one", "name", "value")
        );
        assert_eq!(
            "http://example.com/path?existing=one&na+me=v.alue%3D",
            set("http://example.com/path?existing=one", "na me", "v.alue=")
        );
        assert_eq!(
            "http://example.com/path?existing=one&name=new",
            set(
                "http://example.com/path?existing=one&name=old",
                "name",
                "new"
            )
        );
        assert_eq!(
            "http://example.com/path?na+me=n.ew%3D&existing=one",
            set(
                "http://example.com/path?na+me=old&existing=one",
                "na me",
                "n.ew="
            )
        );
        assert_eq!(
            "http://example.com/path?name=new&existing=one&name=old",
            set(
                "http://example.com/path?name=old&existing=one&name=old",
                "name",
                "new"
            )
        );
        assert_eq!(
            "http://example.com/path?bar&name=new&left=&=right&=&&name=again",
            set(
                "http://example.com/path?bar&name=old&left=&=right&=&&name=again",
                "name",
                "new"
            )
        );
        let remove = |url: &str, name: &str| {
            spec(&append_or_replace_query_parameter(
                &deps,
                &gurl(url),
                name,
                None,
            ))
        };
        assert_eq!(
            "http://example.com/path?abc=xyz",
            remove("http://example.com/path?name=value&abc=xyz", "name")
        );
        assert_eq!(
            "http://example.com/path?",
            remove("http://example.com/path?existing=one", "existing")
        );
        assert_eq!(
            "http://example.com/path?c=d&e=f",
            remove("http://example.com/path?a=b&c=d&e=f", "a")
        );
        assert_eq!(
            "http://example.com/path?existing=one&hello=world",
            remove(
                "http://example.com/path?existing=one&replace=sure&hello=world",
                "replace"
            )
        );
        assert_eq!(
            "http://example.com/path?existing=one",
            remove(
                "http://example.com/path?existing=one&replace=sure",
                "replace"
            )
        );
        assert_eq!(
            "http://example.com/path?existing=one&hello=world",
            remove(
                "http://example.com/path?existing=one&na+me=v.alue%3D&hello=world",
                "na me"
            )
        );
        assert_eq!(
            "http://example.com/path?existing=one&name=old",
            remove("http://example.com/path?existing=one&name=old", "old")
        );
        assert_eq!(
            "http://example.com/path?existing=one&name=old",
            remove(
                "http://example.com/path?name=something&existing=one&name=old",
                "name"
            )
        );
        assert_eq!(
            "http://example.com/path?bar&left=&=right&=&&name=again",
            remove(
                "http://example.com/path?bar&name=old&left=&=right&=&&name=again",
                "name"
            )
        );
    }

    #[test]
    fn append_or_replace_ref_cases() {
        let _serial = crate::test_serial();
        let deps = deps();
        let set_ref =
            |url: &str, reference: &str| spec(&append_or_replace_ref(&deps, &gurl(url), reference));
        assert_eq!(
            "http://example.com/path#ref",
            set_ref("http://example.com/path", "ref")
        );
        assert_eq!(
            "http://example.com/path#ref",
            set_ref("http://example.com/path#old_ref", "ref")
        );
        assert_eq!(
            "http://example.com/path?query=value#ref",
            set_ref("http://example.com/path?query=value#ref", "ref")
        );
        assert_eq!(
            "http://example.com/special-chars?query=value#ref%20chars%%22;'",
            set_ref(
                "http://example.com/special-chars?query=value",
                "ref chars%\";'"
            )
        );
        assert_eq!(
            "http://example.com/special%20chars%%22;'?query=value#ref",
            set_ref("http://example.com/special chars%\";'?query=value", "ref")
        );
    }

    #[test]
    fn get_value_for_key_in_query_cases() {
        let _serial = crate::test_serial();
        let url =
            gurl("http://example.com/path?name=value&boolParam&url=http://test.com/q?n1%3Dv1%26n2");
        assert_eq!(None, get_value_for_key_in_query(&url, "non-exist"));
        assert_eq!(
            Some(b"value".to_vec()),
            get_value_for_key_in_query(&url, "name")
        );
        assert_eq!(
            Some(Vec::new()),
            get_value_for_key_in_query(&url, "boolParam")
        );
        assert_eq!(
            Some(b"http://test.com/q?n1=v1&n2".to_vec()),
            get_value_for_key_in_query(&url, "url")
        );
    }

    #[test]
    fn get_value_for_key_in_query_invalid_url() {
        let _serial = crate::test_serial();
        let url = gurl("http://%01/?test");
        assert_eq!(None, get_value_for_key_in_query(&url, "test"));
    }

    #[test]
    fn get_value_for_key_in_query_without_output() {
        let _serial = crate::test_serial();
        let url =
            gurl("http://example.com/path?name=value&boolParam&url=http://test.com/q?n1%3Dv1%26n2");
        assert!(get_value_for_key_in_query(&url, "name").is_some());
        assert!(get_value_for_key_in_query(&url, "boolParam").is_some());
        assert!(get_value_for_key_in_query(&url, "url").is_some());
        assert!(get_value_for_key_in_query(&url, "non-exist").is_none());
    }

    #[test]
    fn parse_query() {
        let _serial = crate::test_serial();
        let url = gurl(
            "http://example.com/path?name=value&boolParam&\
             url=http://test.com/q?n1%3Dv1%26n2&multikey=value1&multikey=value2&multikey",
        );
        let mut it = QueryIterator::new(&url);
        let mut seen = Vec::new();
        while !it.is_at_end() {
            let key = String::from_utf8_lossy(it.get_key()).into_owned();
            let value = String::from_utf8_lossy(it.get_value()).into_owned();
            let unescaped = String::from_utf8_lossy(it.get_unescaped_value()).into_owned();
            seen.push((key, value, unescaped));
            it.advance();
        }
        let row = |k: &str, v: &str, u: &str| (k.to_string(), v.to_string(), u.to_string());
        assert_eq!(
            vec![
                row("name", "value", "value"),
                row("boolParam", "", ""),
                row(
                    "url",
                    "http://test.com/q?n1%3Dv1%26n2",
                    "http://test.com/q?n1=v1&n2"
                ),
                row("multikey", "value1", "value1"),
                row("multikey", "value2", "value2"),
                row("multikey", "", ""),
            ],
            seen
        );
    }

    #[test]
    fn parse_query_invalid_url() {
        let _serial = crate::test_serial();
        let url = gurl("http://%01/?test");
        let it = QueryIterator::new(&url);
        assert!(it.is_at_end());
    }

    #[test]
    fn parse_host_and_port_cases() {
        let _serial = crate::test_serial();
        let cases: [(&str, bool, &str, i32); 19] = [
            ("foo:10", true, "foo", 10),
            ("foo", true, "foo", -1),
            (
                "[1080:0:0:0:8:800:200C:4171]:11",
                true,
                "1080:0:0:0:8:800:200C:4171",
                11,
            ),
            (
                "[1080:0:0:0:8:800:200C:4171]",
                true,
                "1080:0:0:0:8:800:200C:4171",
                -1,
            ),
            ("]", true, "]", -1),
            ("::1", true, ":", 1),
            ("foo:bar", false, "", -1),
            ("foo:", false, "", -1),
            (":", false, "", -1),
            (":80", false, "", -1),
            ("", false, "", -1),
            ("porttoolong:300000", false, "", -1),
            ("usrname@host", false, "", -1),
            ("usrname:password@host", false, "", -1),
            (":password@host", false, "", -1),
            (":password@host:80", false, "", -1),
            ("@host", false, "", -1),
            ("[", false, "", -1),
            ("[]", false, "", -1),
        ];
        for (input, success, expected_host, expected_port) in cases {
            let parsed = parse_host_and_port(input);
            if success {
                assert_eq!(
                    Some((expected_host.to_string(), expected_port)),
                    parsed,
                    "input {input:?}"
                );
            } else {
                assert_eq!(None, parsed, "input {input:?}");
            }
        }
    }

    #[test]
    fn get_host_and_port_cases() {
        let _serial = crate::test_serial();
        let deps = deps();
        assert_eq!(
            "www.foo.com:80",
            get_host_and_port(&deps, &gurl("http://www.foo.com/x"))
        );
        assert_eq!(
            "www.foo.com:21",
            get_host_and_port(&deps, &gurl("http://www.foo.com:21/x"))
        );
        assert_eq!(
            "[1::2]:80",
            get_host_and_port(&deps, &gurl("http://[1::2]/x"))
        );
        assert_eq!(
            "[::a]:33",
            get_host_and_port(&deps, &gurl("http://[::a]:33/x"))
        );
    }

    #[test]
    fn get_host_and_optional_port_cases() {
        let _serial = crate::test_serial();
        let deps = deps();
        let cases = [
            ("http://www.foo.com/x", "www.foo.com"),
            ("http://www.foo.com:21/x", "www.foo.com:21"),
            ("http://www.foo.com:443/x", "www.foo.com:443"),
            ("https://www.foo.com/x", "www.foo.com"),
            ("https://www.foo.com:80/x", "www.foo.com:80"),
            ("http://[1::2]/x", "[1::2]"),
            ("http://[::a]:33/x", "[::a]:33"),
        ];
        for (url, expected) in cases {
            let url = gurl(url);
            assert_eq!(expected, get_host_and_optional_port(&url));
            let tuple = SchemeHostPort::from_gurl(&deps, &url);
            assert_eq!(expected, get_host_and_optional_port_for_tuple(&tuple));
        }
    }

    #[test]
    fn get_host_or_spec_from_url_cases() {
        let _serial = crate::test_serial();
        assert_eq!(
            "example.com",
            get_host_or_spec_from_url(&gurl("http://example.com/test"))
        );
        assert_eq!(
            "example.com",
            get_host_or_spec_from_url(&gurl("http://example.com./test"))
        );
        assert_eq!(
            "file:///tmp/test.html",
            get_host_or_spec_from_url(&gurl("file:///tmp/test.html"))
        );
    }

    #[test]
    fn get_superdomain_cases() {
        let _serial = crate::test_serial();
        let cases = [
            ("foo.bar.example", "bar.example"),
            ("bar.example", "example"),
            ("example", ""),
            ("google.com", "com"),
            ("google.co.uk", "co.uk"),
            ("", ""),
            ("has.trailing.dot.", "trailing.dot."),
            ("dot.", ""),
            (".has.leading.dot", "has.leading.dot"),
            (".", ""),
            ("..", "."),
            ("127.0.0.1", "0.0.1"),
        ];
        for (domain, expected) in cases {
            assert_eq!(expected, get_superdomain(domain), "domain {domain:?}");
        }
    }

    #[test]
    fn is_subdomain_of_cases() {
        let _serial = crate::test_serial();
        let cases = [
            ("bar.foo.com", "foo.com", true),
            ("barfoo.com", "foo.com", false),
            ("bar.foo.com", "com", true),
            ("bar.foo.com", "other.com", false),
            ("bar.foo.com", "bar.foo.com", true),
            ("bar.foo.com", "baz.foo.com", false),
            ("bar.foo.com", "baz.bar.foo.com", false),
            ("bar.foo.com", "ar.foo.com", false),
            ("foo.com", "foo.com.", false),
            ("bar.foo.com", "foo.com.", false),
            ("", "", true),
            ("a", "", false),
            ("", "a", false),
            ("127.0.0.1", "0.0.1", true),
        ];
        for (subdomain, superdomain, expected) in cases {
            assert_eq!(expected, is_subdomain_of(subdomain, superdomain));
        }
    }

    #[test]
    fn compliant_host_cases() {
        let _serial = crate::test_serial();
        let long_253 = "abcdefghi.".repeat(25) + "abc";
        let label_63 = "z23456789a123456789a123456789a123456789a123456789a123456789a123";
        let label_64 = "123456789a123456789a123456789a123456789a123456789a123456789a1234";
        let label_63_dot = format!("{label_63}.");
        let label_64_dot = format!("{label_64}.");
        let long_253_dot = long_253.clone() + ".";
        let long_254 = "123456789.".repeat(25) + "1234";
        let long_254_dot = long_254.clone() + ".";
        let cases: Vec<(&str, bool)> = vec![
            ("", false),
            ("a", true),
            ("-", false),
            ("_", false),
            (".", false),
            ("9", true),
            ("9a", true),
            ("9_", true),
            ("a.", true),
            (".a", false),
            ("a.a", true),
            ("9.a", true),
            ("a.9", true),
            ("_9a", false),
            ("-9a", false),
            ("a.a9", true),
            ("_.9a", true),
            ("a.-a9", false),
            ("a+9a", false),
            ("-a.a9", true),
            ("a_.a9", true),
            ("1-.a-b", true),
            ("1_.a-b", true),
            ("1-2.a_b", true),
            ("a.b.c.d.e", true),
            ("1.2.3.4.5", true),
            ("1.2.3..4.5", false),
            ("1.2.3.4.5.", true),
            ("1.2.3.4.5..", false),
            ("%20%20noodles.blorg", false),
            ("noo dles.blorg ", false),
            ("noo dles.blorg. ", false),
            ("^noodles.blorg", false),
            ("noodles^.blorg", false),
            ("noo&dles.blorg", false),
            ("noodles.blorg`", false),
            ("www.noodles.blorg", true),
            ("1www.noodles.blorg", true),
            ("www.2noodles.blorg", true),
            ("www.n--oodles.blorg", true),
            ("www.noodl_es.blorg", true),
            ("www.no-_odles.blorg", true),
            ("www_.noodles.blorg", true),
            ("www.noodles.blorg.", true),
            ("_privet._tcp.local", true),
            (label_63, true),
            (&label_63_dot, true),
            (label_64, false),
            (&label_64_dot, false),
            (&long_253, true),
            (&long_253_dot, true),
            (&long_254, false),
            (&long_254_dot, false),
        ];
        for (host, expected) in cases {
            assert_eq!(
                expected,
                is_canonicalized_host_compliant(host),
                "host {host:?}"
            );
        }
    }

    #[test]
    fn non_unique_names() {
        let _serial = crate::test_serial();
        let idna = NoIdna;
        let graph = graph();
        let cases: Vec<(bool, &str)> = vec![
            (true, "com"),
            (true, "com."),
            (true, ".com"),
            (true, "co.uk"),
            (true, "co.uk."),
            (true, ".co.uk"),
            (false, "notarealtld"),
            (false, ".notarealtld"),
            (false, "notarealtld."),
            (true, "google.com"),
            (true, "google.co.uk"),
            (true, "appspot.com"),
            (true, "test.appspot.com"),
            (true, "8.8.8.8"),
            (true, "99.64.0.0"),
            (true, "212.15.0.0"),
            (true, "212.15"),
            (true, "212.15.0"),
            (true, "3557752832"),
            (false, "192.168.0.0"),
            (false, "192.168.0.6"),
            (false, "10.0.0.5"),
            (false, "10.0"),
            (false, "10.0.0"),
            (false, "3232235526"),
            (true, "FFC0:ba98:7654:3210:FEDC:BA98:7654:3210"),
            (true, "2000:ba98:7654:2301:EFCD:BA98:7654:3210"),
            (false, "::192.9.5.5"),
            (false, "FEED::BEEF"),
            (false, "FEC0:ba98:7654:3210:FEDC:BA98:7654:3210"),
            (false, "intranet"),
            (false, "intranet."),
            (false, "intranet.example"),
            (false, "host.intranet.example"),
            (false, "intranet.corp"),
            (false, "intranet.internal"),
            (true, "junk)(\u{00a3})$*!@~#"),
            (true, "w$w.example.com"),
            (true, "nocolonsallowed:example"),
            (true, "[::4.5.6.9]"),
        ];
        for (is_unique, hostname) in cases {
            assert_eq!(
                is_unique,
                !is_hostname_non_unique(&idna, &graph, hostname),
                "hostname {hostname:?}"
            );
        }
    }

    #[test]
    fn is_localhost_cases() {
        let _serial = crate::test_serial();
        for host in [
            "localhost",
            "localHosT",
            "localhost.",
            "localHost.",
            "127.0.0.1",
            "127.0.1.0",
            "127.1.0.0",
            "127.0.0.255",
            "127.0.255.0",
            "127.255.0.0",
            "::1",
            "0:0:0:0:0:0:0:1",
            "foo.localhost",
            "foo.localhost.",
            "foo.localhoST",
            "foo.localhoST.",
        ] {
            assert!(host_string_is_localhost(host), "host {host:?}");
        }
        for host in [
            "localhost.localdomain",
            "localhost.localDOMain",
            "localhost.localdomain.",
            "localhost6",
            "localhost6.",
            "localhost6.localdomain6",
            "localhost6.localdomain6.",
            "localhostx",
            "localhost.x",
            "foo.localdomain",
            "foo.localdomain.x",
            "localhost6x",
            "localhost.localdomain6",
            "localhost6.localdomain",
            "127.0.0.1.1",
            ".127.0.0.255",
            "::2",
            "::1:1",
            "0:0:0:0:1:0:0:1",
            "0:0:0:0:0:0:0:0:1",
            "foo.localhost.com",
            "foo.localhoste",
            "foo.localhos",
            "[::1]",
        ] {
            assert!(!host_string_is_localhost(host), "host {host:?}");
        }
        assert!(is_localhost(&gurl("http://[::1]/")));
    }

    #[test]
    fn simplify_url_for_request_cases() {
        let _serial = crate::test_serial();
        let deps = deps();
        let cases = [
            (
                "http://www.google.com:78/foobar?query=1#hash",
                "http://www.google.com:78/foobar?query=1",
            ),
            (
                "http://192.168.0.1?query=1#hash#10#11#13#14",
                "http://192.168.0.1?query=1",
            ),
            ("http://user:pass@google.com", "http://google.com/"),
            (
                "http://user:pass@google.com:80/sup?yo#X#X",
                "http://google.com/sup?yo",
            ),
            (
                "https://user:pass@google.com:80/sup?yo#X#X",
                "https://google.com:80/sup?yo",
            ),
            (
                "ftp://user:pass@google.com:80/sup?yo#X#X",
                "ftp://google.com:80/sup?yo",
            ),
            (
                "foobar://user:pass@google.com:80/sup?yo#X#X",
                "foobar://google.com:80/sup?yo",
            ),
        ];
        for (input, expected) in cases {
            let simplified = simplify_url_for_request(&deps, &gurl(input));
            assert_eq!(spec(&gurl(expected)), spec(&simplified), "input {input:?}");
        }
    }

    #[test]
    fn remove_credentials_from_url_cases() {
        let _serial = crate::test_serial();
        let deps = deps();
        let cases = [
            (
                "http://a.test:78/foobar?query=1#hash",
                "http://a.test:78/foobar?query=1#hash",
            ),
            ("http://user:pass@a.test", "http://a.test/"),
            (
                "https://user:pass@a.test:80/sup?yo#hash",
                "https://a.test:80/sup?yo#hash",
            ),
            ("ftp://user:pass@a.test:80/sup?yo", "ftp://a.test:80/sup?yo"),
            (
                "foobar://user:pass@a.test:80/sup?yo",
                "foobar://a.test:80/sup?yo",
            ),
        ];
        for (input, expected) in cases {
            let stripped = remove_credentials_from_url(&deps, &gurl(input));
            assert_eq!(spec(&gurl(expected)), spec(&stripped), "input {input:?}");
        }
    }

    #[test]
    fn change_web_socket_scheme_cases() {
        let _serial = crate::test_serial();
        let deps = deps();
        assert_eq!(
            spec(&gurl("http://google.com:78/path?query=1")),
            spec(&change_web_socket_scheme_to_http_scheme(
                &deps,
                &gurl("ws://google.com:78/path?query=1")
            ))
        );
        assert_eq!(
            spec(&gurl("https://google.com:441/path?q=1")),
            spec(&change_web_socket_scheme_to_http_scheme(
                &deps,
                &gurl("wss://google.com:441/path?q=1")
            ))
        );
    }

    #[test]
    fn scheme_has_network_host() {
        let _serial = crate::test_serial();
        let _registry = url_4::scheme_registry::ScopedSchemeRegistryForTests::new();
        let add = |scheme: &str, scheme_type: SchemeType| {
            url_4::scheme_registry::add_standard_scheme(scheme, scheme_type)
                .expect("the scheme is added")
        };
        add("foo", SchemeType::WithHostPortAndUserInformation);
        add("bar", SchemeType::WithHostAndPort);
        add("baz", SchemeType::WithHost);
        add("qux", SchemeType::WithoutAuthority);
        for scheme in ["http", "https", "ws", "wss", "ftp", "file", "foo", "bar"] {
            assert!(
                is_standard_scheme_with_network_host(scheme),
                "scheme {scheme:?}"
            );
        }
        for scheme in ["filesystem", "baz", "qux", "not-registered"] {
            assert!(
                !is_standard_scheme_with_network_host(scheme),
                "scheme {scheme:?}"
            );
        }
    }

    #[test]
    fn origin_relation_cases() {
        let _serial = crate::test_serial();
        let deps = deps();
        let graph = graph();
        let example = Origin::create(&deps, &gurl("https://example.test"));
        let relation = |other: &Origin| get_origin_relation(&deps, &graph, &example, other);
        assert_eq!(OriginRelation::SameOrigin, relation(&example));
        assert_eq!(
            OriginRelation::SameSite,
            relation(&Origin::create(&deps, &gurl("https://other.example.test")))
        );
        assert_eq!(
            OriginRelation::CrossSite,
            relation(&Origin::create(&deps, &gurl("https://cross-site.test")))
        );
        // Same-site rules about schemes are followed.
        assert_eq!(
            OriginRelation::CrossSite,
            relation(&Origin::create(&deps, &gurl("http://example.test")))
        );
        // Same-site rules about opaque origins are followed.
        assert_eq!(
            OriginRelation::CrossSite,
            relation(&Origin::create(&deps, &gurl("data:,")))
        );
        // Cross-port origins are same-site.
        let other_port = Origin::create_from_normalized_tuple(
            example.scheme().to_vec(),
            example.host().to_vec(),
            example.port() + 1,
        );
        assert_eq!(OriginRelation::SameSite, relation(&other_port));
    }

    #[test]
    fn get_identity_from_url_cases() {
        let _serial = crate::test_serial();
        let cases = [
            (
                "http://username:password@google.com",
                "username",
                "password",
            ),
            (
                "http://username:p@ssword@google.com",
                "username",
                "p@ssword",
            ),
            (
                "http://username:p%3fa%26s%2fs%23@google.com",
                "username",
                "p?a&s/s#",
            ),
            (
                "http://use rname:password%25@google.com",
                "use rname",
                "password%",
            ),
            (
                "http://username%2F:password%5C@google.com",
                "username/",
                "password\\",
            ),
            (
                "http://use%00rname%20:pass%01word%25@google.com",
                "use%00rname%20",
                "pass%01word%25",
            ),
            (
                "http://use%0Arname:pass%0Dword@google.com",
                "use%0Arname",
                "pass%0Dword",
            ),
            (
                "http://use+rname:password@google.com",
                "use+rname",
                "password",
            ),
            (
                "http://username:p&ssword@google.com",
                "username",
                "p&ssword",
            ),
            (
                "http://%F0%9F%94%92:%E2%80%82@google.com",
                "\u{1F512}",
                "\u{2002}",
            ),
            (
                "http://%81:%E2%80%82%E2%80@google.com",
                "%81",
                "%E2%80%82%E2%80",
            ),
        ];
        for (input, expected_username, expected_password) in cases {
            let (username, password) = get_identity_from_url(&gurl(input));
            assert_eq!(utf16(expected_username), username, "input {input:?}");
            assert_eq!(utf16(expected_password), password, "input {input:?}");
        }
    }

    #[test]
    fn get_identity_from_url_utf8() {
        let _serial = crate::test_serial();
        let deps = deps();
        let text: Vec<u16> = "http://foo:\u{4f60}\u{597d}@blah.com"
            .encode_utf16()
            .collect();
        let url = GURL::from_utf16(&deps, &text);
        assert_eq!(b"foo".as_slice(), url.get_username().as_slice());
        assert_eq!(
            b"%E4%BD%A0%E5%A5%BD".as_slice(),
            url.get_password().as_slice()
        );
        let (username, password) = get_identity_from_url(&url);
        assert_eq!(utf16("foo"), username);
        assert_eq!(utf16("\u{4f60}\u{597d}"), password);
    }

    #[test]
    fn google_host_cases() {
        let _serial = crate::test_serial();
        let cases = [
            ("http://.google.com", true),
            ("http://.youtube.com", true),
            ("http://.gmail.com", true),
            ("http://.doubleclick.net", true),
            ("http://.gstatic.com", true),
            ("http://.googlevideo.com", true),
            ("http://.googleusercontent.com", true),
            ("http://.googlesyndication.com", true),
            ("http://.google-analytics.com", true),
            ("http://.googleadservices.com", true),
            ("http://.googleapis.com", true),
            ("http://a.google.com", true),
            ("http://b.youtube.com", true),
            ("http://c.gmail.com", true),
            ("http://google.com", false),
            ("http://youtube.com", false),
            ("http://gmail.com", false),
            ("http://google.coma", false),
            ("http://agoogle.com", false),
            ("http://oogle.com", false),
            ("http://google.co", false),
            ("http://oggole.com", false),
        ];
        for (input, expected) in cases {
            assert_eq!(expected, has_google_host(&gurl(input)), "input {input:?}");
        }
    }

    #[test]
    fn is_local_hostname_cases() {
        let _serial = crate::test_serial();
        for host in [
            "localhost",
            "localhost.",
            "LOCALhost",
            "LOCALhost.",
            "abc.localhost",
            "abc.localhost.",
            "abc.LOCALhost",
            "abc.LOCALhost.",
            "abc.def.localhost",
        ] {
            assert!(is_local_hostname(host), "host {host:?}");
        }
        for host in [
            "localhost.actuallynot",
            "notlocalhost",
            "notlocalhost.",
            "still.notlocalhost",
            "localhostjustkidding",
        ] {
            assert!(!is_local_hostname(host), "host {host:?}");
        }
    }

    #[test]
    fn google_host_with_alpn_h3_cases() {
        let _serial = crate::test_serial();
        let cases = [
            ("google.com", true),
            ("www.google.com", true),
            ("google.CoM", true),
            ("www.Google.cOm", true),
            ("www.google.cat", false),
            ("www.google.co.in", false),
            ("www.google.co.jp", false),
        ];
        for (host, expected) in cases {
            assert_eq!(expected, is_google_host_with_alpn_h3(host), "host {host:?}");
        }
    }
}
