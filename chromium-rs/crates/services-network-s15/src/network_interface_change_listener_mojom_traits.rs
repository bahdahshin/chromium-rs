// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/network_interface_change_listener_mojom_traits.h`
//! and `.cc`: the traits of the address map and the online links of the Linux
//! network interface listener, and of `ifaddrmsg`.
//!
//! The C++ `AddressMap` read calls `ReadAddressMap`, which reads each IP address
//! with the IP address traits. Those are not in this crate, so the caller gives
//! the read of one address, `ip_from_mojom`, which returns `None` if it fails.

use std::collections::{BTreeMap, HashSet};

use chromium_mojom::services::network::public::mojom::ip_address::IPAddress as wire_ip_address;
use chromium_mojom::services::network::public::mojom::network_interface_change_listener as wire;
use net_base_s1::ip_address::IPAddress;
use net_base_s2::address_map_linux::IfAddrMsg;

/// `StructTraits<IfAddrMsgDataView, struct ifaddrmsg>`: the fields of the
/// message. The C++ getter widens `ifa_index` to 64 bits, which is the value
/// of the wire field, and `Read` copies every field and returns true.
pub fn if_addr_msg_to_mojom(msg: &IfAddrMsg) -> wire::IfAddrMsg {
    wire::IfAddrMsg {
        ifa_family: msg.ifa_family,
        ifa_prefixlen: msg.ifa_prefixlen,
        ifa_flags: msg.ifa_flags,
        ifa_scope: msg.ifa_scope,
        ifa_index: msg.ifa_index,
    }
}

/// `StructTraits<IfAddrMsgDataView, struct ifaddrmsg>::Read`.
pub fn if_addr_msg_from_mojom(obj: wire::IfAddrMsg) -> IfAddrMsg {
    IfAddrMsg {
        ifa_family: obj.ifa_family,
        ifa_prefixlen: obj.ifa_prefixlen,
        ifa_flags: obj.ifa_flags,
        ifa_scope: obj.ifa_scope,
        ifa_index: obj.ifa_index,
    }
}

/// `StructTraits<AddressMapDataView, net::AddressMapOwnerLinux::AddressMap>::Read`.
///
/// Each address is read with `ip_from_mojom`. A failed read fails the whole
/// map. A key that comes twice keeps its first value, as `std::map::emplace`
/// does in the mojo map read.
pub fn address_map_from_mojom(
    obj: wire::AddressMap,
    ip_from_mojom: impl Fn(&wire_ip_address) -> Option<IPAddress>,
) -> Option<BTreeMap<IPAddress, IfAddrMsg>> {
    let mut address_map = BTreeMap::new();
    for (address, msg) in obj.address_map {
        let ip = ip_from_mojom(&address)?;
        address_map
            .entry(ip)
            .or_insert_with(|| if_addr_msg_from_mojom(msg));
    }
    Some(address_map)
}

/// `StructTraits<OnlineLinksDataView, std::unordered_set<int>>::Read`.
///
/// A link that comes twice is an error, since the value is a set.
pub fn online_links_from_mojom(obj: wire::OnlineLinks) -> Option<HashSet<i32>> {
    let mut online_links = HashSet::with_capacity(obj.online_links.len());
    for link in obj.online_links {
        if !online_links.insert(link) {
            // There was a duplicate link value in the array, but it's supposed to be
            // a set.
            return None;
        }
    }
    Some(online_links)
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s1::ip_address::IPAddressBytes;
    use services_network_s10::network_interface_mojom_traits::{
        ip_address_from_mojom, ip_address_to_mojom,
    };

    fn ip(bytes: &[u8]) -> IPAddress {
        IPAddress::from_ip_address_bytes(IPAddressBytes::from_span(bytes))
    }

    #[test]
    fn if_addr_msg() {
        let original = IfAddrMsg {
            ifa_family: 1,
            ifa_prefixlen: 2,
            ifa_flags: 3,
            ifa_scope: 4,
            ifa_index: 5,
        };
        let copied = if_addr_msg_from_mojom(if_addr_msg_to_mojom(&original));
        assert_eq!(original, copied);
    }

    #[test]
    fn online_links() {
        let original = wire::OnlineLinks {
            online_links: vec![1, 2, 3],
        };
        let copied = online_links_from_mojom(original).unwrap_or_default();
        assert_eq!(copied, HashSet::from([1, 2, 3]));
    }

    #[test]
    fn online_links_reject_a_duplicate() {
        let duplicate = wire::OnlineLinks {
            online_links: vec![1, 2, 1],
        };
        assert!(online_links_from_mojom(duplicate).is_none());
    }

    #[test]
    fn address_map() {
        let addr1 = [192u8, 168, 0, 1];
        let addr2 = [0xFEu8, 0xDC, 0xBA, 0x98, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let ip_address1 = ip(&addr1);
        let ip_address2 = ip(&addr2);
        let msg1 = IfAddrMsg {
            ifa_family: 1,
            ifa_prefixlen: 2,
            ifa_flags: 3,
            ifa_scope: 4,
            ifa_index: 5,
        };
        let msg2 = IfAddrMsg {
            ifa_family: 6,
            ifa_prefixlen: 7,
            ifa_flags: 8,
            ifa_scope: 9,
            ifa_index: 10,
        };
        let original: BTreeMap<IPAddress, IfAddrMsg> = [(ip_address1, msg1), (ip_address2, msg2)]
            .into_iter()
            .collect();
        let wire_map = wire::AddressMap {
            address_map: original
                .iter()
                .map(|(address, msg)| (ip_address_to_mojom(address), if_addr_msg_to_mojom(msg)))
                .collect(),
        };
        let copied = address_map_from_mojom(wire_map, ip_address_from_mojom);
        assert_eq!(copied, Some(original));
    }
}
