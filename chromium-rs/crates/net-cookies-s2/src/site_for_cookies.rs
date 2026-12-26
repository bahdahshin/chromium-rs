// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net/cookies/site_for_cookies.h` and `site_for_cookies.cc`: which site a
//! request belongs to, to decide on `SameSite` cookies.
//!
//! As in `net-base-s1`, the URL functions and the list of public suffixes are
//! parameters. `CHECK`s of the C++ that cannot fail are left out.

use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s1::schemeful_site::SchemefulSite;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// `net::SiteForCookies`. The default matches no URL.
///
/// There is no `PartialEq`, as in C++: use [`SiteForCookies::is_equivalent`].
#[derive(Clone, Debug, Default)]
pub struct SiteForCookies {
    site: SchemefulSite,
    schemefully_same: bool,
}

impl SiteForCookies {
    /// `SiteForCookies(const SchemefulSite&)`. `ws` becomes `http`, and `wss`
    /// becomes `https`.
    pub fn new<D: UrlFunctions>(deps: &D, mut site: SchemefulSite) -> Self {
        let schemefully_same = !site.opaque();
        site.convert_web_socket_to_http(deps);
        Self {
            site,
            schemefully_same,
        }
    }

    /// `FromWire`: `None` if no `SiteForCookies` has these values.
    pub fn from_wire<D: UrlFunctions>(
        deps: &D,
        site: &SchemefulSite,
        schemefully_same: bool,
    ) -> Option<Self> {
        let mut candidate = Self::new(deps, site.clone());
        if *site != candidate.site {
            return None;
        }
        candidate.schemefully_same = schemefully_same;
        Some(candidate)
    }

    /// `FromOrigin`.
    pub fn from_origin<D: UrlFunctions>(deps: &D, graph: &dyn SuffixSet, origin: &Origin) -> Self {
        Self::new(deps, SchemefulSite::from_origin(deps, graph, origin))
    }

    /// `FromUrl`.
    pub fn from_url<D: UrlFunctions>(deps: &D, graph: &dyn SuffixSet, url: &GURL) -> Self {
        Self::from_origin(deps, graph, &Origin::create(deps, url))
    }

    /// `ToDebugString`.
    pub fn to_debug_string(&self) -> String {
        format!(
            "SiteForCookies: {{site={}; schemefully_same={}}}",
            self.site, self.schemefully_same
        )
    }

    /// `IsFirstParty`: whether a request to `url` is to the same site.
    pub fn is_first_party<D: UrlFunctions>(
        &self,
        deps: &D,
        graph: &dyn SuffixSet,
        url: &GURL,
    ) -> bool {
        self.is_first_party_with_schemeful_mode(deps, graph, url, true)
    }

    /// `IsFirstPartyWithSchemefulMode`: `compute_schemefully` says whether the
    /// scheme counts.
    pub fn is_first_party_with_schemeful_mode<D: UrlFunctions>(
        &self,
        deps: &D,
        graph: &dyn SuffixSet,
        url: &GURL,
        compute_schemefully: bool,
    ) -> bool {
        if compute_schemefully {
            self.is_schemefully_first_party(deps, graph, url)
        } else {
            self.is_schemelessly_first_party(deps, graph, url)
        }
    }

    /// `IsEquivalent`: whether both match the same URLs.
    pub fn is_equivalent(&self, other: &Self) -> bool {
        if self.is_null() || other.is_null() {
            return self.is_null() && other.is_null();
        }
        self.site == other.site
    }

    /// `CompareWithFrameTreeSiteAndRevise`: whether `other`, the site of a frame,
    /// is the same site. If not, this one no longer matches anything. If only the
    /// scheme differs, that is remembered.
    pub fn compare_with_frame_tree_site_and_revise(&mut self, other: &SchemefulSite) -> bool {
        if self.site.opaque() {
            return other.opaque();
        }
        let differs = if other.opaque() {
            true
        } else if self.site.has_registrable_domain_or_host() {
            !self.site.schemelessly_equal(other)
        } else {
            self.site != *other
        };
        if differs {
            self.site = SchemefulSite::default();
            return false;
        }
        self.mark_if_cross_scheme(other);
        true
    }

    /// `CompareWithFrameTreeOriginAndRevise`.
    pub fn compare_with_frame_tree_origin_and_revise<D: UrlFunctions>(
        &mut self,
        deps: &D,
        graph: &dyn SuffixSet,
        other: &Origin,
    ) -> bool {
        self.compare_with_frame_tree_site_and_revise(&SchemefulSite::from_origin(
            deps, graph, other,
        ))
    }

    /// `RepresentativeUrl`: a URL that is first-party here. Empty if none is.
    pub fn representative_url<D: UrlFunctions>(&self, deps: &D) -> GURL {
        if self.is_null() {
            return GURL::default();
        }
        let spec = [self.scheme(), b"://", self.registrable_domain(), b"/"].concat();
        GURL::from_bytes(deps, &spec)
    }

    /// `site()`.
    pub fn site(&self) -> &SchemefulSite {
        &self.site
    }
    /// `scheme()`.
    pub fn scheme(&self) -> &[u8] {
        self.site.internal_value().scheme()
    }
    /// `registrable_domain()`, or the host if there is none.
    pub fn registrable_domain(&self) -> &[u8] {
        self.site.internal_value().host()
    }
    /// `schemefully_same()`: whether all frames up to now had the same scheme.
    pub fn schemefully_same(&self) -> bool {
        self.schemefully_same
    }
    /// `SetSchemefullySameForTesting`.
    pub fn set_schemefully_same_for_testing(&mut self, schemefully_same: bool) {
        self.schemefully_same = schemefully_same;
    }
    /// `IsNull`: whether this matches no URL.
    pub fn is_null(&self) -> bool {
        self.site.opaque() || !self.schemefully_same
    }

    /// `operator<`.
    pub fn less_than(&self, other: &Self) -> bool {
        !other.is_null() && (self.is_null() || self.site < other.site)
    }

    /// `IsSchemefullyFirstParty`.
    fn is_schemefully_first_party<D: UrlFunctions>(
        &self,
        deps: &D,
        graph: &dyn SuffixSet,
        url: &GURL,
    ) -> bool {
        if self.is_null() || !url.is_valid() {
            return false;
        }
        let mut other = SchemefulSite::from_url(deps, graph, url);
        other.convert_web_socket_to_http(deps);
        self.site == other
    }

    /// `IsSchemelesslyFirstParty`.
    fn is_schemelessly_first_party<D: UrlFunctions>(
        &self,
        deps: &D,
        graph: &dyn SuffixSet,
        url: &GURL,
    ) -> bool {
        if self.site.opaque() || !url.is_valid() {
            return false;
        }
        let other = SchemefulSite::from_url(deps, graph, url);
        if self.site.has_registrable_domain_or_host() {
            self.site.schemelessly_equal(&other)
        } else {
            self.site == other
        }
    }

    /// `MarkIfCrossScheme`.
    fn mark_if_cross_scheme(&mut self, other: &SchemefulSite) {
        if self.is_null() {
            return;
        }
        let other_scheme = other.internal_value().scheme();
        let same = !other.opaque()
            && (self.scheme() == other_scheme
                || matches!(
                    (self.scheme(), other_scheme),
                    (b"https", b"wss") | (b"http", b"ws")
                ));
        self.schemefully_same = same;
    }
}

#[cfg(test)]
mod tests {
    use net_base_s1::registry_controlled_domain::RuleList;
    use url_4::scheme_registry::SchemeType;

    use url_parse_s1::{gurl, Url};

    use super::*;

    /// The public suffixes that the tests need.
    fn graph() -> RuleList {
        RuleList::new(&["com", "org", "test", "net", "co.uk"], &[])
    }

    /// The scheme that `NormalizedScheme` gives: `ws` is `http`, `wss` is `https`.
    fn normalized_scheme(url: &GURL) -> Vec<u8> {
        if url.scheme_is_ws_or_wss() {
            if url.scheme_is(b"ws") {
                b"http".to_vec()
            } else {
                b"https".to_vec()
            }
        } else {
            url.scheme().to_vec()
        }
    }

    /// `TestEquivalentAndDistinct`.
    fn test_equivalent_and_distinct(equivalent: &[&str], distinct: &[&str], expect_host: &str) {
        let deps = &Url::default();
        let graph = graph();
        for equiv_url_a in equivalent {
            let url_a = gurl(equiv_url_a);
            let equiv_a = SiteForCookies::from_url(deps, &graph, &url_a);
            assert_eq!(normalized_scheme(&url_a), equiv_a.scheme());
            let expected = format!(
                "{}://{}/",
                String::from_utf8_lossy(equiv_a.scheme()),
                expect_host
            );
            assert_eq!(expected.as_bytes(), equiv_a.representative_url(deps).spec());
            for equiv_url_b in equivalent {
                let equiv_b = SiteForCookies::from_url(deps, &graph, &url_a);
                let url_b = gurl(equiv_url_b);
                assert!(equiv_a.is_equivalent(&equiv_b));
                assert!(equiv_b.is_equivalent(&equiv_a));
                assert!(equiv_a.is_first_party(deps, &graph, &url_a));
                assert!(equiv_a.is_first_party(deps, &graph, &url_b));
                assert!(equiv_b.is_first_party(deps, &graph, &url_a));
                assert!(equiv_b.is_first_party(deps, &graph, &url_b));
            }
            for other_url in distinct {
                let other_url = gurl(other_url);
                let other = SiteForCookies::from_url(deps, &graph, &other_url);
                assert_eq!(normalized_scheme(&other_url), other.scheme());
                let expected = format!(
                    "{}://{}/",
                    String::from_utf8_lossy(other.scheme()),
                    String::from_utf8_lossy(other_url.host())
                );
                assert_eq!(expected.as_bytes(), other.representative_url(deps).spec());
                assert!(!equiv_a.is_equivalent(&other));
                assert!(!other.is_equivalent(&equiv_a));
                assert!(!equiv_a.is_first_party(deps, &graph, &other_url));
                assert!(!other.is_first_party(deps, &graph, &url_a));
                assert!(other.is_first_party(deps, &graph, &other_url));
            }
        }
    }

    /// `SiteForCookiesTest.Default`.
    #[test]
    fn default() {
        let deps = &Url::default();
        let graph = graph();
        let should_match_none = SiteForCookies::default();
        assert!(!should_match_none.is_first_party(deps, &graph, &gurl("http://example.com")));
        assert!(!should_match_none.is_first_party(deps, &graph, &gurl("file:///home/me/.bashrc")));
        assert!(!should_match_none.is_first_party(deps, &graph, &gurl("")));
        // Before SiteForCookies existed, empty URL would represent match-none.
        assert!(should_match_none.is_equivalent(&SiteForCookies::from_url(
            deps,
            &graph,
            &gurl("")
        )));
        assert!(should_match_none.representative_url(deps).is_empty());
        assert!(
            should_match_none.is_equivalent(&SiteForCookies::from_origin(
                deps,
                &graph,
                &Origin::new()
            ))
        );
        assert!(should_match_none.site().opaque());
        assert_eq!(b"", should_match_none.scheme());
        assert_eq!(
            "SiteForCookies: {site=null; schemefully_same=false}",
            should_match_none.to_debug_string()
        );
    }

    /// `SiteForCookiesTest.BasicSecure`.
    #[test]
    fn basic_secure() {
        test_equivalent_and_distinct(
            &[
                "https://example.com",
                "wss://example.com",
                "https://sub1.example.com:42/something",
                "wss://sub2.example.com/something",
            ],
            &[
                "http://example.com",
                "https://example.org",
                "ws://example.com",
                "https://com/i_am_a_tld",
                "file://example.com/helo",
            ],
            "example.com",
        );
    }

    /// `SiteForCookiesTest.BasicInsecure`.
    #[test]
    fn basic_insecure() {
        test_equivalent_and_distinct(
            &[
                "http://example.com",
                "ws://example.com",
                "http://sub1.example.com:42/something",
                "ws://sub2.example.com/something",
            ],
            &[
                "https://example.com",
                "http://example.org",
                "wss://example.com",
                "http://com/i_am_a_tld",
                "file://example.com/helo",
            ],
            "example.com",
        );
    }

    /// `SiteForCookiesTest.File`.
    #[test]
    fn file() {
        test_equivalent_and_distinct(
            &["file:///a/b/c", "file:///etc/shaaadow"],
            &["file://nonlocal/file.txt"],
            "",
        );
    }

    /// `SiteForCookiesTest.Extension`.
    #[test]
    fn extension() {
        let _scoped_registry = url_s2::url_util::ScopedSchemeRegistryForTests::new();
        url_s2::url_util::add_standard_scheme("chrome-extension", SchemeType::WithHost)
            .expect("the scheme is added");
        test_equivalent_and_distinct(
            &["chrome-extension://abc/", "chrome-extension://abc/foo.txt"],
            &[
                "chrome-extension://def",
                "https://abc",
                "http://abc",
                "file://abc/bar.txt",
            ],
            "abc",
        );
    }

    /// `SiteForCookiesTest.NonStandard`: an unregistered scheme matches nothing,
    /// not even identical URLs.
    #[test]
    fn non_standard() {
        test_equivalent_and_distinct(
            &[],
            &[
                "non-standard://abc",
                "non-standard://abc",
                "non-standard://def",
            ],
            "",
        );
    }

    /// `SiteForCookiesTest.SecureBlob`.
    #[test]
    fn secure_blob() {
        let deps = &Url::default();
        let graph = graph();
        let from_blob = SiteForCookies::from_url(
            deps,
            &graph,
            &gurl("blob:https://example.org/9115d58c-bcda-ff47-86e5-083e9a2153041"),
        );
        assert!(from_blob.is_first_party(deps, &graph, &gurl("https://sub.example.org/resource")));
        assert!(!from_blob.is_first_party(deps, &graph, &gurl("http://sub.example.org/resource")));
        assert_eq!(b"https", from_blob.scheme());
        assert_eq!(
            "SiteForCookies: {site=https://example.org; schemefully_same=true}",
            from_blob.to_debug_string()
        );
        assert_eq!(
            b"https://example.org/",
            from_blob.representative_url(deps).spec()
        );
        assert!(from_blob.is_equivalent(&SiteForCookies::from_url(
            deps,
            &graph,
            &gurl("https://www.example.org:631")
        )));
        assert!(!from_blob.is_equivalent(&SiteForCookies::from_url(
            deps,
            &graph,
            &gurl("http://www.example.org:631")
        )));
    }

    /// `SiteForCookiesTest.InsecureBlob`.
    #[test]
    fn insecure_blob() {
        let deps = &Url::default();
        let graph = graph();
        let from_blob = SiteForCookies::from_url(
            deps,
            &graph,
            &gurl("blob:http://example.org/9115d58c-bcda-ff47-86e5-083e9a2153041"),
        );
        assert!(from_blob.is_first_party(deps, &graph, &gurl("http://sub.example.org/resource")));
        assert!(!from_blob.is_first_party(deps, &graph, &gurl("https://sub.example.org/resource")));
        assert_eq!(b"http", from_blob.scheme());
        assert_eq!(
            "SiteForCookies: {site=http://example.org; schemefully_same=true}",
            from_blob.to_debug_string()
        );
        assert_eq!(
            b"http://example.org/",
            from_blob.representative_url(deps).spec()
        );
        assert!(from_blob.is_equivalent(&SiteForCookies::from_url(
            deps,
            &graph,
            &gurl("http://www.example.org:631")
        )));
        assert!(!from_blob.is_equivalent(&SiteForCookies::from_url(
            deps,
            &graph,
            &gurl("https://www.example.org:631")
        )));
    }

    /// `SiteForCookiesTest.Wire`.
    #[test]
    fn wire() {
        let deps = &Url::default();
        let graph = graph();
        let site = |url: &str| SchemefulSite::from_url(deps, &graph, &gurl(url));
        // Empty one.
        let out =
            SiteForCookies::from_wire(deps, &SchemefulSite::default(), false).unwrap_or_default();
        assert!(out.is_null());
        let out =
            SiteForCookies::from_wire(deps, &SchemefulSite::default(), true).unwrap_or_default();
        assert!(out.is_null());
        // Not a valid site. (Scheme should have been converted to https.)
        assert!(SiteForCookies::from_wire(deps, &site("wss://host.example.test"), false).is_none());
        // Not a valid scheme. (Same result as opaque SchemefulSite.)
        let out =
            SiteForCookies::from_wire(deps, &site("aH://example.test"), false).unwrap_or_default();
        assert!(out.is_null());
        // Not an eTLD + 1, but this is fine. It becomes the registrable domain.
        let out = SiteForCookies::from_wire(deps, &site("http://sub.example.test"), false)
            .unwrap_or_default();
        assert!(out.is_null());
        assert_eq!(
            "SiteForCookies: {site=http://example.test; schemefully_same=false}",
            out.to_debug_string()
        );
        // IP address is fine.
        let out =
            SiteForCookies::from_wire(deps, &site("https://127.0.0.1"), true).unwrap_or_default();
        assert!(!out.is_null());
        assert_eq!(
            "SiteForCookies: {site=https://127.0.0.1; schemefully_same=true}",
            out.to_debug_string()
        );
        // This one's schemefully_same is false.
        let out =
            SiteForCookies::from_wire(deps, &site("https://127.0.0.1"), false).unwrap_or_default();
        assert!(out.is_null());
        assert_eq!(
            "SiteForCookies: {site=https://127.0.0.1; schemefully_same=false}",
            out.to_debug_string()
        );
        // An actual eTLD+1 is fine.
        let out =
            SiteForCookies::from_wire(deps, &site("http://example.test"), true).unwrap_or_default();
        assert!(!out.is_null());
        assert_eq!(
            "SiteForCookies: {site=http://example.test; schemefully_same=true}",
            out.to_debug_string()
        );
        // This one's schemefully_same is false.
        let out = SiteForCookies::from_wire(deps, &site("http://example.test"), false)
            .unwrap_or_default();
        assert!(out.is_null());
        assert_eq!(
            "SiteForCookies: {site=http://example.test; schemefully_same=false}",
            out.to_debug_string()
        );
    }

    /// `SiteForCookiesTest.SchemefulSite`.
    #[test]
    fn schemeful_site() {
        let deps = &Url::default();
        let graph = graph();
        for url in [
            "opaque.com",
            "http://a.com",
            "https://sub1.example.com:42/something",
            "https://a.com",
            "ws://a.com",
            "wss://a.com",
            "file://a.com",
            "file://folder1/folder2/file.txt",
            "file:///file.txt",
        ] {
            let origin = Origin::create(deps, &gurl(url));
            let from_origin = SiteForCookies::from_origin(deps, &graph, &origin);
            let schemeful_site = SchemefulSite::from_origin(deps, &graph, &origin);
            let from_schemeful_site = SiteForCookies::new(deps, schemeful_site);
            assert!(from_origin.is_equivalent(&from_schemeful_site));
            assert!(from_schemeful_site.is_equivalent(&from_origin));
        }
    }

    /// `SiteForCookiesTest.CompareWithFrameTreeSiteAndRevise`.
    #[test]
    fn compare_with_frame_tree_site_and_revise() {
        let deps = &Url::default();
        let graph = graph();
        let site = |url: &str| SchemefulSite::from_url(deps, &graph, &gurl(url));
        let secure_example = site("https://example.com");
        let insecure_example = site("http://example.com");
        let secure_other = site("https://other.com");
        let insecure_other = site("http://other.com");
        // Other scheme tests.
        let _scoped_registry = url_s2::url_util::ScopedSchemeRegistryForTests::new();
        url_s2::url_util::add_standard_scheme("other", SchemeType::WithHost)
            .expect("the scheme is added");
        let file_scheme = site("file:///C:/Users/Default/Pictures/photo.png");
        let file_scheme2 = site("file:///C:/file.txt");
        let other_scheme = site("other://");

        let mut candidate1 = SiteForCookies::new(deps, secure_example.clone());
        assert!(candidate1.compare_with_frame_tree_site_and_revise(&secure_example));
        assert!(!candidate1.site().opaque());
        assert!(candidate1.schemefully_same());

        let mut candidate2 = SiteForCookies::new(deps, secure_example.clone());
        assert!(candidate2.compare_with_frame_tree_site_and_revise(&insecure_example));
        assert!(!candidate2.site().opaque());
        assert!(!candidate2.schemefully_same());

        let mut candidate3 = SiteForCookies::new(deps, secure_example.clone());
        assert!(!candidate3.compare_with_frame_tree_site_and_revise(&secure_other));
        assert!(candidate3.site().opaque());

        // schemefully_same is N/A if the site() is opaque.
        let mut candidate4 = SiteForCookies::new(deps, secure_example.clone());
        assert!(!candidate4.compare_with_frame_tree_site_and_revise(&insecure_other));
        assert!(candidate4.site().opaque());

        // This function's check is bi-directional, so try reversed pairs too.
        let mut candidate2_reversed = SiteForCookies::new(deps, insecure_example.clone());
        assert!(candidate2_reversed.compare_with_frame_tree_site_and_revise(&secure_example));
        assert!(!candidate2_reversed.site().opaque());
        assert!(!candidate2_reversed.schemefully_same());

        let mut candidate3_reversed = SiteForCookies::new(deps, secure_other.clone());
        assert!(!candidate3_reversed.compare_with_frame_tree_site_and_revise(&secure_example));
        assert!(candidate3_reversed.site().opaque());

        let mut candidate4_reversed = SiteForCookies::new(deps, insecure_other.clone());
        assert!(!candidate4_reversed.compare_with_frame_tree_site_and_revise(&secure_example));
        assert!(candidate4_reversed.site().opaque());

        // Now try some different schemes.
        let mut candidate5 = SiteForCookies::new(deps, file_scheme.clone());
        assert!(candidate5.compare_with_frame_tree_site_and_revise(&file_scheme2));
        assert!(!candidate5.site().opaque());
        assert!(candidate5.schemefully_same());

        let mut candidate6 = SiteForCookies::new(deps, file_scheme.clone());
        assert!(!candidate6.compare_with_frame_tree_site_and_revise(&other_scheme));
        assert!(candidate6.site().opaque());

        let mut candidate5_reversed = SiteForCookies::new(deps, file_scheme2.clone());
        assert!(candidate5_reversed.compare_with_frame_tree_site_and_revise(&file_scheme));
        assert!(!candidate5_reversed.site().opaque());
        assert!(candidate5_reversed.schemefully_same());

        let mut candidate6_reversed = SiteForCookies::new(deps, other_scheme.clone());
        assert!(!candidate6_reversed.compare_with_frame_tree_site_and_revise(&file_scheme));
        assert!(candidate6_reversed.site().opaque());
    }

    /// `SiteForCookiesTest.CompareWithFrameTreeSiteAndReviseOpaque`.
    #[test]
    fn compare_with_frame_tree_site_and_revise_opaque() {
        let deps = &Url::default();
        let graph = graph();
        let opaque1 = Origin::new();
        let opaque2 = Origin::new();
        let opaque_site1 = SchemefulSite::from_origin(deps, &graph, &opaque1);
        let opaque_site2 = SchemefulSite::from_origin(deps, &graph, &opaque2);
        let example = SchemefulSite::from_url(deps, &graph, &gurl("https://example.com"));

        // Opaque origins are able to match on the frame comparison.
        let mut candidate1 = SiteForCookies::new(deps, opaque_site1.clone());
        assert!(candidate1.compare_with_frame_tree_site_and_revise(&opaque_site1));
        assert!(candidate1.site().opaque());
        assert_eq!(candidate1.site(), &opaque_site1);

        let mut candidate2 = SiteForCookies::new(deps, opaque_site1.clone());
        assert!(candidate2.compare_with_frame_tree_site_and_revise(&opaque_site2));
        assert!(candidate2.site().opaque());
        assert_eq!(candidate2.site(), &opaque_site1);

        // But if only one is opaque they won't match.
        let mut candidate3 = SiteForCookies::new(deps, example.clone());
        assert!(!candidate3.compare_with_frame_tree_site_and_revise(&opaque_site1));
        assert!(candidate3.site().opaque());
        assert_ne!(candidate3.site(), &opaque_site1);

        let mut candidate4 = SiteForCookies::new(deps, opaque_site1.clone());
        assert!(!candidate4.compare_with_frame_tree_site_and_revise(&example));
        assert!(candidate4.site().opaque());
        assert_eq!(candidate4.site(), &opaque_site1);
    }

    /// `SiteForCookiesTest.NotSchemefullySameEquivalent`.
    #[test]
    fn not_schemefully_same_equivalent() {
        let deps = &Url::default();
        let graph = graph();
        let mut first = SiteForCookies::from_url(deps, &graph, &gurl("https://www.example.com"));
        let mut second = SiteForCookies::from_url(deps, &graph, &gurl("https://www.example.com"));
        // Two sites match when they are the same.
        assert!(first.is_equivalent(&second));
        assert!(second.is_equivalent(&first));
        // They do not match when one schemefully_same flag is false.
        second.set_schemefully_same_for_testing(false);
        assert!(!first.is_equivalent(&second));
        assert!(!second.is_equivalent(&first));
        // They match when both flags are false, because both are null then.
        first.set_schemefully_same_for_testing(false);
        assert!(first.is_equivalent(&second));
        assert!(second.is_equivalent(&first));
    }

    /// `SiteForCookiesTest.SameScheme`: `mark_if_cross_scheme`.
    #[test]
    fn same_scheme() {
        let deps = &Url::default();
        let graph = graph();
        let cases = [
            ("http://a.com", "http://a.com", true),
            ("https://a.com", "https://a.com", true),
            ("ws://a.com", "ws://a.com", true),
            ("wss://a.com", "wss://a.com", true),
            ("https://a.com", "wss://a.com", true),
            ("wss://a.com", "https://a.com", true),
            ("http://a.com", "ws://a.com", true),
            ("ws://a.com", "http://a.com", true),
            ("file://a.com", "file://a.com", true),
            (
                "file://folder1/folder2/file.txt",
                "file://folder1/folder2/file.txt",
                true,
            ),
            ("ftp://a.com", "ftp://a.com", true),
            ("http://a.com", "file://a.com", false),
            ("ws://a.com", "wss://a.com", false),
            ("wss://a.com", "ws://a.com", false),
            ("https://a.com", "http://a.com", false),
            ("file://a.com", "https://a.com", false),
            ("https://a.com", "file://a.com", false),
            ("file://a.com", "ftp://a.com", false),
            ("ftp://a.com", "file://a.com", false),
        ];
        for (first, second, expected_value) in cases {
            let mut first_site = SiteForCookies::from_url(deps, &graph, &gurl(first));
            let second_site = SchemefulSite::from_url(deps, &graph, &gurl(second));
            assert!(!first_site.is_null());
            first_site.mark_if_cross_scheme(&second_site);
            assert_eq!(
                first_site.schemefully_same(),
                expected_value,
                "{first} {second}"
            );
        }
    }

    /// `SiteForCookiesTest.SameSchemeOpaque`.
    #[test]
    fn same_scheme_opaque() {
        let deps = &Url::default();
        let graph = graph();
        let not_opaque_secure = Origin::create(deps, &gurl("https://site.example"));
        let not_opaque_nonsecure = Origin::create(deps, &gurl("http://site.example"));
        // An opaque origin made from a tuple origin, and one from the default constructor.
        let opaque_origins = [
            not_opaque_secure.derive_new_opaque_origin(),
            not_opaque_nonsecure.derive_new_opaque_origin(),
            Origin::new(),
        ];
        for origin in opaque_origins {
            let mut secure_sfc = SiteForCookies::from_origin(deps, &graph, &not_opaque_secure);
            assert!(!secure_sfc.is_null());
            let mut nonsecure_sfc =
                SiteForCookies::from_origin(deps, &graph, &not_opaque_nonsecure);
            assert!(!nonsecure_sfc.is_null());
            let site = SchemefulSite::from_origin(deps, &graph, &origin);
            assert!(secure_sfc.schemefully_same());
            secure_sfc.mark_if_cross_scheme(&site);
            assert!(!secure_sfc.schemefully_same());
            assert!(nonsecure_sfc.schemefully_same());
            nonsecure_sfc.mark_if_cross_scheme(&site);
            assert!(!nonsecure_sfc.schemefully_same());
            let opaque_sfc = SiteForCookies::new(deps, site);
            assert!(opaque_sfc.is_null());
            // An implementation detail: the value does not matter for null sites.
            assert!(!nonsecure_sfc.schemefully_same());
        }
    }

    /// `SiteForCookiesTest.LessThan`.
    #[test]
    fn less_than() {
        let deps = &Url::default();
        let graph = graph();
        let first = SiteForCookies::from_url(deps, &graph, &gurl("https://example.com"));
        let second = SiteForCookies::from_url(deps, &graph, &gurl("https://examplelonger.com"));
        let third = SiteForCookies::from_url(deps, &graph, &gurl("https://examplelongerstill.com"));
        let null1 = SiteForCookies::default();
        let mut null2 =
            SiteForCookies::from_url(deps, &graph, &gurl("https://examplelongerstillstill.com"));
        null2.set_schemefully_same_for_testing(false);
        assert!(first.less_than(&second));
        assert!(second.less_than(&third));
        assert!(first.less_than(&third));
        assert!(null1.less_than(&first));
        assert!(null2.less_than(&first));
        assert!(!second.less_than(&first));
        assert!(!first.less_than(&null1));
        assert!(!first.less_than(&null2));
        assert!(!null1.less_than(&null2));
        assert!(!null2.less_than(&null1));
    }
}
