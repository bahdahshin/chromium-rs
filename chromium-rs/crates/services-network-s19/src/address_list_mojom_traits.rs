// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/address_list_mojom_traits.{h,cc}`: the
//! `StructTraits` of `net::AddressList`.
//!
//! The C++ getters are the functions [`addresses`] and [`dns_aliases`]. The C++
//! `Read` is [`read`]: it returns `None` where the C++ returns false, that is
//! when an address of the list does not read.

use chromium_mojom::services::network::public::mojom::address_list::AddressList as WireAddressList;
use chromium_mojom::services::network::public::mojom::ip_endpoint::IPEndPoint as WireIpEndPoint;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s4::address_list::AddressList;
use services_network_s10::network_interface_mojom_traits::{
    ip_address_from_mojom, ip_address_to_mojom,
};

/// `StructTraits<AddressListDataView, net::AddressList>::addresses`.
pub fn addresses(obj: &AddressList) -> &[IPEndPoint] {
    obj.endpoints()
}

/// `StructTraits<AddressListDataView, net::AddressList>::dns_aliases`.
pub fn dns_aliases(obj: &AddressList) -> &[String] {
    obj.dns_aliases()
}

/// Reads one endpoint, as the `IPEndPointDataView` read of the C++ does: the
/// address is read first, and it fails with the address.
fn ip_endpoint_from_mojom(input: &WireIpEndPoint) -> Option<IPEndPoint> {
    let address = ip_address_from_mojom(&input.address)?;
    Some(IPEndPoint::new(address, input.port, None))
}

/// The mojom form of one endpoint, from its getters.
fn ip_endpoint_to_mojom(endpoint: &IPEndPoint) -> WireIpEndPoint {
    WireIpEndPoint {
        address: ip_address_to_mojom(endpoint.address()),
        port: endpoint.port(),
    }
}

/// `StructTraits<AddressListDataView, net::AddressList>::Read`. Returns `None`
/// if an address does not read. The C++ reads the endpoints into the list and
/// then sets the DNS aliases.
pub fn read(data: &WireAddressList) -> Option<AddressList> {
    let endpoints = data
        .addresses
        .iter()
        .map(ip_endpoint_from_mojom)
        .collect::<Option<Vec<IPEndPoint>>>()?;
    let mut out = AddressList::from_endpoints(endpoints);
    out.set_dns_aliases(data.dns_aliases.clone());
    Some(out)
}

/// The mojom struct of a list, built from [`addresses`] and [`dns_aliases`].
pub fn to_mojom(obj: &AddressList) -> WireAddressList {
    WireAddressList {
        addresses: addresses(obj).iter().map(ip_endpoint_to_mojom).collect(),
        dns_aliases: dns_aliases(obj).to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::services::network::public::mojom::ip_address::IPAddress as WireIpAddress;
    use net_base_s1::ip_address::IPAddress;

    fn endpoint(last_octet: u8, port: u16) -> IPEndPoint {
        IPEndPoint::new(IPAddress::new(&[192, 168, 0, last_octet]), port, None)
    }

    #[test]
    fn round_trip_keeps_endpoints_and_aliases() {
        let mut list = AddressList::from_endpoints(vec![endpoint(1, 80), endpoint(2, 443)]);
        list.set_dns_aliases(vec!["a.test".to_string(), "b.test".to_string()]);

        let wire = to_mojom(&list);
        let back = read(&wire).expect("valid list reads");

        assert_eq!(back.endpoints(), list.endpoints());
        assert_eq!(back.dns_aliases(), list.dns_aliases());
    }

    #[test]
    fn empty_list_reads_empty() {
        let wire = WireAddressList {
            addresses: Vec::new(),
            dns_aliases: Vec::new(),
        };
        let list = read(&wire).expect("empty list reads");
        assert!(list.endpoints().is_empty());
        assert!(list.dns_aliases().is_empty());
    }

    #[test]
    fn address_of_bad_size_fails_the_whole_list() {
        let mut wire = to_mojom(&AddressList::from_endpoints(vec![endpoint(1, 80)]));
        assert!(read(&wire).is_some());

        wire.addresses.push(WireIpEndPoint {
            address: WireIpAddress {
                address_bytes: vec![1, 2, 3],
            },
            port: 2,
        });
        assert!(read(&wire).is_none());
    }
}
