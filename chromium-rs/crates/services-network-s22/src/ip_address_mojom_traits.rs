// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/ip_address_mojom_traits.{h,cc}`.

use net_base_s1::ip_address::IPAddress;

/// `address_bytes`: the bytes of the address, as the wire carries them.
pub fn address_bytes(ip_address: &IPAddress) -> &[u8] {
    // The address has 0, 4 or 16 bytes; an empty address has none.
    let bytes = ip_address.bytes();
    bytes.data().get(..bytes.size()).unwrap_or(&[])
}

/// `StructTraits<IPAddressDataView, net::IPAddress>::Read`. Accepts an empty
/// address, or one of 4 (IPv4) or 16 (IPv6) bytes.
pub fn read(bytes: &[u8]) -> Option<IPAddress> {
    if !bytes.is_empty()
        && bytes.len() != IPAddress::IPV4_ADDRESS_SIZE
        && bytes.len() != IPAddress::IPV6_ADDRESS_SIZE
    {
        return None;
    }
    Some(IPAddress::new(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipv4() {
        let original = IPAddress::new(&[1, 2, 3, 4]);
        let deserialized = read(address_bytes(&original)).expect("valid");
        assert_eq!(original, deserialized);
    }

    #[test]
    fn ipv6() {
        let original = IPAddress::new(&(1u8..=16).collect::<Vec<u8>>());
        let deserialized = read(address_bytes(&original)).expect("valid");
        assert_eq!(original, deserialized);
    }

    #[test]
    fn invalid_address() {
        let original = IPAddress::new(&[1, 2, 3, 4, 5]);
        assert!(!original.is_valid());
        assert_eq!(read(address_bytes(&original)), None);
    }
}
