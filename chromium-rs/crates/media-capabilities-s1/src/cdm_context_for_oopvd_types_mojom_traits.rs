// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/mojom/cdm_context_for_oopvd_types_mojom_traits.h`.
//!
//! The C++ `mojo::EnumTraits` specialisations are free functions, one pair
//! for each enum. A mojom value that Rust cannot match is not possible here,
//! so the `FromMojom` functions cover every mojom value.

use chromium_mojom::media::mojo::mojom::cdm_context_for_oopvd::{
    CdmContextEvent as MojomCdmContextEvent, DecryptStatus as MojomDecryptStatus,
};
use media_base_s10::cdm_context::CdmEvent;
use media_base_s10::decryptor::DecryptorStatus;

/// `EnumTraits<media::mojom::CdmContextEvent, CdmContext::Event>::ToMojom`.
pub fn cdm_context_event_to_mojom(input: CdmEvent) -> MojomCdmContextEvent {
    match input {
        CdmEvent::HasAdditionalUsableKey => MojomCdmContextEvent::kHasAdditionalUsableKey,
        CdmEvent::HardwareContextReset => MojomCdmContextEvent::kHardwareContextReset,
    }
}

/// `EnumTraits<media::mojom::CdmContextEvent, CdmContext::Event>::FromMojom`.
pub fn cdm_context_event_from_mojom(input: MojomCdmContextEvent) -> CdmEvent {
    match input {
        MojomCdmContextEvent::kHasAdditionalUsableKey => CdmEvent::HasAdditionalUsableKey,
        MojomCdmContextEvent::kHardwareContextReset => CdmEvent::HardwareContextReset,
    }
}

/// `EnumTraits<media::mojom::DecryptStatus, Decryptor::Status>::ToMojom`. Both
/// a `NeedMoreData` and an `Error` status are sent as `kFailure`.
pub fn decrypt_status_to_mojom(input: DecryptorStatus) -> MojomDecryptStatus {
    match input {
        DecryptorStatus::Success => MojomDecryptStatus::kSuccess,
        DecryptorStatus::NoKey => MojomDecryptStatus::kNoKey,
        DecryptorStatus::NeedMoreData => MojomDecryptStatus::kFailure,
        DecryptorStatus::Error => MojomDecryptStatus::kFailure,
    }
}

/// `EnumTraits<media::mojom::DecryptStatus, Decryptor::Status>::FromMojom`.
pub fn decrypt_status_from_mojom(input: MojomDecryptStatus) -> DecryptorStatus {
    match input {
        MojomDecryptStatus::kSuccess => DecryptorStatus::Success,
        MojomDecryptStatus::kNoKey => DecryptorStatus::NoKey,
        MojomDecryptStatus::kFailure => DecryptorStatus::Error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cdm_context_event_maps_both_ways() {
        assert_eq!(
            cdm_context_event_to_mojom(CdmEvent::HasAdditionalUsableKey),
            MojomCdmContextEvent::kHasAdditionalUsableKey
        );
        assert_eq!(
            cdm_context_event_to_mojom(CdmEvent::HardwareContextReset),
            MojomCdmContextEvent::kHardwareContextReset
        );
        for event in [
            CdmEvent::HasAdditionalUsableKey,
            CdmEvent::HardwareContextReset,
        ] {
            assert_eq!(
                cdm_context_event_from_mojom(cdm_context_event_to_mojom(event)),
                event
            );
        }
    }

    #[test]
    fn decrypt_status_to_mojom_sends_failures_as_failure() {
        assert_eq!(
            decrypt_status_to_mojom(DecryptorStatus::Success),
            MojomDecryptStatus::kSuccess
        );
        assert_eq!(
            decrypt_status_to_mojom(DecryptorStatus::NoKey),
            MojomDecryptStatus::kNoKey
        );
        assert_eq!(
            decrypt_status_to_mojom(DecryptorStatus::NeedMoreData),
            MojomDecryptStatus::kFailure
        );
        assert_eq!(
            decrypt_status_to_mojom(DecryptorStatus::Error),
            MojomDecryptStatus::kFailure
        );
    }

    #[test]
    fn decrypt_status_from_mojom_maps_failure_to_error() {
        assert_eq!(
            decrypt_status_from_mojom(MojomDecryptStatus::kSuccess),
            DecryptorStatus::Success
        );
        assert_eq!(
            decrypt_status_from_mojom(MojomDecryptStatus::kNoKey),
            DecryptorStatus::NoKey
        );
        assert_eq!(
            decrypt_status_from_mojom(MojomDecryptStatus::kFailure),
            DecryptorStatus::Error
        );
    }
}
