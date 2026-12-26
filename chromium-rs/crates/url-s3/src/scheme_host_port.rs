// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A (scheme, host, port) tuple: `url/scheme_host_port.cc` and
//! `url/scheme_host_port.h`.
//!
//! The IDNA step is behind [`third_party_api::icu::Idna`]. Constructors that
//! check the host take it. A constructor from a URL does not need it, because
//! the URL is already canonical.

use std::fmt;

use third_party_api::icu::Idna;
use url_4::component::Component;
use url_4::scheme_registry::SchemeType;
use url_s1::parsed::Parsed;
use url_s1::parsed::PORT_UNSPECIFIED;
use url_s1::url_canon::CanonHostInfo;
use url_s1::url_canon::CanonMode;
use url_s1::url_canon::CanonOutput;
use url_s1::url_canon::Family;
use url_s1::url_canon_etc::canonicalize_scheme;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

use crate::url_canon_host::canonicalize_file_host_verbose;
use crate::url_canon_host::canonicalize_non_special_host_verbose;
use crate::url_canon_host::canonicalize_special_host_verbose;
use crate::url_canon_stdurl::default_port_for_scheme;

/// `SchemeHostPort::ConstructPolicy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConstructPolicy {
    /// Check that the host is canonical, and reject it if not.
    CheckCanonicalization,
    /// The host is canonical already, so do not check it.
    AlreadyCanonicalized,
}

/// A (scheme, host, port) tuple taken from a URL.
///
/// It is not an origin. Use [`crate::origin::Origin`] for security decisions.
/// An invalid tuple has an empty scheme and serializes to the empty string.
///
/// The scheme and the host are bytes, as they are in C++. A host is in URL
/// form: IDN names are A-labels and IPv6 addresses are in brackets.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SchemeHostPort {
    // `port` is first, so that it controls the sort order.
    port: u16,
    scheme: Vec<u8>,
    host: Vec<u8>,
}

/// An IDNA implementation for constructions that never reach it. Only
/// [`ConstructPolicy::CheckCanonicalization`] calls IDNA, and this is only
/// given to the constructions that do not check.
struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

impl SchemeHostPort {
    /// `SchemeHostPort(string_view scheme, string_view host, uint16_t port)`:
    /// checks the host, and copies the data. The host must be an A-label.
    pub fn new(idna: &dyn Idna, scheme: &[u8], host: &[u8], port: u16) -> Self {
        Self::new_with_policy(
            idna,
            scheme.to_vec(),
            host.to_vec(),
            port,
            ConstructPolicy::CheckCanonicalization,
        )
    }

    /// `SchemeHostPort(std::string scheme, std::string host, uint16_t port,
    /// ConstructPolicy policy)`. With `AlreadyCanonicalized`, the host is not
    /// checked, so this should not be used for untrusted input.
    pub fn new_with_policy(
        idna: &dyn Idna,
        scheme: Vec<u8>,
        host: Vec<u8>,
        port: u16,
        policy: ConstructPolicy,
    ) -> Self {
        let (host, port) = if Self::should_discard_host_and_port(&scheme) {
            (Vec::new(), 0)
        } else {
            (host, port)
        };
        if !is_valid_input(idna, &scheme, &host, port, policy) {
            return Self::default();
        }
        Self { port, scheme, host }
    }

    /// `SchemeHostPort(const GURL& url)`: the tuple of a URL. An invalid or
    /// non-standard URL gives an invalid tuple.
    pub fn from_gurl<D: UrlFunctions>(deps: &D, url: &GURL) -> Self {
        if !url.is_valid() {
            return Self::default();
        }

        let scheme = url.scheme();
        let mut host = url.host();

        // A valid GURL never has PORT_INVALID.
        let mut port = url.effective_int_port(deps);
        if port == PORT_UNSPECIFIED {
            port = 0;
        }

        if Self::should_discard_host_and_port(scheme) {
            host = &[];
            port = 0;
        }

        let Ok(port) = u16::try_from(port) else {
            return Self::default();
        };
        if !is_valid_input(
            &NoIdna,
            scheme,
            host,
            port,
            ConstructPolicy::AlreadyCanonicalized,
        ) {
            return Self::default();
        }
        Self {
            port,
            scheme: scheme.to_vec(),
            host: host.to_vec(),
        }
    }

    /// The host, in URL form.
    pub fn host(&self) -> &[u8] {
        &self.host
    }

    /// The scheme, which is canonical and lower case.
    pub fn scheme(&self) -> &[u8] {
        &self.scheme
    }

    /// The port. Zero for schemes without a port.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// `IsValid`: true unless the scheme is empty.
    pub fn is_valid(&self) -> bool {
        // The scheme is the only field that can be set on its own.
        !self.scheme.is_empty()
    }

    /// `Serialize`: the canonical form. An invalid tuple gives an empty string.
    pub fn serialize(&self) -> Vec<u8> {
        self.serialize_internal(&mut Parsed::default())
    }

    /// `GetURL`: the URL of the tuple, as `GURL(Serialize())` gives it, without
    /// parsing the text again.
    pub fn get_url<D: UrlFunctions>(&self, deps: &D) -> GURL {
        let mut parsed = Parsed::default();
        let mut serialized = self.serialize_internal(&mut parsed);
        if !self.is_valid() {
            return GURL::from_canonical(deps, &serialized, &parsed, false);
        }

        // An empty host is valid only for file and non-standard URLs, which
        // GURL parses on its own.
        if self.host.is_empty() {
            return GURL::from_bytes(deps, &serialized);
        }

        // A special URL with an empty path gets "/" appended by the parser. Do
        // the same here. A non-special URL does not get it.
        if url_s2::url_util::is_standard_scheme(&self.scheme) {
            let len = to_i32(serialized.len());
            parsed.path = Component::new(len, 1);
            serialized.push(b'/');
        }
        GURL::from_canonical(deps, &serialized, &parsed, true)
    }

    /// `EstimateMemoryUsage`: the bytes held by the scheme and the host.
    pub fn estimate_memory_usage(&self) -> usize {
        self.scheme.capacity() + self.host.capacity()
    }

    /// `ShouldDiscardHostAndPort`: whether the host and port are dropped for
    /// the scheme. This keeps Android WebView working, as it does not use them
    /// for non-special URLs.
    pub fn should_discard_host_and_port(scheme: &[u8]) -> bool {
        url_s2::url_util::is_android_web_view_hack_enabled_scheme(scheme)
    }

    /// `SerializeInternal`: the canonical form, and the components of it in
    /// `parsed`. An invalid tuple gives an empty string.
    pub fn serialize_internal(&self, parsed: &mut Parsed) -> Vec<u8> {
        let mut result = Vec::new();
        if !self.is_valid() {
            return result;
        }

        // Room for the usual scheme://host/ form.
        result.reserve(self.scheme.len() + self.host.len() + 4);

        if !self.scheme.is_empty() {
            parsed.scheme = Component::new(0, to_i32(self.scheme.len()));
            result.extend_from_slice(&self.scheme);
        }

        result.extend_from_slice(b"://");

        if !self.host.is_empty() {
            parsed.host = Component::new(to_i32(result.len()), to_i32(self.host.len()));
            result.extend_from_slice(&self.host);
        }

        // The port is left out when it is the default for the scheme. For a
        // scheme without a default port, 0 means no port.
        let default_port = default_port_for_scheme(&self.scheme);
        let omitted_port = if default_port == PORT_UNSPECIFIED {
            0
        } else {
            default_port
        };
        if i32::from(self.port) != omitted_port {
            result.push(b':');
            let port = self.port.to_string();
            parsed.port = Component::new(to_i32(result.len()), to_i32(port.len()));
            result.extend_from_slice(port.as_bytes());
        }
        result
    }
}

impl fmt::Display for SchemeHostPort {
    /// `operator<<`: writes the serialized form.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", String::from_utf8_lossy(&self.serialize()))
    }
}

/// `int` for a length.
fn to_i32(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

/// `IsCanonicalScheme`: whether the scheme is already canonical.
fn is_canonical_scheme(scheme: &[u8]) -> bool {
    let mut canon_scheme = CanonOutput::new();
    let mut out_scheme = Component::default();
    if !canonicalize_scheme(Some(scheme), &mut canon_scheme, &mut out_scheme) {
        return false;
    }
    out_scheme.as_view_on(canon_scheme.view()) == Some(scheme)
}

/// `IsCanonicalHost`: whether the host is already canonical in `mode`.
fn is_canonical_host(idna: &dyn Idna, host: &[u8], mode: CanonMode) -> bool {
    // The host is the whole input.
    let raw_host_component = Component::new(0, to_i32(host.len()));
    let mut canon_host = CanonOutput::new();
    let mut host_info = CanonHostInfo::default();
    match mode {
        CanonMode::FileUrl => canonicalize_file_host_verbose(
            idna,
            host,
            &raw_host_component,
            &mut canon_host,
            &mut host_info,
        ),
        CanonMode::SpecialUrl => canonicalize_special_host_verbose(
            idna,
            host,
            &raw_host_component,
            &mut canon_host,
            &mut host_info,
        ),
        CanonMode::NonSpecialUrl => canonicalize_non_special_host_verbose(
            idna,
            host,
            &raw_host_component,
            &mut canon_host,
            &mut host_info,
        ),
    }

    // An empty host, or a failure, leaves no canonical host.
    if !(host_info.out_host.is_nonempty() && host_info.family != Family::Broken) {
        canon_host.set_length(0);
    }
    host == canon_host.view()
}

/// `CheckHostCanonicalization`.
fn check_host_canonicalization(
    idna: &dyn Idna,
    host: &[u8],
    mode: CanonMode,
    policy: ConstructPolicy,
) -> bool {
    // A host that is already canonical is not checked again.
    policy != ConstructPolicy::CheckCanonicalization || is_canonical_host(idna, host, mode)
}

/// `IsValidInput`: whether the tuple may be made from these parts.
fn is_valid_input(
    idna: &dyn Idna,
    scheme: &[u8],
    host: &[u8],
    port: u16,
    policy: ConstructPolicy,
) -> bool {
    // The scheme must be valid and canonical. This is checked first, because
    // the registry's standard scheme lookup ignores case, and the others do not.
    if !is_canonical_scheme(scheme) {
        return false;
    }

    // about:blank and the other no-access schemes give an opaque origin.
    if url_s2::url_util::get_no_access_schemes()
        .iter()
        .any(|name| name.as_bytes() == scheme)
    {
        return false;
    }

    let mut scheme_type = SchemeType::WithHostPortAndUserInformation;
    let is_standard = match url_s2::url_util::get_standard_scheme_type(Some(scheme)) {
        Some(found) => {
            scheme_type = found;
            true
        }
        None => false,
    };
    if !is_standard {
        // Local non-standard schemes are allowed to be tuple origins, for
        // consistency with Blink.
        if url_s2::url_util::get_local_schemes()
            .iter()
            .any(|name| name.as_bytes() == scheme)
        {
            if host.is_empty() {
                // A non-special URL cannot have a port without a host.
                return port == 0;
            }
            return check_host_canonicalization(idna, host, CanonMode::NonSpecialUrl, policy);
        }

        // Other non-standard schemes are allowed only with the Android WebView
        // workaround.
        return url_s2::url_util::allow_non_standard_schemes_for_android_web_view();
    }

    let canon_mode = if scheme == b"file" {
        CanonMode::FileUrl
    } else {
        CanonMode::SpecialUrl
    };
    match scheme_type {
        SchemeType::WithHostAndPort | SchemeType::WithHostPortAndUserInformation => {
            // A URL with this scheme must have a host and a port. The port is
            // filled in from the default by GURL, so it may be 0 here.
            if host.is_empty() {
                return false;
            }
            check_host_canonicalization(idna, host, canon_mode, policy)
        }
        SchemeType::WithHost => {
            // A URL with this scheme never has a port.
            if port != 0 {
                return false;
            }
            // Only file URLs may have an empty host, as in "file:///etc/hosts".
            if host.is_empty() && scheme != b"file" {
                return false;
            }
            check_host_canonicalization(idna, host, canon_mode, policy)
        }
        SchemeType::WithoutAuthority => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_invalid() {
        let tuple = SchemeHostPort::default();
        assert!(!tuple.is_valid());
        assert_eq!(tuple.serialize(), b"");
        assert_eq!(tuple.port(), 0);
    }

    #[test]
    fn explicit_construction_and_serialization() {
        let tuple = SchemeHostPort::new(&NoIdna, b"https", b"example.com", 443);
        assert!(tuple.is_valid());
        assert_eq!(tuple.scheme(), b"https");
        assert_eq!(tuple.host(), b"example.com");
        assert_eq!(tuple.port(), 443);
        // The default port is left out.
        assert_eq!(tuple.serialize(), b"https://example.com");

        let tuple = SchemeHostPort::new(&NoIdna, b"https", b"example.com", 8443);
        assert_eq!(tuple.serialize(), b"https://example.com:8443");
    }

    #[test]
    fn invalid_construction() {
        // Uppercase schemes are not canonical.
        assert!(!SchemeHostPort::new(&NoIdna, b"HTTPS", b"example.com", 443).is_valid());
        // A special scheme needs a host.
        assert!(!SchemeHostPort::new(&NoIdna, b"https", b"", 443).is_valid());
        // A host with a forbidden character is not canonical.
        assert!(!SchemeHostPort::new(&NoIdna, b"https", b"exa mple.com", 443).is_valid());
        // about: is a no-access scheme, so it has no tuple.
        assert!(!SchemeHostPort::new(&NoIdna, b"about", b"", 0).is_valid());
    }

    #[test]
    fn host_for_ipv6_and_ports_are_kept() {
        let tuple = SchemeHostPort::new(&NoIdna, b"http", b"[::1]", 80);
        assert_eq!(tuple.serialize(), b"http://[::1]");
        let tuple = SchemeHostPort::new(&NoIdna, b"ws", b"[::1]", 0);
        assert_eq!(tuple.serialize(), b"ws://[::1]:0");
    }

    #[test]
    fn already_canonical_is_not_checked() {
        let tuple = SchemeHostPort::new_with_policy(
            &NoIdna,
            b"https".to_vec(),
            b"example.com".to_vec(),
            443,
            ConstructPolicy::AlreadyCanonicalized,
        );
        assert!(tuple.is_valid());
    }

    #[test]
    fn comparison_is_by_port_then_scheme_then_host() {
        let a = SchemeHostPort::new(&NoIdna, b"https", b"a.example", 443);
        let b = SchemeHostPort::new(&NoIdna, b"https", b"a.example", 443);
        let c = SchemeHostPort::new(&NoIdna, b"https", b"b.example", 443);
        assert_eq!(a, b);
        assert!(a < c);
        assert_ne!(a, SchemeHostPort::default());
    }
}
