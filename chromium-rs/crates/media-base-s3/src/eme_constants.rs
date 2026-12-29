// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/eme_constants.h` and `eme_constants.cc`.
//!
//! The codec sets depend on build flags. The flags below hold the values of
//! a Linux desktop build, with proprietary codecs on and the platform audio
//! and video decoders off. `ENABLE_MSE_MPEG2TS_STREAM_PARSER` is on, and the
//! MP2T set is defined with it.

use media_base_s2::media_switches::{BUILD_ENABLE_IAMF_TOOLS, BUILD_ENABLE_PLATFORM_IAMF_AUDIO};

/// `BUILDFLAG(USE_PROPRIETARY_CODECS)`.
pub const BUILD_USE_PROPRIETARY_CODECS: bool = true;
/// `BUILDFLAG(ENABLE_PLATFORM_AC3_EAC3_AUDIO)`.
pub const BUILD_ENABLE_PLATFORM_AC3_EAC3_AUDIO: bool = false;
/// `BUILDFLAG(ENABLE_PLATFORM_AC4_AUDIO)`.
pub const BUILD_ENABLE_PLATFORM_AC4_AUDIO: bool = false;
/// `BUILDFLAG(ENABLE_PLATFORM_DTS_AUDIO)`.
pub const BUILD_ENABLE_PLATFORM_DTS_AUDIO: bool = false;
/// `BUILDFLAG(ENABLE_PLATFORM_MPEG_H_AUDIO)`.
pub const BUILD_ENABLE_PLATFORM_MPEG_H_AUDIO: bool = false;
/// `BUILDFLAG(ENABLE_PLATFORM_HEVC)`.
pub const BUILD_ENABLE_PLATFORM_HEVC: bool = false;
/// `BUILDFLAG(ENABLE_PLATFORM_DOLBY_VISION)`.
pub const BUILD_ENABLE_PLATFORM_DOLBY_VISION: bool = false;
/// `BUILDFLAG(ENABLE_MSE_MPEG2TS_STREAM_PARSER)`.
pub const BUILD_ENABLE_MSE_MPEG2TS_STREAM_PARSER: bool = true;

/// `media::EmeInitDataType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EmeInitDataType {
    #[default]
    Unknown,
    WebM,
    Cenc,
    KeyIds,
}

/// `EmeInitDataTypeToString`.
pub fn eme_init_data_type_to_string(init_data_type: EmeInitDataType) -> &'static str {
    match init_data_type {
        EmeInitDataType::WebM => "webm",
        EmeInitDataType::Cenc => "cenc",
        EmeInitDataType::KeyIds => "keyids",
        EmeInitDataType::Unknown => "unknown",
    }
}

/// `StringToEmeInitDataType`: an unknown name gives `Unknown`.
pub fn string_to_eme_init_data_type(init_data_type: &str) -> EmeInitDataType {
    match init_data_type {
        "cenc" => EmeInitDataType::Cenc,
        "keyids" => EmeInitDataType::KeyIds,
        "webm" => EmeInitDataType::WebM,
        _ => EmeInitDataType::Unknown,
    }
}

/// `media::EmeCodec` values, as bits of a [`SupportedCodecs`].
pub const EME_CODEC_NONE: u32 = 0;
pub const EME_CODEC_OPUS: u32 = 1 << 0;
pub const EME_CODEC_VORBIS: u32 = 1 << 1;
pub const EME_CODEC_VP8: u32 = 1 << 2;
pub const EME_CODEC_VP9_PROFILE0: u32 = 1 << 3;
pub const EME_CODEC_AAC: u32 = 1 << 4;
pub const EME_CODEC_AVC1: u32 = 1 << 5;
/// VP9 profile 2.
pub const EME_CODEC_VP9_PROFILE2: u32 = 1 << 6;
pub const EME_CODEC_HEVC_PROFILE_MAIN: u32 = 1 << 7;
pub const EME_CODEC_DOLBY_VISION_PROFILE0: u32 = 1 << 8;
pub const EME_CODEC_DOLBY_VISION_PROFILE5: u32 = 1 << 9;
pub const EME_CODEC_DOLBY_VISION_PROFILE7: u32 = 1 << 10;
pub const EME_CODEC_DOLBY_VISION_PROFILE8: u32 = 1 << 11;
pub const EME_CODEC_DOLBY_VISION_PROFILE9: u32 = 1 << 12;
pub const EME_CODEC_AC3: u32 = 1 << 13;
pub const EME_CODEC_EAC3: u32 = 1 << 14;
pub const EME_CODEC_MPEG_H_AUDIO: u32 = 1 << 15;
pub const EME_CODEC_FLAC: u32 = 1 << 16;
pub const EME_CODEC_AV1: u32 = 1 << 17;
pub const EME_CODEC_HEVC_PROFILE_MAIN10: u32 = 1 << 18;
pub const EME_CODEC_DTS: u32 = 1 << 19;
pub const EME_CODEC_DTSXP2: u32 = 1 << 20;
pub const EME_CODEC_DTSE: u32 = 1 << 21;
pub const EME_CODEC_AC4: u32 = 1 << 22;
pub const EME_CODEC_IAMF: u32 = 1 << 23;
pub const EME_CODEC_DOLBY_VISION_PROFILE10: u32 = 1 << 24;
pub const EME_CODEC_DOLBY_VISION_PROFILE20: u32 = 1 << 25;

/// `media::SupportedCodecs`: a set of `EME_CODEC_*` bits.
pub type SupportedCodecs = u32;

pub const EME_CODEC_DOLBY_VISION_AVC: SupportedCodecs =
    EME_CODEC_DOLBY_VISION_PROFILE0 | EME_CODEC_DOLBY_VISION_PROFILE9;
pub const EME_CODEC_DOLBY_VISION_HEVC: SupportedCodecs = EME_CODEC_DOLBY_VISION_PROFILE5
    | EME_CODEC_DOLBY_VISION_PROFILE7
    | EME_CODEC_DOLBY_VISION_PROFILE8
    | EME_CODEC_DOLBY_VISION_PROFILE20;
pub const EME_CODEC_DOLBY_VISION_AV1: SupportedCodecs = EME_CODEC_DOLBY_VISION_PROFILE10;

/// `GetMp4AudioCodecs`.
pub const fn get_mp4_audio_codecs() -> SupportedCodecs {
    let mut codecs = EME_CODEC_OPUS | EME_CODEC_FLAC;
    if BUILD_USE_PROPRIETARY_CODECS {
        codecs |= EME_CODEC_AAC;
        if BUILD_ENABLE_PLATFORM_AC3_EAC3_AUDIO {
            codecs |= EME_CODEC_AC3 | EME_CODEC_EAC3;
        }
        if BUILD_ENABLE_PLATFORM_AC4_AUDIO {
            codecs |= EME_CODEC_AC4;
        }
        if BUILD_ENABLE_PLATFORM_DTS_AUDIO {
            codecs |= EME_CODEC_DTS | EME_CODEC_DTSXP2 | EME_CODEC_DTSE;
        }
        if BUILD_ENABLE_PLATFORM_MPEG_H_AUDIO {
            codecs |= EME_CODEC_MPEG_H_AUDIO;
        }
    }
    if BUILD_ENABLE_PLATFORM_IAMF_AUDIO || BUILD_ENABLE_IAMF_TOOLS {
        codecs |= EME_CODEC_IAMF;
    }
    codecs
}

/// `GetMp4VideoCodecs`.
pub const fn get_mp4_video_codecs() -> SupportedCodecs {
    // VP9 can be in MP4. The legacy VP9 strings can not, and MimeUtil checks
    // that.
    let mut codecs = EME_CODEC_VP9_PROFILE0 | EME_CODEC_VP9_PROFILE2;
    codecs |= EME_CODEC_AV1;
    if BUILD_USE_PROPRIETARY_CODECS {
        codecs |= EME_CODEC_AVC1;
        if BUILD_ENABLE_PLATFORM_HEVC {
            codecs |= EME_CODEC_HEVC_PROFILE_MAIN;
            codecs |= EME_CODEC_HEVC_PROFILE_MAIN10;
        }
        if BUILD_ENABLE_PLATFORM_DOLBY_VISION {
            codecs |= EME_CODEC_DOLBY_VISION_AVC;
            if BUILD_ENABLE_PLATFORM_HEVC {
                codecs |= EME_CODEC_DOLBY_VISION_HEVC;
            }
            codecs |= EME_CODEC_DOLBY_VISION_AV1;
        }
    }
    codecs
}

pub const EME_CODEC_WEBM_AUDIO_ALL: SupportedCodecs = EME_CODEC_OPUS | EME_CODEC_VORBIS;
pub const EME_CODEC_WEBM_VIDEO_ALL: SupportedCodecs =
    EME_CODEC_VP8 | EME_CODEC_VP9_PROFILE0 | EME_CODEC_VP9_PROFILE2 | EME_CODEC_AV1;
pub const EME_CODEC_WEBM_ALL: SupportedCodecs = EME_CODEC_WEBM_AUDIO_ALL | EME_CODEC_WEBM_VIDEO_ALL;
pub const EME_CODEC_MP4_AUDIO_ALL: SupportedCodecs = get_mp4_audio_codecs();
pub const EME_CODEC_MP4_VIDEO_ALL: SupportedCodecs = get_mp4_video_codecs();
pub const EME_CODEC_MP4_ALL: SupportedCodecs = EME_CODEC_MP4_AUDIO_ALL | EME_CODEC_MP4_VIDEO_ALL;
pub const EME_CODEC_AUDIO_ALL: SupportedCodecs = EME_CODEC_WEBM_AUDIO_ALL | EME_CODEC_MP4_AUDIO_ALL;
pub const EME_CODEC_VIDEO_ALL: SupportedCodecs = EME_CODEC_WEBM_VIDEO_ALL | EME_CODEC_MP4_VIDEO_ALL;
pub const EME_CODEC_ALL: SupportedCodecs = EME_CODEC_WEBM_ALL | EME_CODEC_MP4_ALL;

/// `EME_CODEC_MP2T_VIDEO_ALL`. The C++ constant exists only when the MP2T
/// build flags are on, and it is `EME_CODEC_AVC1` then. Here it is 0 when
/// they are off.
pub const EME_CODEC_MP2T_VIDEO_ALL: SupportedCodecs =
    if BUILD_USE_PROPRIETARY_CODECS && BUILD_ENABLE_MSE_MPEG2TS_STREAM_PARSER {
        EME_CODEC_AVC1
    } else {
        EME_CODEC_NONE
    };

// The MP2T set is a subset of the video codecs, as the C++ static_assert says.
const _: () = assert!(
    (EME_CODEC_MP2T_VIDEO_ALL & EME_CODEC_VIDEO_ALL) == EME_CODEC_MP2T_VIDEO_ALL,
    "EME_CODEC_MP2T_VIDEO_ALL should be a subset of EME_CODEC_VIDEO_ALL"
);

/// `media::EmeFeatureSupport`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EmeFeatureSupport {
    /// Invalid default value.
    #[default]
    Invalid,
    /// Access to the feature is not supported at all.
    NotSupported,
    /// Access to the feature may be requested.
    Requestable,
    /// Access to the feature cannot be blocked.
    AlwaysEnabled,
}

/// `media::EmeMediaType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EmeMediaType {
    #[default]
    Audio,
    Video,
}

/// `media::EmeConfigRuleState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EmeConfigRuleState {
    /// The rule is not set. A rule that is unset is supported, and it is
    /// easy to check for.
    #[default]
    Unset,
    /// The rule is not allowed by the current system.
    NotAllowed,
    /// The rule is recommended by the current system. It cannot override
    /// `NotAllowed` or `Required`.
    Recommended,
    /// The rule is required by the current system.
    Required,
}

/// `media::EmeConfig`: the rules for one EME configuration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EmeConfig {
    pub identifier: EmeConfigRuleState,
    pub persistence: EmeConfigRuleState,
    pub hw_secure_codecs: EmeConfigRuleState,
}

/// `EmeConfig::Rule`: `None` is an unsupported rule.
pub type EmeConfigRule = Option<EmeConfig>;

impl EmeConfig {
    /// `EmeConfig::SupportedRule`: a configuration with every state unset.
    pub fn supported_rule() -> EmeConfigRule {
        Some(EmeConfig::default())
    }

    /// `EmeConfig::UnsupportedRule`.
    pub fn unsupported_rule() -> EmeConfigRule {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_data_type_names() {
        assert_eq!(eme_init_data_type_to_string(EmeInitDataType::WebM), "webm");
        assert_eq!(eme_init_data_type_to_string(EmeInitDataType::Cenc), "cenc");
        assert_eq!(
            eme_init_data_type_to_string(EmeInitDataType::KeyIds),
            "keyids"
        );
        assert_eq!(
            eme_init_data_type_to_string(EmeInitDataType::Unknown),
            "unknown"
        );
    }

    #[test]
    fn string_to_init_data_type() {
        assert_eq!(string_to_eme_init_data_type("cenc"), EmeInitDataType::Cenc);
        assert_eq!(
            string_to_eme_init_data_type("keyids"),
            EmeInitDataType::KeyIds
        );
        assert_eq!(string_to_eme_init_data_type("webm"), EmeInitDataType::WebM);
        assert_eq!(
            string_to_eme_init_data_type("CENC"),
            EmeInitDataType::Unknown
        );
        assert_eq!(string_to_eme_init_data_type(""), EmeInitDataType::Unknown);
    }

    #[test]
    fn codec_sets_contain_their_members() {
        assert_eq!(EME_CODEC_WEBM_ALL & EME_CODEC_OPUS, EME_CODEC_OPUS);
        assert_eq!(EME_CODEC_ALL, EME_CODEC_WEBM_ALL | EME_CODEC_MP4_ALL);
        assert_eq!(EME_CODEC_AUDIO_ALL | EME_CODEC_VIDEO_ALL, EME_CODEC_ALL);
        assert_eq!(
            EME_CODEC_DOLBY_VISION_AVC,
            EME_CODEC_DOLBY_VISION_PROFILE0 | EME_CODEC_DOLBY_VISION_PROFILE9
        );
    }

    #[test]
    fn iamf_is_an_mp4_audio_codec_when_iamf_tools_are_built() {
        // ENABLE_PLATFORM_IAMF_AUDIO || ENABLE_IAMF_TOOLS gates EME_CODEC_IAMF.
        assert_ne!(get_mp4_audio_codecs() & EME_CODEC_IAMF, 0);
        assert_ne!(EME_CODEC_MP4_AUDIO_ALL & EME_CODEC_IAMF, 0);
    }

    #[test]
    fn rules() {
        assert_eq!(EmeConfig::supported_rule(), Some(EmeConfig::default()));
        assert_eq!(EmeConfig::unsupported_rule(), None);
        assert_eq!(EmeConfig::default().identifier, EmeConfigRuleState::Unset);
    }
}
