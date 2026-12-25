// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_codecs.h` and `video_codecs.cc`.
//!
//! The C++ names that return `std::string` return `&'static str` here, or a
//! `String` where the value is built.

use std::fmt;

/// `media::VideoCodec`. The discriminants are the C++ values, which are
/// histogrammed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum VideoCodec {
    #[default]
    Unknown = 0,
    H264 = 1,
    VC1 = 2,
    MPEG2 = 3,
    MPEG4 = 4,
    Theora = 5,
    VP8 = 6,
    VP9 = 7,
    HEVC = 8,
    DolbyVision = 9,
    AV1 = 10,
    AV2 = 11,
}

/// `VideoCodec::kMaxValue`: the last real codec.
pub const VIDEO_CODEC_MAX_VALUE: VideoCodec = VideoCodec::AV2;

/// `media::VideoCodecProfile`. The discriminants are the C++ values. The
/// `*_MIN` and `*_MAX` sentinels of the C++ enum are the first and last
/// variants of each codec. The deprecated `DOLBYVISION_PROFILE4` (20) has no
/// variant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum VideoCodecProfile {
    #[default]
    Unknown = -1,
    H264Baseline = 0,
    H264Main = 1,
    H264Extended = 2,
    H264High = 3,
    H264High10 = 4,
    H264High422 = 5,
    H264High444Predictive = 6,
    H264ScalableBaseline = 7,
    H264ScalableHigh = 8,
    H264StereoHigh = 9,
    H264MultiviewHigh = 10,
    Vp8Any = 11,
    Vp9Profile0 = 12,
    Vp9Profile1 = 13,
    Vp9Profile2 = 14,
    Vp9Profile3 = 15,
    HevcMain = 16,
    HevcMain10 = 17,
    HevcMainStillPicture = 18,
    DolbyVisionProfile0 = 19,
    DolbyVisionProfile5 = 21,
    DolbyVisionProfile7 = 22,
    TheoraAny = 23,
    Av1ProfileMain = 24,
    Av1ProfileHigh = 25,
    Av1ProfilePro = 26,
    DolbyVisionProfile8 = 27,
    DolbyVisionProfile9 = 28,
    HevcRext = 29,
    HevcHighThroughput = 30,
    HevcMultiviewMain = 31,
    HevcScalableMain = 32,
    Hevc3dMain = 33,
    HevcScreenExtended = 34,
    HevcScalableRext = 35,
    HevcHighThroughputScreenExtended = 36,
    DolbyVisionProfile10 = 37,
    DolbyVisionProfile20 = 38,
    Av2Main42010Ip0 = 39,
    Av2Main42010Ip1 = 40,
    Av2Main42010Ip2 = 41,
    Av2Main42210Ip1 = 42,
    Av2Main44410Ip1 = 43,
    Av2Main444c12Ip2 = 44,
    Av2Configurable = 45,
}

/// `media::VideoCodecLevel`.
pub type VideoCodecLevel = u32;

/// `kNoVideoCodecLevel`.
pub const NO_VIDEO_CODEC_LEVEL: VideoCodecLevel = 0;

/// `media::CodecProfileLevel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CodecProfileLevel {
    pub codec: VideoCodec,
    pub profile: VideoCodecProfile,
    pub level: VideoCodecLevel,
}

/// `GetCodecName`: the lower-case name of a codec.
pub fn get_codec_name(codec: VideoCodec) -> &'static str {
    match codec {
        VideoCodec::Unknown => "unknown",
        VideoCodec::H264 => "h264",
        VideoCodec::HEVC => "hevc",
        VideoCodec::DolbyVision => "dolbyvision",
        VideoCodec::VC1 => "vc1",
        VideoCodec::MPEG2 => "mpeg2video",
        VideoCodec::MPEG4 => "mpeg4",
        VideoCodec::Theora => "theora",
        VideoCodec::VP8 => "vp8",
        VideoCodec::VP9 => "vp9",
        VideoCodec::AV1 => "av1",
        VideoCodec::AV2 => "av2",
    }
}

/// `GetCodecNameForUMA`: the name of a codec in histograms.
pub fn get_codec_name_for_uma(codec: VideoCodec) -> &'static str {
    match codec {
        VideoCodec::Unknown => "Unknown",
        VideoCodec::H264 => "H264",
        VideoCodec::HEVC => "HEVC",
        VideoCodec::DolbyVision => "DolbyVision",
        VideoCodec::VC1 => "VC1",
        VideoCodec::MPEG2 => "MPEG2Video",
        VideoCodec::MPEG4 => "MPEG4",
        VideoCodec::Theora => "Theora",
        VideoCodec::VP8 => "VP8",
        VideoCodec::VP9 => "VP9",
        VideoCodec::AV1 => "AV1",
        VideoCodec::AV2 => "AV2",
    }
}

/// `GetProfileName`: the readable name of a profile.
pub fn get_profile_name(profile: VideoCodecProfile) -> &'static str {
    match profile {
        VideoCodecProfile::Unknown => "unknown",
        VideoCodecProfile::H264Baseline => "h264 baseline",
        VideoCodecProfile::H264Main => "h264 main",
        VideoCodecProfile::H264Extended => "h264 extended",
        VideoCodecProfile::H264High => "h264 high",
        VideoCodecProfile::H264High10 => "h264 high 10",
        VideoCodecProfile::H264High422 => "h264 high 4:2:2",
        VideoCodecProfile::H264High444Predictive => "h264 high 4:4:4 predictive",
        VideoCodecProfile::H264ScalableBaseline => "h264 scalable baseline",
        VideoCodecProfile::H264ScalableHigh => "h264 scalable high",
        VideoCodecProfile::H264StereoHigh => "h264 stereo high",
        VideoCodecProfile::H264MultiviewHigh => "h264 multiview high",
        VideoCodecProfile::HevcMain => "hevc main",
        VideoCodecProfile::HevcMain10 => "hevc main 10",
        VideoCodecProfile::HevcMainStillPicture => "hevc main still-picture",
        VideoCodecProfile::HevcRext => "hevc range extensions",
        VideoCodecProfile::HevcHighThroughput => "hevc high throughput",
        VideoCodecProfile::HevcMultiviewMain => "hevc multiview main",
        VideoCodecProfile::HevcScalableMain => "hevc scalable main",
        VideoCodecProfile::Hevc3dMain => "hevc 3d main",
        VideoCodecProfile::HevcScreenExtended => "hevc screen extended",
        VideoCodecProfile::HevcScalableRext => "hevc scalable range extensions",
        VideoCodecProfile::HevcHighThroughputScreenExtended => {
            "hevc high throughput screen extended"
        }
        VideoCodecProfile::Vp8Any => "vp8",
        VideoCodecProfile::Vp9Profile0 => "vp9 profile0",
        VideoCodecProfile::Vp9Profile1 => "vp9 profile1",
        VideoCodecProfile::Vp9Profile2 => "vp9 profile2",
        VideoCodecProfile::Vp9Profile3 => "vp9 profile3",
        VideoCodecProfile::DolbyVisionProfile0 => "dolby vision profile 0",
        VideoCodecProfile::DolbyVisionProfile5 => "dolby vision profile 5",
        VideoCodecProfile::DolbyVisionProfile7 => "dolby vision profile 7",
        VideoCodecProfile::DolbyVisionProfile8 => "dolby vision profile 8",
        VideoCodecProfile::DolbyVisionProfile9 => "dolby vision profile 9",
        VideoCodecProfile::DolbyVisionProfile10 => "dolby vision profile 10",
        VideoCodecProfile::DolbyVisionProfile20 => "dolby vision profile 20",
        VideoCodecProfile::TheoraAny => "theora",
        VideoCodecProfile::Av1ProfileMain => "av1 profile main",
        VideoCodecProfile::Av1ProfileHigh => "av1 profile high",
        VideoCodecProfile::Av1ProfilePro => "av1 profile pro",
        VideoCodecProfile::Av2Main42010Ip0 => "av2 main 420 10 ip0",
        VideoCodecProfile::Av2Main42010Ip1 => "av2 main 420 10 ip1",
        VideoCodecProfile::Av2Main42010Ip2 => "av2 main 420 10 ip2",
        VideoCodecProfile::Av2Main42210Ip1 => "av2 main 422 10 ip1",
        VideoCodecProfile::Av2Main44410Ip1 => "av2 main 444 10 ip1",
        VideoCodecProfile::Av2Main444c12Ip2 => "av2 main 444c 12 ip2",
        VideoCodecProfile::Av2Configurable => "av2 configurable",
    }
}

/// `BuildH264MimeSuffix`: `.PPCCLL`, where `PP` is the profile byte, `CC` the
/// constraint flags (0 here) and `LL` the level, as four hex digits. A profile
/// that has no byte gives the empty string.
pub fn build_h264_mime_suffix(profile: VideoCodecProfile, level: u8) -> String {
    let profile_str = match profile {
        VideoCodecProfile::H264Baseline => "42",
        VideoCodecProfile::H264Main => "4d",
        VideoCodecProfile::H264ScalableBaseline => "53",
        VideoCodecProfile::H264ScalableHigh => "56",
        VideoCodecProfile::H264Extended => "58",
        VideoCodecProfile::H264High => "64",
        VideoCodecProfile::H264High10 => "6e",
        VideoCodecProfile::H264MultiviewHigh => "76",
        VideoCodecProfile::H264High422 => "7a",
        VideoCodecProfile::H264StereoHigh => "80",
        VideoCodecProfile::H264High444Predictive => "f4",
        _ => return String::new(),
    };
    format!(".{profile_str}{:04x}", level)
}

/// `VideoCodecProfileToVideoCodec`: the codec that a profile belongs to.
pub fn video_codec_profile_to_video_codec(profile: VideoCodecProfile) -> VideoCodec {
    match profile {
        VideoCodecProfile::Unknown => VideoCodec::Unknown,
        VideoCodecProfile::H264Baseline
        | VideoCodecProfile::H264Main
        | VideoCodecProfile::H264Extended
        | VideoCodecProfile::H264High
        | VideoCodecProfile::H264High10
        | VideoCodecProfile::H264High422
        | VideoCodecProfile::H264High444Predictive
        | VideoCodecProfile::H264ScalableBaseline
        | VideoCodecProfile::H264ScalableHigh
        | VideoCodecProfile::H264StereoHigh
        | VideoCodecProfile::H264MultiviewHigh => VideoCodec::H264,
        VideoCodecProfile::HevcMain
        | VideoCodecProfile::HevcMain10
        | VideoCodecProfile::HevcMainStillPicture
        | VideoCodecProfile::HevcRext
        | VideoCodecProfile::HevcHighThroughput
        | VideoCodecProfile::HevcMultiviewMain
        | VideoCodecProfile::HevcScalableMain
        | VideoCodecProfile::Hevc3dMain
        | VideoCodecProfile::HevcScreenExtended
        | VideoCodecProfile::HevcScalableRext
        | VideoCodecProfile::HevcHighThroughputScreenExtended => VideoCodec::HEVC,
        VideoCodecProfile::Vp8Any => VideoCodec::VP8,
        VideoCodecProfile::Vp9Profile0
        | VideoCodecProfile::Vp9Profile1
        | VideoCodecProfile::Vp9Profile2
        | VideoCodecProfile::Vp9Profile3 => VideoCodec::VP9,
        VideoCodecProfile::DolbyVisionProfile0
        | VideoCodecProfile::DolbyVisionProfile5
        | VideoCodecProfile::DolbyVisionProfile7
        | VideoCodecProfile::DolbyVisionProfile8
        | VideoCodecProfile::DolbyVisionProfile9
        | VideoCodecProfile::DolbyVisionProfile10
        | VideoCodecProfile::DolbyVisionProfile20 => VideoCodec::DolbyVision,
        VideoCodecProfile::TheoraAny => VideoCodec::Theora,
        VideoCodecProfile::Av1ProfileMain
        | VideoCodecProfile::Av1ProfileHigh
        | VideoCodecProfile::Av1ProfilePro => VideoCodec::AV1,
        VideoCodecProfile::Av2Main42010Ip0
        | VideoCodecProfile::Av2Main42010Ip1
        | VideoCodecProfile::Av2Main42010Ip2
        | VideoCodecProfile::Av2Main42210Ip1
        | VideoCodecProfile::Av2Main44410Ip1
        | VideoCodecProfile::Av2Main444c12Ip2
        | VideoCodecProfile::Av2Configurable => VideoCodec::AV2,
    }
}

/// `operator<<` for a codec: prints its name.
impl fmt::Display for VideoCodec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(get_codec_name(*self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codec_names() {
        assert_eq!(get_codec_name(VideoCodec::H264), "h264");
        assert_eq!(get_codec_name(VideoCodec::MPEG2), "mpeg2video");
        assert_eq!(get_codec_name_for_uma(VideoCodec::MPEG2), "MPEG2Video");
        assert_eq!(get_codec_name_for_uma(VideoCodec::AV2), "AV2");
        assert_eq!(VideoCodec::VP9.to_string(), "vp9");
    }

    #[test]
    fn profile_to_codec() {
        assert_eq!(
            video_codec_profile_to_video_codec(VideoCodecProfile::H264High),
            VideoCodec::H264
        );
        assert_eq!(
            video_codec_profile_to_video_codec(VideoCodecProfile::Unknown),
            VideoCodec::Unknown
        );
        assert_eq!(
            video_codec_profile_to_video_codec(VideoCodecProfile::DolbyVisionProfile20),
            VideoCodec::DolbyVision
        );
    }

    #[test]
    fn mime_suffix() {
        assert_eq!(
            build_h264_mime_suffix(VideoCodecProfile::H264Baseline, 0x1e),
            ".42001e"
        );
        assert_eq!(
            build_h264_mime_suffix(VideoCodecProfile::H264High, 40),
            ".640028"
        );
        assert_eq!(build_h264_mime_suffix(VideoCodecProfile::Vp8Any, 1), "");
    }

    #[test]
    fn profile_names() {
        assert_eq!(get_profile_name(VideoCodecProfile::Unknown), "unknown");
        assert_eq!(get_profile_name(VideoCodecProfile::H264High), "h264 high");
        assert_eq!(
            get_profile_name(VideoCodecProfile::Av2Configurable),
            "av2 configurable"
        );
    }
}
