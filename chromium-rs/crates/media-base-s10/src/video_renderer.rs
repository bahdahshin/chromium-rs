// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_renderer.h`: the interface of the renderer of
//! video frames.

use std::rc::Rc;

use chromium_base::time::{TimeDelta, TimeTicks};
use media_base_s5::pipeline_status::PipelineStatusCallback;

use crate::cdm_context::CdmContext;

/// `TimeSource::WallClockTimeCB`: maps media timestamps to wall clock times.
/// The C++ `time_source.h` is not in any crate, so only the type is here. It
/// returns whether the mapping succeeded and fills `wall_clock_times`.
pub type WallClockTimeCb = Rc<dyn Fn(&[TimeDelta], &mut Vec<TimeTicks>) -> bool>;

/// `VideoRenderer`. The C++ takes raw pointers to the demuxer stream, the CDM
/// context and the client, which are owned elsewhere. They are associated types
/// and borrowed parameters here.
pub trait VideoRenderer {
    /// `media::DemuxerStream`.
    type DemuxerStream: ?Sized;
    /// `media::RendererClient`.
    type RendererClient: ?Sized;

    /// `VideoRenderer::Initialize`.
    fn initialize(
        &mut self,
        stream: &mut Self::DemuxerStream,
        cdm_context: Option<&mut dyn CdmContext>,
        client: &mut Self::RendererClient,
        wall_clock_time_cb: WallClockTimeCb,
        init_cb: PipelineStatusCallback,
    );

    /// `VideoRenderer::Flush`: runs `callback` once the frames are flushed.
    fn flush(&mut self, callback: Box<dyn FnOnce()>);

    /// `VideoRenderer::StartPlayingFrom`.
    fn start_playing_from(&mut self, timestamp: TimeDelta);

    /// `VideoRenderer::OnTimeProgressing`.
    fn on_time_progressing(&mut self);

    /// `VideoRenderer::OnTimeStopped`.
    fn on_time_stopped(&mut self);

    /// `VideoRenderer::SetLatencyHint`.
    fn set_latency_hint(&mut self, latency_hint: Option<TimeDelta>);
}
