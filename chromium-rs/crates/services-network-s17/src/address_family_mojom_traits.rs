// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/address_family_mojom_traits.{h,cc}`.
//!
//! The C++ `EnumTraits` has `ToMojom` and `FromMojom`. Both sides of the
//! mapping list every value, so the C++ `NOTREACHED()` after each switch is
//! reached only for values that do not exist.

use chromium_mojom::services::network::public::mojom::address_family::AddressFamily as Wire;
use net_base_s2::address_family::AddressFamily;

/// `EnumTraits<network::mojom::AddressFamily, net::AddressFamily>::ToMojom`.
pub fn to_mojom(address_family: AddressFamily) -> Wire {
    match address_family {
        AddressFamily::Unspecified => Wire::UNSPECIFIED,
        AddressFamily::Ipv4 => Wire::IPV4,
        AddressFamily::Ipv6 => Wire::IPV6,
    }
}

/// `EnumTraits<network::mojom::AddressFamily, net::AddressFamily>::FromMojom`.
pub fn from_mojom(address_family: Wire) -> AddressFamily {
    match address_family {
        Wire::UNSPECIFIED => AddressFamily::Unspecified,
        Wire::IPV4 => AddressFamily::Ipv4,
        Wire::IPV6 => AddressFamily::Ipv6,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_value() {
        for value in [
            AddressFamily::Unspecified,
            AddressFamily::Ipv4,
            AddressFamily::Ipv6,
        ] {
            assert_eq!(from_mojom(to_mojom(value)), value);
        }
    }

    #[test]
    fn maps_to_the_mojom_names() {
        assert_eq!(to_mojom(AddressFamily::Unspecified), Wire::UNSPECIFIED);
        assert_eq!(to_mojom(AddressFamily::Ipv4), Wire::IPV4);
        assert_eq!(to_mojom(AddressFamily::Ipv6), Wire::IPV6);
    }
}
