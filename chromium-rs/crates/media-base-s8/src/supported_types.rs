// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/supported_types.h` and `supported_types.cc`.
//!
//! The functions say which audio and video types the default decoders and
//! encoders support. An embedder's [`SupportedTypesClient`] (the C++
//! `MediaClient`) is asked first, when it is given.
//!
//! ## Build flags
//!
//! The C++ code reads its `BUILDFLAG`s at build time. This port fixes them to
//! the Linux desktop build, in the constants below. The flags that come from
//! `media-base-s2` and `media-base-s3` (`BUILD_USE_PROPRIETARY_CODECS` and the
//! `BUILD_ENABLE_PLATFORM_*` flags) are the same values as there. Where a flag
//! has no crate, its value is an assumption about the Linux desktop build:
//! `ENABLE_LIBVPX`, `ENABLE_LIBAOM`, `ENABLE_AV1_DECODER`, `ENABLE_OPENH264`
//! and `ENABLE_FFMPEG_VIDEO_DECODERS` are true, and `ENABLE_DAV2D_DECODER` and
//! the platform HEVC encode and decode flags are false.

use std::cell::RefCell;
use std::collections::BTreeSet;

use chromium_base::feature::FeatureList;
use media_base_s2::audio_codecs::AudioCodec;
use media_base_s2::media_switches::{
    is_iamf_audio_decoding_supported, DAV2D_VIDEO_DECODER, OPEN_H264_SOFTWARE_ENCODER,
    PLATFORM_HEVC_DECODER_SUPPORT,
};
use media_base_s3::eme_constants::{
    BUILD_ENABLE_PLATFORM_AC3_EAC3_AUDIO, BUILD_ENABLE_PLATFORM_AC4_AUDIO,
    BUILD_ENABLE_PLATFORM_DOLBY_VISION, BUILD_ENABLE_PLATFORM_DTS_AUDIO,
    BUILD_ENABLE_PLATFORM_HEVC, BUILD_USE_PROPRIETARY_CODECS,
};
use media_base_s3::video_codecs::{VideoCodec, VideoCodecProfile};
use media_base_s4::video_color_space::{MatrixID, PrimaryID, TransferID, VideoColorSpace};
use media_base_s9::media_client::MediaClient;
use ui_gfx_s3::color_space::RangeID;
use ui_gfx_s5::hdr_metadata::HdrMetadataType;

use crate::media_types::{AudioType, VideoType};

/// `IS_ANDROID`, `IS_MAC` and `IS_WIN` are false for the Linux build.
const IS_ANDROID: bool = false;
const IS_MAC: bool = false;
const IS_WIN: bool = false;

/// The `ENABLE_*` build flags of the Linux desktop build. See the module
/// documentation.
const ENABLE_LIBVPX: bool = true;
const ENABLE_LIBAOM: bool = true;
const ENABLE_AV1_DECODER: bool = true;
const ENABLE_DAV2D_DECODER: bool = false;
const ENABLE_FFMPEG_VIDEO_DECODERS: bool = true;
const ENABLE_OPENH264: bool = true;
const ENABLE_MOJO_AUDIO_DECODER: bool = false;
const ENABLE_HEVC_PARSER_AND_HW_DECODER: bool = false;
/// `BUILDFLAG(IS_CHROMEOS)`. The Linux desktop build is not ChromeOS, and the
/// ChromeOS side of the HEVC decoder check is ported behind this flag.
const IS_CHROMEOS: bool = false;
const PLATFORM_HAS_OPTIONAL_HEVC_ENCODE_SUPPORT: bool = false;
const PLATFORM_HAS_OPTIONAL_HEVC_DECODE_SUPPORT: bool = false;

/// Whether libvpx's VP9 decoder has high bit depth support. The Linux build
/// compiles libvpx with high bit depth, so this is true. The C++ code asks
/// libvpx at run time, which this port cannot do: libvpx is not ported.
const VPX_SUPPORTS_HBD: bool = true;

/// The C++ `IsOpenH264SoftwareEncoderEnabled`, from `media/base/media_util.cc`.
/// It is in `media-base-s6`'s slice, and it is copied here because it only
/// reads the build flag and one feature.
fn is_open_h264_software_encoder_enabled(features: &FeatureList) -> bool {
    if ENABLE_OPENH264 {
        features.is_enabled(&OPEN_H264_SOFTWARE_ENCODER)
    } else {
        false
    }
}

/// The C++ `SupplementalProfileCache`: a set of profiles that the platform
/// supports in addition to the defaults. The C++ mutex is not needed, because
/// the cache lives in one thread.
#[derive(Debug)]
struct SupplementalProfileCache<T: Ord + Clone> {
    profiles: RefCell<BTreeSet<T>>,
}

impl<T: Ord + Clone> SupplementalProfileCache<T> {
    fn new() -> Self {
        Self {
            profiles: RefCell::new(BTreeSet::new()),
        }
    }

    /// Replaces the profiles of the cache.
    fn update_cache(&self, profiles: &BTreeSet<T>) {
        *self.profiles.borrow_mut() = profiles.clone();
    }

    /// Returns true if `profile` is in the cache.
    fn is_profile_supported(&self, profile: &T) -> bool {
        self.profiles.borrow().contains(profile)
    }
}

// The C++ caches are process-wide statics. Here they are per thread, as the
// rules for this port require. An embedder sets them on each thread that
// decodes.
thread_local! {
    static DECODER_VIDEO_PROFILE_CACHE: SupplementalProfileCache<VideoCodecProfile> =
        SupplementalProfileCache::new();
    static DECODER_AUDIO_TYPE_CACHE: SupplementalProfileCache<AudioType> =
        SupplementalProfileCache::new();
    static ENCODER_VIDEO_PROFILE_CACHE: SupplementalProfileCache<VideoCodecProfile> =
        SupplementalProfileCache::new();
}

/// The media client that the functions here ask first, the C++ `MediaClient`
/// that `GetMediaClient()` returns. A `MediaClient` from `media-base-s9` with
/// `AudioType` and `VideoType` as this crate's types implements it.
pub trait SupportedTypesClient {
    /// The C++ `MediaClient::IsDecoderSupportedAudioType`.
    fn is_decoder_supported_audio_type(&mut self, type_: &AudioType) -> bool;
    /// The C++ `MediaClient::IsDecoderSupportedVideoType`.
    fn is_decoder_supported_video_type(&mut self, type_: &VideoType) -> bool;
    /// The C++ `MediaClient::IsEncoderSupportedVideoType`.
    fn is_encoder_supported_video_type(&mut self, type_: &VideoType) -> bool;
}

impl<C> SupportedTypesClient for C
where
    C: MediaClient<AudioType = AudioType, VideoType = VideoType>,
{
    fn is_decoder_supported_audio_type(&mut self, type_: &AudioType) -> bool {
        MediaClient::is_decoder_supported_audio_type(self, type_)
    }

    fn is_decoder_supported_video_type(&mut self, type_: &VideoType) -> bool {
        MediaClient::is_decoder_supported_video_type(self, type_)
    }

    fn is_encoder_supported_video_type(&mut self, type_: &VideoType) -> bool {
        MediaClient::is_encoder_supported_video_type(self, type_)
    }
}

/// Returns true if the HDR metadata of `type_` can be decoded.
fn is_decoder_supported_hdr_metadata(type_: &VideoType) -> bool {
    match type_.hdr_metadata_type {
        HdrMetadataType::None => true,
        // HDR metadata is only used with the PQ transfer function.
        HdrMetadataType::SmpteSt2086 => type_.color_space.transfer() == TransferID::Smpte2084,
        // SEI metadata of 2094-10 is not Dolby Vision RPU metadata. The Dolby
        // Vision decoders only support RPU metadata.
        HdrMetadataType::SmpteSt2094_10 | HdrMetadataType::SmpteSt2094_40 => false,
    }
}

/// Returns true if the primaries, transfer, matrix and range of the color space
/// can be handled. Some are supported only with color management.
fn is_color_space_supported(color_space: &VideoColorSpace) -> bool {
    match color_space.primaries() {
        // Supported before color management.
        PrimaryID::Bt709
        | PrimaryID::Unspecified
        | PrimaryID::Bt470M
        | PrimaryID::Bt470BG
        | PrimaryID::Smpte170M
        // Supported with color management.
        | PrimaryID::Smpte240M
        | PrimaryID::Film
        | PrimaryID::Bt2020
        | PrimaryID::SmpteSt4281
        | PrimaryID::SmpteRp4312
        | PrimaryID::SmpteEg4321
        | PrimaryID::Ebu3213E => {}
        PrimaryID::Invalid => return false,
    }
    match color_space.transfer() {
        // Supported before color management.
        TransferID::Unspecified
        | TransferID::Gamma22
        | TransferID::Bt709
        | TransferID::Smpte170M
        | TransferID::Bt2020Ten
        | TransferID::Bt2020Twelve
        | TransferID::Iec61966Part21
        // Supported with color management.
        | TransferID::Gamma28
        | TransferID::Smpte240M
        | TransferID::Linear
        | TransferID::Log
        | TransferID::LogSqrt
        | TransferID::Bt1361Ecg
        | TransferID::Smpte2084
        | TransferID::Iec61966Part24
        | TransferID::SmpteSt4281
        | TransferID::AribStdB67 => {}
        // Never supported.
        TransferID::Invalid => return false,
    }
    match color_space.matrix() {
        // Supported before color management.
        MatrixID::Bt709
        | MatrixID::Unspecified
        | MatrixID::Bt470BG
        | MatrixID::Smpte170M
        | MatrixID::Bt2020Ncl
        // Supported with color management.
        | MatrixID::Rgb
        | MatrixID::Fcc
        | MatrixID::Smpte240M
        | MatrixID::YCoCg
        | MatrixID::YDzDx
        | MatrixID::Bt2020Cl => {}
        // Never supported.
        MatrixID::Invalid => return false,
    }
    if color_space.range() == RangeID::Invalid {
        return false;
    }
    true
}

/// Returns true if `codec` is a proprietary video codec. Only used when the
/// proprietary codecs are not built in.
fn is_video_codec_proprietary(codec: VideoCodec) -> bool {
    match codec {
        VideoCodec::VC1
        | VideoCodec::H264
        | VideoCodec::MPEG2
        | VideoCodec::MPEG4
        | VideoCodec::HEVC
        | VideoCodec::DolbyVision => true,
        VideoCodec::Unknown
        | VideoCodec::Theora
        | VideoCodec::VP8
        | VideoCodec::VP9
        | VideoCodec::AV1
        | VideoCodec::AV2 => false,
    }
}

/// Returns true if `codec` is a proprietary audio codec. Only used when the
/// proprietary codecs are not built in.
fn is_audio_codec_proprietary(codec: AudioCodec) -> bool {
    match codec {
        AudioCodec::Aac
        | AudioCodec::Ac3
        | AudioCodec::Eac3
        | AudioCodec::AmrNb
        | AudioCodec::AmrWb
        | AudioCodec::GsmMs
        | AudioCodec::Alac
        | AudioCodec::MpegHAudio
        | AudioCodec::Dts
        | AudioCodec::DtsXp2
        | AudioCodec::Dtse
        | AudioCodec::Ac4 => true,
        AudioCodec::Flac
        | AudioCodec::Iamf
        | AudioCodec::Mp3
        | AudioCodec::Opus
        | AudioCodec::Vorbis
        | AudioCodec::Pcm
        | AudioCodec::PcmMulaw
        | AudioCodec::PcmS16be
        | AudioCodec::PcmS24be
        | AudioCodec::PcmAlaw
        | AudioCodec::Unknown => false,
    }
}

/// Returns true if the HEVC profile of `type_` can be decoded by the platform.
/// The Linux build has no platform HEVC decoder, so this is false.
fn is_decoder_hevc_profile_supported(features: &FeatureList, type_: &VideoType) -> bool {
    is_decoder_hevc_profile_supported_with_flags(
        features,
        type_,
        BUILD_ENABLE_PLATFORM_HEVC,
        IS_CHROMEOS,
        PLATFORM_HAS_OPTIONAL_HEVC_DECODE_SUPPORT,
    )
}

/// The body of [`is_decoder_hevc_profile_supported`], with the build flags that
/// it depends on as arguments, so that both branches can be tested.
fn is_decoder_hevc_profile_supported_with_flags(
    features: &FeatureList,
    type_: &VideoType,
    build_enable_platform_hevc: bool,
    is_chromeos: bool,
    platform_has_optional_hevc_decode_support: bool,
) -> bool {
    if !is_color_space_supported(&type_.color_space) {
        return false;
    }
    if build_enable_platform_hevc {
        if platform_has_optional_hevc_decode_support {
            if is_chromeos && !features.is_enabled(&PLATFORM_HEVC_DECODER_SUPPORT) {
                return false;
            }
            return DECODER_VIDEO_PROFILE_CACHE
                .with(|cache| cache.is_profile_supported(&type_.profile));
        }
        return true;
    }
    false
}

/// Returns true if the VP9 profile of `type_` can be decoded.
fn is_decoder_vp9_profile_supported(type_: &VideoType) -> bool {
    if IS_ANDROID {
        return is_color_space_supported(&type_.color_space);
    }
    if !ENABLE_LIBVPX {
        return false;
    }
    if !is_color_space_supported(&type_.color_space) {
        return false;
    }
    match type_.profile {
        VideoCodecProfile::Vp9Profile0 | VideoCodecProfile::Vp9Profile1 => true,
        VideoCodecProfile::Vp9Profile2 | VideoCodecProfile::Vp9Profile3 => VPX_SUPPORTS_HBD,
        _ => {
            // NOTREACHED in C++. It is a debug assertion here, and the value
            // in a release build is false.
            debug_assert!(false, "unexpected VP9 profile");
            false
        }
    }
}

/// Returns true if the AV1 type of `type_` can be decoded.
fn is_decoder_av1_supported(type_: &VideoType) -> bool {
    if ENABLE_AV1_DECODER {
        return is_color_space_supported(&type_.color_space);
    }
    // The Android SDK check is not needed for the Linux build, which returns
    // false here.
    false
}

/// Returns true if the AV2 type of `type_` can be decoded. Requires the
/// `DAV2D_VIDEO_DECODER` feature, and the dav2d build flag.
fn is_decoder_av2_supported(features: &FeatureList, type_: &VideoType) -> bool {
    if !ENABLE_DAV2D_DECODER {
        return false;
    }
    if !features.is_enabled(&DAV2D_VIDEO_DECODER) || !is_color_space_supported(&type_.color_space) {
        return false;
    }
    matches!(
        type_.profile,
        VideoCodecProfile::Av2Main42010Ip0
            | VideoCodecProfile::Av2Main42010Ip1
            | VideoCodecProfile::Av2Main42010Ip2
    )
}

/// Returns true if the AAC type of `type_` can be decoded by the decoder that
/// the platform has. Only the XHE-AAC profile needs a platform decoder.
fn is_decoder_aac_supported(type_: &AudioType) -> bool {
    if type_.profile != media_base_s2::audio_codecs::AudioCodecProfile::XheAac {
        return true;
    }
    if ENABLE_MOJO_AUDIO_DECODER && (IS_ANDROID || IS_MAC || IS_WIN) {
        return DECODER_AUDIO_TYPE_CACHE.with(|cache| cache.is_profile_supported(type_));
    }
    false
}

/// Returns true if the Dolby Vision profile of `type_` can be decoded.
fn is_decoder_dolby_vision_profile_supported(type_: &VideoType) -> bool {
    if BUILD_ENABLE_PLATFORM_HEVC
        && PLATFORM_HAS_OPTIONAL_HEVC_DECODE_SUPPORT
        && BUILD_ENABLE_PLATFORM_DOLBY_VISION
    {
        return DECODER_VIDEO_PROFILE_CACHE
            .with(|cache| cache.is_profile_supported(&type_.profile));
    }
    false
}

/// Returns true if the AC-3 or E-AC-3 type of `type_` can be decoded.
fn is_decoder_dolby_ac3_eac3_supported(type_: &AudioType) -> bool {
    if BUILD_ENABLE_PLATFORM_AC3_EAC3_AUDIO {
        if ENABLE_MOJO_AUDIO_DECODER && (IS_WIN || IS_MAC) {
            return DECODER_AUDIO_TYPE_CACHE.with(|cache| cache.is_profile_supported(type_));
        }
        return true;
    }
    false
}

/// Returns true if the AC-4 type of `type_` can be decoded.
fn is_decoder_dolby_ac4_supported(type_: &AudioType) -> bool {
    if BUILD_ENABLE_PLATFORM_AC4_AUDIO && ENABLE_MOJO_AUDIO_DECODER && IS_WIN {
        return DECODER_AUDIO_TYPE_CACHE.with(|cache| cache.is_profile_supported(type_));
    }
    false
}

/// Returns true if the H.264 encoder built into the browser supports the
/// profile of `type_`. It needs the OpenH264 feature.
fn is_encoder_h264_built_in_video_type(features: &FeatureList, type_: &VideoType) -> bool {
    if !is_open_h264_software_encoder_enabled(features) {
        return false;
    }
    match type_.profile {
        VideoCodecProfile::H264Baseline
        | VideoCodecProfile::H264Main
        | VideoCodecProfile::H264High
        | VideoCodecProfile::H264Extended => true,
        VideoCodecProfile::H264High10
        | VideoCodecProfile::H264High422
        | VideoCodecProfile::H264High444Predictive
        | VideoCodecProfile::H264ScalableBaseline
        | VideoCodecProfile::H264ScalableHigh
        | VideoCodecProfile::H264StereoHigh
        | VideoCodecProfile::H264MultiviewHigh => false,
        _ => {
            // NOTREACHED in C++. It is a debug assertion here, and the value
            // in a release build is false.
            debug_assert!(false, "unexpected H.264 profile");
            false
        }
    }
}

/// Returns true if the VP8 encoder is built in.
fn is_encoder_vp8_built_in_video_type(_type_: &VideoType) -> bool {
    ENABLE_LIBVPX
}

/// Returns true if the VP9 encoder is built in for the profile of `type_`.
fn is_encoder_vp9_built_in_video_type(type_: &VideoType) -> bool {
    if !ENABLE_LIBVPX {
        return false;
    }
    match type_.profile {
        VideoCodecProfile::Vp9Profile0 | VideoCodecProfile::Vp9Profile1 => true,
        VideoCodecProfile::Vp9Profile2 | VideoCodecProfile::Vp9Profile3 => VPX_SUPPORTS_HBD,
        _ => {
            // NOTREACHED in C++. It is a debug assertion here, and the value
            // in a release build is false.
            debug_assert!(false, "unexpected VP9 profile");
            false
        }
    }
}

/// Returns true if the AV1 encoder is built in for the profile of `type_`.
fn is_encoder_av1_built_in_video_type(type_: &VideoType) -> bool {
    if !ENABLE_LIBAOM {
        return false;
    }
    match type_.profile {
        VideoCodecProfile::Av1ProfileMain | VideoCodecProfile::Av1ProfileHigh => true,
        VideoCodecProfile::Av1ProfilePro => false,
        _ => {
            // NOTREACHED in C++. It is a debug assertion here, and the value
            // in a release build is false.
            debug_assert!(false, "unexpected AV1 profile");
            false
        }
    }
}

/// Returns true if `type_` is supported by the decoder, asking `client` first
/// when there is one. The C++ `IsDecoderSupportedAudioType`.
pub fn is_decoder_supported_audio_type(
    client: Option<&mut dyn SupportedTypesClient>,
    features: &FeatureList,
    type_: &AudioType,
) -> bool {
    match client {
        Some(client) => client.is_decoder_supported_audio_type(type_),
        None => is_default_decoder_supported_audio_type(features, type_),
    }
}

/// Returns true if `type_` is supported by the decoder, asking `client` first
/// when there is one. The C++ `IsDecoderSupportedVideoType`.
pub fn is_decoder_supported_video_type(
    client: Option<&mut dyn SupportedTypesClient>,
    features: &FeatureList,
    type_: &VideoType,
) -> bool {
    match client {
        Some(client) => client.is_decoder_supported_video_type(type_),
        None => is_default_decoder_supported_video_type(features, type_),
    }
}

/// Returns true if `type_` is supported by the encoder, asking `client` first
/// when there is one. The C++ `IsEncoderSupportedVideoType`.
pub fn is_encoder_supported_video_type(
    client: Option<&mut dyn SupportedTypesClient>,
    features: &FeatureList,
    type_: &VideoType,
) -> bool {
    match client {
        Some(client) => client.is_encoder_supported_video_type(type_),
        None => is_default_encoder_supported_video_type(features, type_),
    }
}

/// Returns true if the default decoders support `type_`.
pub fn is_default_decoder_supported_audio_type(features: &FeatureList, type_: &AudioType) -> bool {
    if type_.spatial_rendering {
        return false;
    }
    if !BUILD_USE_PROPRIETARY_CODECS && is_audio_codec_proprietary(type_.codec) {
        return false;
    }
    match type_.codec {
        AudioCodec::Aac => is_decoder_aac_supported(type_),
        AudioCodec::Flac
        | AudioCodec::Mp3
        | AudioCodec::Opus
        | AudioCodec::Pcm
        | AudioCodec::PcmMulaw
        | AudioCodec::PcmS16be
        | AudioCodec::PcmS24be
        | AudioCodec::PcmAlaw
        | AudioCodec::Vorbis => true,
        AudioCodec::AmrNb
        | AudioCodec::AmrWb
        | AudioCodec::GsmMs
        | AudioCodec::Alac
        | AudioCodec::MpegHAudio
        | AudioCodec::Unknown => false,
        AudioCodec::Iamf => is_iamf_audio_decoding_supported(features),
        AudioCodec::Dts | AudioCodec::DtsXp2 | AudioCodec::Dtse => BUILD_ENABLE_PLATFORM_DTS_AUDIO,
        AudioCodec::Ac3 | AudioCodec::Eac3 => is_decoder_dolby_ac3_eac3_supported(type_),
        AudioCodec::Ac4 => is_decoder_dolby_ac4_supported(type_),
    }
}

/// Returns true if the default decoders support `type_`.
pub fn is_default_decoder_supported_video_type(features: &FeatureList, type_: &VideoType) -> bool {
    if !is_decoder_supported_hdr_metadata(type_) {
        return false;
    }
    if !BUILD_USE_PROPRIETARY_CODECS && is_video_codec_proprietary(type_.codec) {
        return false;
    }
    match type_.codec {
        VideoCodec::Theora => is_decoder_built_in_video_codec(features, type_.codec),
        VideoCodec::H264 => true,
        VideoCodec::VP8 => {
            if is_decoder_built_in_video_codec(features, type_.codec) {
                true
            } else {
                DECODER_VIDEO_PROFILE_CACHE.with(|cache| cache.is_profile_supported(&type_.profile))
            }
        }
        VideoCodec::AV1 => is_decoder_av1_supported(type_),
        VideoCodec::AV2 => is_decoder_av2_supported(features, type_),
        VideoCodec::VP9 => is_decoder_vp9_profile_supported(type_),
        VideoCodec::HEVC => is_decoder_hevc_profile_supported(features, type_),
        VideoCodec::DolbyVision => is_decoder_dolby_vision_profile_supported(type_),
        VideoCodec::Unknown | VideoCodec::VC1 | VideoCodec::MPEG2 | VideoCodec::MPEG4 => false,
    }
}

/// Returns true if the default encoders support `type_`.
pub fn is_default_encoder_supported_video_type(features: &FeatureList, type_: &VideoType) -> bool {
    if !BUILD_USE_PROPRIETARY_CODECS && is_video_codec_proprietary(type_.codec) {
        return false;
    }
    if is_encoder_built_in_video_type(features, type_) {
        return true;
    }
    if is_encoder_optional_video_type(features, type_) {
        return ENCODER_VIDEO_PROFILE_CACHE
            .with(|cache| cache.is_profile_supported(&type_.profile));
    }
    false
}

/// Returns true if the encoder for `type_` is built into the browser.
pub fn is_encoder_built_in_video_type(features: &FeatureList, type_: &VideoType) -> bool {
    match type_.codec {
        VideoCodec::H264 => is_encoder_h264_built_in_video_type(features, type_),
        VideoCodec::VP8 => is_encoder_vp8_built_in_video_type(type_),
        VideoCodec::AV1 => is_encoder_av1_built_in_video_type(type_),
        VideoCodec::VP9 => is_encoder_vp9_built_in_video_type(type_),
        VideoCodec::HEVC
        | VideoCodec::Theora
        | VideoCodec::DolbyVision
        | VideoCodec::Unknown
        | VideoCodec::VC1
        | VideoCodec::MPEG2
        | VideoCodec::MPEG4
        | VideoCodec::AV2 => false,
    }
}

/// Returns true if the encoder for `type_` may be provided by the platform,
/// and so is only supported when the platform says so.
pub fn is_encoder_optional_video_type(features: &FeatureList, type_: &VideoType) -> bool {
    if is_encoder_built_in_video_type(features, type_) {
        return false;
    }
    match type_.codec {
        VideoCodec::HEVC => PLATFORM_HAS_OPTIONAL_HEVC_ENCODE_SUPPORT,
        VideoCodec::H264 | VideoCodec::AV1 | VideoCodec::VP8 | VideoCodec::VP9 => true,
        VideoCodec::Theora
        | VideoCodec::DolbyVision
        | VideoCodec::Unknown
        | VideoCodec::VC1
        | VideoCodec::MPEG2
        | VideoCodec::MPEG4
        | VideoCodec::AV2 => false,
    }
}

/// Returns true if the built-in decoder of `codec` exists.
pub fn is_decoder_built_in_video_codec(features: &FeatureList, codec: VideoCodec) -> bool {
    if ENABLE_FFMPEG_VIDEO_DECODERS && BUILD_USE_PROPRIETARY_CODECS && codec == VideoCodec::H264 {
        return true;
    }
    if ENABLE_LIBVPX && (codec == VideoCodec::VP8 || codec == VideoCodec::VP9) {
        return true;
    }
    if ENABLE_AV1_DECODER && codec == VideoCodec::AV1 {
        return true;
    }
    if ENABLE_DAV2D_DECODER && codec == VideoCodec::AV2 {
        return features.is_enabled(&DAV2D_VIDEO_DECODER);
    }
    false
}

/// Returns true if the operating system has a software encoder for `codec`
/// that may be selected, when the bundled OpenH264 encoder is off. Only macOS
/// and Android have one for H.264, and only macOS for HEVC. The Linux build
/// has neither, so this is false.
pub fn may_have_and_allow_select_os_software_encoder(
    features: &FeatureList,
    codec: VideoCodec,
) -> bool {
    let has_bundled_h264_encoder = is_open_h264_software_encoder_enabled(features);
    let has_os_software_h264_encoder = IS_MAC || IS_ANDROID;
    let has_os_software_hevc_encoder = IS_MAC && ENABLE_HEVC_PARSER_AND_HW_DECODER;
    match codec {
        VideoCodec::H264 => has_os_software_h264_encoder && !has_bundled_h264_encoder,
        VideoCodec::HEVC => has_os_software_hevc_encoder,
        _ => false,
    }
}

/// Replaces the video profiles that the default decoders support on this
/// thread, with `profiles`.
pub fn update_default_decoder_supported_video_profiles(profiles: &BTreeSet<VideoCodecProfile>) {
    DECODER_VIDEO_PROFILE_CACHE.with(|cache| cache.update_cache(profiles));
}

/// Replaces the audio types that the default decoders support on this thread,
/// with `types`.
pub fn update_default_decoder_supported_audio_types(types: &BTreeSet<AudioType>) {
    DECODER_AUDIO_TYPE_CACHE.with(|cache| cache.update_cache(types));
}

/// Replaces the video profiles that the default encoders support on this
/// thread, with `profiles`.
pub fn update_default_encoder_supported_video_profiles(profiles: &BTreeSet<VideoCodecProfile>) {
    ENCODER_VIDEO_PROFILE_CACHE.with(|cache| cache.update_cache(profiles));
}

#[cfg(test)]
#[path = "supported_types_tests.rs"]
mod tests;
