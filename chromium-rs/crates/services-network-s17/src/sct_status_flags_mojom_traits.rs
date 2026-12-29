// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/sct_status_flags_mojom_traits.{h,cc}`.
//!
//! `ToMojom` for `SCT_STATUS_NONE` is `NOTREACHED()` in C++. Here it gives
//! `None`, since the mojom type has no value for it.

use chromium_mojom::services::network::public::mojom::sct_status_flags::SCTVerifyStatus as Wire;
use net_ssl_s1::sct_status_flags::SctVerifyStatus;

/// `EnumTraits<network::mojom::SCTVerifyStatus, net::ct::SCTVerifyStatus>::ToMojom`.
/// `None` for `SCT_STATUS_NONE`, which has no mojom value.
pub fn to_mojom(status: SctVerifyStatus) -> Option<Wire> {
    match status {
        SctVerifyStatus::LogUnknown => Some(Wire::kLogUnknown),
        SctVerifyStatus::InvalidSignature => Some(Wire::kInvalidSignature),
        SctVerifyStatus::Ok => Some(Wire::kOk),
        SctVerifyStatus::InvalidTimestamp => Some(Wire::kInvalidTimestamp),
        SctVerifyStatus::None => None,
    }
}

/// `EnumTraits<network::mojom::SCTVerifyStatus, net::ct::SCTVerifyStatus>::FromMojom`.
pub fn from_mojom(input: Wire) -> SctVerifyStatus {
    match input {
        Wire::kLogUnknown => SctVerifyStatus::LogUnknown,
        Wire::kInvalidSignature => SctVerifyStatus::InvalidSignature,
        Wire::kOk => SctVerifyStatus::Ok,
        Wire::kInvalidTimestamp => SctVerifyStatus::InvalidTimestamp,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn none_has_no_mojom_value() {
        assert_eq!(to_mojom(SctVerifyStatus::None), None);
    }

    #[test]
    fn round_trips_every_real_status() {
        for status in [
            SctVerifyStatus::LogUnknown,
            SctVerifyStatus::InvalidSignature,
            SctVerifyStatus::Ok,
            SctVerifyStatus::InvalidTimestamp,
        ] {
            let wire = to_mojom(status);
            assert_eq!(wire.map(from_mojom), Some(status));
        }
    }
}
