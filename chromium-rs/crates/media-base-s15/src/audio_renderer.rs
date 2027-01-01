// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/audio_renderer.h`: the interface of the audio renderer
//! of the pipeline.
//!
//! The C++ constructor and destructor are not part of a Rust trait. A renderer
//! stops all operations and runs all pending callbacks when it is dropped.

use std::rc::Rc;

use chromium_base::time::TimeDelta;
use media_base_s10::cdm_context::CdmContext;
use media_base_s5::pipeline_status::PipelineStatusCallback;

use crate::time_source::TimeSource;

/// `AudioRenderer`: plays the audio of one demuxer stream.
///
/// The associated types are the demuxer stream and the client that the
/// renderer reports to, as `Renderer` in `media-base-s5` has them.
pub trait AudioRenderer {
    /// The demuxer stream that the renderer plays.
    type DemuxerStream: ?Sized;
    /// The client that the renderer reports to.
    type RendererClient: ?Sized;

    /// Initializes the renderer with `stream`, and runs `init_cb` when the
    /// initialization completes. If the initialization fails, only `init_cb`
    /// is called, and not `RendererClient::on_error`.
    ///
    /// `cdm_context` handles encrypted streams, and may be `None` when the
    /// stream is not encrypted.
    ///
    /// The renderer may be initialized again with another stream, by calling
    /// `initialize` after `flush` and before `start_playing`. Media track
    /// switching uses this.
    fn initialize(
        &mut self,
        stream: &mut Self::DemuxerStream,
        cdm_context: Option<&mut dyn CdmContext>,
        client: Rc<Self::RendererClient>,
        init_cb: PipelineStatusCallback,
    );

    /// Returns the time source of the audio rendering, or `None` when there is
    /// none.
    fn get_time_source(&mut self) -> Option<&mut dyn TimeSource>;

    /// Discards the audio data, and runs `callback` when that is complete.
    ///
    /// The client should expect the buffering state to be "have nothing" while
    /// the flush is in progress.
    fn flush(&mut self, callback: Box<dyn FnOnce()>);

    /// Starts playback, by reading from the stream and decoding and rendering
    /// the audio. Valid only after a successful `initialize` or `flush`.
    fn start_playing(&mut self);

    /// Sets the output volume.
    fn set_volume(&mut self, volume: f32);

    /// Sets a hint of the target latency. See the comment in `renderer.h`.
    /// `None` clears the hint, and restores the default of the platform.
    fn set_latency_hint(&mut self, latency_hint: Option<TimeDelta>);

    /// Sets whether the renderer keeps the pitch when it plays at a speed other
    /// than 1.0.
    fn set_preserves_pitch(&mut self, preserves_pitch: bool);

    /// Sets whether the renderer plays muted audio on the active sink, or
    /// switches to a null sink. Does nothing by default.
    fn set_render_muted_audio(&mut self, render_muted_audio: bool) {
        let _ = render_muted_audio;
    }

    /// Sets whether the audio stream was played with user activation and high
    /// media engagement.
    fn set_was_played_with_user_activation_and_high_media_engagement(
        &mut self,
        was_played_with_user_activation_and_high_media_engagement: bool,
    );
}
