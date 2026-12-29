// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/proxy_resolver/public/cpp/mojo_host_mojom_traits.h` and
//! `.cc`: the `EnumTraits` between `net::ProxyResolveDnsOperation` and
//! `proxy_resolver::mojom::HostResolveOperation`.

use chromium_mojom::services::proxy_resolver::public::mojom::proxy_resolver::HostResolveOperation;
use net_disk_cache_s6::proxy_resolve_dns_operation::ProxyResolveDnsOperation;

/// `EnumTraits<proxy_resolver::mojom::HostResolveOperation,
/// net::ProxyResolveDnsOperation>`.
pub struct HostResolveOperationTraits;

impl HostResolveOperationTraits {
    /// `ToMojom`.
    pub fn to_mojom(input: ProxyResolveDnsOperation) -> HostResolveOperation {
        match input {
            ProxyResolveDnsOperation::DnsResolve => HostResolveOperation::DNS_RESOLVE,
            ProxyResolveDnsOperation::DnsResolveEx => HostResolveOperation::DNS_RESOLVE_EX,
            ProxyResolveDnsOperation::MyIpAddress => HostResolveOperation::MY_IP_ADDRESS,
            ProxyResolveDnsOperation::MyIpAddressEx => HostResolveOperation::MY_IP_ADDRESS_EX,
        }
    }

    /// `FromMojom`.
    pub fn from_mojom(input: HostResolveOperation) -> ProxyResolveDnsOperation {
        match input {
            HostResolveOperation::DNS_RESOLVE => ProxyResolveDnsOperation::DnsResolve,
            HostResolveOperation::DNS_RESOLVE_EX => ProxyResolveDnsOperation::DnsResolveEx,
            HostResolveOperation::MY_IP_ADDRESS => ProxyResolveDnsOperation::MyIpAddress,
            HostResolveOperation::MY_IP_ADDRESS_EX => ProxyResolveDnsOperation::MyIpAddressEx,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_operation_maps_to_its_mojom_value() {
        let pairs = [
            (
                ProxyResolveDnsOperation::DnsResolve,
                HostResolveOperation::DNS_RESOLVE,
            ),
            (
                ProxyResolveDnsOperation::DnsResolveEx,
                HostResolveOperation::DNS_RESOLVE_EX,
            ),
            (
                ProxyResolveDnsOperation::MyIpAddress,
                HostResolveOperation::MY_IP_ADDRESS,
            ),
            (
                ProxyResolveDnsOperation::MyIpAddressEx,
                HostResolveOperation::MY_IP_ADDRESS_EX,
            ),
        ];
        for (input, mojom) in pairs {
            assert_eq!(HostResolveOperationTraits::to_mojom(input), mojom);
            assert_eq!(HostResolveOperationTraits::from_mojom(mojom), input);
        }
    }
}
