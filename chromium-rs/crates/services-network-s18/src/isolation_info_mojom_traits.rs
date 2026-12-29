// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/isolation_info_mojom_traits.h` and
//! `.cc`: the enum and struct traits of `net::IsolationInfo`.
//!
//! The C++ `Read` sets a deserialization crash key when the top frame origin,
//! the frame origin, or the consistency check fails. The crash key is
//! `set_deserialization_crash_key_string` of `services-network-s2`.
//! `from_mojom` returns `None` where the C++ returns false.

use chromium_mojom::services::network::public::mojom::isolation_info as wire;
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s4::isolation_info::{FrameAncestorRelation, IsolationInfo, RequestType};
use services_network_s15::cookie_manager_shared_mojom_traits::{
    site_for_cookies_from_mojom, site_for_cookies_to_mojom,
};
use services_network_s15::network_isolation_partition_mojom_traits::{
    network_isolation_partition_from_mojom, network_isolation_partition_to_mojom,
};
use services_network_s2::crash_keys::set_deserialization_crash_key_string;
use url_s2::url_util::UrlFunctions;

use crate::wire_origin::{
    origin_from_wire, origin_to_wire, schemeful_site_from_wire, schemeful_site_to_wire,
    token_from_wire, token_to_wire,
};

/// `EnumTraits<IsolationInfoRequestType, RequestType>::ToMojom`.
pub fn request_type_to_mojom(request_type: RequestType) -> wire::IsolationInfoRequestType {
    match request_type {
        RequestType::MainFrame => wire::IsolationInfoRequestType::kMainFrame,
        RequestType::SubFrame => wire::IsolationInfoRequestType::kSubFrame,
        RequestType::Other => wire::IsolationInfoRequestType::kOther,
    }
}

/// `EnumTraits<IsolationInfoRequestType, RequestType>::FromMojom`.
pub fn request_type_from_mojom(input: wire::IsolationInfoRequestType) -> RequestType {
    match input {
        wire::IsolationInfoRequestType::kMainFrame => RequestType::MainFrame,
        wire::IsolationInfoRequestType::kSubFrame => RequestType::SubFrame,
        wire::IsolationInfoRequestType::kOther => RequestType::Other,
    }
}

/// `EnumTraits<IsolationInfoFrameAncestorRelation, FrameAncestorRelation>::ToMojom`.
pub fn frame_ancestor_relation_to_mojom(
    relation: FrameAncestorRelation,
) -> wire::IsolationInfoFrameAncestorRelation {
    match relation {
        FrameAncestorRelation::SameOrigin => wire::IsolationInfoFrameAncestorRelation::kSameOrigin,
        FrameAncestorRelation::SameSite => wire::IsolationInfoFrameAncestorRelation::kSameSite,
        FrameAncestorRelation::CrossSite => wire::IsolationInfoFrameAncestorRelation::kCrossSite,
    }
}

/// `EnumTraits<IsolationInfoFrameAncestorRelation, FrameAncestorRelation>::FromMojom`.
pub fn frame_ancestor_relation_from_mojom(
    input: wire::IsolationInfoFrameAncestorRelation,
) -> FrameAncestorRelation {
    match input {
        wire::IsolationInfoFrameAncestorRelation::kSameOrigin => FrameAncestorRelation::SameOrigin,
        wire::IsolationInfoFrameAncestorRelation::kSameSite => FrameAncestorRelation::SameSite,
        wire::IsolationInfoFrameAncestorRelation::kCrossSite => FrameAncestorRelation::CrossSite,
    }
}

/// `StructTraits<IsolationInfoDataView, IsolationInfo>`: the getters. `None` if
/// an origin or the site for cookies cannot be written.
pub fn to_mojom(input: &IsolationInfo) -> Option<wire::IsolationInfo> {
    let top_frame_origin = match input.top_frame_origin() {
        None => None,
        Some(origin) => Some(origin_to_wire(origin)?),
    };
    let frame_origin = match input.frame_origin() {
        None => None,
        Some(origin) => Some(origin_to_wire(origin)?),
    };
    Some(wire::IsolationInfo {
        request_type: request_type_to_mojom(input.request_type()),
        top_frame_origin,
        frame_origin,
        nonce: input.nonce().map(token_to_wire),
        site_for_cookies: site_for_cookies_to_mojom(
            input.site_for_cookies(),
            schemeful_site_to_wire,
        )?,
        network_isolation_partition: network_isolation_partition_to_mojom(
            input.get_network_isolation_partition(),
        ),
        frame_ancestor_relation: input
            .frame_ancestor_relation()
            .map(frame_ancestor_relation_to_mojom),
    })
}

/// `StructTraits<IsolationInfoDataView, IsolationInfo>::Read`. The origins
/// are read first, then the rest, and the result must be consistent.
pub fn from_mojom<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    input: &wire::IsolationInfo,
) -> Option<IsolationInfo> {
    let top_frame_origin = match &input.top_frame_origin {
        None => None,
        Some(origin) => match origin_from_wire(origin) {
            Some(origin) => Some(origin),
            None => {
                set_deserialization_crash_key_string(b"isolation_top_origin");
                return None;
            }
        },
    };
    let frame_origin = match &input.frame_origin {
        None => None,
        Some(origin) => match origin_from_wire(origin) {
            Some(origin) => Some(origin),
            None => {
                set_deserialization_crash_key_string(b"isolation_frame_origin");
                return None;
            }
        },
    };
    let nonce = match &input.nonce {
        None => None,
        Some(token) => Some(token_from_wire(token)?),
    };
    let site_for_cookies =
        site_for_cookies_from_mojom(deps, input.site_for_cookies.clone(), |site| {
            schemeful_site_from_wire(deps, graph, &site)
        })?;
    let request_type = request_type_from_mojom(input.request_type);
    let partition = network_isolation_partition_from_mojom(input.network_isolation_partition);
    let frame_ancestor_relation = input
        .frame_ancestor_relation
        .map(frame_ancestor_relation_from_mojom);
    let isolation_info = IsolationInfo::create_if_consistent(
        deps,
        graph,
        request_type,
        top_frame_origin,
        frame_origin,
        site_for_cookies,
        nonce,
        partition,
        frame_ancestor_relation,
    );
    if isolation_info.is_none() {
        set_deserialization_crash_key_string(b"isolation_inconsistent");
    }
    isolation_info
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::UnguessableToken;
    use net_base_s1::registry_controlled_domain::RuleList;
    use net_base_s2::network_isolation_partition::NetworkIsolationPartition;
    use net_base_s4::isolation_info::RequestType as Request;
    use net_cookies_s2::site_for_cookies::SiteForCookies;
    use url_parse_s1::{gurl, Url};
    use url_s3::origin::Origin;

    fn deps() -> Url<'static> {
        Url::default()
    }

    fn graph() -> RuleList {
        RuleList::new(&[], &[])
    }

    fn origin(url: &str) -> Origin {
        Origin::create(&deps(), &gurl(url))
    }

    fn for_origin(url: &str) -> SiteForCookies {
        SiteForCookies::from_origin(&deps(), &graph(), &origin(url))
    }

    fn create(
        request_type: Request,
        top: Origin,
        frame: Origin,
        site_for_cookies: SiteForCookies,
        nonce: Option<UnguessableToken>,
        partition: NetworkIsolationPartition,
        relation: Option<FrameAncestorRelation>,
    ) -> IsolationInfo {
        IsolationInfo::create(
            &deps(),
            &graph(),
            request_type,
            top,
            frame,
            site_for_cookies,
            nonce,
            partition,
            relation,
        )
    }

    fn round_trip(original: &IsolationInfo) -> IsolationInfo {
        let wire = to_mojom(original).expect("writable");
        from_mojom(&deps(), &graph(), &wire).expect("readable")
    }

    #[test]
    fn serialize_and_deserialize() {
        let o1 = "https://a.test/";
        let o2 = "https://b.test/";
        let nonce = UnguessableToken::deserialize(7, 8).expect("token");
        let general = NetworkIsolationPartition::General;
        let fedcm = NetworkIsolationPartition::FedCmUncredentialedRequests;
        let keys = vec![
            IsolationInfo::new_empty(),
            IsolationInfo::create_transient(&deps(), &graph(), None),
            create(
                Request::MainFrame,
                origin(o1),
                origin(o1),
                for_origin(o1),
                None,
                general,
                None,
            ),
            create(
                Request::SubFrame,
                origin(o1),
                origin(o2),
                for_origin(o1),
                None,
                general,
                None,
            ),
            create(
                Request::SubFrame,
                origin(o1),
                origin(o2),
                SiteForCookies::default(),
                None,
                general,
                None,
            ),
            create(
                Request::Other,
                origin(o1),
                origin(o1),
                for_origin(o1),
                None,
                general,
                None,
            ),
            create(
                Request::Other,
                Origin::default(),
                Origin::default(),
                SiteForCookies::default(),
                None,
                general,
                None,
            ),
            create(
                Request::Other,
                Origin::default(),
                Origin::default(),
                SiteForCookies::default(),
                Some(nonce),
                general,
                None,
            ),
            create(
                Request::Other,
                Origin::default(),
                Origin::default(),
                SiteForCookies::default(),
                None,
                general,
                None,
            ),
            create(
                Request::Other,
                Origin::default(),
                Origin::default(),
                SiteForCookies::default(),
                None,
                fedcm,
                None,
            ),
            create(
                Request::Other,
                origin(o1),
                origin(o1),
                SiteForCookies::default(),
                None,
                general,
                None,
            ),
            create(
                Request::Other,
                origin(o1),
                origin(o1),
                SiteForCookies::default(),
                None,
                general,
                Some(FrameAncestorRelation::SameOrigin),
            ),
            create(
                Request::Other,
                origin(o1),
                origin(o1),
                SiteForCookies::default(),
                None,
                general,
                Some(FrameAncestorRelation::SameSite),
            ),
            create(
                Request::Other,
                origin(o1),
                origin(o1),
                SiteForCookies::default(),
                None,
                general,
                Some(FrameAncestorRelation::CrossSite),
            ),
        ];
        for original in keys {
            let copied = round_trip(&original);
            assert!(original.is_equal_for_testing(&copied));
        }
    }

    #[test]
    fn roundtrips_frame_ancestor_relation() {
        for relation in [
            FrameAncestorRelation::SameOrigin,
            FrameAncestorRelation::SameSite,
            FrameAncestorRelation::CrossSite,
        ] {
            let mojom = frame_ancestor_relation_to_mojom(relation);
            assert_eq!(frame_ancestor_relation_from_mojom(mojom), relation);
        }
    }
}
