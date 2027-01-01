// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/components/cdm_factory_daemon/mojom/
//! cdm_types_enum_mojom_traits.h`.
//!
//! The `chromeos.cdm.mojom` enums are generated from
//! `content_decryption_module.mojom`, which no crate has. The five enums that
//! these traits map are written out in [`mojom`], with the variants of that
//! file. Each `ToMojom` and `FromMojom` pair is exhaustive in both
//! directions, so the C++ `NOTREACHED()` after the switches is not needed.

use media_base_s11::cdm_promise::Exception;
use media_base_s11::content_decryption_module::{CdmMessageType, CdmSessionType, HdcpVersion};
use media_base_s3::eme_constants::EmeInitDataType;

/// The `chromeos.cdm.mojom` enums that these traits map.
pub mod mojom {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum EmeInitDataType {
        Unknown,
        Webm,
        Cenc,
        KeyIds,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum CdmSessionType {
        Temporary,
        PersistentLicense,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum CdmMessageType {
        LicenseRequest,
        LicenseRenewal,
        LicenseRelease,
        IndividualizationRequest,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum HdcpVersion {
        HdcpVersionNone,
        HdcpVersion1_0,
        HdcpVersion1_1,
        HdcpVersion1_2,
        HdcpVersion1_3,
        HdcpVersion1_4,
        HdcpVersion2_0,
        HdcpVersion2_1,
        HdcpVersion2_2,
        HdcpVersion2_3,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum PromiseException {
        NotSupportedError,
        InvalidStateError,
        QuotaExceededError,
        TypeError,
    }
}

/// `EnumTraits<CdmMessageType, media::CdmMessageType>::ToMojom`.
pub fn cdm_message_type_to_mojom(input: CdmMessageType) -> mojom::CdmMessageType {
    match input {
        CdmMessageType::LicenseRequest => mojom::CdmMessageType::LicenseRequest,
        CdmMessageType::LicenseRenewal => mojom::CdmMessageType::LicenseRenewal,
        CdmMessageType::LicenseRelease => mojom::CdmMessageType::LicenseRelease,
        CdmMessageType::IndividualizationRequest => mojom::CdmMessageType::IndividualizationRequest,
    }
}

/// `EnumTraits<CdmMessageType, media::CdmMessageType>::FromMojom`. `None`
/// makes the deserialization fail, and the pipe is then disconnected.
pub fn cdm_message_type_from_mojom(input: mojom::CdmMessageType) -> Option<CdmMessageType> {
    Some(match input {
        mojom::CdmMessageType::LicenseRequest => CdmMessageType::LicenseRequest,
        mojom::CdmMessageType::LicenseRenewal => CdmMessageType::LicenseRenewal,
        mojom::CdmMessageType::LicenseRelease => CdmMessageType::LicenseRelease,
        mojom::CdmMessageType::IndividualizationRequest => CdmMessageType::IndividualizationRequest,
    })
}

/// `EnumTraits<CdmSessionType, media::CdmSessionType>::ToMojom`.
pub fn cdm_session_type_to_mojom(input: CdmSessionType) -> mojom::CdmSessionType {
    match input {
        CdmSessionType::Temporary => mojom::CdmSessionType::Temporary,
        CdmSessionType::PersistentLicense => mojom::CdmSessionType::PersistentLicense,
    }
}

/// `EnumTraits<CdmSessionType, media::CdmSessionType>::FromMojom`.
pub fn cdm_session_type_from_mojom(input: mojom::CdmSessionType) -> Option<CdmSessionType> {
    Some(match input {
        mojom::CdmSessionType::Temporary => CdmSessionType::Temporary,
        mojom::CdmSessionType::PersistentLicense => CdmSessionType::PersistentLicense,
    })
}

/// `EnumTraits<EmeInitDataType, media::EmeInitDataType>::ToMojom`.
pub fn eme_init_data_type_to_mojom(input: EmeInitDataType) -> mojom::EmeInitDataType {
    match input {
        EmeInitDataType::WebM => mojom::EmeInitDataType::Webm,
        EmeInitDataType::Cenc => mojom::EmeInitDataType::Cenc,
        EmeInitDataType::KeyIds => mojom::EmeInitDataType::KeyIds,
        EmeInitDataType::Unknown => mojom::EmeInitDataType::Unknown,
    }
}

/// `EnumTraits<EmeInitDataType, media::EmeInitDataType>::FromMojom`.
pub fn eme_init_data_type_from_mojom(input: mojom::EmeInitDataType) -> Option<EmeInitDataType> {
    Some(match input {
        mojom::EmeInitDataType::Webm => EmeInitDataType::WebM,
        mojom::EmeInitDataType::Cenc => EmeInitDataType::Cenc,
        mojom::EmeInitDataType::KeyIds => EmeInitDataType::KeyIds,
        mojom::EmeInitDataType::Unknown => EmeInitDataType::Unknown,
    })
}

/// `EnumTraits<HdcpVersion, media::HdcpVersion>::ToMojom`.
pub fn hdcp_version_to_mojom(input: HdcpVersion) -> mojom::HdcpVersion {
    match input {
        HdcpVersion::HdcpVersionNone => mojom::HdcpVersion::HdcpVersionNone,
        HdcpVersion::HdcpVersion1Dot0 => mojom::HdcpVersion::HdcpVersion1_0,
        HdcpVersion::HdcpVersion1Dot1 => mojom::HdcpVersion::HdcpVersion1_1,
        HdcpVersion::HdcpVersion1Dot2 => mojom::HdcpVersion::HdcpVersion1_2,
        HdcpVersion::HdcpVersion1Dot3 => mojom::HdcpVersion::HdcpVersion1_3,
        HdcpVersion::HdcpVersion1Dot4 => mojom::HdcpVersion::HdcpVersion1_4,
        HdcpVersion::HdcpVersion2Dot0 => mojom::HdcpVersion::HdcpVersion2_0,
        HdcpVersion::HdcpVersion2Dot1 => mojom::HdcpVersion::HdcpVersion2_1,
        HdcpVersion::HdcpVersion2Dot2 => mojom::HdcpVersion::HdcpVersion2_2,
        HdcpVersion::HdcpVersion2Dot3 => mojom::HdcpVersion::HdcpVersion2_3,
    }
}

/// `EnumTraits<HdcpVersion, media::HdcpVersion>::FromMojom`.
pub fn hdcp_version_from_mojom(input: mojom::HdcpVersion) -> Option<HdcpVersion> {
    Some(match input {
        mojom::HdcpVersion::HdcpVersionNone => HdcpVersion::HdcpVersionNone,
        mojom::HdcpVersion::HdcpVersion1_0 => HdcpVersion::HdcpVersion1Dot0,
        mojom::HdcpVersion::HdcpVersion1_1 => HdcpVersion::HdcpVersion1Dot1,
        mojom::HdcpVersion::HdcpVersion1_2 => HdcpVersion::HdcpVersion1Dot2,
        mojom::HdcpVersion::HdcpVersion1_3 => HdcpVersion::HdcpVersion1Dot3,
        mojom::HdcpVersion::HdcpVersion1_4 => HdcpVersion::HdcpVersion1Dot4,
        mojom::HdcpVersion::HdcpVersion2_0 => HdcpVersion::HdcpVersion2Dot0,
        mojom::HdcpVersion::HdcpVersion2_1 => HdcpVersion::HdcpVersion2Dot1,
        mojom::HdcpVersion::HdcpVersion2_2 => HdcpVersion::HdcpVersion2Dot2,
        mojom::HdcpVersion::HdcpVersion2_3 => HdcpVersion::HdcpVersion2Dot3,
    })
}

/// `EnumTraits<PromiseException, media::CdmPromise::Exception>::ToMojom`.
pub fn promise_exception_to_mojom(input: Exception) -> mojom::PromiseException {
    match input {
        Exception::NotSupportedError => mojom::PromiseException::NotSupportedError,
        Exception::InvalidStateError => mojom::PromiseException::InvalidStateError,
        Exception::QuotaExceededError => mojom::PromiseException::QuotaExceededError,
        Exception::TypeError => mojom::PromiseException::TypeError,
    }
}

/// `EnumTraits<PromiseException, media::CdmPromise::Exception>::FromMojom`.
pub fn promise_exception_from_mojom(input: mojom::PromiseException) -> Option<Exception> {
    Some(match input {
        mojom::PromiseException::NotSupportedError => Exception::NotSupportedError,
        mojom::PromiseException::InvalidStateError => Exception::InvalidStateError,
        mojom::PromiseException::QuotaExceededError => Exception::QuotaExceededError,
        mojom::PromiseException::TypeError => Exception::TypeError,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_types_round_trip() {
        for input in [
            CdmMessageType::LicenseRequest,
            CdmMessageType::LicenseRenewal,
            CdmMessageType::LicenseRelease,
            CdmMessageType::IndividualizationRequest,
        ] {
            assert_eq!(
                cdm_message_type_from_mojom(cdm_message_type_to_mojom(input)),
                Some(input)
            );
        }
        assert_eq!(
            cdm_message_type_to_mojom(CdmMessageType::IndividualizationRequest),
            mojom::CdmMessageType::IndividualizationRequest
        );
    }

    #[test]
    fn session_types_round_trip() {
        for input in [CdmSessionType::Temporary, CdmSessionType::PersistentLicense] {
            assert_eq!(
                cdm_session_type_from_mojom(cdm_session_type_to_mojom(input)),
                Some(input)
            );
        }
        assert_eq!(
            cdm_session_type_to_mojom(CdmSessionType::PersistentLicense),
            mojom::CdmSessionType::PersistentLicense
        );
    }

    #[test]
    fn eme_init_data_types_round_trip() {
        for input in [
            EmeInitDataType::Unknown,
            EmeInitDataType::WebM,
            EmeInitDataType::Cenc,
            EmeInitDataType::KeyIds,
        ] {
            assert_eq!(
                eme_init_data_type_from_mojom(eme_init_data_type_to_mojom(input)),
                Some(input)
            );
        }
        assert_eq!(
            eme_init_data_type_to_mojom(EmeInitDataType::KeyIds),
            mojom::EmeInitDataType::KeyIds
        );
    }

    #[test]
    fn hdcp_versions_map_in_order() {
        let media = [
            HdcpVersion::HdcpVersionNone,
            HdcpVersion::HdcpVersion1Dot0,
            HdcpVersion::HdcpVersion1Dot1,
            HdcpVersion::HdcpVersion1Dot2,
            HdcpVersion::HdcpVersion1Dot3,
            HdcpVersion::HdcpVersion1Dot4,
            HdcpVersion::HdcpVersion2Dot0,
            HdcpVersion::HdcpVersion2Dot1,
            HdcpVersion::HdcpVersion2Dot2,
            HdcpVersion::HdcpVersion2Dot3,
        ];
        for input in media {
            assert_eq!(
                hdcp_version_from_mojom(hdcp_version_to_mojom(input)),
                Some(input)
            );
        }
        assert_eq!(
            hdcp_version_to_mojom(HdcpVersion::HdcpVersion2Dot3),
            mojom::HdcpVersion::HdcpVersion2_3
        );
        assert_eq!(
            hdcp_version_to_mojom(HdcpVersion::HdcpVersion1Dot0),
            mojom::HdcpVersion::HdcpVersion1_0
        );
    }

    #[test]
    fn promise_exceptions_round_trip() {
        for input in [
            Exception::NotSupportedError,
            Exception::InvalidStateError,
            Exception::QuotaExceededError,
            Exception::TypeError,
        ] {
            assert_eq!(
                promise_exception_from_mojom(promise_exception_to_mojom(input)),
                Some(input)
            );
        }
        assert_eq!(
            promise_exception_to_mojom(Exception::TypeError),
            mojom::PromiseException::TypeError
        );
    }
}
