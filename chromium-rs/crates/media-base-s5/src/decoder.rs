// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/decoder.h` and `decoder.cc`.
//!
//! The enums are the decoder types that are reported to metrics. The numeric
//! values are kept, because they are persisted to logs.

use chromium_base::feature::FeatureList;
use media_base_s2::media_switches::{BUILD_USE_VAAPI, PREFER_V4_L2_VIDEO_ACCELERATION};
use std::fmt;

/// `BUILDFLAG(USE_V4L2_CODEC)`. It is off in a Linux desktop build, and it is
/// on in the ChromeOS builds, which this crate does not model.
pub const BUILD_USE_V4L2_CODEC: bool = false;

/// The C++ `AudioDecoderType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum AudioDecoderType {
    /// Decoder name string is not recognized or n/a.
    #[default]
    Unknown = 0,
    /// FFmpegAudioDecoder.
    FFmpeg = 1,
    /// MojoAudioDecoder.
    Mojo = 2,
    /// DecryptingAudioDecoder.
    Decrypting = 3,
    /// MediaCodecAudioDecoder (Android).
    MediaCodec = 4,
    /// AudioDecoderBroker.
    Broker = 5,
    /// Never send this to UKM, for tests only.
    Testing = 6,
    /// AudioToolbox (macOS).
    AudioToolbox = 7,
    /// MediaFoundationAudioDecoder.
    MediaFoundation = 8,
    /// Passthrough DTS audio.
    PassthroughDTS = 9,
    /// Rust-backed SymphoniaAudioDecoder.
    Symphonia = 10,
    /// OpusAudioDecoder.
    Opus = 11,
    /// IAMFDecoder.
    Iamf = 12,
}

/// The C++ `VideoDecoderType`. The values 1, 10 and 15 are retired in C++ and
/// are not used here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum VideoDecoderType {
    /// Decoder name string is not recognized or n/a.
    #[default]
    Unknown = 0,
    /// FFmpegVideoDecoder.
    FFmpeg = 2,
    /// VpxVideoDecoder.
    Vpx = 3,
    /// AomVideoDecoder.
    Aom = 4,
    /// MojoVideoDecoder.
    Mojo = 5,
    /// DecryptingVideoDecoder.
    Decrypting = 6,
    /// Dav1dVideoDecoder.
    Dav1d = 7,
    /// FuchsiaVideoDecoder.
    Fuchsia = 8,
    /// MediaCodecVideoDecoder (Android).
    MediaCodec = 9,
    /// D3D11VideoDecoder.
    D3D11 = 11,
    /// VaapiVideoDecoder.
    Vaapi = 12,
    /// VideoDecoderBroker (WebCodecs).
    Broker = 13,
    /// VDAVideoDecoder.
    Vda = 14,
    /// V4L2VideoDecoder.
    V4L2 = 16,
    /// Never send this to UKM, for tests only.
    Testing = 17,
    /// OOPVideoDecoder (Linux and ChromeOS).
    OutOfProcess = 18,
    /// VideoToolboxVideoDecoder (Mac).
    VideoToolbox = 19,
    /// Dav2dVideoDecoder.
    Dav2d = 20,
    /// D3D12VideoDecoder.
    D3D12 = 21,
}

impl AudioDecoderType {
    /// The largest value. The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Iamf;

    /// `GetDecoderName(AudioDecoderType)`.
    pub fn get_decoder_name(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown Audio Decoder",
            Self::FFmpeg => "FFmpegAudioDecoder",
            Self::Mojo => "MojoAudioDecoder",
            Self::Decrypting => "DecryptingAudioDecoder",
            Self::MediaCodec => "MediaCodecAudioDecoder",
            Self::Broker => "AudioDecoderBroker",
            Self::PassthroughDTS => "PassthroughDTSAudioDecoder",
            Self::Testing => "Testing or Mock Audio decoder",
            Self::AudioToolbox => "AudioToolboxAudioDecoder",
            Self::MediaFoundation => "MediaFoundationAudioDecoder",
            Self::Symphonia => "SymphoniaAudioDecoder",
            Self::Opus => "OpusAudioDecoder",
            Self::Iamf => "IamfAudioDecoder",
        }
    }
}

impl VideoDecoderType {
    /// The largest value. The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::D3D12;

    /// `GetDecoderName(VideoDecoderType)`.
    pub fn get_decoder_name(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown Video Decoder",
            Self::FFmpeg => "FFmpegVideoDecoder",
            Self::Vpx => "VpxVideoDecoder",
            Self::Aom => "AomVideoDecoder",
            Self::Mojo => "MojoVideoDecoder",
            Self::Decrypting => "DecryptingVideoDecoder",
            Self::Dav1d => "Dav1dVideoDecoder",
            Self::Dav2d => "Dav2dVideoDecoder",
            Self::Fuchsia => "FuchsiaVideoDecoder",
            Self::MediaCodec => "MediaCodecVideoDecoder",
            Self::D3D11 => "D3D11VideoDecoder",
            Self::Vaapi => "VaapiVideoDecoder",
            Self::Broker => "VideoDecoderBroker",
            Self::Vda => "VDAVideoDecoder",
            Self::V4L2 => "V4L2VideoDecoder",
            Self::Testing => "Testing or Mock Video decoder",
            Self::OutOfProcess => "OOPVideoDecoder",
            Self::VideoToolbox => "VideoToolboxVideoDecoder",
            Self::D3D12 => "D3D12VideoDecoder",
        }
    }
}

/// The name of a decoder type, for `PipelineInfo`, which is generic over the
/// two decoder type enums. The C++ overloads of `GetDecoderName` are this trait.
pub trait DecoderTypeName: Copy {
    /// `GetDecoderName`.
    fn decoder_name(self) -> &'static str;
}

impl DecoderTypeName for AudioDecoderType {
    fn decoder_name(self) -> &'static str {
        self.get_decoder_name()
    }
}

impl DecoderTypeName for VideoDecoderType {
    fn decoder_name(self) -> &'static str {
        self.get_decoder_name()
    }
}

/// The C++ `operator<<` for `AudioDecoderType`: writes the decoder name.
impl fmt::Display for AudioDecoderType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.get_decoder_name())
    }
}

/// The C++ `operator<<` for `VideoDecoderType`: writes the decoder name.
impl fmt::Display for VideoDecoderType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.get_decoder_name())
    }
}

/// `ActiveLinuxVideoDecoderType`. The C++ function exists only when VA-API or
/// V4L2 is in the build. Here it always exists: with neither flag it returns
/// [`VideoDecoderType::Unknown`].
///
/// The feature list is passed in, instead of read from a global.
pub fn active_linux_video_decoder_type(features: &FeatureList) -> VideoDecoderType {
    match (BUILD_USE_VAAPI, BUILD_USE_V4L2_CODEC) {
        (true, true) => {
            if features.is_enabled(&PREFER_V4_L2_VIDEO_ACCELERATION) {
                VideoDecoderType::V4L2
            } else {
                VideoDecoderType::Vaapi
            }
        }
        (true, false) => VideoDecoderType::Vaapi,
        (false, true) => VideoDecoderType::V4L2,
        (false, false) => VideoDecoderType::Unknown,
    }
}

/// The C++ `Decoder` base class. The virtual functions have the C++ defaults.
pub trait Decoder {
    /// Returns true if the implementation is expected to be implemented by the
    /// platform. The value should be available immediately after construction
    /// and should not change within the lifetime of a decoder instance.
    fn is_platform_decoder(&self) -> bool {
        false
    }

    /// Returns true if the implementation supports decoding configs with
    /// encryption.
    fn supports_decryption(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoder_names() {
        assert_eq!(
            VideoDecoderType::Vaapi.get_decoder_name(),
            "VaapiVideoDecoder"
        );
        assert_eq!(
            AudioDecoderType::Opus.get_decoder_name(),
            "OpusAudioDecoder"
        );
        assert_eq!(
            VideoDecoderType::Unknown.to_string(),
            "Unknown Video Decoder"
        );
        assert_eq!(
            AudioDecoderType::Unknown.to_string(),
            "Unknown Audio Decoder"
        );
    }

    #[test]
    fn default_decoder_is_unknown() {
        struct D;
        impl Decoder for D {}
        assert!(!D.is_platform_decoder());
        assert!(!D.supports_decryption());
        assert_eq!(AudioDecoderType::default(), AudioDecoderType::Unknown);
        assert_eq!(VideoDecoderType::default(), VideoDecoderType::Unknown);
    }

    #[test]
    fn active_linux_decoder_is_vaapi_in_linux_build() {
        let features = FeatureList::default();
        assert_eq!(
            active_linux_video_decoder_type(&features),
            VideoDecoderType::Vaapi
        );
    }
}
