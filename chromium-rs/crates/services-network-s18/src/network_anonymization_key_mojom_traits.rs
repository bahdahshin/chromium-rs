// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/network_anonymization_key_mojom_traits.h`
//! and `.cc`: the mojom struct and union of `net::NetworkAnonymizationKey`.
//!
//! The C++ `Read` functions return whether the data could be read. Here
//! `from_mojom` returns `None` in that case.

use chromium_mojom::services::network::public::mojom::network_anonymization_key as wire;
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use services_network_s15::network_isolation_partition_mojom_traits::{
    network_isolation_partition_from_mojom, network_isolation_partition_to_mojom,
};
use url_s2::url_util::UrlFunctions;

use crate::wire_origin::{
    schemeful_site_from_wire, schemeful_site_to_wire, token_from_wire, token_to_wire,
};

/// `StructTraits<NonEmptyNetworkAnonymizationKeyDataView, NetworkAnonymizationKey>`:
/// the getters. `None` if the key has no top frame site, or if the site cannot
/// be written.
pub fn non_empty_to_mojom(
    input: &NetworkAnonymizationKey,
) -> Option<wire::NonEmptyNetworkAnonymizationKey> {
    Some(wire::NonEmptyNetworkAnonymizationKey {
        top_frame_site: schemeful_site_to_wire(input.get_top_frame_site()?)?,
        is_cross_site: input.is_cross_site(),
        nonce: input.get_nonce().map(token_to_wire),
        network_isolation_partition: network_isolation_partition_to_mojom(
            input.network_isolation_partition(),
        ),
    })
}

/// `UnionTraits<NetworkAnonymizationKeyDataView, NetworkAnonymizationKey>`:
/// the tag (`GetTag`) and the getters. `None` if a non-empty key cannot be
/// written.
pub fn to_mojom(input: &NetworkAnonymizationKey) -> Option<wire::NetworkAnonymizationKey> {
    if input.is_empty() {
        Some(wire::NetworkAnonymizationKey::Empty(
            wire::EmptyNetworkAnonymizationKey {},
        ))
    } else {
        Some(wire::NetworkAnonymizationKey::NonEmpty(non_empty_to_mojom(
            input,
        )?))
    }
}

/// `StructTraits<NonEmptyNetworkAnonymizationKeyDataView, NetworkAnonymizationKey>::Read`.
/// `None` if a part cannot be read.
pub fn non_empty_from_mojom<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    input: &wire::NonEmptyNetworkAnonymizationKey,
) -> Option<NetworkAnonymizationKey> {
    let top_frame_site = schemeful_site_from_wire(deps, graph, &input.top_frame_site)?;
    let nonce = match &input.nonce {
        None => None,
        Some(token) => Some(token_from_wire(token)?),
    };
    Some(NetworkAnonymizationKey::create_from_parts(
        top_frame_site,
        input.is_cross_site,
        nonce,
        network_isolation_partition_from_mojom(input.network_isolation_partition),
    ))
}

/// `UnionTraits<NetworkAnonymizationKeyDataView, NetworkAnonymizationKey>::Read`.
/// The empty key is `NetworkAnonymizationKey()`.
pub fn from_mojom<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    input: &wire::NetworkAnonymizationKey,
) -> Option<NetworkAnonymizationKey> {
    match input {
        wire::NetworkAnonymizationKey::Empty(_) => Some(NetworkAnonymizationKey::new()),
        wire::NetworkAnonymizationKey::NonEmpty(non_empty) => {
            non_empty_from_mojom(deps, graph, non_empty)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::UnguessableToken;
    use net_base_s1::registry_controlled_domain::RuleList;
    use net_base_s1::schemeful_site::SchemefulSite;
    use net_base_s2::network_isolation_partition::NetworkIsolationPartition;
    use url_parse_s1::{gurl, Url};

    fn site() -> SchemefulSite {
        SchemefulSite::from_url(
            &Url::default(),
            &RuleList::new(&[], &[]),
            &gurl("http://a.test/"),
        )
    }

    fn to_and_from(key: &NetworkAnonymizationKey) -> NetworkAnonymizationKey {
        let wire = to_mojom(key).expect("writable");
        from_mojom(&Url::default(), &RuleList::new(&[], &[]), &wire).expect("readable")
    }

    #[test]
    fn serialize_and_deserialize_double_key_with_cross_site_flag() {
        let token = UnguessableToken::deserialize(5, 6).expect("token");
        let keys = vec![
            NetworkAnonymizationKey::new(),
            NetworkAnonymizationKey::create_transient(),
            NetworkAnonymizationKey::create_from_parts(
                site(),
                true,
                Some(token),
                NetworkIsolationPartition::General,
            ),
            NetworkAnonymizationKey::create_from_parts(
                site(),
                true,
                None,
                NetworkIsolationPartition::FedCmUncredentialedRequests,
            ),
            NetworkAnonymizationKey::create_from_parts(
                site(),
                true,
                None,
                NetworkIsolationPartition::General,
            ),
            NetworkAnonymizationKey::create_cross_site(site()),
        ];
        for original in keys {
            let copied = to_and_from(&original);
            assert_eq!(original, copied);
        }
    }

    #[test]
    fn empty_key_is_written_as_empty() {
        assert_eq!(
            to_mojom(&NetworkAnonymizationKey::new()),
            Some(wire::NetworkAnonymizationKey::Empty(
                wire::EmptyNetworkAnonymizationKey {}
            ))
        );
    }
}
