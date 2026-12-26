// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/isolation_info.h` and `net/base/isolation_info.cc`.
//!
//! The protocol buffer of `isolation_info.proto` is read and written with the
//! types of `chromium-proto`. The `SiteForCookies` of `net/cookies` is in
//! `net-cookies-s2`. The C++ `DCHECK`s of the constructor and of
//! `CreateForRedirect` are left out, as they are debug checks.

use chromium_base::token::UnguessableToken;
use chromium_proto::net::base::isolation_info as proto;
use chromium_proto::wire::Message;
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s1::url_util::{get_origin_relation, OriginRelation};
use net_base_s2::network_isolation_partition::{
    network_isolation_partition_from_int, NetworkIsolationPartition,
};
use net_base_s3::network_isolation_key::NetworkIsolationKey;
use net_cookies_s2::site_for_cookies::SiteForCookies;
use url_s2::gurl::GURL;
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
/// made from them. There is no `PartialEq`, as the C++ class has no `operator==`:
/// use [`IsolationInfo::is_equal_for_testing`].
#[derive(Clone, Debug)]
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

/// `RequestType` as the number of the protocol buffer.
fn request_type_number(request_type: RequestType) -> i32 {
    match request_type {
        RequestType::MainFrame => 0,
        RequestType::SubFrame => 1,
        RequestType::Other => 2,
    }
}

/// `RequestType` from its number. `None` for a number that is not listed.
fn request_type_from_number(number: i32) -> Option<RequestType> {
    match number {
        0 => Some(RequestType::MainFrame),
        1 => Some(RequestType::SubFrame),
        2 => Some(RequestType::Other),
        _ => None,
    }
}

/// `SerializeFrameAncestorRelation`.
fn serialize_frame_ancestor_relation(
    frame_ancestor_relation: FrameAncestorRelation,
) -> proto::FrameAncestorRelation {
    match frame_ancestor_relation {
        FrameAncestorRelation::SameOrigin => proto::FrameAncestorRelation::SAME_ORIGIN,
        FrameAncestorRelation::SameSite => proto::FrameAncestorRelation::SAME_SITE,
        FrameAncestorRelation::CrossSite => proto::FrameAncestorRelation::CROSS_SITE,
    }
}

/// `DeserializeFrameAncestorRelation`. A value that is not listed gives `None`,
/// where the C++ switch has no case.
fn deserialize_frame_ancestor_relation(
    serialized: &proto::IsolationInfo,
) -> Option<FrameAncestorRelation> {
    match serialized.frame_ancestor_relation? {
        proto::FrameAncestorRelation::SAME_ORIGIN => Some(FrameAncestorRelation::SameOrigin),
        proto::FrameAncestorRelation::SAME_SITE => Some(FrameAncestorRelation::SameSite),
        proto::FrameAncestorRelation::CROSS_SITE => Some(FrameAncestorRelation::CrossSite),
        _ => None,
    }
}

/// `ValidateSameSite`: whether `origin` is consistent with `site_for_cookies`.
fn validate_same_site<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    origin: &Origin,
    site_for_cookies: &SiteForCookies,
) -> bool {
    // If not sending SameSite cookies, or sending them for a non-scheme, all
    // origins are consistent.
    if site_for_cookies.is_null() || !matches!(site_for_cookies.scheme(), b"http" | b"https") {
        return true;
    }
    // Opaque origins must not send cookies.
    if origin.opaque() {
        return false;
    }
    site_for_cookies.is_first_party(deps, graph, &origin.get_url(deps))
}

/// `IsConsistent`: whether these values are consistent. See
/// `IsolationInfo::Create` for what consistent means. The values of the
/// default-constructed info are consistent too.
#[allow(clippy::too_many_arguments)]
fn is_consistent<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    request_type: RequestType,
    top_frame_origin: Option<&Origin>,
    frame_origin: Option<&Origin>,
    site_for_cookies: &SiteForCookies,
    nonce: Option<&UnguessableToken>,
    frame_ancestor_relation: Option<FrameAncestorRelation>,
) -> bool {
    // The default-constructed case.
    let Some(top_frame_origin) = top_frame_origin else {
        return request_type == RequestType::Other
            && frame_origin.is_none()
            && nonce.is_none()
            && site_for_cookies.is_null();
    };

    // As long as there is a top frame origin, the site for cookies must be
    // consistent with it.
    if !validate_same_site(deps, graph, top_frame_origin, site_for_cookies) {
        return false;
    }

    // There must be a frame origin.
    let Some(frame_origin) = frame_origin else {
        return false;
    };
    match request_type {
        RequestType::MainFrame => {
            if frame_ancestor_relation != Some(FrameAncestorRelation::SameOrigin) {
                return false;
            }
        }
        // For subframe navigations, the subframe's origin may not be consistent
        // with the site for cookies, so SameSite cookies may be sent if there is
        // a redirect to the site of the main frame.
        RequestType::SubFrame => {}
        RequestType::Other => {
            // The frame ancestor relation must be consistent with the frame origin
            // and the top frame origin. Only subresource requests have it.
            if let Some(relation) = frame_ancestor_relation {
                let origin_relation =
                    IsolationInfo::origin_relation_to_frame_ancestor_relation(Some(
                        get_origin_relation(deps, graph, top_frame_origin, frame_origin),
                    ));
                if relation != FrameAncestorRelation::CrossSite && Some(relation) < origin_relation
                {
                    return false;
                }
            }
            // The site for cookies must be consistent with the frame origin too.
            return validate_same_site(deps, graph, frame_origin, site_for_cookies);
        }
    }
    true
}

impl IsolationInfo {
    /// `CreateForInternalRequest`: an info for a request that is made by the
    /// browser for `top_frame_origin`.
    pub fn create_for_internal_request<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        top_frame_origin: &Origin,
    ) -> Self {
        Self::new(
            deps,
            graph,
            RequestType::Other,
            Some(top_frame_origin.clone()),
            Some(top_frame_origin.clone()),
            SiteForCookies::from_origin(deps, graph, top_frame_origin),
            None,
            NetworkIsolationPartition::General,
            None,
        )
    }

    /// `CreateIfConsistent`: the info, if these values are consistent. A main
    /// frame request without a frame ancestor relation gets `SameOrigin`.
    #[allow(clippy::too_many_arguments)]
    pub fn create_if_consistent<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        request_type: RequestType,
        top_frame_origin: Option<Origin>,
        frame_origin: Option<Origin>,
        site_for_cookies: SiteForCookies,
        nonce: Option<UnguessableToken>,
        network_isolation_partition: NetworkIsolationPartition,
        frame_ancestor_relation: Option<FrameAncestorRelation>,
    ) -> Option<Self> {
        // In C++, callers should pass a consistent value (crbug.com/420876079).
        let frame_ancestor_relation = match (request_type, frame_ancestor_relation) {
            (RequestType::MainFrame, None) => Some(FrameAncestorRelation::SameOrigin),
            (_, relation) => relation,
        };
        if !is_consistent(
            deps,
            graph,
            request_type,
            top_frame_origin.as_ref(),
            frame_origin.as_ref(),
            &site_for_cookies,
            nonce.as_ref(),
            frame_ancestor_relation,
        ) {
            return None;
        }
        Some(Self::new(
            deps,
            graph,
            request_type,
            top_frame_origin,
            frame_origin,
            site_for_cookies,
            nonce,
            network_isolation_partition,
            frame_ancestor_relation,
        ))
    }

    /// `CreateForRedirect`: the info for a redirect of this request to
    /// `new_origin`.
    ///
    /// A subresource request keeps its info. A subframe request takes the new
    /// origin as its frame origin. A main frame request takes the new origin as
    /// its top frame and frame origin. Its site for cookies is the site of the
    /// new origin if `update_first_party_url_on_redirect` is set. Otherwise it is
    /// kept if it is still consistent with the new origin, and cleared if not.
    pub fn create_for_redirect<D: UrlFunctions>(
        &self,
        deps: &D,
        graph: &dyn SuffixSet,
        new_origin: &Origin,
        update_first_party_url_on_redirect: bool,
    ) -> Self {
        match self.request_type {
            RequestType::Other => return self.clone(),
            RequestType::SubFrame => {
                return Self::new(
                    deps,
                    graph,
                    RequestType::SubFrame,
                    self.top_frame_origin.clone(),
                    Some(new_origin.clone()),
                    self.site_for_cookies.clone(),
                    self.nonce().copied(),
                    self.get_network_isolation_partition(),
                    self.frame_ancestor_relation,
                );
            }
            RequestType::MainFrame => {}
        }

        let new_site_for_cookies = if update_first_party_url_on_redirect {
            SiteForCookies::from_origin(deps, graph, new_origin)
        } else if validate_same_site(deps, graph, new_origin, &self.site_for_cookies) {
            self.site_for_cookies.clone()
        } else {
            SiteForCookies::default()
        };

        Self::new(
            deps,
            graph,
            RequestType::MainFrame,
            Some(new_origin.clone()),
            Some(new_origin.clone()),
            new_site_for_cookies,
            self.nonce().copied(),
            self.get_network_isolation_partition(),
            Some(FrameAncestorRelation::SameOrigin),
        )
    }

    /// `IsEqualForTesting`: whether both infos have the same values. The site
    /// for cookies is compared with `is_equivalent`.
    pub fn is_equal_for_testing(&self, other: &Self) -> bool {
        self.request_type == other.request_type
            && self.top_frame_origin == other.top_frame_origin
            && self.frame_origin == other.frame_origin
            && self.network_isolation_key == other.network_isolation_key
            && self.network_anonymization_key == other.network_anonymization_key
            && self.nonce() == other.nonce()
            && self.site_for_cookies.is_equivalent(&other.site_for_cookies)
            && self.frame_ancestor_relation == other.frame_ancestor_relation
    }

    /// `Serialize`: the protocol buffer of this info. Empty for a transient info,
    /// which is not stored.
    pub fn serialize<D: UrlFunctions>(&self, deps: &D) -> Vec<u8> {
        if self.network_isolation_key.is_transient() {
            return Vec::new();
        }

        let partition = self.get_network_isolation_partition();
        let info = proto::IsolationInfo {
            request_type: Some(request_type_number(self.request_type)),
            top_frame_origin: self
                .top_frame_origin
                .as_ref()
                .map(|origin| String::from_utf8_lossy(&origin.serialize()).into_owned()),
            frame_origin: self
                .frame_origin
                .as_ref()
                .map(|origin| String::from_utf8_lossy(&origin.serialize()).into_owned()),
            // The partition defaults to `General` when it is not in the buffer.
            network_isolation_partition: (partition != NetworkIsolationPartition::General)
                .then_some(partition as i32),
            site_for_cookies: Some(
                String::from_utf8_lossy(self.site_for_cookies.representative_url(deps).spec())
                    .into_owned(),
            ),
            frame_ancestor_relation: self
                .frame_ancestor_relation
                .map(serialize_frame_ancestor_relation),
            ..Default::default()
        };
        info.encode()
    }

    /// `Deserialize`: the info that `serialize` made, if the buffer is valid and
    /// its values are consistent.
    pub fn deserialize<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        serialized: &[u8],
    ) -> Option<Self> {
        let proto = proto::IsolationInfo::decode(serialized).ok()?;

        let top_frame_origin = proto
            .top_frame_origin
            .as_ref()
            .map(|origin| Origin::create(deps, &GURL::from_bytes(deps, origin.as_bytes())));
        let frame_origin = proto
            .frame_origin
            .as_ref()
            .map(|origin| Origin::create(deps, &GURL::from_bytes(deps, origin.as_bytes())));

        let mut network_isolation_partition = NetworkIsolationPartition::General;
        if let Some(number) = proto.network_isolation_partition {
            network_isolation_partition = network_isolation_partition_from_int(number)?;
        }

        let request_type = request_type_from_number(proto.request_type.unwrap_or(0))?;

        let site_url = GURL::from_bytes(
            deps,
            proto.site_for_cookies.as_deref().unwrap_or("").as_bytes(),
        );
        Self::create_if_consistent(
            deps,
            graph,
            request_type,
            top_frame_origin,
            frame_origin,
            SiteForCookies::from_url(deps, graph, &site_url),
            None,
            network_isolation_partition,
            deserialize_frame_ancestor_relation(&proto),
        )
    }

    /// `DebugString`: the values of this info, for logs.
    pub fn debug_string(&self) -> String {
        let mut s = String::new();
        s.push_str("request_type: ");
        s.push_str(match self.request_type {
            RequestType::MainFrame => "kMainFrame",
            RequestType::SubFrame => "kSubFrame",
            RequestType::Other => "kOther",
        });

        s.push_str("; top_frame_origin: ");
        match &self.top_frame_origin {
            Some(origin) => s.push_str(&String::from_utf8_lossy(&origin.get_debug_string(true))),
            None => s.push_str("(none)"),
        }

        s.push_str("; frame_origin: ");
        match &self.frame_origin {
            Some(origin) => s.push_str(&String::from_utf8_lossy(&origin.get_debug_string(true))),
            None => s.push_str("(none)"),
        }

        s.push_str("; network_anonymization_key: ");
        s.push_str(&self.network_anonymization_key.to_debug_string());

        s.push_str("; network_isolation_key: ");
        s.push_str(&self.network_isolation_key.to_debug_string());

        s.push_str("; nonce: ");
        match self.nonce() {
            Some(nonce) => s.push_str(&nonce.to_string()),
            None => s.push_str("(none)"),
        }

        s.push_str("; site_for_cookies: ");
        s.push_str(&self.site_for_cookies.to_debug_string());

        s.push_str("; frame_ancestor_relation: ");
        match self.frame_ancestor_relation {
            Some(relation) => s.push_str(Self::frame_ancestor_relation_string(relation)),
            None => s.push_str("(none)"),
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::collections::BTreeSet;

    use chromium_base::token::Random;
    use chromium_proto::net::base::isolation_info as proto;
    use chromium_proto::wire::Message;
    use net_base_s1::registry_controlled_domain::RuleList;
    use net_base_s1::schemeful_site::SchemefulSite;
    use net_base_s2::network_isolation_partition::NetworkIsolationPartition as Nip;
    use url_4::scheme_registry::SchemeType;
    use url_parse_s1::{gurl, Url};
    use url_s2::url_util::{add_standard_scheme, ScopedSchemeRegistryForTests};

    use super::*;
    use crate::network_anonymization_key::NetworkAnonymizationKey;

    /// A random number source that counts up, so that every token is new.
    struct Counter(Cell<u64>);

    impl Random for Counter {
        fn next_u64(&self) -> u64 {
            let value = self.0.get() + 1;
            self.0.set(value);
            value
        }
    }

    /// The fixture of `IsolationInfoTest`.
    struct Fixture {
        deps: Url<'static>,
        graph: RuleList,
        origin1: Origin,
        site1: Origin,
        origin2: Origin,
        origin3: Origin,
        opaque_origin: Origin,
        nonce1: UnguessableToken,
    }

    impl Fixture {
        fn new() -> Self {
            let deps = Url::default();
            let graph = RuleList::new(&[], &[]);
            let rng = Counter(Cell::new(0));
            let origin = |spec: &str| Origin::create(&deps, &gurl(spec));
            let nonce1 = UnguessableToken::create(&rng);
            Self {
                origin1: origin("https://a.foo.test"),
                site1: origin("https://foo.test"),
                origin2: origin("https://b.bar.test"),
                origin3: origin("https://c.baz.test"),
                opaque_origin: Origin::default(),
                nonce1,
                deps,
                graph,
            }
        }

        fn sfc(&self, origin: &Origin) -> SiteForCookies {
            SiteForCookies::from_origin(&self.deps, &self.graph, origin)
        }

        fn url_of(&self, origin: &Origin) -> GURL {
            origin.get_url(&self.deps)
        }

        fn first_party(&self, sfc: &SiteForCookies, url: &GURL) -> bool {
            sfc.is_first_party(&self.deps, &self.graph, url)
        }

        /// `IsolationInfo::Create` with the defaults of the C++ overload.
        fn create(
            &self,
            request_type: RequestType,
            top: &Origin,
            frame: &Origin,
            sfc: SiteForCookies,
        ) -> IsolationInfo {
            IsolationInfo::create(
                &self.deps,
                &self.graph,
                request_type,
                top.clone(),
                frame.clone(),
                sfc,
                None,
                Nip::General,
                None,
            )
        }

        /// `IsolationInfo::Create` with every argument.
        #[allow(clippy::too_many_arguments)]
        fn create_full(
            &self,
            request_type: RequestType,
            top: &Origin,
            frame: &Origin,
            sfc: SiteForCookies,
            nonce: Option<UnguessableToken>,
            partition: Nip,
            far: Option<FrameAncestorRelation>,
        ) -> IsolationInfo {
            IsolationInfo::create(
                &self.deps,
                &self.graph,
                request_type,
                top.clone(),
                frame.clone(),
                sfc,
                nonce,
                partition,
                far,
            )
        }

        /// `IsolationInfo::CreateIfConsistent`.
        #[allow(clippy::too_many_arguments)]
        fn create_if_consistent(
            &self,
            request_type: RequestType,
            top: Option<&Origin>,
            frame: Option<&Origin>,
            sfc: SiteForCookies,
            nonce: Option<UnguessableToken>,
            partition: Nip,
            far: Option<FrameAncestorRelation>,
        ) -> Option<IsolationInfo> {
            IsolationInfo::create_if_consistent(
                &self.deps,
                &self.graph,
                request_type,
                top.cloned(),
                frame.cloned(),
                sfc,
                nonce,
                partition,
                far,
            )
        }

        fn create_transient(&self, nonce: Option<UnguessableToken>) -> IsolationInfo {
            IsolationInfo::create_transient(&self.deps, &self.graph, nonce)
        }

        fn create_for_internal_request(&self, top: &Origin) -> IsolationInfo {
            IsolationInfo::create_for_internal_request(&self.deps, &self.graph, top)
        }

        fn redirect(
            &self,
            info: &IsolationInfo,
            new_origin: &Origin,
            update_first_party_url_on_redirect: bool,
        ) -> IsolationInfo {
            info.create_for_redirect(
                &self.deps,
                &self.graph,
                new_origin,
                update_first_party_url_on_redirect,
            )
        }

        fn deserialize(&self, serialized: &[u8]) -> Option<IsolationInfo> {
            IsolationInfo::deserialize(&self.deps, &self.graph, serialized)
        }

        fn serialize(&self, info: &IsolationInfo) -> Vec<u8> {
            info.serialize(&self.deps)
        }

        /// `DuplicateAndCompare`.
        fn duplicate_and_compare(&self, info: &IsolationInfo) {
            let duplicate = self
                .create_if_consistent(
                    info.request_type(),
                    info.top_frame_origin(),
                    info.frame_origin(),
                    info.site_for_cookies().clone(),
                    info.nonce().copied(),
                    info.get_network_isolation_partition(),
                    info.frame_ancestor_relation(),
                )
                .expect("the duplicate is consistent");
            assert!(info.is_equal_for_testing(&duplicate));
        }
    }

    fn cache_key(info: &IsolationInfo) -> Option<String> {
        info.network_isolation_key().to_cache_key_string()
    }

    fn some(text: &str) -> Option<String> {
        Some(text.to_string())
    }

    #[test]
    fn debug_string() {
        let f = Fixture::new();
        let nonce = f.nonce1;
        let mut info = f.create_full(
            RequestType::SubFrame,
            &f.origin1,
            &f.origin2,
            f.sfc(&f.origin1),
            Some(nonce),
            Nip::General,
            None,
        );
        let mut parts = vec![
            "request_type: kSubFrame; top_frame_origin: https://a.foo.test; ".to_string(),
            "frame_origin: https://b.bar.test; ".to_string(),
            "network_anonymization_key: ".to_string(),
            info.network_anonymization_key().to_debug_string(),
            "; network_isolation_key: ".to_string(),
            info.network_isolation_key().to_debug_string(),
            "; nonce: ".to_string(),
            nonce.to_string(),
            "; site_for_cookies: SiteForCookies: {site=https://foo.test; schemefully_same=true}"
                .to_string(),
            "; frame_ancestor_relation: (none)".to_string(),
        ];
        assert_eq!(info.debug_string(), parts.concat());

        // Check again with a non-null frame_ancestor_relation.
        parts.pop();
        parts.push("; frame_ancestor_relation: cross-site".to_string());
        info = f.create_full(
            RequestType::SubFrame,
            &f.origin1,
            &f.origin2,
            f.sfc(&f.origin1),
            Some(nonce),
            Nip::General,
            Some(FrameAncestorRelation::CrossSite),
        );
        assert_eq!(info.debug_string(), parts.concat());
    }

    #[test]
    fn request_type_main_frame() {
        let f = Fixture::new();
        let info = f.create(
            RequestType::MainFrame,
            &f.origin1,
            &f.origin1,
            f.sfc(&f.origin1),
        );
        assert_eq!(info.request_type(), RequestType::MainFrame);
        assert_eq!(info.top_frame_origin(), Some(&f.origin1));
        assert_eq!(info.frame_origin(), Some(&f.origin1));
        assert_eq!(cache_key(&info), some("https://foo.test https://foo.test"));
        assert!(!info.network_isolation_key().is_empty());
        assert!(!info.network_isolation_key().is_transient());
        assert!(f.first_party(info.site_for_cookies(), &f.url_of(&f.origin1)));
        assert!(info.nonce().is_none());
        assert!(info.is_main_frame_request());
        assert!(info.is_outermost_main_frame_request());
        f.duplicate_and_compare(&info);

        let redirected = f.redirect(&info, &f.origin3, true);
        assert_eq!(redirected.request_type(), RequestType::MainFrame);
        assert_eq!(redirected.top_frame_origin(), Some(&f.origin3));
        assert_eq!(redirected.frame_origin(), Some(&f.origin3));
        assert!(!redirected.network_isolation_key().is_empty());
        assert!(!redirected.network_isolation_key().is_transient());
        assert_eq!(
            cache_key(&redirected),
            some("https://baz.test https://baz.test")
        );
        assert!(f.first_party(redirected.site_for_cookies(), &f.url_of(&f.origin3)));
        assert!(redirected.nonce().is_none());
        assert!(redirected.is_main_frame_request());
        assert!(redirected.is_outermost_main_frame_request());
    }

    #[test]
    fn request_type_main_frame_null_site_for_cookies_updated_on_redirect() {
        // A top-level navigation starting from an opaque origin starts with a null
        // SiteForCookies, and updates it to the destination origin on redirect to an
        // HTTP(S) URL.
        let f = Fixture::new();
        let info = f.create(
            RequestType::MainFrame,
            &f.opaque_origin,
            &f.opaque_origin,
            SiteForCookies::default(),
        );
        assert!(info.site_for_cookies().is_null());
        f.duplicate_and_compare(&info);

        let redirected = f.redirect(&info, &f.origin3, true);
        assert_eq!(redirected.request_type(), RequestType::MainFrame);
        assert_eq!(redirected.top_frame_origin(), Some(&f.origin3));
        assert_eq!(redirected.frame_origin(), Some(&f.origin3));
        assert_eq!(
            cache_key(&redirected),
            some("https://baz.test https://baz.test")
        );
        assert!(f.first_party(redirected.site_for_cookies(), &f.url_of(&f.origin3)));
        f.duplicate_and_compare(&redirected);
    }

    #[test]
    fn request_type_main_frame_null_site_for_cookies_not_updated_on_redirect() {
        // Restricted cross-origin main-frame prefetches start with a null
        // SiteForCookies and must keep it null across redirects.
        let f = Fixture::new();
        let null_sfc_info = f.create(
            RequestType::MainFrame,
            &f.origin1,
            &f.origin1,
            SiteForCookies::default(),
        );
        f.duplicate_and_compare(&null_sfc_info);
        let redirected = f.redirect(&null_sfc_info, &f.origin3, false);
        assert_eq!(redirected.request_type(), RequestType::MainFrame);
        assert_eq!(redirected.top_frame_origin(), Some(&f.origin3));
        assert_eq!(redirected.frame_origin(), Some(&f.origin3));
        assert_eq!(
            cache_key(&redirected),
            some("https://baz.test https://baz.test")
        );
        assert!(redirected.site_for_cookies().is_null());
        f.duplicate_and_compare(&redirected);
    }

    #[test]
    fn request_type_main_frame_same_site_redirect_preserves_site_for_cookies() {
        let f = Fixture::new();
        let info = f.create(
            RequestType::MainFrame,
            &f.origin1,
            &f.origin1,
            f.sfc(&f.origin1),
        );
        let redirected = f.redirect(&info, &f.site1, false);
        assert_eq!(redirected.top_frame_origin(), Some(&f.site1));
        assert_eq!(redirected.frame_origin(), Some(&f.site1));
        assert!(f.first_party(redirected.site_for_cookies(), &f.url_of(&f.site1)));
        f.duplicate_and_compare(&redirected);
    }

    #[test]
    fn request_type_main_frame_cross_site_redirect_clears_site_for_cookies() {
        let f = Fixture::new();
        let info = f.create(
            RequestType::MainFrame,
            &f.origin1,
            &f.origin1,
            f.sfc(&f.origin1),
        );
        let redirected = f.redirect(&info, &f.origin3, false);
        assert_eq!(redirected.top_frame_origin(), Some(&f.origin3));
        assert_eq!(redirected.frame_origin(), Some(&f.origin3));
        assert!(redirected.site_for_cookies().is_null());
        f.duplicate_and_compare(&redirected);
    }

    #[test]
    fn request_type_main_frame_cross_scheme_redirect_clears_site_for_cookies() {
        let f = Fixture::new();
        let http_origin = Origin::create(&f.deps, &gurl("http://a.foo.test"));
        let info = f.create(
            RequestType::MainFrame,
            &http_origin,
            &http_origin,
            f.sfc(&http_origin),
        );
        let redirected = f.redirect(&info, &f.origin1, false);
        assert_eq!(redirected.top_frame_origin(), Some(&f.origin1));
        assert_eq!(redirected.frame_origin(), Some(&f.origin1));
        assert!(redirected.site_for_cookies().is_null());
        f.duplicate_and_compare(&redirected);
    }

    #[test]
    fn request_type_main_frame_opaque_origin_redirect_clears_site_for_cookies() {
        let f = Fixture::new();
        let info = f.create(
            RequestType::MainFrame,
            &f.origin1,
            &f.origin1,
            f.sfc(&f.origin1),
        );
        let redirected = f.redirect(&info, &f.opaque_origin, false);
        assert!(redirected.top_frame_origin().is_some_and(Origin::opaque));
        assert!(redirected.frame_origin().is_some_and(Origin::opaque));
        assert!(redirected.network_isolation_key().is_transient());
        assert!(redirected.site_for_cookies().is_null());
        f.duplicate_and_compare(&redirected);
    }

    #[test]
    fn request_type_main_frame_custom_scheme_redirect_preserves_site_for_cookies() {
        let _registry = ScopedSchemeRegistryForTests::new();
        add_standard_scheme("foo", SchemeType::WithHost).expect("the scheme is added");
        let f = Fixture::new();
        let custom_origin_url = gurl("foo://a.foo.com");
        let custom_origin = Origin::create(&f.deps, &custom_origin_url);
        let info = f.create(
            RequestType::MainFrame,
            &custom_origin,
            &custom_origin,
            f.sfc(&custom_origin),
        );
        let redirected = f.redirect(&info, &f.origin1, false);
        assert_eq!(redirected.top_frame_origin(), Some(&f.origin1));
        assert_eq!(redirected.frame_origin(), Some(&f.origin1));
        assert!(f.first_party(redirected.site_for_cookies(), &custom_origin_url));
        f.duplicate_and_compare(&redirected);
    }

    #[test]
    fn request_type_sub_frame() {
        let f = Fixture::new();
        let info = f.create(
            RequestType::SubFrame,
            &f.origin1,
            &f.origin2,
            f.sfc(&f.origin1),
        );
        assert_eq!(info.request_type(), RequestType::SubFrame);
        assert_eq!(info.top_frame_origin(), Some(&f.origin1));
        assert_eq!(info.frame_origin(), Some(&f.origin2));
        assert_eq!(cache_key(&info), some("https://foo.test https://bar.test"));
        assert!(!info.network_isolation_key().is_empty());
        assert!(!info.network_isolation_key().is_transient());
        assert!(f.first_party(info.site_for_cookies(), &f.url_of(&f.origin1)));
        assert!(info.nonce().is_none());
        assert!(!info.is_main_frame_request());
        assert!(!info.is_outermost_main_frame_request());
        f.duplicate_and_compare(&info);

        let redirected = f.redirect(&info, &f.origin3, false);
        assert!(redirected.is_equal_for_testing(&f.redirect(&info, &f.origin3, true)));
        assert_eq!(redirected.request_type(), RequestType::SubFrame);
        assert_eq!(redirected.top_frame_origin(), Some(&f.origin1));
        assert_eq!(redirected.frame_origin(), Some(&f.origin3));
        assert_eq!(
            cache_key(&redirected),
            some("https://foo.test https://baz.test")
        );
        assert!(!redirected.network_isolation_key().is_empty());
        assert!(!redirected.network_isolation_key().is_transient());
        assert!(f.first_party(redirected.site_for_cookies(), &f.url_of(&f.origin1)));
        assert!(redirected.nonce().is_none());
        assert!(!redirected.is_main_frame_request());
        assert!(!redirected.is_outermost_main_frame_request());
    }

    #[test]
    fn request_type_main_frame_with_nonce() {
        let f = Fixture::new();
        let info = f.create_full(
            RequestType::MainFrame,
            &f.origin1,
            &f.origin1,
            f.sfc(&f.origin1),
            Some(f.nonce1),
            Nip::General,
            None,
        );
        assert_eq!(info.request_type(), RequestType::MainFrame);
        assert_eq!(info.top_frame_origin(), Some(&f.origin1));
        assert_eq!(info.frame_origin(), Some(&f.origin1));
        assert!(!info.network_isolation_key().is_empty());
        assert!(info.network_isolation_key().is_transient());
        assert_eq!(cache_key(&info), None);
        assert!(f.first_party(info.site_for_cookies(), &f.url_of(&f.origin1)));
        assert_eq!(info.nonce(), Some(&f.nonce1));
        assert!(info.is_main_frame_request());
        assert!(!info.is_outermost_main_frame_request());
        f.duplicate_and_compare(&info);

        let redirected = f.redirect(&info, &f.origin3, true);
        assert_eq!(redirected.request_type(), RequestType::MainFrame);
        assert_eq!(redirected.top_frame_origin(), Some(&f.origin3));
        assert_eq!(redirected.frame_origin(), Some(&f.origin3));
        assert!(!redirected.network_isolation_key().is_empty());
        assert!(redirected.network_isolation_key().is_transient());
        assert_eq!(cache_key(&redirected), None);
        assert!(f.first_party(redirected.site_for_cookies(), &f.url_of(&f.origin3)));
        assert_eq!(redirected.nonce(), Some(&f.nonce1));
        assert!(redirected.is_main_frame_request());
        assert!(!redirected.is_outermost_main_frame_request());
    }

    #[test]
    fn request_type_main_frame_with_non_general_network_isolation_partition() {
        let f = Fixture::new();
        let info = f.create_full(
            RequestType::MainFrame,
            &f.origin1,
            &f.origin1,
            f.sfc(&f.origin1),
            None,
            Nip::FedCmUncredentialedRequests,
            None,
        );
        assert_eq!(info.request_type(), RequestType::MainFrame);
        assert_eq!(info.top_frame_origin(), Some(&f.origin1));
        assert_eq!(info.frame_origin(), Some(&f.origin1));
        assert_eq!(
            info.get_network_isolation_partition(),
            Nip::FedCmUncredentialedRequests
        );
        assert_eq!(
            info.network_anonymization_key()
                .network_isolation_partition(),
            Nip::FedCmUncredentialedRequests
        );
        assert_eq!(
            info.network_isolation_key()
                .get_network_isolation_partition(),
            Nip::FedCmUncredentialedRequests
        );
        assert_eq!(
            cache_key(&info),
            some("https://foo.test https://foo.test 2")
        );
        assert!(!info.network_isolation_key().is_empty());
        assert!(!info.network_isolation_key().is_transient());
        assert!(f.first_party(info.site_for_cookies(), &f.url_of(&f.origin1)));
        assert!(info.nonce().is_none());
        assert!(info.is_main_frame_request());
        assert!(info.is_outermost_main_frame_request());
        f.duplicate_and_compare(&info);

        let redirected = f.redirect(&info, &f.origin3, true);
        assert_eq!(redirected.request_type(), RequestType::MainFrame);
        assert_eq!(redirected.top_frame_origin(), Some(&f.origin3));
        assert_eq!(redirected.frame_origin(), Some(&f.origin3));
        assert_eq!(
            redirected.get_network_isolation_partition(),
            Nip::FedCmUncredentialedRequests
        );
        assert_eq!(
            redirected
                .network_anonymization_key()
                .network_isolation_partition(),
            Nip::FedCmUncredentialedRequests
        );
        assert_eq!(
            redirected
                .network_isolation_key()
                .get_network_isolation_partition(),
            Nip::FedCmUncredentialedRequests
        );
        assert!(!redirected.network_isolation_key().is_empty());
        assert!(!redirected.network_isolation_key().is_transient());
        assert_eq!(
            cache_key(&redirected),
            some("https://baz.test https://baz.test 2")
        );
        assert!(f.first_party(redirected.site_for_cookies(), &f.url_of(&f.origin3)));
        assert!(redirected.nonce().is_none());
        assert!(redirected.is_main_frame_request());
        assert!(redirected.is_outermost_main_frame_request());
    }

    #[test]
    fn request_type_sub_frame_with_nonce() {
        let f = Fixture::new();
        let info = f.create_full(
            RequestType::SubFrame,
            &f.origin1,
            &f.origin2,
            f.sfc(&f.origin1),
            Some(f.nonce1),
            Nip::General,
            None,
        );
        assert_eq!(info.request_type(), RequestType::SubFrame);
        assert_eq!(info.top_frame_origin(), Some(&f.origin1));
        assert_eq!(info.frame_origin(), Some(&f.origin2));
        assert!(!info.network_isolation_key().is_empty());
        assert!(info.network_isolation_key().is_transient());
        assert_eq!(cache_key(&info), None);
        assert!(f.first_party(info.site_for_cookies(), &f.url_of(&f.origin1)));
        assert_eq!(info.nonce(), Some(&f.nonce1));
        assert!(!info.is_main_frame_request());
        assert!(!info.is_outermost_main_frame_request());
        f.duplicate_and_compare(&info);

        let redirected = f.redirect(&info, &f.origin3, false);
        assert_eq!(redirected.request_type(), RequestType::SubFrame);
        assert_eq!(redirected.top_frame_origin(), Some(&f.origin1));
        assert_eq!(redirected.frame_origin(), Some(&f.origin3));
        assert!(!redirected.network_isolation_key().is_empty());
        assert!(redirected.network_isolation_key().is_transient());
        assert_eq!(cache_key(&redirected), None);
        assert!(f.first_party(redirected.site_for_cookies(), &f.url_of(&f.origin1)));
        assert_eq!(redirected.nonce(), Some(&f.nonce1));
        assert!(!redirected.is_main_frame_request());
        assert!(!redirected.is_outermost_main_frame_request());
    }

    #[test]
    fn request_type_other() {
        let f = Fixture::new();
        let info = IsolationInfo::new_empty();
        assert_eq!(info.request_type(), RequestType::Other);
        assert!(info.top_frame_origin().is_none());
        assert!(info.frame_origin().is_none());
        assert!(info.network_isolation_key().is_empty());
        assert!(info.site_for_cookies().is_null());
        assert!(info.nonce().is_none());
        assert!(!info.is_main_frame_request());
        assert!(!info.is_outermost_main_frame_request());
        assert!(info.frame_ancestor_relation().is_none());
        f.duplicate_and_compare(&info);

        let redirected = f.redirect(&info, &f.origin3, false);
        assert!(info.is_equal_for_testing(&redirected));
        assert!(info.is_equal_for_testing(&f.redirect(&info, &f.origin3, true)));
    }

    #[test]
    fn request_type_other_with_site_for_cookies() {
        let f = Fixture::new();
        let info = f.create(
            RequestType::Other,
            &f.origin1,
            &f.origin1,
            f.sfc(&f.origin1),
        );
        assert_eq!(info.request_type(), RequestType::Other);
        assert_eq!(info.top_frame_origin(), Some(&f.origin1));
        assert_eq!(info.frame_origin(), Some(&f.origin1));
        assert_eq!(cache_key(&info), some("https://foo.test https://foo.test"));
        assert!(!info.network_isolation_key().is_empty());
        assert!(!info.network_isolation_key().is_transient());
        assert!(f.first_party(info.site_for_cookies(), &f.url_of(&f.origin1)));
        assert!(info.nonce().is_none());
        assert!(!info.is_main_frame_request());
        assert!(!info.is_outermost_main_frame_request());
        f.duplicate_and_compare(&info);

        let redirected = f.redirect(&info, &f.origin3, false);
        assert!(info.is_equal_for_testing(&redirected));
    }

    #[test]
    fn request_type_other_with_empty_site_for_cookies() {
        // A subresource of a cross-site subframe has an empty site for cookies.
        let f = Fixture::new();
        let info = f.create(
            RequestType::Other,
            &f.origin1,
            &f.origin2,
            SiteForCookies::default(),
        );
        assert_eq!(info.request_type(), RequestType::Other);
        assert_eq!(info.top_frame_origin(), Some(&f.origin1));
        assert_eq!(info.frame_origin(), Some(&f.origin2));
        assert_eq!(cache_key(&info), some("https://foo.test https://bar.test"));
        assert!(!info.network_isolation_key().is_empty());
        assert!(!info.network_isolation_key().is_transient());
        assert!(info.site_for_cookies().is_null());
        assert!(info.nonce().is_none());
        assert!(!info.is_main_frame_request());
        assert!(!info.is_outermost_main_frame_request());
        f.duplicate_and_compare(&info);

        let redirected = f.redirect(&info, &f.origin3, false);
        assert!(info.is_equal_for_testing(&redirected));
    }

    #[test]
    fn create_transient() {
        let f = Fixture::new();
        let info = f.create_transient(None);
        assert_eq!(info.request_type(), RequestType::Other);
        assert!(info.top_frame_origin().is_some_and(Origin::opaque));
        assert!(info.frame_origin().is_some_and(Origin::opaque));
        assert!(!info.network_isolation_key().is_empty());
        assert!(info.network_isolation_key().is_transient());
        assert!(info.site_for_cookies().is_null());
        assert!(info.nonce().is_none());
        assert!(!info.is_main_frame_request());
        assert!(!info.is_outermost_main_frame_request());
        f.duplicate_and_compare(&info);

        let redirected = f.redirect(&info, &f.origin3, false);
        assert!(info.is_equal_for_testing(&redirected));
    }

    #[test]
    fn create_transient_with_nonce() {
        let f = Fixture::new();
        let info = f.create_transient(Some(f.nonce1));
        assert_eq!(info.request_type(), RequestType::Other);
        assert!(info.top_frame_origin().is_some_and(Origin::opaque));
        assert!(info.frame_origin().is_some_and(Origin::opaque));
        assert!(!info.network_isolation_key().is_empty());
        assert!(info.network_isolation_key().is_transient());
        assert!(info.site_for_cookies().is_null());
        assert_eq!(info.nonce(), Some(&f.nonce1));
        assert!(!info.is_main_frame_request());
        assert!(!info.is_outermost_main_frame_request());
        f.duplicate_and_compare(&info);

        let redirected = f.redirect(&info, &f.origin3, false);
        assert!(info.is_equal_for_testing(&redirected));

        let new_info_same_nonce = f.create_transient(Some(f.nonce1));
        assert_eq!(new_info_same_nonce.nonce(), Some(&f.nonce1));
        // The new NIK is distinct from the first one because it uses a new opaque
        // origin, even if the nonce is the same.
        assert_ne!(
            info.network_isolation_key(),
            new_info_same_nonce.network_isolation_key()
        );
    }

    #[test]
    fn create_for_internal_request() {
        let f = Fixture::new();
        let info = f.create_for_internal_request(&f.origin1);
        assert_eq!(info.request_type(), RequestType::Other);
        assert_eq!(info.top_frame_origin(), Some(&f.origin1));
        assert_eq!(info.frame_origin(), Some(&f.origin1));
        assert_eq!(cache_key(&info), some("https://foo.test https://foo.test"));
        assert!(!info.network_isolation_key().is_empty());
        assert!(!info.network_isolation_key().is_transient());
        assert!(f.first_party(info.site_for_cookies(), &f.url_of(&f.origin1)));
        assert!(info.nonce().is_none());
        assert!(!info.is_main_frame_request());
        assert!(!info.is_outermost_main_frame_request());
        f.duplicate_and_compare(&info);

        let redirected = f.redirect(&info, &f.origin3, false);
        assert!(info.is_equal_for_testing(&redirected));
    }

    #[test]
    fn custom_scheme_request_type_other() {
        // The scheme must be registered, or the origin is opaque.
        let _registry = ScopedSchemeRegistryForTests::new();
        add_standard_scheme("foo", SchemeType::WithHost).expect("the scheme is added");
        let f = Fixture::new();
        let custom_origin_url = gurl("foo://a.foo.com");
        let custom_origin = Origin::create(&f.deps, &custom_origin_url);
        let info = f.create(
            RequestType::Other,
            &custom_origin,
            &f.origin1,
            f.sfc(&custom_origin),
        );
        assert_eq!(info.request_type(), RequestType::Other);
        assert_eq!(info.top_frame_origin(), Some(&custom_origin));
        assert_eq!(info.frame_origin(), Some(&f.origin1));
        assert_eq!(cache_key(&info), some("foo://a.foo.com https://foo.test"));
        assert!(!info.network_isolation_key().is_empty());
        assert!(!info.network_isolation_key().is_transient());
        assert!(f.first_party(info.site_for_cookies(), &custom_origin_url));
        assert!(info.nonce().is_none());
        assert!(!info.is_main_frame_request());
        assert!(!info.is_outermost_main_frame_request());
        f.duplicate_and_compare(&info);

        let redirected = f.redirect(&info, &f.origin2, false);
        assert!(info.is_equal_for_testing(&redirected));
    }

    #[test]
    fn create_if_consistent_fails() {
        let f = Fixture::new();
        let (o1, o2) = (&f.origin1, &f.origin2);
        let none = Nip::General;
        // Main frames with inconsistent SiteForCookies.
        assert!(f
            .create_if_consistent(
                RequestType::MainFrame,
                Some(o1),
                Some(o1),
                f.sfc(o2),
                None,
                none,
                Some(FrameAncestorRelation::SameOrigin),
            )
            .is_none());
        assert!(f
            .create_if_consistent(
                RequestType::MainFrame,
                Some(&f.opaque_origin),
                Some(&f.opaque_origin),
                f.sfc(o1),
                None,
                none,
                Some(FrameAncestorRelation::SameOrigin),
            )
            .is_none());
        // Sub frame with inconsistent SiteForCookies.
        assert!(f
            .create_if_consistent(
                RequestType::SubFrame,
                Some(o1),
                Some(o2),
                f.sfc(o2),
                None,
                none,
                None,
            )
            .is_none());
        // Sub resources with inconsistent SiteForCookies.
        assert!(f
            .create_if_consistent(
                RequestType::Other,
                Some(o1),
                Some(o2),
                f.sfc(o2),
                None,
                none,
                None
            )
            .is_none());
        // Correctly have empty/non-empty origins.
        assert!(f
            .create_if_consistent(
                RequestType::Other,
                None,
                None,
                SiteForCookies::default(),
                None,
                none,
                None,
            )
            .is_some());
        // Incorrectly have empty/non-empty origins.
        assert!(f
            .create_if_consistent(
                RequestType::Other,
                None,
                Some(o1),
                SiteForCookies::default(),
                None,
                none,
                None
            )
            .is_none());
        assert!(f
            .create_if_consistent(
                RequestType::SubFrame,
                None,
                Some(o2),
                SiteForCookies::default(),
                None,
                none,
                None
            )
            .is_none());
        // Empty frame origins are incorrect.
        assert!(f
            .create_if_consistent(
                RequestType::Other,
                Some(o1),
                None,
                SiteForCookies::default(),
                None,
                none,
                None
            )
            .is_none());
        assert!(f
            .create_if_consistent(
                RequestType::SubFrame,
                Some(o1),
                None,
                SiteForCookies::default(),
                None,
                none,
                None
            )
            .is_none());
        assert!(f
            .create_if_consistent(
                RequestType::MainFrame,
                Some(o1),
                None,
                f.sfc(o1),
                None,
                none,
                Some(FrameAncestorRelation::SameOrigin),
            )
            .is_none());
        assert!(f
            .create_if_consistent(
                RequestType::Other,
                Some(o1),
                Some(o2),
                f.sfc(o1),
                None,
                none,
                None
            )
            .is_none());
        // No origins with non-null SiteForCookies.
        assert!(f
            .create_if_consistent(RequestType::Other, None, None, f.sfc(o1), None, none, None)
            .is_none());
        // No origins with non-null nonce.
        assert!(f
            .create_if_consistent(
                RequestType::Other,
                None,
                None,
                SiteForCookies::default(),
                Some(f.nonce1),
                none,
                None,
            )
            .is_none());
        // Non-kSameOrigin `frame_ancestor_relation` for kMainFrame RequestType.
        assert!(f
            .create_if_consistent(
                RequestType::MainFrame,
                Some(o1),
                Some(o2),
                f.sfc(o1),
                None,
                none,
                Some(FrameAncestorRelation::SameSite),
            )
            .is_none());
        // kSameOrigin `frame_ancestor_relation` with cross-site origins on a
        // subresource request.
        assert!(f
            .create_if_consistent(
                RequestType::Other,
                Some(o1),
                Some(o2),
                f.sfc(o1),
                None,
                none,
                Some(FrameAncestorRelation::SameOrigin),
            )
            .is_none());
    }

    #[test]
    fn serialization() {
        let f = Fixture::new();
        assert!(f.deserialize(b"").is_none());
        assert!(f.deserialize(b"garbage").is_none());

        let positive = [
            f.create(
                RequestType::SubFrame,
                &f.origin1,
                &f.origin2,
                f.sfc(&f.origin1),
            ),
            // Without SiteForCookies.
            f.create(
                RequestType::SubFrame,
                &f.origin1,
                &f.origin2,
                SiteForCookies::default(),
            ),
            // Request type kOther.
            f.create(
                RequestType::Other,
                &f.origin1,
                &f.origin1,
                f.sfc(&f.origin1),
            ),
            // Request type kMainFrame.
            f.create_full(
                RequestType::MainFrame,
                &f.origin1,
                &f.origin1,
                f.sfc(&f.origin1),
                None,
                Nip::General,
                Some(FrameAncestorRelation::SameOrigin),
            ),
            // Non-general NetworkIsolationPartition.
            f.create_full(
                RequestType::MainFrame,
                &f.origin1,
                &f.origin1,
                f.sfc(&f.origin1),
                None,
                Nip::SharedWorkerSameSiteCookiesNone,
                Some(FrameAncestorRelation::SameOrigin),
            ),
            // Second non-general NetworkIsolationPartition.
            f.create_full(
                RequestType::MainFrame,
                &f.origin1,
                &f.origin1,
                f.sfc(&f.origin1),
                None,
                Nip::FedCmUncredentialedRequests,
                Some(FrameAncestorRelation::SameOrigin),
            ),
            // Non-none FrameAncestorRelation.
            f.create_full(
                RequestType::Other,
                &f.origin1,
                &f.origin1,
                f.sfc(&f.origin1),
                None,
                Nip::General,
                Some(FrameAncestorRelation::SameOrigin),
            ),
            // Second non-none FrameAncestorRelation.
            f.create_full(
                RequestType::Other,
                &f.origin1,
                &f.origin1,
                f.sfc(&f.origin1),
                None,
                Nip::General,
                Some(FrameAncestorRelation::CrossSite),
            ),
        ];
        let mut serialized_values = BTreeSet::new();
        for info in &positive {
            let serialized = f.serialize(info);
            // Ensure this serialization is unique.
            assert!(serialized_values.insert(serialized.clone()));
            let round_trip = f.deserialize(&serialized).expect("valid serialization");
            assert!(round_trip.is_equal_for_testing(info));
        }

        let transient = [
            // Empty with general NetworkIsolationPartition.
            IsolationInfo::new_empty(),
            // Empty with non-general NetworkIsolationPartition.
            IsolationInfo::create_empty_with_partition(Nip::DnsOverHttps),
            // Using CreateTransient (no nonce).
            f.create_transient(None),
            // With nonce (i.e transient).
            f.create_full(
                RequestType::SubFrame,
                &f.origin1,
                &f.origin2,
                f.sfc(&f.origin1),
                Some(f.nonce1),
                Nip::General,
                None,
            ),
            // With an opaque frame origin.
            f.create(
                RequestType::SubFrame,
                &f.origin1,
                &f.opaque_origin,
                f.sfc(&f.origin1),
            ),
        ];
        for info in &transient {
            assert!(f.serialize(info).is_empty());
        }
    }

    #[test]
    fn create_empty_with_partition() {
        let info = IsolationInfo::create_empty_with_partition(Nip::DnsOverHttps);
        assert_eq!(info.request_type(), RequestType::Other);
        assert!(info.top_frame_origin().is_none());
        assert!(info.frame_origin().is_none());
        assert!(info.site_for_cookies().is_null());
        assert_eq!(info.get_network_isolation_partition(), Nip::DnsOverHttps);
        assert!(info.nonce().is_none());
        assert!(info.frame_ancestor_relation().is_none());
        // The NetworkIsolationKey.
        assert!(info.network_isolation_key().is_empty());
        assert!(info.network_isolation_key().is_transient());
        assert_eq!(
            info.network_isolation_key()
                .get_network_isolation_partition(),
            Nip::DnsOverHttps
        );
        // The NetworkAnonymizationKey.
        assert!(info.network_anonymization_key().is_empty());
        assert!(info.network_anonymization_key().is_transient());
        assert_eq!(
            info.network_anonymization_key()
                .network_isolation_partition(),
            Nip::DnsOverHttps
        );
    }

    #[test]
    fn deserialization_accepts_valid_network_isolation_partition_only() {
        let f = Fixture::new();
        let mut info = proto::IsolationInfo {
            request_type: Some(1),
            top_frame_origin: Some(String::from_utf8_lossy(&f.origin1.serialize()).into_owned()),
            frame_origin: Some(String::from_utf8_lossy(&f.origin2.serialize()).into_owned()),
            ..Default::default()
        };
        // A missing NetworkIsolationPartition is accepted.
        let deserialized = f.deserialize(&info.encode()).expect("valid");
        assert_eq!(deserialized.get_network_isolation_partition(), Nip::General);

        // The max value of NetworkIsolationPartition is accepted.
        info.network_isolation_partition = Some(Nip::SharedWorkerSameSiteCookiesNone as i32);
        let deserialized = f.deserialize(&info.encode()).expect("valid");
        assert_eq!(
            deserialized.get_network_isolation_partition(),
            Nip::SharedWorkerSameSiteCookiesNone
        );

        // The min value of NetworkIsolationPartition is accepted.
        info.network_isolation_partition = Some(0);
        let deserialized = f.deserialize(&info.encode()).expect("valid");
        assert_eq!(deserialized.get_network_isolation_partition(), Nip::General);

        // A negative value is refused.
        info.network_isolation_partition = Some(-1);
        assert!(f.deserialize(&info.encode()).is_none());

        // A too large value is refused.
        info.network_isolation_partition = Some(Nip::SharedWorkerSameSiteCookiesNone as i32 + 1);
        assert!(f.deserialize(&info.encode()).is_none());

        // A removed value is refused. The value 1 was a partition that is removed.
        info.network_isolation_partition = Some(1);
        assert!(f.deserialize(&info.encode()).is_none());
    }

    #[test]
    fn deserialization_handles_invalid_request_type() {
        let f = Fixture::new();
        let mut info = proto::IsolationInfo {
            request_type: Some(1337),
            top_frame_origin: Some(String::from_utf8_lossy(&f.origin1.serialize()).into_owned()),
            frame_origin: Some(String::from_utf8_lossy(&f.origin2.serialize()).into_owned()),
            ..Default::default()
        };
        assert!(f.deserialize(&info.encode()).is_none());
        info.request_type = Some(-42);
        assert!(f.deserialize(&info.encode()).is_none());
    }

    #[test]
    fn deserialization_with_frame_ancestor_relation() {
        let f = Fixture::new();
        let mut info = proto::IsolationInfo {
            request_type: Some(0),
            top_frame_origin: Some(String::from_utf8_lossy(&f.origin1.serialize()).into_owned()),
            frame_origin: Some(String::from_utf8_lossy(&f.origin2.serialize()).into_owned()),
            ..Default::default()
        };
        // Without a FrameAncestorRelation, a main frame request gets SameOrigin as
        // the "recovery" that makes the info consistent.
        let deserialized = f.deserialize(&info.encode()).expect("valid");
        assert_eq!(
            deserialized.frame_ancestor_relation(),
            Some(FrameAncestorRelation::SameOrigin)
        );

        // Without a FrameAncestorRelation and not a main frame request, there is none.
        info.request_type = Some(1);
        let deserialized = f.deserialize(&info.encode()).expect("valid");
        assert_eq!(deserialized.frame_ancestor_relation(), None);
    }

    #[test]
    fn origin_relation_to_frame_ancestor_relation() {
        assert_eq!(
            IsolationInfo::origin_relation_to_frame_ancestor_relation(None),
            None
        );
        assert_eq!(
            IsolationInfo::origin_relation_to_frame_ancestor_relation(Some(
                OriginRelation::SameOrigin
            )),
            Some(FrameAncestorRelation::SameOrigin)
        );
        assert_eq!(
            IsolationInfo::origin_relation_to_frame_ancestor_relation(Some(
                OriginRelation::SameSite
            )),
            Some(FrameAncestorRelation::SameSite)
        );
        assert_eq!(
            IsolationInfo::origin_relation_to_frame_ancestor_relation(Some(
                OriginRelation::CrossSite
            )),
            Some(FrameAncestorRelation::CrossSite)
        );
    }

    #[test]
    fn compute_new_frame_ancestor_relation() {
        let f = Fixture::new();
        // If cur_relation is nullopt, nullopt is returned.
        assert_eq!(
            IsolationInfo::compute_new_frame_ancestor_relation(
                &f.deps, &f.graph, None, &f.origin1, &f.origin2,
            ),
            None
        );
        // kSameOrigin is replaced by kSameSite.
        assert_eq!(
            IsolationInfo::compute_new_frame_ancestor_relation(
                &f.deps,
                &f.graph,
                Some(FrameAncestorRelation::SameSite),
                &f.origin1,
                &f.site1,
            ),
            Some(FrameAncestorRelation::SameSite)
        );
        // kCrossSite is not replaced by kSameSite.
        assert_eq!(
            IsolationInfo::compute_new_frame_ancestor_relation(
                &f.deps,
                &f.graph,
                Some(FrameAncestorRelation::CrossSite),
                &f.origin1,
                &f.site1,
            ),
            Some(FrameAncestorRelation::CrossSite)
        );
    }

    #[test]
    fn validate_frame_ancestor_relation_for_redirects() {
        let f = Fixture::new();
        let cases = [
            (
                RequestType::SubFrame,
                Some(FrameAncestorRelation::SameOrigin),
                "kSubframe request frame ancestor relation remains kSameOrigin across redirect",
            ),
            (
                RequestType::SubFrame,
                Some(FrameAncestorRelation::CrossSite),
                "kSubframe request frame ancestor relation remains kCrossSite across redirect",
            ),
            (
                RequestType::SubFrame,
                None,
                "kSubframe request frame ancestor relation remains nullopt across redirect",
            ),
            (
                RequestType::Other,
                Some(FrameAncestorRelation::SameOrigin),
                "kOther request frame ancestor relation remains kSameOrigin across redirect",
            ),
            (
                RequestType::Other,
                Some(FrameAncestorRelation::CrossSite),
                "kOther request frame ancestor relation remains kCrossSite across redirect",
            ),
            (
                RequestType::Other,
                None,
                "kOther request frame ancestor relation remains nullopt across redirect",
            ),
            (
                RequestType::MainFrame,
                Some(FrameAncestorRelation::SameOrigin),
                "kMainFrame request frame ancestor relation remains kSameOrigin across redirect",
            ),
        ];
        for (request_type, far, desc) in cases {
            let info = f.create_full(
                request_type,
                &f.origin1,
                &f.origin1,
                f.sfc(&f.origin1),
                None,
                Nip::General,
                far,
            );
            assert_eq!(info.frame_ancestor_relation(), far, "{desc}");
            let update_first_party_url_on_redirect = request_type == RequestType::MainFrame;
            let intermediate = f.redirect(&info, &f.origin2, update_first_party_url_on_redirect);
            assert_eq!(intermediate.frame_ancestor_relation(), far, "{desc}");
            let final_info = f.redirect(
                &intermediate,
                &f.origin1,
                update_first_party_url_on_redirect,
            );
            assert_eq!(final_info.frame_ancestor_relation(), far, "{desc}");
        }
    }

    #[test]
    fn do_not_use_create_partial_from_nak() {
        let f = Fixture::new();
        // An empty NAK with the general partition.
        let empty_nak_general = NetworkAnonymizationKey::create_empty_with_partition(Nip::General);
        let info = IsolationInfo::do_not_use_create_partial_from_nak(
            &f.deps,
            &f.graph,
            &empty_nak_general,
        );
        assert!(info.is_empty());
        assert_eq!(info.get_network_isolation_partition(), Nip::General);

        // An empty NAK with a non-general partition.
        let empty_nak_doh = NetworkAnonymizationKey::create_empty_with_partition(Nip::DnsOverHttps);
        let info =
            IsolationInfo::do_not_use_create_partial_from_nak(&f.deps, &f.graph, &empty_nak_doh);
        assert!(info.is_empty());
        assert_eq!(info.get_network_isolation_partition(), Nip::DnsOverHttps);

        // A non-empty NAK with the general partition.
        let non_empty_nak_general = NetworkAnonymizationKey::create_from_frame_site(
            &SchemefulSite::from_origin(&f.deps, &f.graph, &f.origin1),
            &SchemefulSite::from_origin(&f.deps, &f.graph, &f.origin2),
            None,
            Nip::General,
        );
        let info = IsolationInfo::do_not_use_create_partial_from_nak(
            &f.deps,
            &f.graph,
            &non_empty_nak_general,
        );
        assert!(!info.is_empty());
        assert_eq!(info.top_frame_origin(), Some(&f.site1));
        assert!(info.frame_origin().is_some_and(Origin::opaque));
        assert_eq!(info.get_network_isolation_partition(), Nip::General);

        // A non-empty NAK with a non-general partition.
        let non_empty_nak_doh = NetworkAnonymizationKey::create_from_frame_site(
            &SchemefulSite::from_origin(&f.deps, &f.graph, &f.origin1),
            &SchemefulSite::from_origin(&f.deps, &f.graph, &f.origin2),
            None,
            Nip::DnsOverHttps,
        );
        let info = IsolationInfo::do_not_use_create_partial_from_nak(
            &f.deps,
            &f.graph,
            &non_empty_nak_doh,
        );
        assert!(!info.is_empty());
        assert_eq!(info.top_frame_origin(), Some(&f.site1));
        // A cross-site NAK gets an opaque frame origin.
        assert!(info.frame_origin().is_some_and(Origin::opaque));
        assert_eq!(info.get_network_isolation_partition(), Nip::DnsOverHttps);
    }
}
