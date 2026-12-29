// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/smbfs/ip_address_mojom_traits.{h,cc}`.
//!
//! The C++ `StructTraits` specialisation converts between the mojom
//! `smbfs::mojom::IPAddress` and `net::IPAddress`. The mojom struct is a plain
//! Rust struct in `chromium-mojom`, so the two conversions are functions.

use chromium_mojom::chromeos::ash::components::smbfs::mojom::ip_address::IPAddress as MojomIpAddress;
use net_base_s1::ip_address::IPAddress;

/// `StructTraits::address_bytes`: the bytes of the address.
pub fn address_bytes(ip_address: &IPAddress) -> &[u8] {
    ip_address.bytes().span()
}

/// `StructTraits::Read`: converts a mojom IP address to a `net::IPAddress`.
///
/// Returns `None` if the mojom message is not valid. The C++ accepts an empty
/// byte array, which gives an empty address, and sizes of 4 and 16 bytes. Any
/// other size makes the message invalid.
pub fn read(data: &MojomIpAddress) -> Option<IPAddress> {
    let bytes = &data.address_bytes;
    if !bytes.is_empty()
        && bytes.len() != IPAddress::IPV4_ADDRESS_SIZE
        && bytes.len() != IPAddress::IPV6_ADDRESS_SIZE
    {
        return None;
    }
    Some(IPAddress::new(bytes))
}
