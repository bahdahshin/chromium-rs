// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/address_family.h` and `net/base/address_family.cc`.

use net_base_s1::ip_address::IPAddress;

/// `net::AddressFamily`: the address families that host resolvers use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AddressFamily {
    #[default]
    Unspecified,
    Ipv4,
    Ipv6,
}

/// `AF_UNSPEC` on Linux. The `sys_addrinfo.h` header is not in this crate.
pub const AF_UNSPEC: i32 = 0;
/// `AF_INET` on Linux.
pub const AF_INET: i32 = 2;
/// `AF_INET6` on Linux.
pub const AF_INET6: i32 = 10;

/// `net::HostResolverFlags`: `addrinfo.ai_flags` values and resolver hints.
pub type HostResolverFlags = i32;
/// `AI_CANONNAME`.
pub const HOST_RESOLVER_CANONNAME: HostResolverFlags = 1 << 0;
/// Hint to the resolver proc that only loopback addresses are configured.
pub const HOST_RESOLVER_LOOPBACK_ONLY: HostResolverFlags = 1 << 1;
/// The address family was set because no IPv6 support was detected.
pub const HOST_RESOLVER_DEFAULT_FAMILY_SET_DUE_TO_NO_IPV6: HostResolverFlags = 1 << 2;
/// The resolver should avoid resolving using multicast protocols (LLMNR or
/// mDNS).
pub const HOST_RESOLVER_AVOID_MULTICAST: HostResolverFlags = 1 << 3;

/// `net::GetAddressFamily`.
pub fn get_address_family(address: &IPAddress) -> AddressFamily {
    if address.is_ipv4() {
        AddressFamily::Ipv4
    } else if address.is_ipv6() {
        AddressFamily::Ipv6
    } else {
        AddressFamily::Unspecified
    }
}

/// `net::ConvertAddressFamily`: `AF_UNSPEC`, `AF_INET` or `AF_INET6`.
pub fn convert_address_family(address_family: AddressFamily) -> i32 {
    match address_family {
        AddressFamily::Unspecified => AF_UNSPEC,
        AddressFamily::Ipv4 => AF_INET,
        AddressFamily::Ipv6 => AF_INET6,
    }
}

/// `net::ToAddressFamily`. Returns `None` for any other `AF_` value, where the
/// C++ reaches `NOTREACHED()`.
pub fn to_address_family(family: i32) -> Option<AddressFamily> {
    match family {
        AF_INET => Some(AddressFamily::Ipv4),
        AF_INET6 => Some(AddressFamily::Ipv6),
        AF_UNSPEC => Some(AddressFamily::Unspecified),
        _ => None,
    }
}

/// `net::AddressFamilyToString`: the name used for histograms.
pub fn address_family_to_string(address_family: AddressFamily) -> &'static str {
    match address_family {
        AddressFamily::Unspecified => "Unspecified",
        AddressFamily::Ipv4 => "IPv4",
        AddressFamily::Ipv6 => "IPv6",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_address_family_of_addresses() {
        let mut address = IPAddress::default();
        assert_eq!(AddressFamily::Unspecified, get_address_family(&address));
        assert!(address.assign_from_ip_literal("192.168.0.1"));
        assert_eq!(AddressFamily::Ipv4, get_address_family(&address));
        assert!(address.assign_from_ip_literal("1:abcd::3:4:ff"));
        assert_eq!(AddressFamily::Ipv6, get_address_family(&address));
    }

    #[test]
    fn to_address_family_maps_families() {
        assert_eq!(Some(AddressFamily::Ipv4), to_address_family(AF_INET));
        assert_eq!(Some(AddressFamily::Ipv6), to_address_family(AF_INET6));
        assert_eq!(
            Some(AddressFamily::Unspecified),
            to_address_family(AF_UNSPEC)
        );
        assert_eq!(None, to_address_family(1));
    }

    #[test]
    fn convert_and_names() {
        assert_eq!(AF_INET, convert_address_family(AddressFamily::Ipv4));
        assert_eq!("IPv6", address_family_to_string(AddressFamily::Ipv6));
    }
}
