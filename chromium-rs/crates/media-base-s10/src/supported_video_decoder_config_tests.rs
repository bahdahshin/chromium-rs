// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use media_base_s3::video_codecs::{VideoCodec, VideoCodecProfile};
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use ui_gfx_s1::geometry::size::Size;

use super::{is_video_decoder_config_supported, SupportedVideoDecoderConfig};
use crate::test_helpers::normal_codec_profile;

/// The C++ fixture: a config that matches `supported_config`, and the
/// supported config.
struct Fixture {
    supported_config: SupportedVideoDecoderConfig,
    decoder_config: VideoDecoderConfig,
}

fn fixture() -> Fixture {
    let supported_config = SupportedVideoDecoderConfig {
        profile_min: VideoCodecProfile::H264Baseline,
        profile_max: VideoCodecProfile::H264MultiviewHigh,
        coded_size_min: Size::new(10, 20),
        coded_size_max: Size::new(10000, 20000),
        allow_encrypted: true,
        require_encrypted: false,
    };
    Fixture {
        supported_config,
        decoder_config: normal_codec_profile(VideoCodec::H264, VideoCodecProfile::H264Extended),
    }
}

#[test]
fn construction_with_args() {
    let f = fixture();
    let config2 = SupportedVideoDecoderConfig::new(
        f.supported_config.profile_min,
        f.supported_config.profile_max,
        f.supported_config.coded_size_min,
        f.supported_config.coded_size_max,
        f.supported_config.allow_encrypted,
        f.supported_config.require_encrypted,
    );
    assert_eq!(f.supported_config, config2);
}

#[test]
fn matching_config_matches() {
    let mut f = fixture();
    assert!(f.supported_config.matches(&f.decoder_config));

    // Since `supported_config` allows encrypted, this should also succeed.
    f.decoder_config.set_is_encrypted(true);
    assert!(f.supported_config.matches(&f.decoder_config));
}

#[test]
fn lower_profile_mismatches() {
    let mut f = fixture();
    // Raise `profile_min` above the decoder config.
    f.supported_config.profile_min = VideoCodecProfile::H264High;
    assert!(!f.supported_config.matches(&f.decoder_config));
}

#[test]
fn higher_profile_mismatches() {
    let mut f = fixture();
    // Lower `profile_max` below the decoder config.
    f.supported_config.profile_max = VideoCodecProfile::H264Main;
    assert!(!f.supported_config.matches(&f.decoder_config));
}

#[test]
fn smaller_min_width_mismatches() {
    let mut f = fixture();
    f.supported_config.coded_size_min = Size::new(f.decoder_config.coded_size().width() + 1, 0);
    assert!(!f.supported_config.matches(&f.decoder_config));
}

#[test]
fn smaller_min_height_mismatches() {
    let mut f = fixture();
    f.supported_config.coded_size_min = Size::new(0, f.decoder_config.coded_size().height() + 1);
    assert!(!f.supported_config.matches(&f.decoder_config));
}

#[test]
fn larger_max_width_mismatches() {
    let mut f = fixture();
    f.supported_config.coded_size_max = Size::new(f.decoder_config.coded_size().width() - 1, 10000);
    assert!(!f.supported_config.matches(&f.decoder_config));
}

#[test]
fn larger_max_height_mismatches() {
    let mut f = fixture();
    f.supported_config.coded_size_max =
        Size::new(10000, f.decoder_config.coded_size().height() - 1);
    assert!(!f.supported_config.matches(&f.decoder_config));
}

#[test]
fn required_encryption_mismatches() {
    let mut f = fixture();
    f.supported_config.require_encrypted = true;
    assert!(!f.supported_config.matches(&f.decoder_config));

    // The encrypted version should succeed.
    f.decoder_config.set_is_encrypted(true);
    assert!(f.supported_config.matches(&f.decoder_config));
}

#[test]
fn allowed_encryption_mismatches() {
    let mut f = fixture();
    f.supported_config.allow_encrypted = false;
    f.decoder_config.set_is_encrypted(true);
    assert!(!f.supported_config.matches(&f.decoder_config));
}

#[test]
fn default_is_invalid_and_allows_encryption() {
    let config = SupportedVideoDecoderConfig::default();
    assert!(config.allow_encrypted);
    assert!(!config.require_encrypted);
    assert!(!config.is_valid());
}

#[test]
fn is_valid_checks_the_ranges() {
    let f = fixture();
    assert!(f.supported_config.is_valid());

    let mut config = f.supported_config;
    config.coded_size_max = Size::new(5, 5);
    assert!(!config.is_valid());

    let mut config = f.supported_config;
    config.profile_max = VideoCodecProfile::Unknown;
    assert!(!config.is_valid());

    let mut config = f.supported_config;
    config.require_encrypted = true;
    config.allow_encrypted = false;
    assert!(!config.is_valid());
}

#[test]
fn is_video_decoder_config_supported_checks_all() {
    let f = fixture();
    let configs = vec![SupportedVideoDecoderConfig {
        profile_min: VideoCodecProfile::H264High,
        profile_max: VideoCodecProfile::H264High,
        ..f.supported_config
    }];
    assert!(!is_video_decoder_config_supported(
        &configs,
        &f.decoder_config
    ));

    let mut configs = configs;
    configs.push(f.supported_config);
    assert!(is_video_decoder_config_supported(
        &configs,
        &f.decoder_config
    ));
}
