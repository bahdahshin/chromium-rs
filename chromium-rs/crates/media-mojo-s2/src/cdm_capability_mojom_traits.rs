// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/mojom/cdm_capability_mojom_traits.h` and `.cc`.
//!
//! The C++ traits convert `media::VideoCodecInfo`, `media::CdmCapability` and
//! `media::CdmCapabilityQueryStatus` to and from the types of
//! `key_system_support.mojom`. The generated types are not in any crate, so the
//! `mojom` module below has them with the values of the mojom file. The data
//! views hold the fields that the generated reader gives to `Read`; the
//! reader has already checked each enum number, so those fields are typed
//! here. The wire encoding of mojo is not ported.

use std::collections::{BTreeMap, BTreeSet};

use media_base_s11::content_decryption_module::CdmSessionType;
use media_base_s12::cdm_capability::{
    CdmCapability, CdmCapabilityQueryStatus, Version, VideoCodecInfo,
};
use media_base_s2::audio_codecs::AudioCodec;
use media_base_s2::encryption_scheme::{EncryptionScheme, EncryptionSchemeSet};
use media_base_s3::video_codecs::{VideoCodec, VideoCodecProfile};

/// The generated types of `key_system_support.mojom`, as this file uses them.
pub mod mojom {
    use super::*;

    /// `media.mojom.CdmCapabilityQueryStatus`. The values are 0 to 13 in this
    /// order, as the mojom file numbers them.
    #[allow(non_camel_case_types)]
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum CdmCapabilityQueryStatus {
        kSuccess = 0,
        kUnknown = 1,
        kHardwareSecureCodecNotSupported = 2,
        kNoSupportedVideoCodec = 3,
        kNoSupportedEncryptionScheme = 4,
        kUnsupportedKeySystem = 5,
        kMediaFoundationCdmNotSupported = 6,
        kDisconnectionError = 7,
        kMediaFoundationGetCdmFactoryFailed = 8,
        kCreateDummyMediaFoundationCdmFailed = 9,
        kUnexpectedEmptyCapability = 10,
        kNoMediaDrmSupport = 11,
        kMediaFoundationGetExtendedDRMTypeSupportFailed = 12,
        kPending = 13,
    }

    /// `media.mojom.VideoCodecInfo`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct VideoCodecInfoDataView {
        pub supported_profiles: Vec<VideoCodecProfile>,
        pub supports_clear_lead: bool,
    }

    /// `media.mojom.CdmCapability`. The mojom map of video codecs keeps the
    /// entries of the reader, and the encryption schemes may repeat.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct CdmCapabilityDataView {
        pub audio_codecs: Vec<AudioCodec>,
        pub video_codecs: BTreeMap<VideoCodec, VideoCodecInfoDataView>,
        pub encryption_schemes: Vec<EncryptionScheme>,
        pub session_types: Vec<CdmSessionType>,
        pub version: Version,
    }
}

use mojom::{CdmCapabilityDataView, VideoCodecInfoDataView};

/// `AreUnique`: true when no element of `values` is repeated. The C++ puts the
/// values in a `std::set`, which needs `operator<`, so this needs `Ord`.
pub fn are_unique<T: Ord>(values: &[T]) -> bool {
    let unique: BTreeSet<&T> = values.iter().collect();
    unique.len() == values.len()
}

/// The encryption-scheme loop of `CdmCapability::Read`: each scheme is put in
/// a set, so a scheme that repeats is kept once.
pub fn read_encryption_schemes(data: &[EncryptionScheme]) -> EncryptionSchemeSet {
    let mut encryption_schemes = EncryptionSchemeSet::new();
    for scheme in data {
        encryption_schemes.insert(*scheme);
    }
    encryption_schemes
}

/// `StructTraits<VideoCodecInfoDataView, VideoCodecInfo>`.
pub struct VideoCodecInfoStructTraits;

impl VideoCodecInfoStructTraits {
    /// The supported profiles of the codec.
    pub fn supported_profiles(input: &VideoCodecInfo) -> &BTreeSet<VideoCodecProfile> {
        &input.supported_profiles
    }

    /// Whether clear lead is supported.
    pub fn supports_clear_lead(input: &VideoCodecInfo) -> bool {
        input.supports_clear_lead
    }

    /// `Read`: builds the codec info. The profiles that repeat are kept once,
    /// as `base::flat_set` does.
    pub fn read(input: &VideoCodecInfoDataView) -> Option<VideoCodecInfo> {
        Some(VideoCodecInfo::with_clear_lead(
            input.supported_profiles.iter().copied().collect(),
            input.supports_clear_lead,
        ))
    }

    /// The data view that the writer of the mojom struct sends for `input`.
    pub fn to_data_view(input: &VideoCodecInfo) -> VideoCodecInfoDataView {
        VideoCodecInfoDataView {
            supported_profiles: Self::supported_profiles(input).iter().copied().collect(),
            supports_clear_lead: Self::supports_clear_lead(input),
        }
    }
}

/// `StructTraits<CdmCapabilityDataView, CdmCapability>`.
pub struct CdmCapabilityStructTraits;

impl CdmCapabilityStructTraits {
    /// The audio codecs of the CDM.
    pub fn audio_codecs(input: &CdmCapability) -> &BTreeSet<AudioCodec> {
        &input.audio_codecs
    }

    /// The video codecs of the CDM, with their profiles.
    pub fn video_codecs(input: &CdmCapability) -> &BTreeMap<VideoCodec, VideoCodecInfo> {
        &input.video_codecs
    }

    /// The encryption schemes that the CDM supports, such as cenc.
    pub fn encryption_schemes(input: &CdmCapability) -> EncryptionSchemeSet {
        input.encryption_schemes.clone()
    }

    /// The session types that the CDM supports.
    pub fn session_types(input: &CdmCapability) -> &BTreeSet<CdmSessionType> {
        &input.session_types
    }

    /// The version of the CDM.
    pub fn version(input: &CdmCapability) -> Version {
        input.version.clone()
    }

    /// `Read`: builds the capability from its data view. The audio codecs and
    /// the session types are kept once each, as `base::flat_set` does. A video
    /// codec whose info does not read makes the whole read fail.
    pub fn read(input: &CdmCapabilityDataView) -> Option<CdmCapability> {
        let audio_codecs: BTreeSet<AudioCodec> = input.audio_codecs.iter().copied().collect();
        let mut video_codecs = BTreeMap::new();
        for (codec, info) in &input.video_codecs {
            video_codecs.insert(*codec, VideoCodecInfoStructTraits::read(info)?);
        }
        let encryption_schemes = read_encryption_schemes(&input.encryption_schemes);
        let session_types: BTreeSet<CdmSessionType> = input.session_types.iter().copied().collect();
        Some(CdmCapability::new(
            audio_codecs,
            video_codecs,
            encryption_schemes,
            session_types,
            input.version.clone(),
        ))
    }

    /// The data view that the writer of the mojom struct sends for `input`.
    pub fn to_data_view(input: &CdmCapability) -> CdmCapabilityDataView {
        CdmCapabilityDataView {
            audio_codecs: Self::audio_codecs(input).iter().copied().collect(),
            video_codecs: Self::video_codecs(input)
                .iter()
                .map(|(codec, info)| (*codec, VideoCodecInfoStructTraits::to_data_view(info)))
                .collect(),
            encryption_schemes: Self::encryption_schemes(input).into_iter().collect(),
            session_types: Self::session_types(input).iter().copied().collect(),
            version: Self::version(input),
        }
    }
}

/// `EnumTraits<CdmCapabilityQueryStatus, media::CdmCapabilityQueryStatus>`.
pub struct CdmCapabilityQueryStatusEnumTraits;

impl CdmCapabilityQueryStatusEnumTraits {
    /// `ToMojom`: the mojom value of a query status.
    pub fn to_mojom(input: CdmCapabilityQueryStatus) -> mojom::CdmCapabilityQueryStatus {
        use mojom::CdmCapabilityQueryStatus as M;
        match input {
            CdmCapabilityQueryStatus::Success => M::kSuccess,
            CdmCapabilityQueryStatus::Unknown => M::kUnknown,
            CdmCapabilityQueryStatus::HardwareSecureCodecNotSupported => {
                M::kHardwareSecureCodecNotSupported
            }
            CdmCapabilityQueryStatus::NoSupportedVideoCodec => M::kNoSupportedVideoCodec,
            CdmCapabilityQueryStatus::NoSupportedEncryptionScheme => {
                M::kNoSupportedEncryptionScheme
            }
            CdmCapabilityQueryStatus::UnsupportedKeySystem => M::kUnsupportedKeySystem,
            CdmCapabilityQueryStatus::MediaFoundationCdmNotSupported => {
                M::kMediaFoundationCdmNotSupported
            }
            CdmCapabilityQueryStatus::DisconnectionError => M::kDisconnectionError,
            CdmCapabilityQueryStatus::MediaFoundationGetCdmFactoryFailed => {
                M::kMediaFoundationGetCdmFactoryFailed
            }
            CdmCapabilityQueryStatus::CreateDummyMediaFoundationCdmFailed => {
                M::kCreateDummyMediaFoundationCdmFailed
            }
            CdmCapabilityQueryStatus::UnexpectedEmptyCapability => M::kUnexpectedEmptyCapability,
            CdmCapabilityQueryStatus::NoMediaDrmSupport => M::kNoMediaDrmSupport,
            CdmCapabilityQueryStatus::MediaFoundationGetExtendedDrmTypeSupportFailed => {
                M::kMediaFoundationGetExtendedDRMTypeSupportFailed
            }
            CdmCapabilityQueryStatus::Pending => M::kPending,
        }
    }

    /// `FromMojom`: the query status of a mojom value. Every value of the enum
    /// has one.
    pub fn from_mojom(input: mojom::CdmCapabilityQueryStatus) -> CdmCapabilityQueryStatus {
        use mojom::CdmCapabilityQueryStatus as M;
        match input {
            M::kSuccess => CdmCapabilityQueryStatus::Success,
            M::kUnknown => CdmCapabilityQueryStatus::Unknown,
            M::kHardwareSecureCodecNotSupported => {
                CdmCapabilityQueryStatus::HardwareSecureCodecNotSupported
            }
            M::kNoSupportedVideoCodec => CdmCapabilityQueryStatus::NoSupportedVideoCodec,
            M::kNoSupportedEncryptionScheme => {
                CdmCapabilityQueryStatus::NoSupportedEncryptionScheme
            }
            M::kUnsupportedKeySystem => CdmCapabilityQueryStatus::UnsupportedKeySystem,
            M::kMediaFoundationCdmNotSupported => {
                CdmCapabilityQueryStatus::MediaFoundationCdmNotSupported
            }
            M::kDisconnectionError => CdmCapabilityQueryStatus::DisconnectionError,
            M::kMediaFoundationGetCdmFactoryFailed => {
                CdmCapabilityQueryStatus::MediaFoundationGetCdmFactoryFailed
            }
            M::kCreateDummyMediaFoundationCdmFailed => {
                CdmCapabilityQueryStatus::CreateDummyMediaFoundationCdmFailed
            }
            M::kUnexpectedEmptyCapability => CdmCapabilityQueryStatus::UnexpectedEmptyCapability,
            M::kNoMediaDrmSupport => CdmCapabilityQueryStatus::NoMediaDrmSupport,
            M::kMediaFoundationGetExtendedDRMTypeSupportFailed => {
                CdmCapabilityQueryStatus::MediaFoundationGetExtendedDrmTypeSupportFailed
            }
            M::kPending => CdmCapabilityQueryStatus::Pending,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A data view with no video codecs, for the encryption-scheme tests.
    fn capability_with(
        audio_codecs: &[AudioCodec],
        encryption_schemes: Vec<EncryptionScheme>,
        session_types: &[CdmSessionType],
        version: Version,
    ) -> CdmCapabilityDataView {
        CdmCapabilityDataView {
            audio_codecs: audio_codecs.to_vec(),
            video_codecs: BTreeMap::new(),
            encryption_schemes,
            session_types: session_types.to_vec(),
            version,
        }
    }

    #[test]
    fn round_trip() {
        let input = CdmCapability::new(
            BTreeSet::from([AudioCodec::Opus, AudioCodec::Vorbis]),
            BTreeMap::from([(
                VideoCodec::VP9,
                VideoCodecInfo::with_clear_lead(
                    BTreeSet::from([
                        VideoCodecProfile::Vp9Profile0,
                        VideoCodecProfile::Vp9Profile2,
                    ]),
                    false,
                ),
            )]),
            EncryptionSchemeSet::from([EncryptionScheme::Cenc, EncryptionScheme::Cbcs]),
            BTreeSet::from([CdmSessionType::Temporary, CdmSessionType::PersistentLicense]),
            Version::new(vec![1, 2, 3, 4]),
        );
        let data = CdmCapabilityStructTraits::to_data_view(&input);
        let output = CdmCapabilityStructTraits::read(&data).expect("read");
        assert_eq!(output, input);
        assert_eq!(output.version, input.version);
    }

    #[test]
    fn empty_encryption_schemes() {
        let input = CdmCapability::new(
            BTreeSet::from([AudioCodec::Opus]),
            BTreeMap::new(),
            EncryptionSchemeSet::new(),
            BTreeSet::from([CdmSessionType::Temporary]),
            Version::new(vec![1, 0, 0, 0]),
        );
        let data = CdmCapabilityStructTraits::to_data_view(&input);
        let output = CdmCapabilityStructTraits::read(&data).expect("read");
        assert!(output.encryption_schemes.is_empty());
        assert_eq!(output, input);
    }

    #[test]
    fn all_encryption_schemes() {
        let all = [
            EncryptionScheme::Unencrypted,
            EncryptionScheme::Cenc,
            EncryptionScheme::Cbcs,
        ];
        let input = CdmCapability::new(
            BTreeSet::from([AudioCodec::Opus]),
            BTreeMap::new(),
            EncryptionSchemeSet::from(all),
            BTreeSet::from([CdmSessionType::Temporary]),
            Version::new(vec![1, 0, 0, 0]),
        );
        let data = CdmCapabilityStructTraits::to_data_view(&input);
        let output = CdmCapabilityStructTraits::read(&data).expect("read");
        assert_eq!(output.encryption_schemes, EncryptionSchemeSet::from(all));
        assert_eq!(output, input);
    }

    #[test]
    fn duplicate_encryption_schemes() {
        let data = capability_with(
            &[AudioCodec::Opus],
            vec![
                EncryptionScheme::Cenc,
                EncryptionScheme::Cbcs,
                EncryptionScheme::Cenc,
            ],
            &[CdmSessionType::Temporary],
            Version::new(vec![1, 0, 0, 0]),
        );
        let output = CdmCapabilityStructTraits::read(&data).expect("read");
        assert_eq!(
            output.encryption_schemes,
            EncryptionSchemeSet::from([EncryptionScheme::Cenc, EncryptionScheme::Cbcs])
        );
    }

    #[test]
    fn read_keeps_a_repeated_session_type_once() {
        let data = capability_with(
            &[AudioCodec::Opus],
            Vec::new(),
            &[CdmSessionType::Temporary, CdmSessionType::Temporary],
            Version::default(),
        );
        let output = CdmCapabilityStructTraits::read(&data).expect("read");
        assert_eq!(
            output.session_types,
            BTreeSet::from([CdmSessionType::Temporary])
        );
    }

    #[test]
    fn are_unique_tells_repeated_values_apart() {
        assert!(are_unique::<u32>(&[]));
        assert!(are_unique(&[1, 2, 3]));
        assert!(!are_unique(&[1, 2, 1]));
        assert!(!are_unique(&["a", "a"]));
    }

    #[test]
    fn video_codec_info_reads_the_profiles_and_clear_lead() {
        let input = VideoCodecInfo::with_clear_lead(
            BTreeSet::from([VideoCodecProfile::Vp9Profile1]),
            false,
        );
        let data = VideoCodecInfoStructTraits::to_data_view(&input);
        assert_eq!(VideoCodecInfoStructTraits::read(&data), Some(input));
    }

    #[test]
    fn every_query_status_round_trips_through_the_mojom_enum() {
        let all = [
            CdmCapabilityQueryStatus::Success,
            CdmCapabilityQueryStatus::Unknown,
            CdmCapabilityQueryStatus::HardwareSecureCodecNotSupported,
            CdmCapabilityQueryStatus::NoSupportedVideoCodec,
            CdmCapabilityQueryStatus::NoSupportedEncryptionScheme,
            CdmCapabilityQueryStatus::UnsupportedKeySystem,
            CdmCapabilityQueryStatus::MediaFoundationCdmNotSupported,
            CdmCapabilityQueryStatus::DisconnectionError,
            CdmCapabilityQueryStatus::MediaFoundationGetCdmFactoryFailed,
            CdmCapabilityQueryStatus::CreateDummyMediaFoundationCdmFailed,
            CdmCapabilityQueryStatus::UnexpectedEmptyCapability,
            CdmCapabilityQueryStatus::NoMediaDrmSupport,
            CdmCapabilityQueryStatus::MediaFoundationGetExtendedDrmTypeSupportFailed,
            CdmCapabilityQueryStatus::Pending,
        ];
        for status in all {
            let mojom = CdmCapabilityQueryStatusEnumTraits::to_mojom(status);
            assert_eq!(
                CdmCapabilityQueryStatusEnumTraits::from_mojom(mojom),
                status
            );
        }
        assert_eq!(mojom::CdmCapabilityQueryStatus::kPending as i32, 13);
        assert_eq!(mojom::CdmCapabilityQueryStatus::kSuccess as i32, 0);
    }
}
