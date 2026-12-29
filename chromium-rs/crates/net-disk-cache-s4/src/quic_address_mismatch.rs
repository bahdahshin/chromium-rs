// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/quic/quic_address_mismatch.{h,cc}`: classifies how two QUIC
//! endpoints differ, for a histogram.
//!
//! The C++ enum `QuicAddressMismatch` has enumerators with the same value (the
//! `_BASE` names are aliases), so the values are constants here, and the
//! function returns an `i32` as the C++ does.

use net_base_s1::ip_address::{convert_ipv4_mapped_ipv6_to_ipv4, IPAddress};
use net_base_s2::ip_endpoint::IPEndPoint;

/// `QUIC_ADDRESS_MISMATCH_BASE`: the addresses don't match.
pub const QUIC_ADDRESS_MISMATCH_BASE: i32 = 0;
/// `QUIC_ADDRESS_MISMATCH_V4_V4`.
pub const QUIC_ADDRESS_MISMATCH_V4_V4: i32 = 0;
/// `QUIC_ADDRESS_MISMATCH_V6_V6`.
pub const QUIC_ADDRESS_MISMATCH_V6_V6: i32 = 1;
/// `QUIC_ADDRESS_MISMATCH_V4_V6`.
pub const QUIC_ADDRESS_MISMATCH_V4_V6: i32 = 2;
/// `QUIC_ADDRESS_MISMATCH_V6_V4`.
pub const QUIC_ADDRESS_MISMATCH_V6_V4: i32 = 3;
/// `QUIC_PORT_MISMATCH_BASE`: the addresses match, but the ports don't match.
pub const QUIC_PORT_MISMATCH_BASE: i32 = 4;
/// `QUIC_PORT_MISMATCH_V4_V4`.
pub const QUIC_PORT_MISMATCH_V4_V4: i32 = 4;
/// `QUIC_PORT_MISMATCH_V6_V6`.
pub const QUIC_PORT_MISMATCH_V6_V6: i32 = 5;
/// `QUIC_ADDRESS_AND_PORT_MATCH_BASE`.
pub const QUIC_ADDRESS_AND_PORT_MATCH_BASE: i32 = 6;
/// `QUIC_ADDRESS_AND_PORT_MATCH_V4_V4`.
pub const QUIC_ADDRESS_AND_PORT_MATCH_V4_V4: i32 = 6;
/// `QUIC_ADDRESS_AND_PORT_MATCH_V6_V6`.
pub const QUIC_ADDRESS_AND_PORT_MATCH_V6_V6: i32 = 7;
/// `QUIC_ADDRESS_MISMATCH_MAX`: the number of values.
pub const QUIC_ADDRESS_MISMATCH_MAX: i32 = 8;

/// `GetAddressMismatch`: returns the value of the `QuicAddressMismatch` enum
/// that says how `first_address` differs from `second_address`. Returns -1 if
/// either address is empty.
pub fn get_address_mismatch(first_address: &IPEndPoint, second_address: &IPEndPoint) -> i32 {
    if first_address.address().empty() || second_address.address().empty() {
        return -1;
    }

    let mut first_ip_address = *first_address.address();
    if first_ip_address.is_ipv4_mapped_ipv6() {
        first_ip_address = convert_mapped(&first_ip_address);
    }

    let mut second_ip_address = *second_address.address();
    if second_ip_address.is_ipv4_mapped_ipv6() {
        second_ip_address = convert_mapped(&second_ip_address);
    }

    let mut sample = if first_ip_address != second_ip_address {
        QUIC_ADDRESS_MISMATCH_BASE
    } else if first_address.port() != second_address.port() {
        QUIC_PORT_MISMATCH_BASE
    } else {
        QUIC_ADDRESS_AND_PORT_MATCH_BASE
    };

    // Add an offset to `sample`:
    //   V4_V4: add 0
    //   V6_V6: add 1
    //   V4_V6: add 2
    //   V6_V4: add 3
    let first_ipv4 = first_ip_address.is_ipv4();
    if first_ipv4 != second_ip_address.is_ipv4() {
        // CHECK_EQ(sample, QUIC_ADDRESS_MISMATCH_BASE).
        assert_eq!(sample, QUIC_ADDRESS_MISMATCH_BASE);
        sample += 2;
    }

    if !first_ipv4 {
        sample += 1;
    }

    sample
}

/// `ConvertIPv4MappedIPv6ToIPv4` on an address that is known to be mapped. The
/// callers check `IsIPv4MappedIPv6` first, so the address is always converted.
fn convert_mapped(address: &IPAddress) -> IPAddress {
    match convert_ipv4_mapped_ipv6_to_ipv4(address) {
        Some(converted) => converted,
        // Unreachable: the caller has checked `is_ipv4_mapped_ipv6`.
        None => *address,
    }
}

#[cfg(test)]
mod tests {
    use net_base_s1::ip_address::{convert_ipv4_to_ipv4_mapped_ipv6, IPAddress};
    use net_base_s2::ip_endpoint::IPEndPoint;

    use super::{
        get_address_mismatch, QUIC_ADDRESS_AND_PORT_MATCH_V4_V4, QUIC_ADDRESS_AND_PORT_MATCH_V6_V6,
        QUIC_ADDRESS_MISMATCH_V4_V4, QUIC_ADDRESS_MISMATCH_V4_V6, QUIC_ADDRESS_MISMATCH_V6_V4,
        QUIC_ADDRESS_MISMATCH_V6_V6, QUIC_PORT_MISMATCH_V4_V4, QUIC_PORT_MISMATCH_V6_V6,
    };

    fn literal(text: &str) -> IPAddress {
        IPAddress::from_ip_literal(text).expect("valid literal")
    }

    fn mapped(address: &IPAddress) -> IPAddress {
        convert_ipv4_to_ipv4_mapped_ipv6(address).expect("IPv4 address")
    }

    fn endpoint(address: IPAddress, port: u16) -> IPEndPoint {
        IPEndPoint::new(address, port, None)
    }

    // Test all cases of the GetAddressMismatch function.
    #[test]
    fn get_address_mismatch_cases() {
        let ip4_1 = literal("1.2.3.4");
        let ip4_2 = literal("5.6.7.8");
        let ip6_1 = literal("1234::1");
        let ip6_2 = literal("1234::2");
        let ip4_mapped_1 = mapped(&ip4_1);
        let ip4_mapped_2 = mapped(&ip4_2);

        assert_ne!(ip4_1, ip4_2);
        assert_ne!(ip6_1, ip6_2);
        assert_ne!(ip4_mapped_1, ip4_mapped_2);

        let empty = IPEndPoint::default();
        assert_eq!(-1, get_address_mismatch(&empty, &empty));
        assert_eq!(-1, get_address_mismatch(&empty, &endpoint(ip4_1, 443)));
        assert_eq!(-1, get_address_mismatch(&endpoint(ip4_1, 443), &empty));
        assert_eq!(
            QUIC_ADDRESS_AND_PORT_MATCH_V4_V4,
            get_address_mismatch(&endpoint(ip4_1, 443), &endpoint(ip4_1, 443))
        );
        assert_eq!(
            QUIC_ADDRESS_AND_PORT_MATCH_V4_V4,
            get_address_mismatch(&endpoint(ip4_1, 443), &endpoint(ip4_mapped_1, 443))
        );
        assert_eq!(
            QUIC_ADDRESS_AND_PORT_MATCH_V4_V4,
            get_address_mismatch(&endpoint(ip4_mapped_1, 443), &endpoint(ip4_mapped_1, 443))
        );
        assert_eq!(
            QUIC_ADDRESS_AND_PORT_MATCH_V6_V6,
            get_address_mismatch(&endpoint(ip6_1, 443), &endpoint(ip6_1, 443))
        );
        assert_eq!(
            QUIC_PORT_MISMATCH_V4_V4,
            get_address_mismatch(&endpoint(ip4_1, 80), &endpoint(ip4_1, 443))
        );
        assert_eq!(
            QUIC_PORT_MISMATCH_V4_V4,
            get_address_mismatch(&endpoint(ip4_1, 80), &endpoint(ip4_mapped_1, 443))
        );
        assert_eq!(
            QUIC_PORT_MISMATCH_V4_V4,
            get_address_mismatch(&endpoint(ip4_mapped_1, 80), &endpoint(ip4_mapped_1, 443))
        );
        assert_eq!(
            QUIC_PORT_MISMATCH_V6_V6,
            get_address_mismatch(&endpoint(ip6_1, 80), &endpoint(ip6_1, 443))
        );
        assert_eq!(
            QUIC_ADDRESS_MISMATCH_V4_V4,
            get_address_mismatch(&endpoint(ip4_1, 443), &endpoint(ip4_2, 443))
        );
        assert_eq!(
            QUIC_ADDRESS_MISMATCH_V4_V4,
            get_address_mismatch(&endpoint(ip4_1, 443), &endpoint(ip4_mapped_2, 443))
        );
        assert_eq!(
            QUIC_ADDRESS_MISMATCH_V4_V4,
            get_address_mismatch(&endpoint(ip4_mapped_1, 443), &endpoint(ip4_mapped_2, 443))
        );
        assert_eq!(
            QUIC_ADDRESS_MISMATCH_V4_V4,
            get_address_mismatch(&endpoint(ip4_1, 80), &endpoint(ip4_2, 443))
        );
        assert_eq!(
            QUIC_ADDRESS_MISMATCH_V4_V4,
            get_address_mismatch(&endpoint(ip4_1, 80), &endpoint(ip4_mapped_2, 443))
        );
        assert_eq!(
            QUIC_ADDRESS_MISMATCH_V4_V4,
            get_address_mismatch(&endpoint(ip4_mapped_1, 80), &endpoint(ip4_mapped_2, 443))
        );
        assert_eq!(
            QUIC_ADDRESS_MISMATCH_V6_V6,
            get_address_mismatch(&endpoint(ip6_1, 443), &endpoint(ip6_2, 443))
        );
        assert_eq!(
            QUIC_ADDRESS_MISMATCH_V6_V6,
            get_address_mismatch(&endpoint(ip6_1, 80), &endpoint(ip6_2, 443))
        );
        assert_eq!(
            QUIC_ADDRESS_MISMATCH_V4_V6,
            get_address_mismatch(&endpoint(ip4_1, 443), &endpoint(ip6_1, 443))
        );
        assert_eq!(
            QUIC_ADDRESS_MISMATCH_V4_V6,
            get_address_mismatch(&endpoint(ip4_mapped_1, 443), &endpoint(ip6_1, 443))
        );
        assert_eq!(
            QUIC_ADDRESS_MISMATCH_V4_V6,
            get_address_mismatch(&endpoint(ip4_1, 80), &endpoint(ip6_1, 443))
        );
        assert_eq!(
            QUIC_ADDRESS_MISMATCH_V4_V6,
            get_address_mismatch(&endpoint(ip4_mapped_1, 80), &endpoint(ip6_1, 443))
        );
        assert_eq!(
            QUIC_ADDRESS_MISMATCH_V6_V4,
            get_address_mismatch(&endpoint(ip6_1, 443), &endpoint(ip4_1, 443))
        );
        assert_eq!(
            QUIC_ADDRESS_MISMATCH_V6_V4,
            get_address_mismatch(&endpoint(ip6_1, 443), &endpoint(ip4_mapped_1, 443))
        );
        assert_eq!(
            QUIC_ADDRESS_MISMATCH_V6_V4,
            get_address_mismatch(&endpoint(ip6_1, 80), &endpoint(ip4_1, 443))
        );
        assert_eq!(
            QUIC_ADDRESS_MISMATCH_V6_V4,
            get_address_mismatch(&endpoint(ip6_1, 80), &endpoint(ip4_mapped_1, 443))
        );
    }
}
