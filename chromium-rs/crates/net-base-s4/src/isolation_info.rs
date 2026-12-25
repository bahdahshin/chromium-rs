// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/isolation_info.h` and `net/base/isolation_info.cc`, in
//! part.
//!
//! Not ported here, because they need `net::SiteForCookies` methods that no
//! slice ports (`net/cookies/site_for_cookies.cc`), or the
//! `net/base/isolation_info.proto` messages, which `chromium-proto` does not
//! have: `CreateForInternalRequest`, `Deserialize`, `CreateIfConsistent`,
//! `CreateForRedirect`, `IsEqualForTesting`, `Serialize` and `DebugString`, and
//! the helpers they use. See the documentation of the crate.
//!
//! The C++ `DCHECK` that the constructor makes the info consistent is left out,
//! since it depends on those helpers.

use chromium_base::token::UnguessableToken;
use chromium_mojom::services::network::public::mojom::site_for_cookies::SiteForCookies;
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s1::url_util::{get_origin_relation, OriginRelation};
use net_base_s2::network_isolation_partition::NetworkIsolationPartition;
use net_base_s3::network_isolation_key::NetworkIsolationKey;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

use crate::network_anonymization_key::NetworkAnonymizationKey;

/// What kind of request an isolation info is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RequestType {
    /// A main frame navigation.
    MainFrame,
    /// A sub frame navigation.
    SubFrame,
    /// Any other request, such as a subresource request.
    #[default]
    Other,
}

/// How a frame is related to the top frame. Later variants are less related.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FrameAncestorRelation {
    /// The frame and the top frame have the same origin.
    SameOrigin,
    /// The frame and the top frame have the same site.
    SameSite,
    /// The frame and the top frame have different sites.
    CrossSite,
}

/// The isolation of a request: the top frame and the frame origins, and the keys
/// made from them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IsolationInfo {
    request_type: RequestType,
    top_frame_origin: Option<Origin>,
    frame_origin: Option<Origin>,
    frame_ancestor_relation: Option<FrameAncestorRelation>,
    site_for_cookies: SiteForCookies,
    network_isolation_key: NetworkIsolationKey,
    network_anonymization_key: NetworkAnonymizationKey,
}

impl IsolationInfo {
    /// Makes an empty isolation info. The C++ default constructor does this.
    pub fn new_empty() -> Self {
        Self::create_empty_with_partition(NetworkIsolationPartition::General)
    }

    /// Converts a frame ancestor relation from an origin relation. An unknown
    /// relation, which is `None`, stays `None`.
    pub fn origin_relation_to_frame_ancestor_relation(
        origin_relation_value: Option<OriginRelation>,
    ) -> Option<FrameAncestorRelation> {
        match origin_relation_value? {
            OriginRelation::SameOrigin => Some(FrameAncestorRelation::SameOrigin),
            OriginRelation::SameSite => Some(FrameAncestorRelation::SameSite),
            OriginRelation::CrossSite => Some(FrameAncestorRelation::CrossSite),
        }
    }

    /// Computes the frame ancestor relation for a frame, given the one so far.
    ///
    /// A `CrossSite` relation stays as it is. The result is the less related of
    /// the two relations, which is the larger value.
    pub fn compute_new_frame_ancestor_relation<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        cur_relation: Option<FrameAncestorRelation>,
        frame_origin: &Origin,
        top_frame_origin: &Origin,
    ) -> Option<FrameAncestorRelation> {
        let cur_relation = cur_relation?;
        // A value of `CrossSite` cannot be superseded, so skip the computation.
        if cur_relation == FrameAncestorRelation::CrossSite {
            return Some(FrameAncestorRelation::CrossSite);
        }
        let new_relation = Self::origin_relation_to_frame_ancestor_relation(Some(
            get_origin_relation(deps, graph, frame_origin, top_frame_origin),
        ));
        // The C++ checks that the new relation exists. The origin relation is
        // always one of the three values, so it does.
        match new_relation {
            Some(new_relation) => Some(cur_relation.max(new_relation)),
            None => Some(cur_relation),
        }
    }

    /// The name of a frame ancestor relation, for logs.
    pub fn frame_ancestor_relation_string(
        frame_ancestor_relation: FrameAncestorRelation,
    ) -> &'static str {
        match frame_ancestor_relation {
            FrameAncestorRelation::SameOrigin => "same-origin",
            FrameAncestorRelation::SameSite => "same-site",
            FrameAncestorRelation::CrossSite => "cross-site",
        }
    }

    /// Makes an isolation info that is transient, with an opaque origin and an
    /// optional nonce.
    pub fn create_transient<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        nonce: Option<UnguessableToken>,
    ) -> Self {
        // An opaque origin, as `url::Origin()` makes.
        let opaque_origin = Origin::default();
        Self::new(
            deps,
            graph,
            RequestType::Other,
            Some(opaque_origin.clone()),
            Some(opaque_origin),
            SiteForCookies::default(),
            nonce,
            NetworkIsolationPartition::General,
            None,
        )
    }

    /// Makes an empty isolation info with a partition.
    pub fn create_empty_with_partition(
        network_isolation_partition: NetworkIsolationPartition,
    ) -> Self {
        let network_isolation_key =
            NetworkIsolationKey::create_empty_with_partition(network_isolation_partition);
        let network_anonymization_key =
            NetworkAnonymizationKey::create_from_network_isolation_key(&network_isolation_key);
        Self {
            request_type: RequestType::Other,
            top_frame_origin: None,
            frame_origin: None,
            frame_ancestor_relation: None,
            site_for_cookies: SiteForCookies::default(),
            network_isolation_key,
            network_anonymization_key,
        }
    }

    /// Creates an isolation info, as `IsolationInfo::Create`.
    ///
    /// A main frame request without a frame ancestor relation gets
    /// `SameOrigin`.
    #[allow(clippy::too_many_arguments)]
    pub fn create<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        request_type: RequestType,
        top_frame_origin: Origin,
        frame_origin: Origin,
        site_for_cookies: SiteForCookies,
        nonce: Option<UnguessableToken>,
        network_isolation_partition: NetworkIsolationPartition,
        frame_ancestor_relation: Option<FrameAncestorRelation>,
    ) -> Self {
        // In C++, callers should pass a consistent value (crbug.com/420876079).
        let frame_ancestor_relation = match (request_type, frame_ancestor_relation) {
            (RequestType::MainFrame, None) => Some(FrameAncestorRelation::SameOrigin),
            (_, relation) => relation,
        };
        Self::new(
            deps,
            graph,
            request_type,
            Some(top_frame_origin),
            Some(frame_origin),
            site_for_cookies,
            nonce,
            network_isolation_partition,
            frame_ancestor_relation,
        )
    }

    /// Makes an isolation info from the parts of a network anonymization key.
    ///
    /// The name keeps the C++ name, which says that the info is partial.
    pub fn do_not_use_create_partial_from_nak<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) -> Self {
        let Some(top_frame_site) = network_anonymization_key.get_top_frame_site() else {
            return Self::create_empty_with_partition(
                network_anonymization_key.network_isolation_partition(),
            );
        };
        let top_frame_origin = top_frame_site.internal_value().clone();
        // A cross-site key gets an empty origin as the frame origin, which is
        // cross-site with the top frame origin. Otherwise the top frame origin is
        // used for the frame.
        let frame_origin = if network_anonymization_key.is_cross_site() {
            Origin::default()
        } else {
            top_frame_origin.clone()
        };
        Self::create(
            deps,
            graph,
            RequestType::Other,
            top_frame_origin,
            frame_origin,
            SiteForCookies::default(),
            network_anonymization_key.get_nonce().copied(),
            network_anonymization_key.network_isolation_partition(),
            None,
        )
    }

    /// Makes an isolation info with the top frame, the frame, the site for
    /// cookies, the nonce and the partition, as the C++ constructor does.
    ///
    /// The keys are made from the origins. A zero nonce is refused by
    /// `NetworkIsolationKey`, and the key is then empty with the partition.
    /// The C++ constructor does not allow that case.
    #[allow(clippy::too_many_arguments)]
    fn new<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        request_type: RequestType,
        top_frame_origin: Option<Origin>,
        frame_origin: Option<Origin>,
        site_for_cookies: SiteForCookies,
        nonce: Option<UnguessableToken>,
        network_isolation_partition: NetworkIsolationPartition,
        frame_ancestor_relation: Option<FrameAncestorRelation>,
    ) -> Self {
        let network_isolation_key = match &top_frame_origin {
            None => NetworkIsolationKey::create_empty_with_partition(network_isolation_partition),
            Some(top) => {
                // The C++ dereferences `frame_origin`, which callers always set
                // when there is a top frame origin.
                let frame = frame_origin.as_ref().unwrap_or(top);
                let top_site =
                    net_base_s1::schemeful_site::SchemefulSite::from_origin(deps, graph, top);
                let frame_site =
                    net_base_s1::schemeful_site::SchemefulSite::from_origin(deps, graph, frame);
                NetworkIsolationKey::new(top_site, frame_site, nonce, network_isolation_partition)
                    .unwrap_or_else(|| {
                        NetworkIsolationKey::create_empty_with_partition(
                            network_isolation_partition,
                        )
                    })
            }
        };
        let network_anonymization_key =
            NetworkAnonymizationKey::create_from_network_isolation_key(&network_isolation_key);
        Self {
            request_type,
            top_frame_origin,
            frame_origin,
            frame_ancestor_relation,
            site_for_cookies,
            network_isolation_key,
            network_anonymization_key,
        }
    }

    /// The kind of request.
    pub fn request_type(&self) -> RequestType {
        self.request_type
    }

    /// The relation of the frame to the top frame, if known.
    pub fn frame_ancestor_relation(&self) -> Option<FrameAncestorRelation> {
        self.frame_ancestor_relation
    }

    /// Whether this is a main frame request.
    pub fn is_main_frame_request(&self) -> bool {
        RequestType::MainFrame == self.request_type()
    }

    /// Whether this is a main frame request without a nonce.
    pub fn is_outermost_main_frame_request(&self) -> bool {
        self.is_main_frame_request() && self.nonce().is_none()
    }

    /// Whether there is no top frame origin.
    pub fn is_empty(&self) -> bool {
        self.top_frame_origin.is_none()
    }

    /// The top frame origin, if any.
    pub fn top_frame_origin(&self) -> Option<&Origin> {
        self.top_frame_origin.as_ref()
    }

    /// The frame origin, if any.
    pub fn frame_origin(&self) -> Option<&Origin> {
        self.frame_origin.as_ref()
    }

    /// The network isolation key.
    pub fn network_isolation_key(&self) -> &NetworkIsolationKey {
        &self.network_isolation_key
    }

    /// The network anonymization key.
    pub fn network_anonymization_key(&self) -> &NetworkAnonymizationKey {
        &self.network_anonymization_key
    }

    /// The nonce, which is the nonce of the network isolation key.
    pub fn nonce(&self) -> Option<&UnguessableToken> {
        self.network_isolation_key.get_nonce()
    }

    /// The network isolation partition.
    pub fn get_network_isolation_partition(&self) -> NetworkIsolationPartition {
        self.network_isolation_key.get_network_isolation_partition()
    }

    /// The site for cookies.
    pub fn site_for_cookies(&self) -> &SiteForCookies {
        &self.site_for_cookies
    }
}
