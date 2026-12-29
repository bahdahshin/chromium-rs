// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/alternate_protocol_usage.h`.

/// `net::AlternateProtocolUsage`. The values are used in histograms and must
/// not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[repr(i32)]
pub enum AlternateProtocolUsage {
    NoRace = 0,
    WonRace = 1,
    MainJobWonRace = 2,
    MappingMissing = 3,
    Broken = 4,
    DnsAlpnH3JobWonWithoutRace = 5,
    DnsAlpnH3JobWonRace = 6,
    /// The default of `HttpResponseInfo::alternate_protocol_usage`.
    #[default]
    UnspecifiedReason = 7,
}

/// `ALTERNATE_PROTOCOL_USAGE_MAX`: one more than the largest value.
pub const ALTERNATE_PROTOCOL_USAGE_MAX: i32 = 8;

/// `net::AdvertisedAltSvcState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum AdvertisedAltSvcState {
    #[default]
    Unknown = 0,
    QuicNotBroken = 1,
    QuicBroken = 2,
}

/// `AdvertisedAltSvcState::kMaxValue`.
pub const ADVERTISED_ALT_SVC_STATE_MAX_VALUE: AdvertisedAltSvcState =
    AdvertisedAltSvcState::QuicBroken;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_persisted_numbers() {
        assert_eq!(0, AlternateProtocolUsage::NoRace as i32);
        assert_eq!(7, AlternateProtocolUsage::UnspecifiedReason as i32);
        assert_eq!(ALTERNATE_PROTOCOL_USAGE_MAX, 8);
        assert_eq!(2, AdvertisedAltSvcState::QuicBroken as i32);
    }
}
