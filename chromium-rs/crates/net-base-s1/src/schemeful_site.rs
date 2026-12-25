// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `net/base/schemeful_site.h` and `net/base/schemeful_site.cc`: a site
//! is a scheme and a registrable domain, such as `https://example.com`.
//!
//! The C++ takes a `GURL` or an origin, and reads the registry and the URL
//! parser through globals. Here the caller passes a [`UrlFunctions`] value as
//! `deps` and a [`SuffixSet`] as `graph`.
//!
//! The `base::PassKey` arguments of the C++ restrict some functions to friend
//! classes. Rust has no friends, so these functions are public, and the
//! `PassKey` argument is left out.

use std::fmt;

use url_4::url_constants::{FILE_SCHEME, WSS_SCHEME, WS_SCHEME};
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;
use url_s3::url_canon_stdurl::default_port_for_scheme;

use crate::registry_controlled_domain::{
    get_domain_and_registry_as_string_piece_for_origin, PrivateRegistryFilter, SuffixSet,
};
use crate::url_util::{
    change_web_socket_scheme_to_http_scheme, is_standard_scheme_with_network_host,
};

/// `url::PORT_UNSPECIFIED`.
const PORT_UNSPECIFIED: i32 = -1;

/// The scheme of an origin as text. A scheme that is not UTF-8 is not a
/// standard scheme, so it gives the empty string.
fn scheme_str(origin: &Origin) -> &str {
    std::str::from_utf8(origin.scheme()).unwrap_or("")
}

/// `SchemefulSite::ObtainASite`: the origin that a site is stored as, and
/// whether a registerable domain was used. The origin is `None` when the
/// origin itself is the site.
fn obtain_a_site<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    origin: &Origin,
) -> (Option<Origin>, bool) {
    if origin.opaque() {
        return (None, false);
    }
    let mut port = default_port_for_scheme(origin.scheme());
    if port == PORT_UNSPECIFIED {
        port = 0;
    }
    let mut registerable_domain: &str = "";
    if is_standard_scheme_with_network_host(scheme_str(origin)) {
        registerable_domain = get_domain_and_registry_as_string_piece_for_origin(
            deps,
            graph,
            origin,
            PrivateRegistryFilter::IncludePrivateRegistries,
        );
        if !registerable_domain.is_empty()
            && registerable_domain.len() == origin.host().len()
            && i32::from(origin.port()) == port
        {
            return (None, true);
        }
    }
    let used_registerable_domain = !registerable_domain.is_empty();
    if !used_registerable_domain {
        registerable_domain = std::str::from_utf8(origin.host()).unwrap_or("");
    }
    (
        Some(Origin::create_from_normalized_tuple(
            origin.scheme().to_vec(),
            registerable_domain.as_bytes().to_vec(),
            u16::try_from(port).unwrap_or(0),
        )),
        used_registerable_domain,
    )
}

/// `IsSameSiteInternal`. `a_is_site` says that `a` is already a site, so its
/// host is the registerable domain.
fn is_same_site_internal<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    a: &Origin,
    b: &Origin,
    a_is_site: bool,
) -> bool {
    if a.opaque() || b.opaque() {
        return a == b;
    }
    if a.scheme() != b.scheme() {
        return false;
    }
    if a.host() == b.host() {
        return true;
    }
    if !is_standard_scheme_with_network_host(scheme_str(a)) {
        return false;
    }
    let b_site = get_domain_and_registry_as_string_piece_for_origin(
        deps,
        graph,
        b,
        PrivateRegistryFilter::IncludePrivateRegistries,
    );
    if b_site.is_empty() {
        return false;
    }
    let a_site = if a_is_site {
        std::str::from_utf8(a.host()).unwrap_or("")
    } else {
        get_domain_and_registry_as_string_piece_for_origin(
            deps,
            graph,
            a,
            PrivateRegistryFilter::IncludePrivateRegistries,
        )
    };
    a_site == b_site
}

/// A site: the scheme and the registrable domain, or the host, or the origin
/// if the origin is opaque. The default site is opaque.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SchemefulSite {
    /// The origin that holds the site. Its host is the registrable domain, or
    /// the host when there is no registrable domain.
    site_as_origin: Origin,
}

impl SchemefulSite {
    /// `SchemefulSite(const url::Origin&)`: the site of an origin.
    pub fn from_origin<D: UrlFunctions>(deps: &D, graph: &dyn SuffixSet, origin: &Origin) -> Self {
        let (site, _used) = obtain_a_site(deps, graph, origin);
        SchemefulSite {
            site_as_origin: site.unwrap_or_else(|| origin.clone()),
        }
    }

    /// `SchemefulSite(const GURL&)`: the site of the origin of a URL.
    pub fn from_url<D: UrlFunctions>(deps: &D, graph: &dyn SuffixSet, url: &GURL) -> Self {
        SchemefulSite::from_origin(deps, graph, &Origin::create(deps, url))
    }

    /// `IsSameSite(const url::Origin&, const url::Origin&)`.
    pub fn is_same_site_origins<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        a: &Origin,
        b: &Origin,
    ) -> bool {
        let same_site = is_same_site_internal(deps, graph, a, b, false);
        debug_assert_eq!(
            same_site,
            SchemefulSite::from_origin(deps, graph, a)
                == SchemefulSite::from_origin(deps, graph, b)
        );
        same_site
    }

    /// `IsSameSiteWith(const url::Origin&)`: true if this site is the site of
    /// `other`.
    pub fn is_same_site_with<D: UrlFunctions>(
        &self,
        deps: &D,
        graph: &dyn SuffixSet,
        other: &Origin,
    ) -> bool {
        let same_site = is_same_site_internal(deps, graph, &self.site_as_origin, other, true);
        debug_assert_eq!(
            same_site,
            *self == SchemefulSite::from_origin(deps, graph, other)
        );
        same_site
    }

    /// `IsSameSite(const GURL&, const GURL&)`.
    pub fn is_same_site_urls<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        a: &GURL,
        b: &GURL,
    ) -> bool {
        SchemefulSite::is_same_site_origins(
            deps,
            graph,
            &Origin::create(deps, a),
            &Origin::create(deps, b),
        )
    }

    /// `IsSameSiteWith(const GURL&)`: true if this site is the site of `other`.
    pub fn is_same_site_with_url<D: UrlFunctions>(
        &self,
        deps: &D,
        graph: &dyn SuffixSet,
        other: &GURL,
    ) -> bool {
        self.is_same_site_with(deps, graph, &Origin::create(deps, other))
    }

    /// `FromWire`: the site stored in `site_as_origin`, if it is a site. The
    /// stored origin must be unchanged when it is made into a site.
    pub fn from_wire<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        site_as_origin: &Origin,
    ) -> Option<SchemefulSite> {
        let candidate = SchemefulSite::from_origin(deps, graph, site_as_origin);
        if candidate.site_as_origin != *site_as_origin {
            return None;
        }
        Some(candidate)
    }

    /// `CreateIfHasRegisterableDomain`: the site of `origin`, if it has a
    /// registerable domain.
    pub fn create_if_has_registerable_domain<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        origin: &Origin,
    ) -> Option<SchemefulSite> {
        let (site, used_registerable_domain) = obtain_a_site(deps, graph, origin);
        if !used_registerable_domain {
            return None;
        }
        Some(SchemefulSite {
            site_as_origin: site.unwrap_or_else(|| origin.clone()),
        })
    }

    /// `ConvertWebSocketToHttp`: a `ws` site becomes `http`, and `wss` becomes
    /// `https`.
    pub fn convert_web_socket_to_http<D: UrlFunctions>(&mut self, deps: &D) {
        let scheme = self.site_as_origin.scheme();
        if scheme == WS_SCHEME.as_bytes() || scheme == WSS_SCHEME.as_bytes() {
            let url =
                change_web_socket_scheme_to_http_scheme(deps, &self.site_as_origin.get_url(deps));
            self.site_as_origin = Origin::create(deps, &url);
        }
    }

    /// `Deserialize`: the site of the URL `value`.
    pub fn deserialize<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        value: &[u8],
    ) -> SchemefulSite {
        SchemefulSite::from_url(deps, graph, &GURL::from_bytes(deps, value))
    }

    /// `Serialize`: the origin of the site, as text.
    pub fn serialize(&self) -> Vec<u8> {
        self.site_as_origin.serialize()
    }

    /// `SerializeFileSiteWithHost`: the serialized tuple of a file site.
    /// The scheme must be `file`, as the C++ checks.
    pub fn serialize_file_site_with_host(&self) -> Vec<u8> {
        debug_assert_eq!(FILE_SCHEME.as_bytes(), self.site_as_origin.scheme());
        self.site_as_origin
            .get_tuple_or_precursor_tuple_if_opaque()
            .serialize()
    }

    /// `GetDebugString`: the origin of the site, with its nonce, for logs.
    pub fn get_debug_string(&self) -> Vec<u8> {
        self.site_as_origin.get_debug_string(true)
    }

    /// `GetURL`: the URL of the site.
    pub fn get_url<D: UrlFunctions>(&self, deps: &D) -> GURL {
        self.site_as_origin.get_url(deps)
    }

    /// `GetInternalOriginForTesting`: the origin that holds the site.
    pub fn get_internal_origin_for_testing(&self) -> &Origin {
        &self.site_as_origin
    }

    /// `EstimateMemoryUsage`: the heap memory held by the origin.
    pub fn estimate_memory_usage(&self) -> usize {
        self.site_as_origin.estimate_memory_usage()
    }

    /// `Deserialize` with a nonce, as `SchemefulSite::DeserializeWithNonce`.
    pub fn deserialize_with_nonce<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        value: &[u8],
    ) -> Option<SchemefulSite> {
        let origin = Origin::deserialize(deps, value)?;
        Some(SchemefulSite::from_origin(deps, graph, &origin))
    }

    /// `SerializeWithNonce`: the origin of the site with its nonce, or `None`
    /// if it has none.
    pub fn serialize_with_nonce(&self) -> Option<String> {
        self.site_as_origin.serialize_with_nonce()
    }

    /// `opaque()`: true if the site is opaque.
    pub fn opaque(&self) -> bool {
        self.site_as_origin.opaque()
    }

    /// `has_registrable_domain_or_host()`: true if the site has a host.
    pub fn has_registrable_domain_or_host(&self) -> bool {
        !self.registrable_domain_or_host().is_empty()
    }

    /// `registrable_domain_or_host_for_testing()`.
    pub fn registrable_domain_or_host_for_testing(&self) -> &[u8] {
        self.registrable_domain_or_host()
    }

    /// `registrable_domain_or_host()`: the host of the site.
    fn registrable_domain_or_host(&self) -> &[u8] {
        self.site_as_origin.host()
    }

    /// `internal_value()`: the origin that holds the site.
    pub fn internal_value(&self) -> &Origin {
        &self.site_as_origin
    }

    /// `SchemelesslyEqual`: true if the two sites have the same host, whatever
    /// their schemes.
    pub fn schemelessly_equal(&self, other: &SchemefulSite) -> bool {
        self.site_as_origin.host() == other.site_as_origin.host()
    }
}

/// `operator<<`: writes the serialized site.
impl fmt::Display for SchemefulSite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&String::from_utf8_lossy(&self.serialize()))
    }
}
