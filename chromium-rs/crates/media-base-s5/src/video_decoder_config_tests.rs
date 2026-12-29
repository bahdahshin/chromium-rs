// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_decoder_config_unittest.cc`.

use super::*;
use media_base_s2::video_spatial_format::{VideoProjectionType, VideoStereoMode};

fn coded_size() -> Size {
    Size::new(320, 240)
}

fn visible_rect() -> Rect {
    Rect::from_xywh(0, 0, 320, 240)
}

fn natural_size() -> Size {
    Size::new(320, 240)
}

fn make_config(alpha_mode: AlphaMode) -> VideoDecoderConfig {
    VideoDecoderConfig::new(
        VideoCodec::VP8,
        VideoCodecProfile::Unknown,
        alpha_mode,
        VideoColorSpace::default(),
        NO_TRANSFORMATION,
        coded_size(),
        visible_rect(),
        natural_size(),
        &[],
        EncryptionScheme::Unencrypted,
    )
}

#[test]
fn alpha_mode_set_correctly() {
    let mut config = make_config(AlphaMode::IsOpaque);
    assert!(config.is_valid_config());
    assert_eq!(config.alpha_mode(), AlphaMode::IsOpaque);

    config.initialize(
        VideoCodec::VP8,
        VideoCodecProfile::Unknown,
        AlphaMode::HasAlpha,
        VideoColorSpace::default(),
        NO_TRANSFORMATION,
        coded_size(),
        visible_rect(),
        natural_size(),
        &[],
        EncryptionScheme::Unencrypted,
    );
    assert_eq!(config.alpha_mode(), AlphaMode::HasAlpha);
}

#[test]
fn set_profile() {
    let mut config = VideoDecoderConfig::new(
        VideoCodec::VP9,
        VideoCodecProfile::Vp9Profile0,
        AlphaMode::IsOpaque,
        VideoColorSpace::default(),
        NO_TRANSFORMATION,
        coded_size(),
        visible_rect(),
        natural_size(),
        &[],
        EncryptionScheme::Unencrypted,
    );
    config.set_profile(VideoCodecProfile::Vp9Profile2);
    assert_eq!(config.profile(), VideoCodecProfile::Vp9Profile2);
}

#[test]
fn matches_with_projection() {
    let mut config = make_config(AlphaMode::IsOpaque);
    assert_eq!(
        config.spatial_format().projection_type,
        VideoProjectionType::None
    );
    assert_eq!(config.spatial_format().stereo_mode, VideoStereoMode::Mono);

    let mut config2 = config.clone();
    assert!(config.matches(&config2));

    config.set_spatial_format(VideoSpatialFormat {
        projection_type: VideoProjectionType::Equirect360,
        stereo_mode: VideoStereoMode::SideBySideLeftFirst,
    });
    assert!(!config.matches(&config2));

    config2.set_spatial_format(VideoSpatialFormat {
        projection_type: VideoProjectionType::Equirect360,
        stereo_mode: VideoStereoMode::SideBySideLeftFirst,
    });
    assert!(config.matches(&config2));
}

#[test]
fn default_is_not_valid() {
    let config = VideoDecoderConfig::default();
    assert!(!config.is_valid_config());
    assert_eq!(config.codec(), VideoCodec::Unknown);
    assert_eq!(config.level(), NO_VIDEO_CODEC_LEVEL);
    assert!(!config.is_encrypted());
}

#[test]
fn visible_rect_outside_coded_size_is_not_valid() {
    let mut config = make_config(AlphaMode::IsOpaque);
    config.set_visible_rect(Rect::from_xywh(0, 0, 321, 240));
    assert!(!config.is_valid_config());
}

#[test]
fn set_is_encrypted_round_trip() {
    let mut config = make_config(AlphaMode::IsOpaque);
    config.set_is_encrypted(true);
    assert_eq!(config.encryption_scheme(), EncryptionScheme::Cenc);
    assert!(config.is_encrypted());
    config.set_is_encrypted(false);
    assert_eq!(config.encryption_scheme(), EncryptionScheme::Unencrypted);
}
