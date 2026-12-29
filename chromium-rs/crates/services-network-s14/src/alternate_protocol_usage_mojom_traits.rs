// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/alternate_protocol_usage_mojom_traits.{h,cc}`.
//!
//! The C++ `EnumTraits` become two functions. `to_mojom` maps every net value
//! and the default to `kUnspecifiedReason`. `from_mojom` maps the mojom values
//! one to one. See the crate documentation for the one value that differs.

use chromium_mojom::services::network::public::mojom::alternate_protocol_usage::AlternateProtocolUsage as MojomAlternateProtocolUsage;
use net_http_s4::alternate_protocol_usage::{AlternateProtocolUsage, ALTERNATE_PROTOCOL_USAGE_MAX};

/// `EnumTraits<network::mojom::AlternateProtocolUsage, net::AlternateProtocolUsage>::ToMojom`.
pub fn to_mojom(input: AlternateProtocolUsage) -> MojomAlternateProtocolUsage {
    match input {
        AlternateProtocolUsage::NoRace => MojomAlternateProtocolUsage::kNoRace,
        AlternateProtocolUsage::WonRace => MojomAlternateProtocolUsage::kWonRace,
        AlternateProtocolUsage::MainJobWonRace => MojomAlternateProtocolUsage::kMainJobWonRace,
        AlternateProtocolUsage::MappingMissing => MojomAlternateProtocolUsage::kMappingMissing,
        AlternateProtocolUsage::Broken => MojomAlternateProtocolUsage::kBroken,
        AlternateProtocolUsage::DnsAlpnH3JobWonWithoutRace => {
            MojomAlternateProtocolUsage::kDnsAlpnH3JobWonWithoutRace
        }
        AlternateProtocolUsage::DnsAlpnH3JobWonRace => {
            MojomAlternateProtocolUsage::kDnsAlpnH3JobWonRace
        }
        // The C++ `default:` case. It also covers the reason that is unknown.
        AlternateProtocolUsage::UnspecifiedReason => {
            MojomAlternateProtocolUsage::kUnspecifiedReason
        }
    }
}

/// `EnumTraits<network::mojom::AlternateProtocolUsage, net::AlternateProtocolUsage>::FromMojom`
/// for the values that `net::AlternateProtocolUsage` has.
///
/// `kMaxValue` and `kUnspecifiedReason` are the same number (7), and the C++
/// switch maps it to `ALTERNATE_PROTOCOL_USAGE_MAX`. This function cannot
/// return that value, so it maps 7 to `UnspecifiedReason`. Use
/// [`from_mojom_value`] where the value 8 must come out as in C++.
pub fn from_mojom(input: MojomAlternateProtocolUsage) -> AlternateProtocolUsage {
    match input {
        MojomAlternateProtocolUsage::kNoRace => AlternateProtocolUsage::NoRace,
        MojomAlternateProtocolUsage::kWonRace => AlternateProtocolUsage::WonRace,
        MojomAlternateProtocolUsage::kMainJobWonRace => AlternateProtocolUsage::MainJobWonRace,
        MojomAlternateProtocolUsage::kMappingMissing => AlternateProtocolUsage::MappingMissing,
        MojomAlternateProtocolUsage::kBroken => AlternateProtocolUsage::Broken,
        MojomAlternateProtocolUsage::kDnsAlpnH3JobWonWithoutRace => {
            AlternateProtocolUsage::DnsAlpnH3JobWonWithoutRace
        }
        MojomAlternateProtocolUsage::kDnsAlpnH3JobWonRace => {
            AlternateProtocolUsage::DnsAlpnH3JobWonRace
        }
        MojomAlternateProtocolUsage::kUnspecifiedReason => {
            AlternateProtocolUsage::UnspecifiedReason
        }
    }
}

/// `EnumTraits::FromMojom` with the C++ result for every mojom value.
///
/// The C++ `case kMaxValue` returns `ALTERNATE_PROTOCOL_USAGE_MAX` (8), and
/// `kMaxValue` is the same number as `kUnspecifiedReason` (7), so 7 gives 8.
/// The other values give their `net::AlternateProtocolUsage` numbers.
pub fn from_mojom_value(input: MojomAlternateProtocolUsage) -> i32 {
    match input {
        MojomAlternateProtocolUsage::kUnspecifiedReason => ALTERNATE_PROTOCOL_USAGE_MAX,
        other => from_mojom(other) as i32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_mojom_maps_each_value() {
        assert_eq!(
            to_mojom(AlternateProtocolUsage::NoRace),
            MojomAlternateProtocolUsage::kNoRace
        );
        assert_eq!(
            to_mojom(AlternateProtocolUsage::Broken),
            MojomAlternateProtocolUsage::kBroken
        );
        assert_eq!(
            to_mojom(AlternateProtocolUsage::DnsAlpnH3JobWonRace),
            MojomAlternateProtocolUsage::kDnsAlpnH3JobWonRace
        );
        assert_eq!(
            to_mojom(AlternateProtocolUsage::UnspecifiedReason),
            MojomAlternateProtocolUsage::kUnspecifiedReason
        );
    }

    #[test]
    fn from_mojom_value_matches_cpp_switch() {
        assert_eq!(from_mojom_value(MojomAlternateProtocolUsage::kNoRace), 0);
        assert_eq!(
            from_mojom_value(MojomAlternateProtocolUsage::kDnsAlpnH3JobWonRace),
            6
        );
        // C++ `case kMaxValue` is the same number as kUnspecifiedReason.
        assert_eq!(
            from_mojom_value(MojomAlternateProtocolUsage::kUnspecifiedReason),
            8
        );
    }

    #[test]
    fn round_trips_every_usage() {
        let all = [
            AlternateProtocolUsage::NoRace,
            AlternateProtocolUsage::WonRace,
            AlternateProtocolUsage::MainJobWonRace,
            AlternateProtocolUsage::MappingMissing,
            AlternateProtocolUsage::Broken,
            AlternateProtocolUsage::DnsAlpnH3JobWonWithoutRace,
            AlternateProtocolUsage::DnsAlpnH3JobWonRace,
            AlternateProtocolUsage::UnspecifiedReason,
        ];
        for usage in all {
            assert_eq!(from_mojom(to_mojom(usage)), usage);
        }
    }
}
