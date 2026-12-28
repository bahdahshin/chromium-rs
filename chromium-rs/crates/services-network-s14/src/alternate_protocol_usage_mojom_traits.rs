// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/alternate_protocol_usage_mojom_traits.{h,cc}`.
//!
//! The C++ `EnumTraits` become two functions. `to_mojom` maps every net value
//! and the default to `kUnspecifiedReason`. `from_mojom` maps the mojom values
//! one to one. See the crate documentation for the one value that differs.

use chromium_mojom::services::network::public::mojom::alternate_protocol_usage::AlternateProtocolUsage as MojomAlternateProtocolUsage;
use net_http_s4::alternate_protocol_usage::AlternateProtocolUsage;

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

/// `EnumTraits<network::mojom::AlternateProtocolUsage, net::AlternateProtocolUsage>::FromMojom`.
///
/// The C++ maps `kMaxValue` to `ALTERNATE_PROTOCOL_USAGE_MAX`, which is 8. That
/// value is not a usage, and `kMaxValue` has the same number as
/// `kUnspecifiedReason` (7). This port has no value 8, so both map to
/// `UnspecifiedReason`. See the crate documentation.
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
