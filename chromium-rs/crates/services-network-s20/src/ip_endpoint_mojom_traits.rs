// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/ip_endpoint_mojom_traits.{h,cc}`: the
//! `StructTraits` of `net::IPEndPoint`, and the `IPAddress` read that the
//! endpoint needs (`services/network/public/cpp/ip_address_mojom_traits.cc`).

use chromium_mojom::services::network::public::mojom::ip_address::IPAddress as WireIpAddress;
use chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint as Wire;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;

/// `StructTraits<IPEndPointDataView, net::IPEndPoint>::address`.
pub fn address(endpoint: &IPEndPoint) -> &IPAddress {
    endpoint.address()
}

/// `StructTraits<IPEndPointDataView, net::IPEndPoint>::port`.
pub fn port(endpoint: &IPEndPoint) -> u16 {
    endpoint.port()
}

/// `StructTraits<IPAddressDataView, net::IPAddress>::Read`. The address is
/// empty, or 4 bytes (IPv4) or 16 bytes (IPv6). Any other length is refused.
pub fn read_ip_address(data: &WireIpAddress) -> Option<IPAddress> {
    let bytes = &data.address_bytes;
    if !bytes.is_empty()
        && bytes.len() != IPAddress::IPV4_ADDRESS_SIZE
        && bytes.len() != IPAddress::IPV6_ADDRESS_SIZE
    {
        return None;
    }
    Some(IPAddress::new(bytes))
}

/// `StructTraits<IPEndPointDataView, net::IPEndPoint>::Read`: the address is
/// read first, and a refused address refuses the whole endpoint. The scope id
/// is not set, as in the C++ constructor call.
pub fn read(data: Wire) -> Option<IPEndPoint> {
    let address = read_ip_address(&data.address)?;
    Some(IPEndPoint::new(address, data.port, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipv4_endpoint_round_trip() {
        let wire = Wire {
            address: WireIpAddress {
                address_bytes: vec![192, 168, 0, 1],
            },
            port: 8080,
        };
        let endpoint = read(wire).expect("a 4 byte address is valid");
        assert_eq!(address(&endpoint).bytes().span(), &[192, 168, 0, 1]);
        assert_eq!(port(&endpoint), 8080);
        assert_eq!(endpoint.scope_id(), None);
    }

    #[test]
    fn ipv6_endpoint_round_trip() {
        let mut bytes = vec![0u8; 16];
        bytes[15] = 1;
        let endpoint = read(Wire {
            address: WireIpAddress {
                address_bytes: bytes.clone(),
            },
            port: 443,
        })
        .expect("a 16 byte address is valid");
        assert_eq!(address(&endpoint).bytes().span(), bytes.as_slice());
        assert_eq!(port(&endpoint), 443);
    }

    #[test]
    fn empty_address_is_accepted() {
        let endpoint = read(Wire {
            address: WireIpAddress {
                address_bytes: Vec::new(),
            },
            port: 0,
        })
        .expect("an empty address is accepted, as in the C++");
        assert!(address(&endpoint).bytes().span().is_empty());
    }

    #[test]
    fn wrong_length_address_is_refused() {
        for len in [1usize, 3, 5, 15, 17] {
            let wire = Wire {
                address: WireIpAddress {
                    address_bytes: vec![7; len],
                },
                port: 1,
            };
            assert!(read(wire).is_none(), "length {len} must be refused");
        }
    }
}
