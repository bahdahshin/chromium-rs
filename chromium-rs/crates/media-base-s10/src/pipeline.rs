// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/pipeline.h`: the interface of the media pipeline and of
//! the client that it reports to.
//!
//! The C++ `Pipeline::Client` is `PipelineClient` here. The C++ raw pointers
//! to the demuxer, the client and the CDM context are borrowed parameters.

use chromium_base::time::TimeDelta;
use media_base_s2::buffering_state::{BufferingState, BufferingStateChangeReason};
use media_base_s2::waiting::WaitingReason;
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s4::ranges::Ranges;
use media_base_s5::media_track::MediaTrackId;
use media_base_s5::pipeline_status::{PipelineStatistics, PipelineStatus, PipelineStatusCallback};
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use ui_gfx_s1::geometry::size::Size;

use crate::cdm_context::CdmContext;
use crate::pipeline_metadata::PipelineMetadata;

/// `Pipeline::Client`: the object that the pipeline reports to.
pub trait PipelineClient {
    /// `Pipeline::Client::OnError`.
    fn on_error(&mut self, status: PipelineStatus);
    /// `Pipeline::Client::OnFallback`.
    fn on_fallback(&mut self, status: PipelineStatus);
    /// `Pipeline::Client::OnEnded`.
    fn on_ended(&mut self);
    /// `Pipeline::Client::OnMetadata`.
    fn on_metadata(&mut self, metadata: &PipelineMetadata);
    /// `Pipeline::Client::OnBufferingStateChange`.
    fn on_buffering_state_change(
        &mut self,
        state: BufferingState,
        reason: BufferingStateChangeReason,
    );
    /// `Pipeline::Client::OnDurationChange`.
    fn on_duration_change(&mut self);
    /// `Pipeline::Client::OnWaiting`.
    fn on_waiting(&mut self, reason: WaitingReason);
    /// `Pipeline::Client::OnVideoNaturalSizeChange`.
    fn on_video_natural_size_change(&mut self, size: Size);
    /// `Pipeline::Client::OnVideoOpacityChange`.
    fn on_video_opacity_change(&mut self, opaque: bool);
    /// `Pipeline::Client::OnVideoAverageKeyframeDistanceUpdate`.
    fn on_video_average_keyframe_distance_update(&mut self);
    /// `Pipeline::Client::OnAudioConfigChange`.
    fn on_audio_config_change(&mut self, config: &AudioDecoderConfig);
    /// `Pipeline::Client::OnVideoConfigChange`.
    fn on_video_config_change(&mut self, config: &VideoDecoderConfig);
    /// `Pipeline::Client::OnAudioPipelineInfoChange`.
    fn on_audio_pipeline_info_change(
        &mut self,
        info: &media_base_s5::pipeline_status::AudioPipelineInfo,
    );
    /// `Pipeline::Client::OnVideoPipelineInfoChange`.
    fn on_video_pipeline_info_change(
        &mut self,
        info: &media_base_s5::pipeline_status::VideoPipelineInfo,
    );
    /// `Pipeline::Client::OnVideoFrameRateChange`.
    fn on_video_frame_rate_change(&mut self, fps: Option<i32>);
    /// `Pipeline::Client::OnRendererSwitchRequired`.
    fn on_renderer_switch_required(&mut self);
}

/// `Pipeline::StartType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StartType {
    /// Follow the normal startup path.
    #[default]
    Normal,
    /// Suspend after metadata for audio only.
    SuspendAfterMetadataForAudioOnly,
    /// Always suspend after metadata.
    SuspendAfterMetadata,
}

/// `Pipeline::CdmAttachedCB`: called with whether the CDM was attached.
pub type CdmAttachedCb = Box<dyn FnOnce(bool)>;

/// `Pipeline`. The demuxer is an associated type, since `Demuxer` is not
/// object safe.
pub trait Pipeline {
    /// `media::Demuxer`.
    type Demuxer: ?Sized;

    /// `Pipeline::Start`.
    fn start(
        &mut self,
        start_type: StartType,
        demuxer: &mut Self::Demuxer,
        client: &mut dyn PipelineClient,
        seek_cb: PipelineStatusCallback,
    );

    /// `Pipeline::OnEnabledAudioTracksChanged`.
    fn on_enabled_audio_tracks_changed(
        &mut self,
        enabled_track_id: Option<MediaTrackId>,
        change_completed_cb: Box<dyn FnOnce()>,
    );

    /// `Pipeline::OnSelectedVideoTrackChanged`.
    fn on_selected_video_track_changed(
        &mut self,
        selected_track_id: Option<MediaTrackId>,
        change_completed_cb: Box<dyn FnOnce()>,
    );

    /// `Pipeline::OnExternalVideoFrameRequest`.
    fn on_external_video_frame_request(&mut self);

    /// `Pipeline::Stop`.
    fn stop(&mut self);

    /// `Pipeline::Seek`.
    fn seek(&mut self, time: TimeDelta, seek_cb: PipelineStatusCallback);

    /// `Pipeline::Suspend`.
    fn suspend(&mut self, suspend_cb: PipelineStatusCallback);

    /// `Pipeline::Resume`.
    fn resume(&mut self, timestamp: TimeDelta, seek_cb: PipelineStatusCallback);

    /// `Pipeline::IsRunning`.
    fn is_running(&self) -> bool;

    /// `Pipeline::IsSuspended`.
    fn is_suspended(&self) -> bool;

    /// `Pipeline::GetPlaybackRate`.
    fn get_playback_rate(&self) -> f64;

    /// `Pipeline::SetPlaybackRate`.
    fn set_playback_rate(&mut self, playback_rate: f64);

    /// `Pipeline::GetVolume`.
    fn get_volume(&self) -> f32;

    /// `Pipeline::SetVolume`.
    fn set_volume(&mut self, volume: f32);

    /// `Pipeline::SetLatencyHint`.
    fn set_latency_hint(&mut self, latency_hint: Option<TimeDelta>);

    /// `Pipeline::SetPreservesPitch`.
    fn set_preserves_pitch(&mut self, preserves_pitch: bool);

    /// `Pipeline::SetRenderMutedAudio`. The C++ default does nothing.
    fn set_render_muted_audio(&mut self, _render_muted_audio: bool) {}

    /// `Pipeline::SetWasPlayedWithUserActivationAndHighMediaEngagement`.
    fn set_was_played_with_user_activation_and_high_media_engagement(
        &mut self,
        was_played_with_user_activation_and_high_media_engagement: bool,
    );

    /// `Pipeline::GetMediaTime`.
    fn get_media_time(&self) -> TimeDelta;

    /// `Pipeline::GetBufferedTimeRanges`.
    fn get_buffered_time_ranges(&self) -> Ranges<TimeDelta>;

    /// `Pipeline::GetMediaDuration`.
    fn get_media_duration(&self) -> TimeDelta;

    /// `Pipeline::DidLoadingProgress`.
    fn did_loading_progress(&mut self) -> bool;

    /// `Pipeline::GetStatistics`.
    fn get_statistics(&self) -> PipelineStatistics;

    /// `Pipeline::SetCdm`.
    fn set_cdm(&mut self, cdm_context: &mut dyn CdmContext, cdm_attached_cb: CdmAttachedCb);
}
