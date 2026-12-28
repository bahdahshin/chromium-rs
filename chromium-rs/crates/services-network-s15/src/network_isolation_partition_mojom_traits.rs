// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/network_isolation_partition_mojom_traits.h`
//! and `.cc`: the `EnumTraits` of `net::NetworkIsolationPartition`.

use chromium_mojom::services::network::public::mojom::network_isolation_partition as wire;
use net_base_s2::network_isolation_partition::NetworkIsolationPartition;

/// `EnumTraits<NetworkIsolationPartition>::ToMojom`.
pub fn network_isolation_partition_to_mojom(
    partition: NetworkIsolationPartition,
) -> wire::NetworkIsolationPartition {
    match partition {
        NetworkIsolationPartition::General => wire::NetworkIsolationPartition::kGeneral,
        NetworkIsolationPartition::FedCmUncredentialedRequests => {
            wire::NetworkIsolationPartition::kFedCmUncredentialedRequests
        }
        NetworkIsolationPartition::DnsOverHttps => wire::NetworkIsolationPartition::kDnsOverHttps,
        NetworkIsolationPartition::SharedWorkerSameSiteCookiesNone => {
            wire::NetworkIsolationPartition::kSharedWorkerSameSiteCookiesNone
        }
    }
}

/// `EnumTraits<NetworkIsolationPartition>::FromMojom`.
pub fn network_isolation_partition_from_mojom(
    partition: wire::NetworkIsolationPartition,
) -> NetworkIsolationPartition {
    match partition {
        wire::NetworkIsolationPartition::kGeneral => NetworkIsolationPartition::General,
        wire::NetworkIsolationPartition::kFedCmUncredentialedRequests => {
            NetworkIsolationPartition::FedCmUncredentialedRequests
        }
        wire::NetworkIsolationPartition::kDnsOverHttps => NetworkIsolationPartition::DnsOverHttps,
        wire::NetworkIsolationPartition::kSharedWorkerSameSiteCookiesNone => {
            NetworkIsolationPartition::SharedWorkerSameSiteCookiesNone
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_partition_round_trips() {
        for partition in [
            NetworkIsolationPartition::General,
            NetworkIsolationPartition::FedCmUncredentialedRequests,
            NetworkIsolationPartition::DnsOverHttps,
            NetworkIsolationPartition::SharedWorkerSameSiteCookiesNone,
        ] {
            assert_eq!(
                network_isolation_partition_from_mojom(network_isolation_partition_to_mojom(
                    partition
                )),
                partition
            );
        }
    }
}
