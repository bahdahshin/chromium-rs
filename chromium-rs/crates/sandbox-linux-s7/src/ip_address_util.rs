// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/ip_address_util.h` and `net/base/ip_address_util.cc`:
//! the conversion of a [`IPAddress`] to the `in_addr` and `in6_addr` of the
//! socket API.
//!
//! The C++ structures are unions of bytes. Here they are byte arrays of the
//! same size, in the order of the address, as the type aliases [`InAddr`] and
//! [`In6Addr`] say. No byte order is changed, as in the C++.

use net_base_s1::ip_address::IPAddress;

/// `in_addr`: four bytes, in the order of the IPv4 address.
pub type InAddr = [u8; IPAddress::IPV4_ADDRESS_SIZE];

/// `in6_addr`: sixteen bytes, in the order of the IPv6 address.
pub type In6Addr = [u8; IPAddress::IPV6_ADDRESS_SIZE];

/// `ToInAddr`: converts an IPv4 address to an `in_addr`.
///
/// # Panics
///
/// Panics if `ip_address` is not an IPv4 address (`CHECK`). No conversion
/// between IPv4 and IPv6 is made.
pub fn to_in_addr(ip_address: &IPAddress) -> InAddr {
    let span = ip_address.bytes().span();
    assert_eq!(
        span.len(),
        IPAddress::IPV4_ADDRESS_SIZE,
        "ToInAddr needs an IPv4 address"
    );
    let mut ret: InAddr = [0; IPAddress::IPV4_ADDRESS_SIZE];
    ret.copy_from_slice(span);
    ret
}

/// `ToIn6Addr`: converts an IPv6 address to an `in6_addr`.
///
/// # Panics
///
/// Panics if `ip_address` is not an IPv6 address (`CHECK`). No conversion
/// between IPv4 and IPv6 is made.
pub fn to_in6_addr(ip_address: &IPAddress) -> In6Addr {
    let span = ip_address.bytes().span();
    assert_eq!(
        span.len(),
        IPAddress::IPV6_ADDRESS_SIZE,
        "ToIn6Addr needs an IPv6 address"
    );
    let mut ret: In6Addr = [0; IPAddress::IPV6_ADDRESS_SIZE];
    ret.copy_from_slice(span);
    ret
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_in_addr() {
        let raw_ip_address = [1u8, 2, 3, 4];
        let ip_address = IPAddress::new(&raw_ip_address);
        let addr = super::to_in_addr(&ip_address);
        // The bytes of the structure are the bytes of the address.
        assert_eq!(addr, raw_ip_address);
    }

    #[test]
    fn to_in6_addr() {
        let raw_ip_address: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
        let ip_address = IPAddress::new(&raw_ip_address);
        let addr = super::to_in6_addr(&ip_address);
        // The bytes of the structure are the bytes of the address.
        assert_eq!(addr, raw_ip_address);
    }

    #[test]
    #[should_panic(expected = "ToInAddr needs an IPv4 address")]
    fn to_in_addr_refuses_ipv6() {
        let ip_address = IPAddress::new(&[0u8; 16]);
        let _ = super::to_in_addr(&ip_address);
    }

    #[test]
    #[should_panic(expected = "ToIn6Addr needs an IPv6 address")]
    fn to_in6_addr_refuses_ipv4() {
        let ip_address = IPAddress::new(&[0u8; 4]);
        let _ = super::to_in6_addr(&ip_address);
    }
}
