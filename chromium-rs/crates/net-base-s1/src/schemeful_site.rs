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

#[cfg(test)]
mod tests {
    use url_4::scheme_registry::SchemeType;
    use url_4::scheme_registry::{add_standard_scheme, ScopedSchemeRegistryForTests};
    use url_parse_s1::Url;

    use super::*;
    use crate::registry_controlled_domain::RuleList;

    fn deps() -> Url<'static> {
        Url::default()
    }

    fn gurl(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    fn origin(spec: &str) -> Origin {
        Origin::create(&deps(), &gurl(spec))
    }

    /// The public suffix rules that these tests need, from the list.
    fn graph() -> RuleList {
        RuleList::new(&["com", "uk", "co.uk", "test"], &["appspot.com"])
    }

    /// `SchemefulSite(origin)`.
    fn site_of(origin: &Origin) -> SchemefulSite {
        SchemefulSite::from_origin(&deps(), &graph(), origin)
    }

    /// `SchemefulSite(GURL)`.
    fn site_of_url(spec: &str) -> SchemefulSite {
        SchemefulSite::from_url(&deps(), &graph(), &gurl(spec))
    }

    fn spec(url: &GURL) -> String {
        String::from_utf8_lossy(url.spec()).into_owned()
    }

    #[test]
    fn different_origin_same_registerable_domain() {
        let _serial = crate::test_serial();
        let origins = [
            origin("http://a.foo.test"),
            origin("http://b.foo.test"),
            origin("http://foo.test"),
            origin("http://a.b.foo.test"),
        ];
        for origin_a in &origins {
            for origin_b in &origins {
                assert_eq!(site_of(origin_a), site_of(origin_b));
            }
        }
    }

    #[test]
    fn is_same_site_opaque() {
        let _serial = crate::test_serial();
        let deps = deps();
        let graph = graph();
        let opaque = Origin::new();
        let cases = [
            (Origin::new(), Origin::new(), false),
            (Origin::new(), origin("http://foo.test/"), false),
            (opaque.clone(), Origin::new(), false),
            (opaque.clone(), opaque.clone(), true),
        ];
        for (a, b, same_site) in cases {
            assert_eq!(
                same_site,
                SchemefulSite::is_same_site_origins(&deps, &graph, &a, &b)
            );
            assert_eq!(
                same_site,
                SchemefulSite::is_same_site_origins(&deps, &graph, &b, &a)
            );
            assert_eq!(same_site, site_of(&a).is_same_site_with(&deps, &graph, &b));
            assert_eq!(same_site, site_of(&b).is_same_site_with(&deps, &graph, &a));
            assert!(SchemefulSite::is_same_site_origins(&deps, &graph, &a, &a));
            assert!(SchemefulSite::is_same_site_origins(&deps, &graph, &b, &b));
            assert!(site_of(&a).is_same_site_with(&deps, &graph, &a));
            assert!(site_of(&b).is_same_site_with(&deps, &graph, &b));
        }
    }

    #[test]
    fn is_same_site() {
        let _serial = crate::test_serial();
        let _registry = ScopedSchemeRegistryForTests::new();
        add_standard_scheme("custom", SchemeType::WithHost).expect("the scheme is added");
        let deps = deps();
        let graph = graph();
        let cases = [
            ("http://foo.test/", "https://foo.test/", false),
            (
                "http://foo.test/some-path",
                "https://foo.test/some-path",
                false,
            ),
            ("http://foo.test/path1", "https://foo.test/path2", false),
            ("http://bar.test/", "http://foo.test/", false),
            ("http://bar.test/path", "http://foo.test/path", false),
            ("file://foo", "file://bar", false),
            // The custom scheme is not a network host, so the full host is compared.
            ("custom://foo.bar.test", "custom://bar.test", false),
            ("http://bar.foo.test/", "http://bar.foo.test/", true),
            ("file://", "file://", true),
            ("file://foo", "file://foo", true),
            ("http://bar.foo.test/", "http://baz.foo.test/", true),
            (
                "http://bar.foo.test/path1",
                "http://baz.foo.test/path1",
                true,
            ),
            (
                "http://bar.foo.test/path1",
                "http://baz.foo.test/path2",
                true,
            ),
            ("http://bar.foo.test:80/", "http://baz.foo.test:81/", true),
            (
                "http://bar.foo.test:80/path1",
                "http://baz.foo.test:81/path1",
                true,
            ),
            ("blob:https://a.test/", "https://a.test/", true),
            ("blob:https://a.test/", "blob:https://b.test/", false),
            ("blob:https://a.test/", "https://b.test/", false),
        ];
        for (a, b, same_site) in cases {
            let a_url = gurl(a);
            let b_url = gurl(b);
            let a_origin = Origin::create(&deps, &a_url);
            let b_origin = Origin::create(&deps, &b_url);
            assert_eq!(
                same_site,
                SchemefulSite::is_same_site_origins(&deps, &graph, &a_origin, &b_origin),
                "{a} {b}"
            );
            assert_eq!(
                same_site,
                SchemefulSite::is_same_site_origins(&deps, &graph, &b_origin, &a_origin),
                "{a} {b}"
            );
            assert_eq!(
                same_site,
                site_of(&a_origin).is_same_site_with(&deps, &graph, &b_origin),
                "{a} {b}"
            );
            assert_eq!(
                same_site,
                site_of(&b_origin).is_same_site_with(&deps, &graph, &a_origin),
                "{a} {b}"
            );
            assert!(SchemefulSite::is_same_site_origins(
                &deps, &graph, &a_origin, &a_origin
            ));
            assert!(site_of(&b_origin).is_same_site_with(&deps, &graph, &b_origin));
            // GURL tests.
            assert_eq!(
                same_site,
                SchemefulSite::is_same_site_urls(&deps, &graph, &a_url, &b_url),
                "{a} {b}"
            );
            assert_eq!(
                same_site,
                SchemefulSite::is_same_site_urls(&deps, &graph, &b_url, &a_url),
                "{a} {b}"
            );
            assert_eq!(
                same_site,
                site_of_url(a).is_same_site_with_url(&deps, &graph, &b_url),
                "{a} {b}"
            );
            assert_eq!(
                same_site,
                site_of_url(b).is_same_site_with_url(&deps, &graph, &a_url),
                "{a} {b}"
            );
            assert!(SchemefulSite::is_same_site_urls(
                &deps, &graph, &a_url, &a_url
            ));
            assert!(site_of_url(b).is_same_site_with_url(&deps, &graph, &b_url));
        }
    }

    #[test]
    fn operators() {
        let _serial = crate::test_serial();
        // Origins that all have different schemeful sites, in ascending order.
        let origins = [
            origin("data:text/html,<body>Hello World</body>"),
            origin("file://"),
            origin("file://foo"),
            origin("http://a.bar.test"),
            origin("http://c.test"),
            origin("http://d.test"),
            origin("http://a.foo.test"),
            origin("https://a.bar.test"),
            origin("https://c.test"),
            origin("https://d.test"),
            origin("https://a.foo.test"),
        ];
        let deps = deps();
        let graph = graph();
        for first in 0..origins.len() {
            let site1 = site_of(&origins[first]);
            assert_eq!(site1, site1);
            assert!(SchemefulSite::is_same_site_origins(
                &deps,
                &graph,
                &origins[first],
                &origins[first]
            ));
            assert!(site1.is_same_site_with(&deps, &graph, &origins[first]));
            assert!(site1 >= site1);
            let site1_copy = site1.clone();
            assert_eq!(site1, site1_copy);
            for second in first + 1..origins.len() {
                let site2 = site_of(&origins[second]);
                assert!(site1 < site2);
                assert!(!(site2 < site1));
                assert_ne!(site1, site2);
                assert_ne!(site2, site1);
                assert!(!SchemefulSite::is_same_site_origins(
                    &deps,
                    &graph,
                    &origins[first],
                    &origins[second]
                ));
                assert!(!site1.is_same_site_with(&deps, &graph, &origins[second]));
            }
        }
        // The hash agrees with equality for the distinct sites.
        let mut sites: Vec<SchemefulSite> = origins.iter().map(site_of).collect();
        sites.sort();
        sites.dedup();
        assert_eq!(origins.len(), sites.len());
    }

    #[test]
    fn scheme_used() {
        let _serial = crate::test_serial();
        assert_ne!(
            site_of(&origin("https://foo.test")),
            site_of(&origin("http://foo.test"))
        );
    }

    #[test]
    fn port_ignored() {
        let _serial = crate::test_serial();
        assert_eq!(
            site_of(&origin("https://foo.test:80")),
            site_of(&origin("https://foo.test:2395"))
        );
    }

    #[test]
    fn top_level_domains_not_modified() {
        let _serial = crate::test_serial();
        assert_eq!(
            origin("https://com"),
            *site_of(&origin("https://com")).get_internal_origin_for_testing()
        );
        // Unknown TLDs are not modified.
        assert_eq!(
            origin("https://bar"),
            *site_of(&origin("https://bar:1234")).get_internal_origin_for_testing()
        );
        // Two-part TLDs are not modified.
        assert_eq!(
            origin("http://a.co.uk"),
            *site_of(&origin("http://a.co.uk")).get_internal_origin_for_testing()
        );
    }

    #[test]
    fn non_standard_scheme() {
        let _serial = crate::test_serial();
        let _registry = ScopedSchemeRegistryForTests::new();
        add_standard_scheme("foo", SchemeType::WithHost).expect("the scheme is added");
        let a = origin("foo://a.b.test");
        assert!(!a.opaque());
        // Registerable domains are not used for non-standard schemes.
        assert_eq!(
            origin("foo://a.b.test"),
            *site_of(&a).get_internal_origin_for_testing()
        );
    }

    #[test]
    fn ip_based_origins_remove_port() {
        let _serial = crate::test_serial();
        let ipv4_a = origin("http://127.0.0.1:1234");
        let ipv4_b = origin("http://127.0.0.1");
        assert_eq!(
            origin("http://127.0.0.1"),
            *site_of(&ipv4_a).get_internal_origin_for_testing()
        );
        assert_eq!(site_of(&ipv4_a), site_of(&ipv4_b));
        let ipv6 = origin("https://[::1]");
        assert_eq!(
            origin("https://[::1]"),
            *site_of(&ipv6).get_internal_origin_for_testing()
        );
    }

    #[test]
    fn localhost_origins_remove_port() {
        let _serial = crate::test_serial();
        assert_eq!(
            origin("http://localhost"),
            *site_of(&origin("http://localhost:1234")).get_internal_origin_for_testing()
        );
        assert_eq!(
            origin("https://localhost"),
            *site_of(&origin("https://localhost:1234")).get_internal_origin_for_testing()
        );
    }

    #[test]
    fn opaque_origins() {
        let _serial = crate::test_serial();
        let a = origin("data:text/html,<body>Hello World</body>");
        // The site of an opaque origin equals other sites of the same origin.
        assert_eq!(site_of(&a), site_of(&a));
        // Two different opaque origins never have the same site.
        let b = origin("data:text/html,<body>Hello World</body>");
        assert_ne!(site_of(&a), site_of(&b));
    }

    #[test]
    fn file_origin_without_hostname() {
        let _serial = crate::test_serial();
        let site1 = site_of(&origin("file:///"));
        let site2 = site_of(&origin("file:///path/"));
        assert_eq!(site1, site2);
        assert!(site1.get_internal_origin_for_testing().host().is_empty());
    }

    #[test]
    fn scheme_with_network_host() {
        let _serial = crate::test_serial();
        let _registry = ScopedSchemeRegistryForTests::new();
        add_standard_scheme("network", SchemeType::WithHostPortAndUserInformation)
            .expect("the scheme is added");
        add_standard_scheme("non-network", SchemeType::WithHost).expect("the scheme is added");
        let deps = deps();
        let graph = graph();
        assert!(url_4::scheme_registry::get_standard_scheme_type(Some("network")).is_some());
        let network_host_site = SchemefulSite::create_if_has_registerable_domain(
            &deps,
            &graph,
            &origin("network://site.example.test:1337"),
        );
        let network_host_site = network_host_site.expect("the site has a registerable domain");
        assert_eq!(
            b"network",
            network_host_site.get_internal_origin_for_testing().scheme()
        );
        assert_eq!(
            b"example.test",
            network_host_site.get_internal_origin_for_testing().host()
        );
        assert_eq!(
            None,
            SchemefulSite::create_if_has_registerable_domain(
                &deps,
                &graph,
                &origin("non-network://site.example.test")
            )
        );
        let non_network_host_site = site_of_url("non-network://site.example.test");
        assert_eq!(
            b"non-network",
            non_network_host_site
                .get_internal_origin_for_testing()
                .scheme()
        );
        // The host is used as it is, without a registrable domain.
        assert_eq!(
            b"site.example.test",
            non_network_host_site
                .get_internal_origin_for_testing()
                .host()
        );
    }

    #[test]
    fn file_scheme_has_registrable_domain() {
        let _serial = crate::test_serial();
        let origin_file = origin("file:///dir1/dir2/file.txt");
        assert!(origin_file.host().is_empty());
        let site_file = site_of(&origin_file);
        assert_eq!(
            origin("file:///"),
            *site_file.get_internal_origin_for_testing()
        );
        let origin_file_with_host = origin("file://host.example.test/file");
        assert_eq!(b"host.example.test", origin_file_with_host.host());
        let site_file_with_host = site_of(&origin_file_with_host);
        assert_eq!(
            origin("file://example.test"),
            *site_file_with_host.get_internal_origin_for_testing()
        );
        let origin_file_registrable = origin("file://example.test/file");
        assert_eq!(b"example.test", origin_file_registrable.host());
        let site_file_registrable = site_of(&origin_file_registrable);
        assert_eq!(
            origin("file://example.test"),
            *site_file_registrable.get_internal_origin_for_testing()
        );
        assert_ne!(site_file, site_file_with_host);
        assert_ne!(site_file, site_file_registrable);
        assert_eq!(site_file_with_host, site_file_registrable);
    }

    #[test]
    fn serialization_consistent() {
        let _serial = crate::test_serial();
        let _registry = ScopedSchemeRegistryForTests::new();
        add_standard_scheme("chrome", SchemeType::WithHost).expect("the scheme is added");
        let deps = deps();
        let graph = graph();
        let sites = [
            site_of(&origin("http://a.foo.test")),
            site_of(&origin("https://b.foo.test")),
            site_of(&origin("http://b.foo.test")),
            site_of(&origin("http://a.b.foo.test")),
            site_of(&origin("chrome://a.b.test")),
        ];
        for site in &sites {
            assert!(!site.get_internal_origin_for_testing().opaque());
            let serialized = site.serialize();
            let deserialized = SchemefulSite::deserialize(&deps, &graph, &serialized);
            assert_eq!(*site, deserialized);
        }
    }

    #[test]
    fn serialization_file_site_with_host() {
        let _serial = crate::test_serial();
        let cases = [
            (site_of_url("file:///etc/passwd"), "file://"),
            (
                site_of_url("file://example.com/etc/passwd"),
                "file://example.com",
            ),
            (site_of_url("file://example.com"), "file://example.com"),
        ];
        let deps = deps();
        let graph = graph();
        for (site, expected) in cases {
            let serialized = site.serialize_file_site_with_host();
            assert_eq!(expected.as_bytes(), serialized.as_slice());
            let deserialized = SchemefulSite::deserialize(&deps, &graph, &serialized);
            assert_eq!(site, deserialized);
        }
    }

    #[test]
    fn file_url_with_host_equality() {
        let _serial = crate::test_serial();
        let site1 = site_of_url("file://foo/some/path.txt");
        let site2 = site_of_url("file://bar/some/path.txt");
        assert_ne!(site1, site2);
        let site3 = site_of_url("file://foo/another/path.pdf");
        assert_eq!(site1, site3);
    }

    #[test]
    fn opaque_serialization() {
        let _serial = crate::test_serial();
        let deps = deps();
        let graph = graph();
        let sites = [
            SchemefulSite::default(),
            site_of(&Origin::new()),
            site_of_url("data:text/html,<body>Hello World</body>"),
        ];
        for site in &sites {
            let serialized = site.serialize_with_nonce().expect("the site serializes");
            let deserialized =
                SchemefulSite::deserialize_with_nonce(&deps, &graph, serialized.as_bytes());
            assert_eq!(Some(site.clone()), deserialized);
        }
    }

    #[test]
    fn from_wire() {
        let _serial = crate::test_serial();
        let deps = deps();
        let graph = graph();
        // An opaque origin.
        let out = SchemefulSite::from_wire(&deps, &graph, &Origin::new());
        assert!(out.as_ref().is_some_and(|site| site.opaque()));
        // A valid origin.
        let valid = origin("https://example.test");
        assert_eq!(
            Some(site_of(&valid)),
            SchemefulSite::from_wire(&deps, &graph, &valid)
        );
        // An invalid origin, which is not a registrable domain.
        assert_eq!(
            None,
            SchemefulSite::from_wire(&deps, &graph, &origin("https://sub.example.test"))
        );
        // An invalid origin, with a non-default port.
        assert_eq!(
            None,
            SchemefulSite::from_wire(&deps, &graph, &origin("https://example.test:1337"))
        );
    }

    #[test]
    fn create_if_has_registerable_domain() {
        let _serial = crate::test_serial();
        let deps = deps();
        let graph = graph();
        for spec in [
            "http://a.bar.test",
            "http://c.test",
            "http://a.foo.test",
            "https://a.bar.test",
            "https://c.test",
            "https://a.foo.test",
        ] {
            let site_origin = origin(spec);
            assert_eq!(
                Some(site_of(&site_origin)),
                SchemefulSite::create_if_has_registerable_domain(&deps, &graph, &site_origin),
                "site = {spec:?}"
            );
        }
        for spec in [
            "data:text/html,<body>Hello World</body>",
            "file:///",
            "file://foo",
            "http://127.0.0.1:1234",
            "https://127.0.0.1:1234",
        ] {
            assert_eq!(
                None,
                SchemefulSite::create_if_has_registerable_domain(&deps, &graph, &origin(spec)),
                "site = {spec:?}"
            );
        }
    }

    #[test]
    fn convert_web_socket_to_http() {
        let _serial = crate::test_serial();
        let deps = deps();
        let mut ws_site = site_of(&origin("ws://site.example.test"));
        let http_site = site_of(&origin("http://site.example.test"));
        let mut wss_site = site_of(&origin("wss://site.example.test"));
        let https_site = site_of(&origin("https://site.example.test"));
        assert_ne!(ws_site, wss_site);
        assert_ne!(ws_site, http_site);
        assert_ne!(ws_site, https_site);
        assert_ne!(wss_site, http_site);
        assert_ne!(wss_site, https_site);
        ws_site.convert_web_socket_to_http(&deps);
        wss_site.convert_web_socket_to_http(&deps);
        assert_eq!(ws_site, http_site);
        assert_eq!(wss_site, https_site);
        // Non-WebSocket sites are not changed.
        let mut http_site_copy = http_site.clone();
        http_site_copy.convert_web_socket_to_http(&deps);
        assert_eq!(http_site, http_site_copy);
        assert_eq!(
            b"http",
            http_site_copy.get_internal_origin_for_testing().scheme()
        );
        let mut file_site = site_of(&origin("file:///"));
        file_site.convert_web_socket_to_http(&deps);
        assert_eq!(
            b"file",
            file_site.get_internal_origin_for_testing().scheme()
        );
    }

    #[test]
    fn get_gurl() {
        let _serial = crate::test_serial();
        let deps = deps();
        let cases = [
            ("data:text/html,<body>Hello World</body>", ""),
            ("file://foo", "file:///"),
            ("http://a.bar.test", "http://bar.test"),
            ("http://c.test", "http://c.test"),
            ("http://c.test:8000", "http://c.test"),
            ("https://a.bar.test", "https://bar.test"),
            ("https://c.test", "https://c.test"),
            ("https://c.test:1337", "https://c.test"),
        ];
        for (site_spec, want) in cases {
            let site = site_of(&origin(site_spec));
            let got = site.get_url(&deps);
            if want.is_empty() {
                assert!(got.spec().is_empty(), "site {site_spec:?}");
            } else {
                assert_eq!(spec(&gurl(want)), spec(&got), "site {site_spec:?}");
            }
        }
    }

    #[test]
    fn internal_value() {
        let _serial = crate::test_serial();
        let site_origin = origin("https://example.com");
        let site = site_of(&site_origin);
        assert_eq!(&site_origin, site.internal_value());
        let opaque_origin = Origin::new();
        let opaque_site = site_of(&opaque_origin);
        assert_eq!(&opaque_origin, opaque_site.internal_value());
    }
}
