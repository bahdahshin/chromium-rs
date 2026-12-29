// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `audio_decoder_config.rs`, from
//! `media/base/audio_decoder_config_unittest.cc`.

use super::*;
use media_base_s1::channel_layout::ChannelLayout;
use media_base_s1::sample_format::SampleFormat;

#[test]
fn initialize_with_channel_layout_config_discrete() {
    let mut config = AudioDecoderConfig::default();
    let layout_config = ChannelLayoutConfig::new(ChannelLayout::Discrete, 2);
    config.initialize(
        AudioCodec::Opus,
        SampleFormat::F32,
        layout_config,
        48000,
        &[],
        EncryptionScheme::Unencrypted,
        TimeDelta::default(),
        0,
    );
    assert!(config.is_valid_config());
    assert_eq!(config.channel_layout(), ChannelLayout::Discrete);
    assert_eq!(config.channels(), 2);
    assert_eq!(config.bytes_per_frame(), 8);
}

#[test]
fn initialize_with_channel_layout_config_stereo() {
    let mut config = AudioDecoderConfig::default();
    let layout_config = ChannelLayoutConfig::new(ChannelLayout::Stereo, 2);
    config.initialize(
        AudioCodec::Opus,
        SampleFormat::F32,
        layout_config,
        48000,
        &[],
        EncryptionScheme::Unencrypted,
        TimeDelta::default(),
        0,
    );
    assert!(config.is_valid_config());
    assert_eq!(config.channel_layout(), ChannelLayout::Stereo);
    assert_eq!(config.channels(), 2);
    assert_eq!(config.bytes_per_frame(), 8);
}

#[test]
fn initialize_with_channel_layout_config_bitstream() {
    let mut config = AudioDecoderConfig::default();
    let layout_config = ChannelLayoutConfig::new(ChannelLayout::Bitstream, 0);
    config.initialize(
        AudioCodec::Opus,
        SampleFormat::F32,
        layout_config,
        48000,
        &[],
        EncryptionScheme::Unencrypted,
        TimeDelta::default(),
        0,
    );
    assert!(config.is_valid_config());
    assert_eq!(config.channel_layout(), ChannelLayout::Bitstream);
    // This information is in the bitstream, so we expect zero here.
    assert_eq!(config.channels(), 0);
    assert_eq!(config.bytes_per_frame(), 0);
}

#[test]
fn is_valid_config_invalid_sample_format() {
    let mut config = AudioDecoderConfig::default();
    let layout_config = ChannelLayoutConfig::new(ChannelLayout::Stereo, 2);
    config.initialize(
        AudioCodec::Opus,
        SampleFormat::Unknown,
        layout_config,
        48000,
        &[],
        EncryptionScheme::Unencrypted,
        TimeDelta::default(),
        0,
    );
    assert!(!config.is_valid_config());
}
