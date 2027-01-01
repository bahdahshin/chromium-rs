// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/components/cdm_factory_daemon/mojom/
//! cdm_key_information_mojom_traits.h` and `.cc`.
//!
//! The C++ traits convert `media::CdmKeyInformation` to and from the mojom type
//! `chromeos::cdm::mojom::CdmKeyInformation`, which is generated from
//! `content_decryption_module.mojom`. The generated types are not in any crate,
//! so the `mojom` module below has the types that this file uses, with the
//! values of the mojom file. The serialization of mojo is not ported: the data
//! view is the value that the generated reader gives to `Read`.

use media_base_s11::cdm_key_information::{CdmKeyInformation, KeyStatus};

/// The generated types of `chromeos.cdm.mojom`, as this file uses them.
pub mod mojom {
    /// `chromeos.cdm.mojom.CdmKeyStatus`. The values are 0 to 7 in this order.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum CdmKeyStatus {
        Usable,
        InternalError,
        Expired,
        OutputRestricted,
        OutputDownscaled,
        KeyStatusPending,
        Released,
        UsableInFuture,
    }

    impl CdmKeyStatus {
        /// The mojom enum from its wire number. `None` for a number that the
        /// enum does not have, which the generated reader rejects.
        pub fn from_i32(number: i32) -> Option<Self> {
            Some(match number {
                0 => Self::Usable,
                1 => Self::InternalError,
                2 => Self::Expired,
                3 => Self::OutputRestricted,
                4 => Self::OutputDownscaled,
                5 => Self::KeyStatusPending,
                6 => Self::Released,
                7 => Self::UsableInFuture,
                _ => return None,
            })
        }
    }

    /// `chromeos.cdm.mojom.CdmKeyInformation`, as the reader gives it: the
    /// status is the wire number, which `read` checks.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct CdmKeyInformationDataView {
        pub key_id: Vec<u8>,
        pub status: i32,
        pub system_code: u32,
    }
}

use mojom::{CdmKeyInformationDataView, CdmKeyStatus};

/// `EnumTraits<CdmKeyStatus, media::CdmKeyInformation::KeyStatus>`.
pub struct CdmKeyStatusEnumTraits;

impl CdmKeyStatusEnumTraits {
    /// `ToMojom`: the mojom value of a key status.
    pub fn to_mojom(input: KeyStatus) -> CdmKeyStatus {
        match input {
            KeyStatus::Usable => CdmKeyStatus::Usable,
            KeyStatus::InternalError => CdmKeyStatus::InternalError,
            KeyStatus::Expired => CdmKeyStatus::Expired,
            KeyStatus::OutputRestricted => CdmKeyStatus::OutputRestricted,
            KeyStatus::OutputDownscaled => CdmKeyStatus::OutputDownscaled,
            KeyStatus::KeyStatusPending => CdmKeyStatus::KeyStatusPending,
            KeyStatus::Released => CdmKeyStatus::Released,
            KeyStatus::UsableInFuture => CdmKeyStatus::UsableInFuture,
        }
    }

    /// `FromMojom`: the key status of a mojom value. Every value of the enum
    /// has one.
    pub fn from_mojom(input: CdmKeyStatus) -> Option<KeyStatus> {
        Some(match input {
            CdmKeyStatus::Usable => KeyStatus::Usable,
            CdmKeyStatus::InternalError => KeyStatus::InternalError,
            CdmKeyStatus::Expired => KeyStatus::Expired,
            CdmKeyStatus::OutputRestricted => KeyStatus::OutputRestricted,
            CdmKeyStatus::OutputDownscaled => KeyStatus::OutputDownscaled,
            CdmKeyStatus::KeyStatusPending => KeyStatus::KeyStatusPending,
            CdmKeyStatus::Released => KeyStatus::Released,
            CdmKeyStatus::UsableInFuture => KeyStatus::UsableInFuture,
        })
    }
}

/// `StructTraits<CdmKeyInformationDataView, std::unique_ptr<CdmKeyInformation>>`.
pub struct CdmKeyInformationStructTraits;

impl CdmKeyInformationStructTraits {
    /// The key id of the struct.
    pub fn key_id(input: &CdmKeyInformation) -> &[u8] {
        &input.key_id
    }

    /// The status of the struct.
    pub fn status(input: &CdmKeyInformation) -> KeyStatus {
        input.status
    }

    /// The system code of the struct.
    pub fn system_code(input: &CdmKeyInformation) -> u32 {
        input.system_code
    }

    /// `Read`: builds the struct from the data view. Returns `None` when the
    /// status is not a value of the enum, and the C++ `Read` returns false.
    pub fn read(input: &CdmKeyInformationDataView) -> Option<CdmKeyInformation> {
        let status = CdmKeyStatus::from_i32(input.status)?;
        let status = CdmKeyStatusEnumTraits::from_mojom(status)?;
        Some(CdmKeyInformation::new(
            &input.key_id,
            status,
            input.system_code,
        ))
    }

    /// The data view that the writer of the mojom struct sends for `input`.
    /// Used by the tests to round trip the struct.
    pub fn to_data_view(input: &CdmKeyInformation) -> CdmKeyInformationDataView {
        CdmKeyInformationDataView {
            key_id: Self::key_id(input).to_vec(),
            status: CdmKeyStatusEnumTraits::to_mojom(Self::status(input)) as i32,
            system_code: Self::system_code(input),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_STATUSES: [KeyStatus; 8] = [
        KeyStatus::Usable,
        KeyStatus::InternalError,
        KeyStatus::Expired,
        KeyStatus::OutputRestricted,
        KeyStatus::OutputDownscaled,
        KeyStatus::KeyStatusPending,
        KeyStatus::Released,
        KeyStatus::UsableInFuture,
    ];

    #[test]
    fn round_trip_of_a_key_information() {
        let input = CdmKeyInformation::new(b"key_id", KeyStatus::Usable, 23);
        let data = CdmKeyInformationStructTraits::to_data_view(&input);
        let output = CdmKeyInformationStructTraits::read(&data).expect("valid");
        assert_eq!(output.key_id, input.key_id);
        assert_eq!(output.status, input.status);
        assert_eq!(output.system_code, input.system_code);
    }

    #[test]
    fn every_status_round_trips_through_the_mojom_enum() {
        for status in ALL_STATUSES {
            let mojom = CdmKeyStatusEnumTraits::to_mojom(status);
            assert_eq!(CdmKeyStatusEnumTraits::from_mojom(mojom), Some(status));
        }
    }

    #[test]
    fn mojom_values_are_the_wire_numbers_of_the_mojom_file() {
        assert_eq!(CdmKeyStatus::Usable as i32, 0);
        assert_eq!(CdmKeyStatus::InternalError as i32, 1);
        assert_eq!(CdmKeyStatus::UsableInFuture as i32, 7);
    }

    #[test]
    fn a_status_that_is_not_in_the_enum_is_rejected() {
        let data = CdmKeyInformationDataView {
            key_id: b"key".to_vec(),
            status: 8,
            system_code: 1,
        };
        assert_eq!(CdmKeyInformationStructTraits::read(&data), None);
        let negative = CdmKeyInformationDataView { status: -1, ..data };
        assert_eq!(CdmKeyInformationStructTraits::read(&negative), None);
    }

    #[test]
    fn key_id_bytes_that_are_not_utf8_are_kept() {
        let input = CdmKeyInformation::new(&[0xff, 0x00, 0x80], KeyStatus::Expired, 0);
        let data = CdmKeyInformationStructTraits::to_data_view(&input);
        let output = CdmKeyInformationStructTraits::read(&data).expect("valid");
        assert_eq!(output.key_id, vec![0xff, 0x00, 0x80]);
    }
}
