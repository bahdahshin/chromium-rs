// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/renderer.h` and `renderer.cc`.
//!
//! `Renderer` is the interface of a media renderer. The C++ class has default
//! implementations for some virtual methods, and they are default methods here.
//!
//! The C++ class takes raw pointers to the media resource, the client, the CDM
//! context and the demuxer stream. Here they are references or `Rc`s, and the
//! types are associated types, because they come from other slices.

use crate::pipeline_status::PipelineStatusCallback;
use chromium_base::time::TimeDelta;
use media_base_s3::demuxer_stream::DemuxerStreamType;
use std::rc::Rc;

/// `RendererType`: the kind of a renderer. The numeric values are persisted to
/// logs. `kMediaPlayer` (2) and `kFuchsia` (7) are deprecated and not defined.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum RendererType {
    /// RendererImplFactory.
    RendererImpl = 0,
    /// MojoRendererFactory.
    Mojo = 1,
    /// CourierRendererFactory.
    Courier = 3,
    /// FlingingRendererClientFactory.
    Flinging = 4,
    /// CastRendererClientFactory.
    Cast = 5,
    /// MediaFoundationRendererClientFactory.
    MediaFoundation = 6,
    /// RemotingRendererFactory for remoting::Receiver.
    Remoting = 8,
    /// PlaybackCommandForwardingRendererFactory.
    CastStreaming = 9,
    /// Defined by the content embedder.
    ContentEmbedderDefined = 10,
    /// Renderer implementations used in tests.
    Test = 11,
}

/// `RendererType::kMaxValue`.
pub const RENDERER_TYPE_MAX_VALUE: RendererType = RendererType::Test;

/// `GetRendererName`: the name of a renderer type.
pub fn get_renderer_name(renderer_type: RendererType) -> &'static str {
    match renderer_type {
        RendererType::RendererImpl => "RendererImpl",
        RendererType::Mojo => "MojoRenderer",
        RendererType::Courier => "CourierRenderer",
        RendererType::Flinging => "FlingingRenderer",
        RendererType::Cast => "CastRenderer",
        RendererType::MediaFoundation => "MediaFoundationRenderer",
        // media::remoting::Receiver
        RendererType::Remoting => "RemotingRenderer",
        RendererType::CastStreaming => "CastStreamingRenderer",
        RendererType::ContentEmbedderDefined => "EmbedderDefined",
        RendererType::Test => "Media Renderer Implementation For Testing",
    }
}

/// The C++ `Renderer` interface.
///
/// The methods after `initialize` must be called after `initialize`.
pub trait Renderer {
    /// The media resource that the renderer plays.
    type MediaResource: ?Sized;
    /// The client that the renderer reports to.
    type RendererClient: ?Sized;
    /// The CDM context that the renderer decrypts with.
    type CdmContext: ?Sized;
    /// The demuxer stream of a track.
    type DemuxerStream: ?Sized;

    /// Initializes the renderer with `media_resource`, and runs `init_cb` when
    /// the initialization completes. The media resource must be valid for the
    /// lifetime of the renderer. `init_cb` must only be run after this method
    /// has returned, because running it may destroy the caller.
    fn initialize(
        &mut self,
        media_resource: &mut Self::MediaResource,
        client: Rc<Self::RendererClient>,
        init_cb: PipelineStatusCallback,
    );

    /// Associates `cdm_context` with this renderer for decryption (and decoding)
    /// of media data, then runs `cdm_attached_cb` with whether the operation
    /// succeeded. The default is not supported, so it runs the callback with
    /// `false`.
    fn set_cdm(
        &mut self,
        _cdm_context: Option<&mut Self::CdmContext>,
        cdm_attached_cb: Box<dyn FnOnce(bool)>,
    ) {
        cdm_attached_cb(false);
    }

    /// Specifies a latency hint from the site. Renderers should clamp the hint to
    /// reasonable min and max values, and use the result as a target latency,
    /// such that the buffering state reaches HAVE_ENOUGH when this amount of
    /// decoded data is buffered. `None` means the user cleared their preference,
    /// and the renderer restores its default buffering thresholds.
    fn set_latency_hint(&mut self, latency_hint: Option<TimeDelta>);

    /// Sets whether pitch adjustment is applied when the playback rate is not
    /// 1.0. Most renderers ignore it.
    fn set_preserves_pitch(&mut self, _preserves_pitch: bool) {}

    /// Sets a flag indicating whether to render muted audio to the active sink,
    /// or to switch to a null sink. Most renderers ignore it.
    fn set_render_muted_audio(&mut self, _render_muted_audio: bool) {}

    /// Sets a flag indicating whether the audio stream was played with user
    /// activation. Most renderers ignore it.
    fn set_was_played_with_user_activation_and_high_media_engagement(
        &mut self,
        _was_played_with_user_activation_and_high_media_engagement: bool,
    ) {
    }

    /// Discards any buffered data, and runs `flush_cb` when completed.
    fn flush(&mut self, flush_cb: Box<dyn FnOnce()>);

    /// Starts rendering from `time`.
    fn start_playing_from(&mut self, time: TimeDelta);

    /// Updates the current playback rate. The default playback rate is 0.
    fn set_playback_rate(&mut self, playback_rate: f64);

    /// Sets the output volume. The default volume is 1.
    fn set_volume(&mut self, volume: f32);

    /// Returns the current media time. This method must be safe to call from any
    /// thread.
    fn get_media_time(&mut self) -> TimeDelta;

    /// If `enabled_track` is `Some`, it is played by the renderer subclass that
    /// is associated with `track_type`. If it is `None`, the tracks of that type
    /// are flushed and disabled. The default does not support track changes, so
    /// it runs `change_completed_cb` at once.
    fn on_tracks_changed(
        &mut self,
        _track_type: DemuxerStreamType,
        _enabled_track: Option<&mut Self::DemuxerStream>,
        change_completed_cb: Box<dyn FnOnce()>,
    ) {
        change_completed_cb();
    }

    /// Signals to the renderer that a client requested access to a video frame.
    /// The renderer may use it to operate in a mode that produces a video frame
    /// that the client can use. The default does nothing.
    fn on_external_video_frame_request(&mut self) {}

    /// Returns the type of the renderer implementation. This is required, so
    /// that every implementation registers a [`RendererType`].
    fn get_renderer_type(&self) -> RendererType;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renderer_names() {
        assert_eq!(
            get_renderer_name(RendererType::RendererImpl),
            "RendererImpl"
        );
        assert_eq!(
            get_renderer_name(RendererType::Remoting),
            "RemotingRenderer"
        );
        assert_eq!(
            get_renderer_name(RendererType::Test),
            "Media Renderer Implementation For Testing"
        );
        assert_eq!(RENDERER_TYPE_MAX_VALUE as i32, 11);
    }
}
