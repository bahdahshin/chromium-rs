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
