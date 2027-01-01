// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/decoder_factory.{h,cc}`.
//!
//! The factory that creates the audio and video decoders. The default
//! implementations add no decoders. `DefaultDecoderFactory` of the C++ is in
//! `media/renderers`, not in this file. The `SequencedTaskRunner` argument of the
//! C++ methods is left out: no crate has that type, and the default bodies do
//! not use it.

use media_base_s4::overlay_info::RequestOverlayInfoCb;
use media_base_s6::audio_decoder::AudioDecoder;
use media_base_s6::media_log::MediaLog;
use media_base_s8::video_decoder::VideoDecoder;
use ui_gfx_s3::color_space::ColorSpace;

/// The GPU factories that video decoders use. The C++ class is not in the
/// source tree as a crate, so it has no methods here.
pub trait GpuVideoAcceleratorFactories {}

/// Creates decoders. See the module documentation.
pub trait DecoderFactory {
    /// Adds the audio decoders that this factory has to `audio_decoders`.
    fn create_audio_decoders(
        &self,
        media_log: &MediaLog,
        audio_decoders: &mut Vec<Box<dyn AudioDecoder>>,
    ) {
        let _ = (media_log, audio_decoders);
    }

    /// Adds the video decoders that this factory has to `video_decoders`.
    fn create_video_decoders(
        &self,
        gpu_factories: Option<&dyn GpuVideoAcceleratorFactories>,
        media_log: &MediaLog,
        request_overlay_info_cb: RequestOverlayInfoCb,
        target_color_space: &ColorSpace,
        video_decoders: &mut Vec<Box<dyn VideoDecoder>>,
    ) {
        let _ = (
            gpu_factories,
            media_log,
            request_overlay_info_cb,
            target_color_space,
            video_decoders,
        );
    }
}
