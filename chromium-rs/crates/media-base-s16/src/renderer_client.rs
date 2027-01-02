// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/renderer_client.h` and `.cc`.
//!
//! `RendererClient` is the interface that a renderer uses to report to the
//! pipeline. The C++ class has only pure virtual methods, except
//! `IsVideoStreamAvailable`, which is a trait method with a default body.

use media_base_s2::buffering_state::{BufferingState, BufferingStateChangeReason};
use media_base_s2::waiting::WaitingReason;
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s5::pipeline_status::{PipelineStatistics, PipelineStatus};
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use ui_gfx_s1::geometry::size::Size;

/// The callbacks of a renderer to its client.
pub trait RendererClient {
    /// Executed if any error was encountered after Renderer initialization.
    fn on_error(&mut self, status: PipelineStatus);

    /// Executed if there is a non-fatal fallback that should be reported.
    fn on_fallback(&mut self, status: PipelineStatus);

    /// Executed when rendering has reached the end of stream.
    fn on_ended(&mut self);

    /// Executed periodically with rendering statistics. Fields `*_decoded*`,
    /// `*_dropped` and `*memory_usage` should be the delta since the last
    /// `on_statistics_update` call.
    fn on_statistics_update(&mut self, stats: &PipelineStatistics);

    /// Executed when buffering state is changed. `reason` indicates the cause of
    /// the state change, when known.
    fn on_buffering_state_change(
        &mut self,
        state: BufferingState,
        reason: BufferingStateChangeReason,
    );

    /// Executed whenever the Renderer is waiting because of `reason`.
    fn on_waiting(&mut self, reason: WaitingReason);

    /// Executed whenever DemuxerStream status returns kConfigChange. Initial
    /// configs provided by OnMetadata.
    fn on_audio_config_change(&mut self, config: &AudioDecoderConfig);
    fn on_video_config_change(&mut self, config: &VideoDecoderConfig);

    /// Executed for the first video frame and whenever natural size changes.
    /// Only used if media stream contains a video track.
    fn on_video_natural_size_change(&mut self, size: Size);

    /// Executed for the first video frame and whenever opacity changes.
    /// Only used if media stream contains a video track.
    fn on_video_opacity_change(&mut self, opaque: bool);

    /// Returns true if video stream is available in the media resource.
    // Used by AudioRendererImpl (crbug.com/40638012). This can be removed when
    // that bug is resolved.
    fn is_video_stream_available(&self) -> bool {
        true
    }

    /// Called when the bucketed frames per second has changed. `fps` is `None`
    /// if the frame rate is unstable. The duration used for the frame rate is
    /// based on the wall clock time, not the media time.
    fn on_video_frame_rate_change(&mut self, fps: Option<i32>);
}
