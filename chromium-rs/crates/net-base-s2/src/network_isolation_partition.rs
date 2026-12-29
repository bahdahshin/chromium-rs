// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/network_isolation_partition.h` and `.cc`.

/// `net::NetworkIsolationPartition`: the use case that partitions network
/// state, such as the HTTP cache. The values are persisted, so they must not
/// change. Value 1 was removed and must not be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum NetworkIsolationPartition {
    /// General use case, for most requests.
    General = 0,
    /// FedCM requests that do not send credentials.
    FedCmUncredentialedRequests = 2,
    /// DNS over HTTPS requests.
    DnsOverHttps = 3,
    /// SharedWorkers with SameSite=None cookie access restrictions.
    SharedWorkerSameSiteCookiesNone = 4,
}

/// `NetworkIsolationPartition::kMaxValue`.
pub const MAX_VALUE: NetworkIsolationPartition =
    NetworkIsolationPartition::SharedWorkerSameSiteCookiesNone;

/// `net::NetworkIsolationPartitionToDebugString`.
pub fn network_isolation_partition_to_debug_string(
    network_isolation_partition: NetworkIsolationPartition,
) -> &'static str {
    match network_isolation_partition {
        NetworkIsolationPartition::General => "general partition",
        NetworkIsolationPartition::FedCmUncredentialedRequests => "fedcm uncredentialed requests",
        NetworkIsolationPartition::DnsOverHttps => "dns over https",
        NetworkIsolationPartition::SharedWorkerSameSiteCookiesNone => {
            "shared worker same site cookies none"
        }
    }
}

/// `net::NetworkIsolationPartitionFromInt`. Returns `None` for a value that is
/// not a current partition, including the removed value 1. Use this when
/// reading persisted values.
pub fn network_isolation_partition_from_int(value: i32) -> Option<NetworkIsolationPartition> {
    match value {
        0 => Some(NetworkIsolationPartition::General),
        2 => Some(NetworkIsolationPartition::FedCmUncredentialedRequests),
        3 => Some(NetworkIsolationPartition::DnsOverHttps),
        4 => Some(NetworkIsolationPartition::SharedWorkerSameSiteCookiesNone),
        _ => None,
    }
}

/// `net::NetworkIsolationPartitionAlwaysAllowEmptyPartition`: requests in this
/// partition may have an empty IsolationInfo even when the network anonymization
/// key is required.
pub fn network_isolation_partition_always_allow_empty_partition(
    network_isolation_partition: NetworkIsolationPartition,
) -> bool {
    network_isolation_partition == NetworkIsolationPartition::DnsOverHttps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_int_rejects_removed_and_out_of_range_values() {
        assert_eq!(
            Some(NetworkIsolationPartition::General),
            network_isolation_partition_from_int(0)
        );
        assert_eq!(None, network_isolation_partition_from_int(1));
        assert_eq!(None, network_isolation_partition_from_int(-1));
        assert_eq!(None, network_isolation_partition_from_int(5));
        assert_eq!(
            Some(MAX_VALUE),
            network_isolation_partition_from_int(MAX_VALUE as i32)
        );
    }

    #[test]
    fn only_dns_over_https_allows_empty_partition() {
        assert!(network_isolation_partition_always_allow_empty_partition(
            NetworkIsolationPartition::DnsOverHttps
        ));
        assert!(!network_isolation_partition_always_allow_empty_partition(
            NetworkIsolationPartition::General
        ));
        assert_eq!(
            "dns over https",
            network_isolation_partition_to_debug_string(NetworkIsolationPartition::DnsOverHttps)
        );
    }
}
