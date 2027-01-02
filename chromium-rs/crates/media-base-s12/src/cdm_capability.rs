// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/cdm_capability.h` and `cdm_capability.cc`: what a CDM
//! (content decryption module) can decrypt, and the status of the query.

use std::collections::{BTreeMap, BTreeSet};

use media_base_s11::content_decryption_module::CdmSessionType;
use media_base_s2::audio_codecs::AudioCodec;
use media_base_s2::encryption_scheme::EncryptionSchemeSet;
use media_base_s3::video_codecs::{VideoCodec, VideoCodecProfile};

/// `kMediaFoundationGetCdmFactoryHresultUmaPostfix`.
pub const MEDIA_FOUNDATION_GET_CDM_FACTORY_HRESULT_UMA_POSTFIX: &str =
    "MediaFoundationGetCdmFactoryHresult";

/// `kCreateDummyMediaFoundationCdmHresultUmaPostfix`.
pub const CREATE_DUMMY_MEDIA_FOUNDATION_CDM_HRESULT_UMA_POSTFIX: &str =
    "CreateDummyMediaFoundationCdmHresult";

/// `base::Version`: the components of a version such as `1.2.3`. The crates
/// have no `base::Version`, so only the components are kept. An empty version
/// is unknown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Version {
    components: Vec<u32>,
}

impl Version {
    /// A version with the given components.
    pub fn new(components: Vec<u32>) -> Self {
        Self { components }
    }

    /// The components of the version.
    pub fn components(&self) -> &[u32] {
        &self.components
    }

    /// True if the version is known: it has components.
    pub fn is_valid(&self) -> bool {
        !self.components.is_empty()
    }
}

/// `VideoCodecInfo`: the profiles of a video codec that a CDM supports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoCodecInfo {
    /// The supported profiles. If none are given for a codec, all profiles are
    /// supported.
    pub supported_profiles: BTreeSet<VideoCodecProfile>,
    /// True if clear lead is supported. Defaults to true: in most cases the
    /// CDM does support clear lead.
    pub supports_clear_lead: bool,
}

impl Default for VideoCodecInfo {
    /// `VideoCodecInfo()`: no profiles, and clear lead is supported.
    fn default() -> Self {
        Self {
            supported_profiles: BTreeSet::new(),
            supports_clear_lead: true,
        }
    }
}

impl VideoCodecInfo {
    /// `VideoCodecInfo(supported_profiles, supports_clear_lead)`.
    pub fn with_clear_lead(
        supported_profiles: BTreeSet<VideoCodecProfile>,
        supports_clear_lead: bool,
    ) -> Self {
        Self {
            supported_profiles,
            supports_clear_lead,
        }
    }

    /// `VideoCodecInfo(supported_profiles)`: clear lead is supported.
    pub fn new(supported_profiles: BTreeSet<VideoCodecProfile>) -> Self {
        Self::with_clear_lead(supported_profiles, true)
    }
}

/// `CdmCapability`: what a CDM supports.
#[derive(Debug, Clone, Default)]
pub struct CdmCapability {
    /// The audio codecs, without their profiles.
    pub audio_codecs: BTreeSet<AudioCodec>,
    /// The video codecs, with their profiles and clear lead support.
    pub video_codecs: BTreeMap<VideoCodec, VideoCodecInfo>,
    /// The encryption schemes.
    pub encryption_schemes: EncryptionSchemeSet,
    /// The session types.
    pub session_types: BTreeSet<CdmSessionType>,
    /// The version of the CDM. It may be unknown.
    pub version: Version,
}

impl CdmCapability {
    /// `CdmCapability(audio_codecs, video_codecs, encryption_schemes,
    /// session_types, version)`.
    pub fn new(
        audio_codecs: BTreeSet<AudioCodec>,
        video_codecs: BTreeMap<VideoCodec, VideoCodecInfo>,
        encryption_schemes: EncryptionSchemeSet,
        session_types: BTreeSet<CdmSessionType>,
        version: Version,
    ) -> Self {
        Self {
            audio_codecs,
            video_codecs,
            encryption_schemes,
            session_types,
            version,
        }
    }
}

/// `operator==` of `CdmCapability`. The version is not compared.
impl PartialEq for CdmCapability {
    fn eq(&self, other: &Self) -> bool {
        self.audio_codecs == other.audio_codecs
            && self.video_codecs == other.video_codecs
            && self.encryption_schemes == other.encryption_schemes
            && self.session_types == other.session_types
    }
}

/// `CdmCapabilityQueryStatus`: the result of a capability query, when it is not
/// a capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CdmCapabilityQueryStatus {
    /// The query succeeded. It is only reported, for the UMA of the results.
    Success = 0,
    /// Unknown. For example the CDM is disabled for some reason.
    Unknown = 1,
    /// A hardware secure codec is not supported for the key system.
    HardwareSecureCodecNotSupported = 2,
    /// No supported video codec.
    NoSupportedVideoCodec = 3,
    /// No supported encryption scheme.
    NoSupportedEncryptionScheme = 4,
    /// Unsupported key system.
    UnsupportedKeySystem = 5,
    /// The MediaFoundation CDM is not supported, for example on an old OS
    /// version. Only applies to Windows.
    MediaFoundationCdmNotSupported = 6,
    /// Disconnection error, for example a crash while checking the capability.
    DisconnectionError = 7,
    /// `MediaFoundationCdmModule::GetCdmFactory` failed with an HRESULT.
    MediaFoundationGetCdmFactoryFailed = 8,
    /// `CreateDummyMediaFoundationCdm` failed with an HRESULT.
    CreateDummyMediaFoundationCdmFailed = 9,
    /// An empty video codec, encryption scheme or session type was not
    /// expected.
    UnexpectedEmptyCapability = 10,
    /// MediaDrm is not available for the key system and robustness.
    NoMediaDrmSupport = 11,
    /// Creating the IMFExtendedDRMTypeSupport failed.
    MediaFoundationGetExtendedDrmTypeSupportFailed = 12,
    /// The lazy capability check has not started (the key system was not
    /// requested), or is still in progress.
    Pending = 13,
}

/// `CdmCapabilityQueryStatus::kMaxValue`.
pub const CDM_CAPABILITY_QUERY_STATUS_MAX_VALUE: CdmCapabilityQueryStatus =
    CdmCapabilityQueryStatus::Pending;

/// `CdmCapabilityQueryStatusToString`: the name of the status, or `(empty)`.
pub fn cdm_capability_query_status_to_string(status: Option<CdmCapabilityQueryStatus>) -> String {
    let Some(status) = status else {
        return "(empty)".to_owned();
    };
    match status {
        CdmCapabilityQueryStatus::Success => "kSuccess".to_owned(),
        CdmCapabilityQueryStatus::Unknown => "kUnknown".to_owned(),
        CdmCapabilityQueryStatus::HardwareSecureCodecNotSupported => {
            "kHardwareSecureCodecNotSupported".to_owned()
        }
        CdmCapabilityQueryStatus::NoSupportedVideoCodec => "kNoSupportedVideoCodec".to_owned(),
        CdmCapabilityQueryStatus::NoSupportedEncryptionScheme => {
            "kNoSupportedEncryptionScheme".to_owned()
        }
        CdmCapabilityQueryStatus::UnsupportedKeySystem => "kUnsupportedKeySystem".to_owned(),
        CdmCapabilityQueryStatus::MediaFoundationCdmNotSupported => {
            "kMediaFoundationCdmNotSupported".to_owned()
        }
        CdmCapabilityQueryStatus::DisconnectionError => "kDisconnectionError".to_owned(),
        CdmCapabilityQueryStatus::MediaFoundationGetCdmFactoryFailed => format!(
            "kMediaFoundationGetCdmFactoryFailed. For the actual error code, \
             please check out about://histograms/#{MEDIA_FOUNDATION_GET_CDM_FACTORY_HRESULT_UMA_POSTFIX}"
        ),
        CdmCapabilityQueryStatus::CreateDummyMediaFoundationCdmFailed => format!(
            "kCreateDummyMediaFoundationCdmFailed. For the actual error code, \
             please check out about://histograms/#{CREATE_DUMMY_MEDIA_FOUNDATION_CDM_HRESULT_UMA_POSTFIX}"
        ),
        CdmCapabilityQueryStatus::UnexpectedEmptyCapability => {
            "kUnexpectedEmptyCapability".to_owned()
        }
        CdmCapabilityQueryStatus::NoMediaDrmSupport => {
            "MediaDrm not available for the key system and robustness specified.".to_owned()
        }
        CdmCapabilityQueryStatus::MediaFoundationGetExtendedDrmTypeSupportFailed => {
            "kMediaFoundationGetExtendedDRMTypeSupportFailed".to_owned()
        }
        CdmCapabilityQueryStatus::Pending => "kPending".to_owned(),
    }
}

/// `CdmCapabilityOrStatus`.
pub type CdmCapabilityOrStatus = Result<CdmCapability, CdmCapabilityQueryStatus>;

/// `CdmCapabilityCB`.
pub type CdmCapabilityCb = Box<dyn FnOnce(CdmCapabilityOrStatus)>;

#[cfg(test)]
mod tests {
    use media_base_s2::encryption_scheme::EncryptionScheme;

    use super::*;

    #[test]
    fn status_names() {
        assert_eq!(cdm_capability_query_status_to_string(None), "(empty)");
        assert_eq!(
            cdm_capability_query_status_to_string(Some(CdmCapabilityQueryStatus::Success)),
            "kSuccess"
        );
        assert_eq!(
            cdm_capability_query_status_to_string(Some(CdmCapabilityQueryStatus::Pending)),
            "kPending"
        );
        assert_eq!(
            cdm_capability_query_status_to_string(Some(
                CdmCapabilityQueryStatus::MediaFoundationGetCdmFactoryFailed
            )),
            "kMediaFoundationGetCdmFactoryFailed. For the actual error code, please check out about://histograms/#MediaFoundationGetCdmFactoryHresult"
        );
    }

    #[test]
    fn equality_ignores_version() {
        let mut a = CdmCapability::default();
        a.audio_codecs.insert(AudioCodec::Opus);
        let mut b = a.clone();
        b.version = Version::new(vec![1, 2, 3]);
        assert_eq!(a, b);
        b.encryption_schemes.insert(EncryptionScheme::Cenc);
        assert_ne!(a, b);
    }

    #[test]
    fn video_codec_info_clears_lead_by_default() {
        assert!(VideoCodecInfo::default().supports_clear_lead);
        assert!(VideoCodecInfo::new(BTreeSet::new()).supports_clear_lead);
        assert!(!VideoCodecInfo::with_clear_lead(BTreeSet::new(), false).supports_clear_lead);
    }
}
