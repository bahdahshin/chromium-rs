// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `demuxer_memory_limit_cast.rs`, ported from
//! `demuxer_memory_limit_cast_unittest.cc`.

use super::*;
use media_base_s1::channel_layout::{ChannelLayout, ChannelLayoutConfig};
use media_base_s1::sample_format::SampleFormat;
use media_base_s2::encryption_scheme::EncryptionScheme;
use media_base_s2::video_transformation::NO_TRANSFORMATION;
use media_base_s3::video_codecs::VideoCodecProfile;
use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s5::video_decoder_config::AlphaMode;
use media_base_s6::media_util::empty_extra_data;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

fn coded_size() -> Size {
    Size::new(320, 240)
}

fn visible_rect() -> Rect {
    Rect::new(320, 240)
}

fn natural_size() -> Size {
    Size::new(320, 240)
}

fn audio_config(codec: AudioCodec, layout: ChannelLayoutConfig) -> AudioDecoderConfig {
    AudioDecoderConfig::new(
        codec,
        SampleFormat::S16,
        layout,
        5000,
        &empty_extra_data(),
        EncryptionScheme::Unencrypted,
    )
}

fn stereo() -> ChannelLayoutConfig {
    ChannelLayoutConfig::stereo()
}

fn five_zero() -> ChannelLayoutConfig {
    ChannelLayoutConfig::from_layout(ChannelLayout::FiveZero)
}

fn five_one() -> ChannelLayoutConfig {
    ChannelLayoutConfig::from_layout(ChannelLayout::FiveOne)
}

#[test]
fn get_demuxer_stream_audio_memory_limit_cases() {
    assert_eq!(
        get_demuxer_stream_audio_memory_limit(None),
        internal::DEMUXER_STREAM_AUDIO_MEMORY_LIMIT_LOW
    );

    let opus = audio_config(AudioCodec::Opus, stereo());
    assert_eq!(
        get_demuxer_stream_audio_memory_limit(Some(&opus)),
        internal::DEMUXER_STREAM_AUDIO_MEMORY_LIMIT_LOW
    );

    let ac3 = audio_config(AudioCodec::Ac3, stereo());
    assert_eq!(
        get_demuxer_stream_audio_memory_limit(Some(&ac3)),
        internal::DEMUXER_STREAM_AUDIO_MEMORY_LIMIT_MEDIUM
    );

    let aac_5_0 = audio_config(AudioCodec::Aac, five_zero());
    assert_eq!(
        get_demuxer_stream_audio_memory_limit(Some(&aac_5_0)),
        internal::DEMUXER_STREAM_AUDIO_MEMORY_LIMIT_MEDIUM
    );

    let aac_stereo = audio_config(AudioCodec::Aac, stereo());
    assert_eq!(
        get_demuxer_stream_audio_memory_limit(Some(&aac_stereo)),
        internal::DEMUXER_STREAM_AUDIO_MEMORY_LIMIT_LOW
    );

    let dts_stereo = audio_config(AudioCodec::Dts, stereo());
    assert_eq!(
        get_demuxer_stream_audio_memory_limit(Some(&dts_stereo)),
        internal::DEMUXER_STREAM_AUDIO_MEMORY_LIMIT_MEDIUM
    );

    let dts_5_1 = audio_config(AudioCodec::Dts, five_one());
    assert_eq!(
        get_demuxer_stream_audio_memory_limit(Some(&dts_5_1)),
        internal::DEMUXER_STREAM_AUDIO_MEMORY_LIMIT_MEDIUM
    );

    let dtsxp2_stereo = audio_config(AudioCodec::DtsXp2, stereo());
    assert_eq!(
        get_demuxer_stream_audio_memory_limit(Some(&dtsxp2_stereo)),
        internal::DEMUXER_STREAM_AUDIO_MEMORY_LIMIT_MEDIUM
    );

    let dtsxp2_5_1 = audio_config(AudioCodec::DtsXp2, five_one());
    assert_eq!(
        get_demuxer_stream_audio_memory_limit(Some(&dtsxp2_5_1)),
        internal::DEMUXER_STREAM_AUDIO_MEMORY_LIMIT_MEDIUM
    );
}

#[test]
fn get_demuxer_stream_video_memory_limit_cases() {
    assert_eq!(
        get_demuxer_stream_video_memory_limit(DemuxerType::FFmpegDemuxer, None),
        internal::DEMUXER_STREAM_VIDEO_MEMORY_LIMIT_DEFAULT
    );
    assert_eq!(
        get_demuxer_stream_video_memory_limit(DemuxerType::ChunkDemuxer, None),
        internal::DEMUXER_STREAM_VIDEO_MEMORY_LIMIT_LOW
    );

    let mut video_config = VideoDecoderConfig::new(
        VideoCodec::VP8,
        VideoCodecProfile::Unknown,
        AlphaMode::IsOpaque,
        VideoColorSpace::default(),
        NO_TRANSFORMATION,
        coded_size(),
        visible_rect(),
        natural_size(),
        &empty_extra_data(),
        EncryptionScheme::Unencrypted,
    );
    assert_eq!(
        get_demuxer_stream_video_memory_limit(DemuxerType::FFmpegDemuxer, Some(&video_config)),
        internal::DEMUXER_STREAM_VIDEO_MEMORY_LIMIT_DEFAULT
    );
    assert_eq!(
        get_demuxer_stream_video_memory_limit(DemuxerType::ChunkDemuxer, Some(&video_config)),
        internal::DEMUXER_STREAM_VIDEO_MEMORY_LIMIT_LOW
    );

    video_config.initialize(
        VideoCodec::VP9,
        VideoCodecProfile::Unknown,
        AlphaMode::IsOpaque,
        VideoColorSpace::default(),
        NO_TRANSFORMATION,
        coded_size(),
        visible_rect(),
        natural_size(),
        &empty_extra_data(),
        EncryptionScheme::Unencrypted,
    );
    assert_eq!(
        get_demuxer_stream_video_memory_limit(DemuxerType::FFmpegDemuxer, Some(&video_config)),
        internal::DEMUXER_STREAM_VIDEO_MEMORY_LIMIT_DEFAULT
    );
    assert_eq!(
        get_demuxer_stream_video_memory_limit(DemuxerType::ChunkDemuxer, Some(&video_config)),
        internal::DEMUXER_STREAM_VIDEO_MEMORY_LIMIT_MEDIUM
    );
}

#[test]
fn get_demuxer_memory_limit_cases() {
    assert_eq!(
        get_demuxer_memory_limit(DemuxerType::FFmpegDemuxer),
        internal::DEMUXER_STREAM_AUDIO_MEMORY_LIMIT_LOW
            + internal::DEMUXER_STREAM_VIDEO_MEMORY_LIMIT_DEFAULT
    );
    assert_eq!(
        get_demuxer_memory_limit(DemuxerType::ChunkDemuxer),
        internal::DEMUXER_STREAM_AUDIO_MEMORY_LIMIT_LOW
            + internal::DEMUXER_STREAM_VIDEO_MEMORY_LIMIT_LOW
    );
}
