// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/visitedlink/core/visited_link.{h,cc}`.

use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s1::schemeful_site::SchemefulSite;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// `visitedlink::VisitedLink`: a link key of the form (link, top-level site,
/// frame origin).
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct VisitedLink {
    pub link_url: GURL,
    pub top_level_site: SchemefulSite,
    pub frame_origin: Origin,
}

impl VisitedLink {
    /// `MaybeCreateSelfLink`: the self-link version of this link, which is
    /// `<link_url, link_url, link_url>`. Returns `None` if the top-level
    /// origin and the frame origin are not equal, or if the self-link is not
    /// valid. Self-links are only for top-level frames and same-origin
    /// subframes, which keeps cross-site leaks out.
    pub fn maybe_create_self_link<D: UrlFunctions>(
        &self,
        deps: &D,
        graph: &dyn SuffixSet,
    ) -> Option<VisitedLink> {
        let top_level_origin = Origin::create(deps, &self.top_level_site.get_url(deps));
        if self.frame_origin != top_level_origin {
            return None;
        }
        let self_link = VisitedLink {
            link_url: self.link_url.clone(),
            top_level_site: SchemefulSite::from_url(deps, graph, &self.link_url),
            frame_origin: Origin::create(deps, &self.link_url),
        };
        if self_link.is_valid() {
            Some(self_link)
        } else {
            None
        }
    }

    /// `IsValid`: the URL is valid, and neither the site nor the frame origin
    /// is opaque.
    pub fn is_valid(&self) -> bool {
        self.link_url.is_valid() && !self.top_level_site.opaque() && !self.frame_origin.opaque()
    }
}

/// `CreatePseudoPartitionedLink`: a link whose site and frame origin come from
/// `url` itself.
pub fn create_pseudo_partitioned_link<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    url: &GURL,
) -> VisitedLink {
    VisitedLink {
        link_url: url.clone(),
        top_level_site: SchemefulSite::from_url(deps, graph, url),
        frame_origin: Origin::create(deps, url),
    }
}
