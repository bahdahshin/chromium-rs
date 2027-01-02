// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/mojom/cdm_key_information_mojom_traits.h` and `.cc`.
//!
//! The C++ traits convert `media::CdmKeyInformation` to and from the mojom
//! `CdmKeyInformation` of `content_decryption_module.mojom`. The generated
//! enum `CdmKeyStatus` is in `chromium-mojom`. The data view holds the fields
//! that the generated reader gives to `Read`. The wire encoding of mojo is not
//! ported.

use chromium_mojom::media::mojo::mojom::content_decryption_module::CdmKeyStatus as MojomCdmKeyStatus;
use media_base_s11::cdm_key_information::{CdmKeyInformation, KeyStatus};

/// The data view of `media.mojom.CdmKeyInformation`.
pub mod mojom {
    use super::*;

    /// `media.mojom.CdmKeyInformation`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct CdmKeyInformationDataView {
        pub key_id: Vec<u8>,
        pub status: MojomCdmKeyStatus,
        pub system_code: u32,
    }
}

use mojom::CdmKeyInformationDataView;

/// `EnumTraits<CdmKeyStatus, media::CdmKeyInformation::KeyStatus>`.
pub struct CdmKeyStatusEnumTraits;

impl CdmKeyStatusEnumTraits {
    /// `ToMojom`: the mojom value of a key status.
    pub fn to_mojom(input: KeyStatus) -> MojomCdmKeyStatus {
        match input {
            KeyStatus::Usable => MojomCdmKeyStatus::USABLE,
            KeyStatus::InternalError => MojomCdmKeyStatus::INTERNAL_ERROR,
            KeyStatus::Expired => MojomCdmKeyStatus::EXPIRED,
            KeyStatus::OutputRestricted => MojomCdmKeyStatus::OUTPUT_RESTRICTED,
            KeyStatus::OutputDownscaled => MojomCdmKeyStatus::OUTPUT_DOWNSCALED,
            KeyStatus::KeyStatusPending => MojomCdmKeyStatus::KEY_STATUS_PENDING,
            KeyStatus::Released => MojomCdmKeyStatus::RELEASED,
            KeyStatus::UsableInFuture => MojomCdmKeyStatus::USABLE_IN_FUTURE,
        }
    }

    /// `FromMojom`: the key status of a mojom value. Every value has one.
    pub fn from_mojom(input: MojomCdmKeyStatus) -> KeyStatus {
        match input {
            MojomCdmKeyStatus::USABLE => KeyStatus::Usable,
            MojomCdmKeyStatus::INTERNAL_ERROR => KeyStatus::InternalError,
            MojomCdmKeyStatus::EXPIRED => KeyStatus::Expired,
            MojomCdmKeyStatus::OUTPUT_RESTRICTED => KeyStatus::OutputRestricted,
            MojomCdmKeyStatus::OUTPUT_DOWNSCALED => KeyStatus::OutputDownscaled,
            MojomCdmKeyStatus::KEY_STATUS_PENDING => KeyStatus::KeyStatusPending,
            MojomCdmKeyStatus::RELEASED => KeyStatus::Released,
            MojomCdmKeyStatus::USABLE_IN_FUTURE => KeyStatus::UsableInFuture,
        }
    }
}

/// `StructTraits<CdmKeyInformationDataView, std::unique_ptr<CdmKeyInformation>>`.
/// The C++ owns the struct through a `unique_ptr`, which Rust does not need.
pub struct CdmKeyInformationStructTraits;

impl CdmKeyInformationStructTraits {
    /// The key id of the struct.
    pub fn key_id(input: &CdmKeyInformation) -> &[u8] {
        &input.key_id
    }

    /// The status of the key.
    pub fn status(input: &CdmKeyInformation) -> KeyStatus {
        input.status
    }

    /// The system code of the key.
    pub fn system_code(input: &CdmKeyInformation) -> u32 {
        input.system_code
    }

    /// `Read`: builds the struct from the data view.
    pub fn read(input: &CdmKeyInformationDataView) -> Option<CdmKeyInformation> {
        Some(CdmKeyInformation::new(
            &input.key_id,
            CdmKeyStatusEnumTraits::from_mojom(input.status),
            input.system_code,
        ))
    }

    /// The data view that the writer of the mojom struct sends for `input`.
    pub fn to_data_view(input: &CdmKeyInformation) -> CdmKeyInformationDataView {
        CdmKeyInformationDataView {
            key_id: Self::key_id(input).to_vec(),
            status: CdmKeyStatusEnumTraits::to_mojom(Self::status(input)),
            system_code: Self::system_code(input),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_cdm_key_information() {
        let input = CdmKeyInformation::new(b"key_id", KeyStatus::Usable, 23);
        let data = CdmKeyInformationStructTraits::to_data_view(&input);
        let output = CdmKeyInformationStructTraits::read(&data).expect("valid");
        assert_eq!(output.key_id, input.key_id);
        assert_eq!(output.status, input.status);
        assert_eq!(output.system_code, input.system_code);
    }

    #[test]
    fn every_status_round_trips_through_the_mojom_enum() {
        for status in [
            KeyStatus::Usable,
            KeyStatus::InternalError,
            KeyStatus::Expired,
            KeyStatus::OutputRestricted,
            KeyStatus::OutputDownscaled,
            KeyStatus::KeyStatusPending,
            KeyStatus::Released,
            KeyStatus::UsableInFuture,
        ] {
            let mojom = CdmKeyStatusEnumTraits::to_mojom(status);
            assert_eq!(CdmKeyStatusEnumTraits::from_mojom(mojom), status);
        }
    }

    #[test]
    fn key_id_bytes_that_are_not_utf8_are_kept() {
        let input = CdmKeyInformation::new(&[0xff, 0x00, 0x80], KeyStatus::Expired, 0);
        let data = CdmKeyInformationStructTraits::to_data_view(&input);
        let output = CdmKeyInformationStructTraits::read(&data).expect("valid");
        assert_eq!(output.key_id, vec![0xff, 0x00, 0x80]);
    }
}
