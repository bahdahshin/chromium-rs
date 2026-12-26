// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/trust_tokens/types.{h,cc}`, in namespace
//! `network::internal`.

use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::services::network::public::mojom::trust_tokens::{
    TrustTokenOperationType, TrustTokenProtocolVersion,
};
use chromium_proto::services::network::trust_tokens::proto::public::Timestamp;

/// C++ `internal::TimestampToTime`: the time since the Windows epoch.
pub fn TimestampToTime(timestamp: &Timestamp) -> Time {
    Time::from_origin(TimeDelta::from_micros(timestamp.micros()))
}

/// C++ `internal::TimeToTimestamp`.
pub fn TimeToTimestamp(time: Time) -> Timestamp {
    Timestamp {
        micros: Some(time.since_origin().in_micros()),
        ..Default::default()
    }
}

/// C++ `internal::TrustTokenOperationTypeToString`. The strings are used to
/// build histogram names.
pub fn TrustTokenOperationTypeToString(type_: TrustTokenOperationType) -> &'static str {
    match type_ {
        TrustTokenOperationType::kIssuance => "Issuance",
        TrustTokenOperationType::kRedemption => "Redemption",
        TrustTokenOperationType::kSigning => "Signing",
    }
}

/// C++ `internal::ProtocolVersionToString`.
pub fn ProtocolVersionToString(my_version: TrustTokenProtocolVersion) -> &'static str {
    match my_version {
        TrustTokenProtocolVersion::kTrustTokenV3Pmb => "PrivateStateTokenV3PMB",
        TrustTokenProtocolVersion::kTrustTokenV3Voprf => "PrivateStateTokenV3VOPRF",
        TrustTokenProtocolVersion::kPrivateStateTokenV1Pmb => "PrivateStateTokenV1PMB",
        TrustTokenProtocolVersion::kPrivateStateTokenV1Voprf => "PrivateStateTokenV1VOPRF",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_to_timestamp_round_trip() {
        // C++: base::Time::UnixEpoch() + base::Milliseconds(373849174829374).
        let my_time = Time::UNIX_EPOCH + TimeDelta::from_millis(373_849_174_829_374);
        assert_eq!(TimestampToTime(&TimeToTimestamp(my_time)), my_time);
    }

    #[test]
    fn operation_type_strings() {
        assert_eq!(
            TrustTokenOperationTypeToString(TrustTokenOperationType::kIssuance),
            "Issuance"
        );
        assert_eq!(
            TrustTokenOperationTypeToString(TrustTokenOperationType::kRedemption),
            "Redemption"
        );
        assert_eq!(
            TrustTokenOperationTypeToString(TrustTokenOperationType::kSigning),
            "Signing"
        );
    }

    #[test]
    fn protocol_version_strings() {
        assert_eq!(
            ProtocolVersionToString(TrustTokenProtocolVersion::kTrustTokenV3Pmb),
            "PrivateStateTokenV3PMB"
        );
        assert_eq!(
            ProtocolVersionToString(TrustTokenProtocolVersion::kPrivateStateTokenV1Voprf),
            "PrivateStateTokenV1VOPRF"
        );
    }
}
