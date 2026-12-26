// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/media_types.h` and `media_types.cc`.
//!
//! [`AudioType`] and [`VideoType`] describe the type of a stream, for support
//! checks.

use std::cmp::Ordering;

use media_base_s2::audio_codecs::{AudioCodec, AudioCodecProfile};
use media_base_s3::video_codecs::{
    VideoCodec, VideoCodecLevel, VideoCodecProfile, NO_VIDEO_CODEC_LEVEL,
};
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s4::video_types::VideoChromaSampling;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use ui_gfx_s5::hdr_metadata::HdrMetadataType;

/// The type of an audio stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioType {
    pub codec: AudioCodec,
    pub profile: AudioCodecProfile,
    pub spatial_rendering: bool,
}

impl Default for AudioType {
    fn default() -> Self {
        Self {
            codec: AudioCodec::Unknown,
            profile: AudioCodecProfile::Unknown,
            spatial_rendering: false,
        }
    }
}

impl AudioType {
    /// Returns the type of the stream that `config` describes.
    pub fn from_decoder_config(config: &AudioDecoderConfig) -> AudioType {
        AudioType {
            codec: config.codec(),
            profile: config.profile(),
            spatial_rendering: false,
        }
    }
}

impl PartialOrd for AudioType {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for AudioType {
    /// Orders by codec, profile and spatial rendering, as the C++ `operator<`
    /// does. The other fields are the same for all the values that it sorts.
    fn cmp(&self, other: &Self) -> Ordering {
        (self.codec, self.profile, self.spatial_rendering).cmp(&(
            other.codec,
            other.profile,
            other.spatial_rendering,
        ))
    }
}

/// The type of a video stream.
#[derive(Clone, Copy, Debug)]
pub struct VideoType {
    pub codec: VideoCodec,
    pub profile: VideoCodecProfile,
    pub level: VideoCodecLevel,
    pub color_space: VideoColorSpace,
    pub hdr_metadata_type: HdrMetadataType,
    pub subsampling: Option<VideoChromaSampling>,
    pub bit_depth: Option<u8>,
}

impl Default for VideoType {
    fn default() -> Self {
        Self {
            codec: VideoCodec::Unknown,
            profile: VideoCodecProfile::Unknown,
            level: NO_VIDEO_CODEC_LEVEL,
            color_space: VideoColorSpace::default(),
            hdr_metadata_type: HdrMetadataType::None,
            subsampling: None,
            bit_depth: None,
        }
    }
}

impl VideoType {
    /// Returns the type of the stream that `config` describes.
    ///
    /// The level is not part of `config`. It is not always known from the
    /// container metadata, and it is not used to decide support. This function
    /// guesses the lowest level for the codec, as the C++ does.
    pub fn from_decoder_config(config: &VideoDecoderConfig) -> VideoType {
        // Zero is not a valid level for the codecs below. It means "unknown" or
        // "no level", for example for VP8.
        let level: VideoCodecLevel = match config.codec() {
            // These have no notion of level.
            VideoCodec::Unknown
            | VideoCodec::Theora
            | VideoCodec::VP8
            // These use non-numeric levels, are not part of the MIME code, and
            // are ancient with very limited support.
            | VideoCodec::VC1
            | VideoCodec::MPEG2
            | VideoCodec::MPEG4 => 0,
            // IANA infers level 3.1 (93) when the level is not known.
            VideoCodec::HEVC => 93,
            // 10 is the level_idc for level 1.0.
            VideoCodec::H264 | VideoCodec::VP9 => 10,
            // Dolby does not use decimals, so 1 is just 1.
            VideoCodec::DolbyVision => 1,
            // AV1 starts at 2.0.
            VideoCodec::AV1 | VideoCodec::AV2 => 20,
        };
        VideoType {
            codec: config.codec(),
            profile: config.profile(),
            level,
            color_space: config.color_space_info(),
            hdr_metadata_type: HdrMetadataType::None,
            subsampling: None,
            bit_depth: None,
        }
    }
}

impl PartialEq for VideoType {
    /// Compares the codec, profile, level and color space only, as the C++
    /// `operator==` does. The HDR metadata type, subsampling and bit depth are
    /// not compared.
    fn eq(&self, other: &Self) -> bool {
        self.codec == other.codec
            && self.profile == other.profile
            && self.level == other.level
            && self.color_space == other.color_space
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use media_base_s2::encryption_scheme::EncryptionScheme;
    use media_base_s2::video_transformation::VideoTransformation;
    use media_base_s5::video_decoder_config::AlphaMode;
    use ui_gfx_s1::geometry::size::Size;
    use ui_gfx_s2::geometry::rect::Rect;

    fn video_config(codec: VideoCodec, profile: VideoCodecProfile) -> VideoDecoderConfig {
        let mut config = VideoDecoderConfig::default();
        config.initialize(
            codec,
            profile,
            AlphaMode::IsOpaque,
            VideoColorSpace::default(),
            VideoTransformation::default(),
            Size::new(16, 16),
            Rect::from_xywh(0, 0, 16, 16),
            Size::new(16, 16),
            &[],
            EncryptionScheme::Unencrypted,
        );
        config
    }

    #[test]
    fn default_audio_type_is_unknown() {
        let audio = AudioType::default();
        assert_eq!(audio.codec, AudioCodec::Unknown);
        assert_eq!(audio.profile, AudioCodecProfile::Unknown);
        assert!(!audio.spatial_rendering);
    }

    #[test]
    fn audio_type_ordering_uses_codec_profile_and_spatial() {
        let a = AudioType {
            codec: AudioCodec::Aac,
            profile: AudioCodecProfile::Unknown,
            spatial_rendering: false,
        };
        let b = AudioType {
            spatial_rendering: true,
            ..a
        };
        assert!(a < b);
        assert!(a != b);
        assert_eq!(a.cmp(&a), Ordering::Equal);
    }

    #[test]
    fn video_type_equality_ignores_hdr_subsampling_and_bit_depth() {
        let a = VideoType {
            codec: VideoCodec::VP9,
            level: 10,
            ..VideoType::default()
        };
        let b = VideoType {
            hdr_metadata_type: HdrMetadataType::SmpteSt2086,
            subsampling: Some(VideoChromaSampling::K420),
            bit_depth: Some(10),
            ..a
        };
        assert!(a == b);
        assert!(!(a != b));
        let c = VideoType { level: 20, ..a };
        assert!(a != c);
    }

    #[test]
    fn video_type_levels_by_codec() {
        let levels = [
            (VideoCodec::Unknown, 0),
            (VideoCodec::VP8, 0),
            (VideoCodec::MPEG4, 0),
            (VideoCodec::HEVC, 93),
            (VideoCodec::H264, 10),
            (VideoCodec::VP9, 10),
            (VideoCodec::DolbyVision, 1),
            (VideoCodec::AV1, 20),
            (VideoCodec::AV2, 20),
        ];
        for (codec, level) in levels {
            let config = video_config(codec, VideoCodecProfile::Unknown);
            let video = VideoType::from_decoder_config(&config);
            assert_eq!(video.codec, codec);
            assert_eq!(video.level, level, "codec {codec:?}");
            assert_eq!(video.hdr_metadata_type, HdrMetadataType::None);
            assert_eq!(video.subsampling, None);
            assert_eq!(video.bit_depth, None);
        }
    }

    #[test]
    fn video_type_keeps_profile() {
        let config = video_config(VideoCodec::H264, VideoCodecProfile::H264High);
        let video = VideoType::from_decoder_config(&config);
        assert_eq!(video.profile, VideoCodecProfile::H264High);
    }
}
