// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/pipeline_metadata.h`: what the pipeline learns about a
//! media file before it plays it.

use chromium_base::time::Time;
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use ui_gfx_s1::geometry::size::Size;

/// `PipelineMetadata`. The C++ constructors, destructor and copy constructor
/// are the derived `Default` and `Clone`.
#[derive(Clone, Debug, Default)]
pub struct PipelineMetadata {
    pub has_audio: bool,
    pub has_video: bool,
    pub audio_decoder_config: AudioDecoderConfig,
    pub video_decoder_config: VideoDecoderConfig,
    /// Rotated according to the video rotation.
    pub natural_size: Size,
    pub timeline_offset: Time,
}
