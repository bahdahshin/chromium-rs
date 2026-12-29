// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `media/base/test_helpers.cc` that these tests use: a mono
//! float `AudioBuffer` whose samples count up, and a normal video config.

use chromium_base::time::TimeDelta;
use media_base_s1::channel_layout::ChannelLayout;
use media_base_s1::sample_format::SampleFormat;
use media_base_s2::encryption_scheme::EncryptionScheme;
use media_base_s2::video_transformation::{VideoRotation, VideoTransformation};
use media_base_s3::audio_buffer::{AudioBuffer, AudioBufferSpec};
use media_base_s3::video_codecs::{VideoCodec, VideoCodecProfile};
use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s5::video_decoder_config::{AlphaMode, VideoDecoderConfig};
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

/// `MakeAudioBuffer<float>` for a planar float buffer with one channel: sample
/// `i` is `(start + i * increment) / 65535`, computed in `f32` as the C++ does.
pub fn make_mono_float_audio_buffer(
    sample_rate: i32,
    start: f32,
    increment: f32,
    frames: i32,
    timestamp: TimeDelta,
) -> AudioBuffer {
    let spec = AudioBufferSpec {
        sample_format: SampleFormat::PlanarF32,
        channel_layout: ChannelLayout::Mono,
        channel_count: 1,
        sample_rate,
        frame_count: frames,
    };
    let mut buffer = AudioBuffer::create_buffer(spec, None);
    buffer.set_timestamp(timestamp);
    let samples: Vec<f32> = (0..frames)
        .map(|i| {
            let v = start;
            (v + i as f32 * increment) / f32::from(u16::MAX)
        })
        .collect();
    buffer.update_planar_channel_cast::<f32>(0, &samples);
    buffer
}

/// `TestVideoConfig::NormalCodecProfile`: a 320x240 unencrypted JPEG-range
/// config with no rotation.
pub fn normal_codec_profile(codec: VideoCodec, profile: VideoCodecProfile) -> VideoDecoderConfig {
    let coded_size = Size::new(320, 240);
    VideoDecoderConfig::new(
        codec,
        profile,
        AlphaMode::IsOpaque,
        VideoColorSpace::jpeg(),
        VideoTransformation {
            rotation: VideoRotation::Rotate0,
            ..Default::default()
        },
        coded_size,
        Rect::new(coded_size.width(), coded_size.height()),
        coded_size,
        &[],
        EncryptionScheme::Unencrypted,
    )
}
