// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/network_isolation_key_mojom_traits.h`
//! and `.cc`: the mojom struct and union of `net::NetworkIsolationKey`.
//!
//! The C++ `Read` functions return whether the data could be read. Here
//! `from_mojom` returns `None` in that case. The C++ `CHECK` in the non-empty
//! constructor is a `None` too, since [`NetworkIsolationKey::new`] refuses a
//! zero nonce.

use chromium_mojom::services::network::public::mojom::network_isolation_key as wire;
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s2::network_isolation_partition::NetworkIsolationPartition;
use net_base_s3::network_isolation_key::NetworkIsolationKey;
use url_s2::url_util::UrlFunctions;

use services_network_s15::network_isolation_partition_mojom_traits::{
    network_isolation_partition_from_mojom, network_isolation_partition_to_mojom,
};

use crate::wire_origin::{
    schemeful_site_from_wire, schemeful_site_to_wire, token_from_wire, token_to_wire,
};

/// `StructTraits<NonEmptyNetworkIsolationKeyDataView, NetworkIsolationKey>`:
/// the getters. `None` if the key is empty, which has no top frame site.
pub fn non_empty_to_mojom(
    input: &NetworkIsolationKey,
) -> Option<wire::NonEmptyNetworkIsolationKey> {
    Some(wire::NonEmptyNetworkIsolationKey {
        top_frame_site: schemeful_site_to_wire(input.get_top_frame_site()?)?,
        frame_site: schemeful_site_to_wire(input.get_frame_site_for_serialization()?)?,
        nonce: input.get_nonce().map(token_to_wire),
        network_isolation_partition: network_isolation_partition_to_mojom(
            input.get_network_isolation_partition(),
        ),
    })
}

/// `UnionTraits<NetworkIsolationKeyDataView, NetworkIsolationKey>`: the tag
/// (`GetTag`) and the getters. `None` if a non-empty key cannot be written.
pub fn to_mojom(input: &NetworkIsolationKey) -> Option<wire::NetworkIsolationKey> {
    if input.is_empty() {
        Some(wire::NetworkIsolationKey::Empty(
            wire::EmptyNetworkIsolationKey {},
        ))
    } else {
        Some(wire::NetworkIsolationKey::NonEmpty(non_empty_to_mojom(
            input,
        )?))
    }
}

/// `StructTraits<NonEmptyNetworkIsolationKeyDataView, NetworkIsolationKey>::Read`.
/// `None` if a site or the nonce cannot be read, or if the nonce is zero.
pub fn non_empty_from_mojom<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    input: &wire::NonEmptyNetworkIsolationKey,
) -> Option<NetworkIsolationKey> {
    let top_frame_site = schemeful_site_from_wire(deps, graph, &input.top_frame_site)?;
    let frame_site = schemeful_site_from_wire(deps, graph, &input.frame_site)?;
    let nonce = match &input.nonce {
        None => None,
        Some(token) => Some(token_from_wire(token)?),
    };
    let partition = network_isolation_partition_from_mojom(input.network_isolation_partition);
    NetworkIsolationKey::new(top_frame_site, frame_site, nonce, partition)
}

/// `UnionTraits<NetworkIsolationKeyDataView, NetworkIsolationKey>::Read`.
/// An empty key has the default partition, `kGeneral`.
pub fn from_mojom<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    input: &wire::NetworkIsolationKey,
) -> Option<NetworkIsolationKey> {
    match input {
        wire::NetworkIsolationKey::Empty(_) => Some(
            NetworkIsolationKey::create_empty_with_partition(NetworkIsolationPartition::General),
        ),
        wire::NetworkIsolationKey::NonEmpty(non_empty) => {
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
    use url_parse_s1::{gurl, Url};

    fn site(url: &str) -> SchemefulSite {
        SchemefulSite::from_url(&Url::default(), &RuleList::new(&[], &[]), &gurl(url))
    }

    fn to_and_from(key: &NetworkIsolationKey) -> NetworkIsolationKey {
        let wire = to_mojom(key).expect("writable");
        from_mojom(&Url::default(), &RuleList::new(&[], &[]), &wire).expect("readable")
    }

    #[test]
    fn serialize_and_deserialize() {
        let token = UnguessableToken::deserialize(3, 4).expect("token");
        let keys = vec![
            NetworkIsolationKey::create_empty_with_partition(NetworkIsolationPartition::General),
            NetworkIsolationKey::create_transient_for_testing(),
            NetworkIsolationKey::new(
                site("http://a.test/"),
                SchemefulSite::default(),
                None,
                NetworkIsolationPartition::General,
            )
            .unwrap(),
            NetworkIsolationKey::new(
                site("http://a.test/"),
                site("http://b.test/"),
                None,
                NetworkIsolationPartition::General,
            )
            .unwrap(),
            NetworkIsolationKey::new(
                site("http://foo.a.test/"),
                site("http://bar.b.test/"),
                None,
                NetworkIsolationPartition::General,
            )
            .unwrap(),
            NetworkIsolationKey::new(
                site("http://a.test/"),
                site("http://b.test/"),
                Some(token),
                NetworkIsolationPartition::General,
            )
            .unwrap(),
            NetworkIsolationKey::new(
                site("http://foo.a.test/"),
                site("http://bar.b.test/"),
                Some(token),
                NetworkIsolationPartition::General,
            )
            .unwrap(),
            NetworkIsolationKey::new(
                site("http://foo.a.test/"),
                site("http://bar.b.test/"),
                None,
                NetworkIsolationPartition::FedCmUncredentialedRequests,
            )
            .unwrap(),
            NetworkIsolationKey::new(
                site("http://foo.a.test/"),
                site("http://bar.b.test/"),
                None,
                NetworkIsolationPartition::General,
            )
            .unwrap(),
        ];
        for original in keys {
            let copied = to_and_from(&original);
            assert_eq!(original, copied);
            assert_eq!(original.get_top_frame_site(), copied.get_top_frame_site());
            assert_eq!(
                original.get_frame_site_for_testing(),
                copied.get_frame_site_for_testing()
            );
            assert_eq!(original.is_transient(), copied.is_transient());
        }
    }

    #[test]
    fn zero_nonce_is_refused() {
        let input = wire::NonEmptyNetworkIsolationKey {
            top_frame_site: schemeful_site_to_wire(&site("http://a.test/")).expect("site"),
            frame_site: schemeful_site_to_wire(&site("http://b.test/")).expect("site"),
            nonce: Some(chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken { high: 0, low: 0 }),
            network_isolation_partition:
                chromium_mojom::services::network::public::mojom::network_isolation_partition::NetworkIsolationPartition::kGeneral,
        };
        assert_eq!(
            non_empty_from_mojom(&Url::default(), &RuleList::new(&[], &[]), &input),
            None
        );
    }
}
