// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/proxy_resolve_dns_operation.h`.

/// `net::ProxyResolveDnsOperation`: the DNS operation that a proxy resolve
/// request performs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProxyResolveDnsOperation {
    /// `DNS_RESOLVE`. The C++ enum class has no default value, so there is
    /// no `Default` here.
    DnsResolve,
    /// `DNS_RESOLVE_EX`.
    DnsResolveEx,
    /// `MY_IP_ADDRESS`.
    MyIpAddress,
    /// `MY_IP_ADDRESS_EX`.
    MyIpAddressEx,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants_are_distinct() {
        let all = [
            ProxyResolveDnsOperation::DnsResolve,
            ProxyResolveDnsOperation::DnsResolveEx,
            ProxyResolveDnsOperation::MyIpAddress,
            ProxyResolveDnsOperation::MyIpAddressEx,
        ];
        for (i, a) in all.iter().enumerate() {
            for (j, b) in all.iter().enumerate() {
                assert_eq!(i == j, a == b);
            }
        }
    }
}
