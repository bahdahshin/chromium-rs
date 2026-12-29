// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/pipeline_controller.h` and `pipeline_controller.cc`.
//!
//! `PipelineController` wraps a `Pipeline` and sequences the requests made to
//! it: start, seek, suspend, resume and track changes. A request that arrives
//! while the pipeline is busy is kept as a pending flag, and it runs when the
//! pipeline is ready. Requests that cancel each other are merged.
//!
//! The C++ class is used on one thread, and the pipeline calls back later, from
//! its own tasks. This port keeps the state in `Rc<RefCell<..>>`. The pipeline
//! callbacks hold a `Weak` reference, so the controller is not kept alive by
//! them. The user callbacks of the controller run after its `RefCell` borrow is
//! released, so they may call back into the controller. The calls to the
//! pipeline and to the demuxer are made while the state is borrowed, so the
//! pipeline must not call back into the controller during such a call. The
//! CDM callback of `set_cdm` is passed to the pipeline inside that borrow too.

use chromium_base::time::TimeDelta;
use media_base_s10::cdm_context::CdmContext;
use media_base_s10::pipeline::{CdmAttachedCb, Pipeline, PipelineClient, StartType};
use media_base_s4::ranges::Ranges;
use media_base_s5::media_track::MediaTrackId;
use media_base_s5::pipeline_status::{
    PipelineStatistics, PipelineStatus, PipelineStatusCallback, RepeatingPipelineStatusCallback,
};
use media_base_s6::demuxer::Demuxer;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `PipelineController::SeekedCB`. The argument is `time_updated`.
pub type SeekedCb = Rc<dyn Fn(bool)>;

/// `SuspendedCB`, `BeforeResumeCB` and `ResumedCB`: a repeating closure.
pub type ClosureCb = Rc<dyn Fn()>;

/// `PipelineController::State`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Stopped,
    Starting,
    Playing,
    PlayingOrSuspended,
    Seeking,
    SwitchingTracks,
    Suspending,
    Suspended,
    Resuming,
}

/// The state that the controller shares with the callbacks of the pipeline.
struct Inner<D: Demuxer + ?Sized + 'static> {
    pipeline: Box<dyn Pipeline<Demuxer = D>>,
    started_cb: RepeatingPipelineStatusCallback,
    seeked_cb: SeekedCb,
    suspended_cb: ClosureCb,
    before_resume_cb: ClosureCb,
    resumed_cb: ClosureCb,
    error_cb: RepeatingPipelineStatusCallback,

    // The C++ raw pointer. It is null after `stop()`.
    demuxer: Option<Rc<RefCell<D>>>,
    waiting_for_seek: bool,
    is_streaming: bool,
    is_static: bool,
    state: State,
    previous_track_change_state: State,
    pending_seeked_cb: bool,
    pending_seek_except_start: bool,
    pending_time_updated: bool,
    seek_time: TimeDelta,
    pending_seek: bool,
    pending_suspend: bool,
    pending_resume: bool,
    pending_audio_track_change: bool,
    pending_video_track_change: bool,
    pending_seek_time: TimeDelta,
    pending_audio_track_change_id: Option<MediaTrackId>,
    pending_video_track_change_id: Option<MediaTrackId>,
    pending_startup: bool,
}

/// `media::PipelineController`.
pub struct PipelineController<D: Demuxer + ?Sized + 'static> {
    inner: Rc<RefCell<Inner<D>>>,
}

/// Creates a pipeline callback that runs `on_pipeline_status` with `expected`
/// as the state, if the controller is still alive.
fn status_callback<D: Demuxer + ?Sized + 'static>(
    inner: &Rc<RefCell<Inner<D>>>,
    expected: State,
) -> PipelineStatusCallback {
    let weak: Weak<RefCell<Inner<D>>> = Rc::downgrade(inner);
    Box::new(move |status| {
        if let Some(inner) = weak.upgrade() {
            on_pipeline_status(&inner, expected, status);
        }
    })
}

/// Creates a pipeline callback that runs `on_track_change_complete`.
fn track_change_callback<D: Demuxer + ?Sized + 'static>(
    inner: &Rc<RefCell<Inner<D>>>,
) -> Box<dyn FnOnce()> {
    let weak: Weak<RefCell<Inner<D>>> = Rc::downgrade(inner);
    Box::new(move || {
        if let Some(inner) = weak.upgrade() {
            on_track_change_complete(&inner);
        }
    })
}

/// `OnPipelineStatus()`.
fn on_pipeline_status<D: Demuxer + ?Sized + 'static>(
    inner: &Rc<RefCell<Inner<D>>>,
    expected_state: State,
    pipeline_status: PipelineStatus,
) {
    let started_cb = {
        let i = inner.borrow();
        (i.state == State::Starting).then(|| Rc::clone(&i.started_cb))
    };
    if let Some(started_cb) = started_cb {
        started_cb(pipeline_status.clone());
    }

    if !pipeline_status.is_ok() {
        let error_cb = Rc::clone(&inner.borrow().error_cb);
        error_cb(pipeline_status);
        return;
    }

    let resumed_cb = {
        let mut guard = inner.borrow_mut();
        let i = &mut *guard;
        let old_state = i.state;
        i.state = expected_state;
        if i.state == State::PlayingOrSuspended {
            i.waiting_for_seek = false;
            i.state = if i.pipeline.is_suspended() {
                State::Suspended
            } else {
                State::Playing
            };
            if i.state == State::Suspended {
                i.pending_suspend = false;
            }
        }

        let mut resumed_cb = None;
        if i.state == State::Playing {
            i.waiting_for_seek = false;
            if old_state == State::Resuming {
                debug_assert!(!i.pipeline.is_suspended());
                debug_assert!(!i.pending_resume);
                resumed_cb = Some(Rc::clone(&i.resumed_cb));
            }
        }
        resumed_cb
    };

    if let Some(cb) = resumed_cb {
        cb();
    }

    // The C++ reads `state_` again here, after the resumed callback, which may
    // change it. The suspended callback follows that state.
    let suspended_cb = {
        let guard = inner.borrow();
        if guard.state == State::Suspended {
            debug_assert!(guard.pipeline.is_suspended());
            debug_assert!(!guard.pending_suspend);
            Some(Rc::clone(&guard.suspended_cb))
        } else {
            None
        }
    };
    if let Some(cb) = suspended_cb {
        cb();
    }
    dispatch(inner);
}

/// `OnTrackChangeComplete()`.
fn on_track_change_complete<D: Demuxer + ?Sized + 'static>(inner: &Rc<RefCell<Inner<D>>>) {
    {
        let mut i = inner.borrow_mut();
        if i.state == State::SwitchingTracks {
            i.state = i.previous_track_change_state;
        }
    }
    dispatch(inner);
}

/// Returns the demuxer of the controller. The demuxer is set by `start()` and
/// cleared by `stop()`. The requests that reach this function run only while a
/// pipeline is started, so the panic does not happen in them.
fn demuxer_of<D: Demuxer + ?Sized + 'static>(i: &Inner<D>) -> Rc<RefCell<D>> {
    match &i.demuxer {
        Some(demuxer) => Rc::clone(demuxer),
        None => panic!("the demuxer is null"),
    }
}

/// `Dispatch()`. Runs the first request that can run now. Each step releases
/// the `RefCell` borrow before it calls a user callback.
fn dispatch<D: Demuxer + ?Sized + 'static>(inner: &Rc<RefCell<Inner<D>>>) {
    if dispatch_suspend(inner) || dispatch_resume(inner) {
        return;
    }

    if dispatch_cancel_seek(inner) {
        return;
    }

    if dispatch_track_change(inner) {
        return;
    }

    if dispatch_seek(inner) {
        return;
    }

    dispatch_seeked_cb(inner);
}

/// Starts a suspend if one is pending while playing. Returns true if it did.
fn dispatch_suspend<D: Demuxer + ?Sized + 'static>(inner: &Rc<RefCell<Inner<D>>>) -> bool {
    let mut guard = inner.borrow_mut();
    if !(guard.pending_suspend && guard.state == State::Playing) {
        return false;
    }
    guard.pending_suspend = false;
    guard.state = State::Suspending;
    let cb = status_callback(inner, State::Suspended);
    guard.pipeline.suspend(cb);
    true
}

/// Starts a resume, or a start at the pending seek. Returns true if it did.
fn dispatch_resume<D: Demuxer + ?Sized + 'static>(inner: &Rc<RefCell<Inner<D>>>) -> bool {
    let (before_resume_cb, demuxer) = {
        let mut guard = inner.borrow_mut();
        let i = &mut *guard;
        if !((i.pending_resume || (i.pending_startup && i.pending_seek))
            && i.state == State::Suspended)
        {
            return false;
        }

        if i.pending_seek {
            i.seek_time = i.pending_seek_time;
            i.pending_seek = false;
        } else {
            i.seek_time = i.pipeline.get_media_time();
        }
        if i.is_streaming && i.seek_time != TimeDelta::ZERO {
            i.seek_time = TimeDelta::ZERO;
            i.pending_time_updated = true;
        }

        debug_assert!(!i.waiting_for_seek);
        i.waiting_for_seek = true;
        let demuxer = demuxer_of(i);
        demuxer.borrow_mut().start_waiting_for_seek(i.seek_time);
        i.pending_resume = false;
        i.state = State::Resuming;
        (Rc::clone(&i.before_resume_cb), demuxer)
    };
    drop(demuxer);

    before_resume_cb();

    let mut guard = inner.borrow_mut();
    let seek_time = guard.seek_time;
    let cb = status_callback(inner, State::Playing);
    guard.pipeline.resume(seek_time, cb);
    true
}

/// Cancels a seek that the demuxer is waiting for, when a newer request is
/// pending. Returns true if it did.
fn dispatch_cancel_seek<D: Demuxer + ?Sized + 'static>(inner: &Rc<RefCell<Inner<D>>>) -> bool {
    let mut guard = inner.borrow_mut();
    let i = &mut *guard;
    let pending = i.pending_seek
        || i.pending_suspend
        || i.pending_audio_track_change
        || i.pending_video_track_change;
    if !(pending && i.waiting_for_seek) {
        return false;
    }
    if !i.pending_seek {
        i.pending_seek_time = i.seek_time;
        i.pending_seek = true;
    }
    i.waiting_for_seek = false;
    let demuxer = demuxer_of(i);
    demuxer
        .borrow_mut()
        .cancel_pending_seek(i.pending_seek_time);
    true
}

/// Starts a track change while the pipeline is playing or suspended. Returns
/// true if it did.
fn dispatch_track_change<D: Demuxer + ?Sized + 'static>(inner: &Rc<RefCell<Inner<D>>>) -> bool {
    let mut guard = inner.borrow_mut();
    let i = &mut *guard;
    let pending = i.pending_audio_track_change || i.pending_video_track_change;
    if !(pending && (i.state == State::Playing || i.state == State::Suspended)) {
        return false;
    }
    i.previous_track_change_state = i.state;
    i.state = State::SwitchingTracks;
    if i.pending_audio_track_change {
        i.pending_audio_track_change = false;
        let id = i.pending_audio_track_change_id.take();
        let cb = track_change_callback(inner);
        i.pipeline.on_enabled_audio_tracks_changed(id, cb);
        return true;
    }
    if i.pending_video_track_change {
        i.pending_video_track_change = false;
        let id = i.pending_video_track_change_id.take();
        let cb = track_change_callback(inner);
        i.pipeline.on_selected_video_track_changed(id, cb);
        return true;
    }
    // Unreachable: one of the two flags is pending.
    true
}

/// Starts a seek while the pipeline is playing. Returns true if it did.
fn dispatch_seek<D: Demuxer + ?Sized + 'static>(inner: &Rc<RefCell<Inner<D>>>) -> bool {
    let mut guard = inner.borrow_mut();
    let i = &mut *guard;
    if !(i.pending_seek && i.state == State::Playing) {
        return false;
    }
    i.seek_time = i.pending_seek_time;
    debug_assert!(!i.waiting_for_seek);
    i.waiting_for_seek = true;
    let demuxer = demuxer_of(i);
    demuxer.borrow_mut().start_waiting_for_seek(i.seek_time);
    i.pending_seek = false;
    i.state = State::Seeking;
    let seek_time = i.seek_time;
    let cb = status_callback(inner, State::Playing);
    i.pipeline.seek(seek_time, cb);
    true
}

/// Reports a seek to the user when the pipeline is ready. Runs at the end of
/// `dispatch`.
fn dispatch_seeked_cb<D: Demuxer + ?Sized + 'static>(inner: &Rc<RefCell<Inner<D>>>) {
    let seeked = {
        let mut guard = inner.borrow_mut();
        let i = &mut *guard;
        let ready = i.state == State::Playing || (i.state == State::Suspended && i.pending_startup);
        if !(i.pending_seeked_cb && ready) {
            return;
        }
        i.pending_startup = false;
        i.pending_seeked_cb = false;
        i.pending_seek_except_start = false;
        let was_pending_time_updated = i.pending_time_updated;
        i.pending_time_updated = false;
        (Rc::clone(&i.seeked_cb), was_pending_time_updated)
    };
    let (seeked_cb, was_pending_time_updated) = seeked;
    seeked_cb(was_pending_time_updated);
}

impl<D: Demuxer + ?Sized + 'static> PipelineController<D> {
    /// `PipelineController(...)`.
    ///
    /// The C++ `DCHECK`s that the callbacks are not null. The Rust types make
    /// them non-null.
    pub fn new(
        pipeline: Box<dyn Pipeline<Demuxer = D>>,
        started_cb: RepeatingPipelineStatusCallback,
        seeked_cb: SeekedCb,
        suspended_cb: ClosureCb,
        before_resume_cb: ClosureCb,
        resumed_cb: ClosureCb,
        error_cb: RepeatingPipelineStatusCallback,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                pipeline,
                started_cb,
                seeked_cb,
                suspended_cb,
                before_resume_cb,
                resumed_cb,
                error_cb,
                demuxer: None,
                waiting_for_seek: false,
                is_streaming: false,
                is_static: true,
                state: State::Stopped,
                previous_track_change_state: State::Stopped,
                pending_seeked_cb: false,
                pending_seek_except_start: false,
                pending_time_updated: false,
                seek_time: TimeDelta::ZERO,
                pending_seek: false,
                pending_suspend: false,
                pending_resume: false,
                pending_audio_track_change: false,
                pending_video_track_change: false,
                pending_seek_time: TimeDelta::ZERO,
                pending_audio_track_change_id: None,
                pending_video_track_change_id: None,
                pending_startup: false,
            })),
        }
    }

    /// `Start()`.
    ///
    /// # Panics
    ///
    /// Panics if the state is not stopped (the C++ `DCHECK_EQ`).
    pub fn start(
        &self,
        start_type: StartType,
        demuxer: Rc<RefCell<D>>,
        client: &mut dyn PipelineClient,
        is_streaming: bool,
        is_static: bool,
    ) {
        let inner = &self.inner;
        let mut guard = inner.borrow_mut();
        let i = &mut *guard;
        debug_assert_eq!(i.state, State::Stopped);
        i.pending_startup = true;
        i.pending_seeked_cb = true;
        i.state = State::Starting;
        i.demuxer = Some(Rc::clone(&demuxer));
        i.is_streaming = is_streaming;
        i.is_static = is_static;
        let expected = if start_type == StartType::Normal {
            State::Playing
        } else {
            State::PlayingOrSuspended
        };
        let cb = status_callback(inner, expected);
        let mut demuxer_ref = demuxer.borrow_mut();
        i.pipeline.start(start_type, &mut *demuxer_ref, client, cb);
    }

    /// `Seek()`.
    pub fn seek(&self, time: TimeDelta, time_updated: bool) {
        {
            let mut guard = self.inner.borrow_mut();
            let i = &mut *guard;
            if time_updated {
                i.pending_time_updated = true;
            }
            i.pending_seeked_cb = true;
            i.pending_seek_except_start = true;
            if (i.state == State::Seeking || i.state == State::Resuming)
                && i.waiting_for_seek
                && i.seek_time == time
                && i.is_static
            {
                debug_assert!(!i.pending_seek);
                return;
            }
            i.pending_seek_time = time;
            i.pending_seek = true;
        }
        dispatch(&self.inner);
    }

    /// `Suspend()`.
    pub fn suspend(&self) {
        {
            let mut guard = self.inner.borrow_mut();
            let i = &mut *guard;
            i.pending_resume = false;
            if i.state == State::Suspending || i.state == State::Suspended {
                return;
            }
            i.pending_suspend = true;
        }
        dispatch(&self.inner);
    }

    /// `Resume()`.
    pub fn resume(&self) {
        {
            let mut guard = self.inner.borrow_mut();
            let i = &mut *guard;
            i.pending_suspend = false;
            let can_resume = i.state == State::Suspending
                || i.state == State::Suspended
                || (i.state == State::SwitchingTracks
                    && i.previous_track_change_state == State::Suspended);
            if !can_resume {
                return;
            }
            i.pending_resume = true;
        }
        dispatch(&self.inner);
    }

    /// `OnDecoderStateLost()`. The decoders lost their state, so the pipeline
    /// seeks to the current media time.
    pub fn on_decoder_state_lost(&self) {
        {
            let mut guard = self.inner.borrow_mut();
            let i = &mut *guard;
            i.pending_seek_except_start = true;
            if i.state == State::Seeking || i.state == State::Resuming || i.pending_seek {
                return;
            }
            let media_time = i.pipeline.get_media_time();
            i.pending_seek_time = media_time;
            i.pending_seek = true;
        }
        dispatch(&self.inner);
    }

    /// `IsStable()`: the pipeline is playing.
    pub fn is_stable(&self) -> bool {
        self.inner.borrow().state == State::Playing
    }

    /// `IsPendingSeek()`.
    pub fn is_pending_seek(&self) -> bool {
        self.inner.borrow().pending_seek_except_start
    }

    /// `IsSuspended()`.
    pub fn is_suspended(&self) -> bool {
        let i = self.inner.borrow();
        (i.pending_suspend || i.state == State::Suspending || i.state == State::Suspended)
            && !i.pending_resume
    }

    /// `IsPipelineSuspended()`.
    pub fn is_pipeline_suspended(&self) -> bool {
        self.inner.borrow().state == State::Suspended
    }

    /// `Stop()`. Does nothing if the controller is already stopped.
    pub fn stop(&self) {
        let mut guard = self.inner.borrow_mut();
        let i = &mut *guard;
        if i.state == State::Stopped {
            return;
        }
        i.demuxer = None;
        i.waiting_for_seek = false;
        i.pending_seeked_cb = false;
        i.pending_seek_except_start = false;
        i.pending_time_updated = false;
        i.pending_seek = false;
        i.pending_suspend = false;
        i.pending_resume = false;
        i.pending_audio_track_change = false;
        i.pending_video_track_change = false;
        i.state = State::Stopped;
        i.pipeline.stop();
    }

    /// `IsPipelineRunning()`.
    pub fn is_pipeline_running(&self) -> bool {
        self.inner.borrow().pipeline.is_running()
    }

    /// `GetPlaybackRate()`.
    pub fn get_playback_rate(&self) -> f64 {
        self.inner.borrow().pipeline.get_playback_rate()
    }

    /// `SetPlaybackRate()`.
    pub fn set_playback_rate(&self, playback_rate: f64) {
        self.inner
            .borrow_mut()
            .pipeline
            .set_playback_rate(playback_rate);
    }

    /// `GetVolume()`.
    pub fn get_volume(&self) -> f32 {
        self.inner.borrow().pipeline.get_volume()
    }

    /// `SetVolume()`.
    pub fn set_volume(&self, volume: f32) {
        self.inner.borrow_mut().pipeline.set_volume(volume);
    }

    /// `SetLatencyHint()`.
    ///
    /// # Panics
    ///
    /// Debug builds panic if the hint is negative (the C++ `DCHECK`).
    pub fn set_latency_hint(&self, latency_hint: Option<TimeDelta>) {
        debug_assert!(latency_hint.is_none_or(|hint| hint >= TimeDelta::ZERO));
        self.inner
            .borrow_mut()
            .pipeline
            .set_latency_hint(latency_hint);
    }

    /// `SetPreservesPitch()`.
    pub fn set_preserves_pitch(&self, preserves_pitch: bool) {
        self.inner
            .borrow_mut()
            .pipeline
            .set_preserves_pitch(preserves_pitch);
    }

    /// `SetWasPlayedWithUserActivationAndHighMediaEngagement()`.
    pub fn set_was_played_with_user_activation_and_high_media_engagement(
        &self,
        was_played_with_user_activation_and_high_media_engagement: bool,
    ) {
        self.inner
            .borrow_mut()
            .pipeline
            .set_was_played_with_user_activation_and_high_media_engagement(
                was_played_with_user_activation_and_high_media_engagement,
            );
    }

    /// `GetMediaTime()`.
    pub fn get_media_time(&self) -> TimeDelta {
        self.inner.borrow().pipeline.get_media_time()
    }

    /// `GetBufferedTimeRanges()`.
    pub fn get_buffered_time_ranges(&self) -> Ranges<TimeDelta> {
        self.inner.borrow().pipeline.get_buffered_time_ranges()
    }

    /// `GetMediaDuration()`.
    pub fn get_media_duration(&self) -> TimeDelta {
        self.inner.borrow().pipeline.get_media_duration()
    }

    /// `DidLoadingProgress()`.
    pub fn did_loading_progress(&self) -> bool {
        self.inner.borrow_mut().pipeline.did_loading_progress()
    }

    /// `GetStatistics()`.
    pub fn get_statistics(&self) -> PipelineStatistics {
        self.inner.borrow().pipeline.get_statistics()
    }

    /// `SetCdm()`.
    pub fn set_cdm(&self, cdm_context: &mut dyn CdmContext, cdm_attached_cb: CdmAttachedCb) {
        self.inner
            .borrow_mut()
            .pipeline
            .set_cdm(cdm_context, cdm_attached_cb);
    }

    /// `OnEnabledAudioTracksChanged()`. `None` stands for `std::nullopt`.
    pub fn on_enabled_audio_tracks_changed(&self, enabled_track_id: Option<MediaTrackId>) {
        {
            let mut i = self.inner.borrow_mut();
            i.pending_audio_track_change = true;
            i.pending_audio_track_change_id = enabled_track_id;
        }
        dispatch(&self.inner);
    }

    /// `OnSelectedVideoTrackChanged()`. `None` stands for `std::nullopt`.
    pub fn on_selected_video_track_changed(&self, selected_track_id: Option<MediaTrackId>) {
        {
            let mut i = self.inner.borrow_mut();
            i.pending_video_track_change = true;
            i.pending_video_track_change_id = selected_track_id;
        }
        dispatch(&self.inner);
    }

    /// `OnExternalVideoFrameRequest()`.
    pub fn on_external_video_frame_request(&self) {
        self.inner
            .borrow_mut()
            .pipeline
            .on_external_video_frame_request();
    }

    /// `FireOnTrackChangeCompleteForTesting()`.
    pub fn fire_on_track_change_complete_for_testing(&self, set_to: State) {
        self.inner.borrow_mut().previous_track_change_state = set_to;
        on_track_change_complete(&self.inner);
    }

    /// `SetRenderMutedAudio()`.
    pub fn set_render_muted_audio(&self, render_muted_audio: bool) {
        self.inner
            .borrow_mut()
            .pipeline
            .set_render_muted_audio(render_muted_audio);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use media_base_s10::pipeline::{CdmAttachedCb, Pipeline, PipelineClient, StartType};
    use media_base_s3::demuxer_stream::{DemuxerStream, DemuxerStreamType, ReadCb, StreamLiveness};
    use media_base_s4::audio_decoder_config::AudioDecoderConfig;
    use media_base_s5::media_resource::MediaResource;
    use media_base_s5::pipeline_status::PipelineStatusCallback;
    use media_base_s5::pipeline_status::{AudioPipelineInfo, VideoPipelineInfo};
    use media_base_s5::video_decoder_config::VideoDecoderConfig;
    use media_base_s6::container_names::MediaContainerName;
    use media_base_s6::demuxer::{Demuxer, DemuxerHost, DemuxerType, TrackChangeCb};
    use std::collections::VecDeque;

    fn s(n: i64) -> TimeDelta {
        TimeDelta::from_secs(n)
    }

    /// One call made to the fake pipeline.
    #[derive(Clone, Debug, PartialEq)]
    enum Call {
        Start(StartType),
        Seek(TimeDelta),
        Suspend,
        Resume(TimeDelta),
        OnSelectedVideoTrackChanged(Option<MediaTrackId>),
        OnEnabledAudioTracksChanged(Option<MediaTrackId>),
        SetPreservesPitch(bool),
        Stop,
    }

    /// The state of the fake pipeline, which the test reads and writes.
    #[derive(Default)]
    struct PipelineLog {
        calls: Vec<Call>,
        /// Callbacks of start, seek, suspend and resume, in call order.
        status_cbs: VecDeque<PipelineStatusCallback>,
        track_cbs: VecDeque<Box<dyn FnOnce()>>,
        is_suspended: bool,
        media_time: TimeDelta,
        /// Number of `get_media_time` calls, which the tests count.
        media_time_calls: u32,
    }

    /// A pipeline that records its calls, and keeps the callbacks for the test.
    struct FakePipeline {
        log: Rc<RefCell<PipelineLog>>,
    }

    impl Pipeline for FakePipeline {
        type Demuxer = FakeDemuxer;

        fn start(
            &mut self,
            start_type: StartType,
            _demuxer: &mut FakeDemuxer,
            _client: &mut dyn PipelineClient,
            seek_cb: PipelineStatusCallback,
        ) {
            let mut log = self.log.borrow_mut();
            log.calls.push(Call::Start(start_type));
            log.status_cbs.push_back(seek_cb);
        }

        fn on_enabled_audio_tracks_changed(
            &mut self,
            enabled_track_id: Option<MediaTrackId>,
            change_completed_cb: Box<dyn FnOnce()>,
        ) {
            let mut log = self.log.borrow_mut();
            log.calls
                .push(Call::OnEnabledAudioTracksChanged(enabled_track_id));
            log.track_cbs.push_back(change_completed_cb);
        }

        fn on_selected_video_track_changed(
            &mut self,
            selected_track_id: Option<MediaTrackId>,
            change_completed_cb: Box<dyn FnOnce()>,
        ) {
            let mut log = self.log.borrow_mut();
            log.calls
                .push(Call::OnSelectedVideoTrackChanged(selected_track_id));
            log.track_cbs.push_back(change_completed_cb);
        }

        fn on_external_video_frame_request(&mut self) {}

        fn stop(&mut self) {
            self.log.borrow_mut().calls.push(Call::Stop);
        }

        fn seek(&mut self, time: TimeDelta, seek_cb: PipelineStatusCallback) {
            let mut log = self.log.borrow_mut();
            log.calls.push(Call::Seek(time));
            log.status_cbs.push_back(seek_cb);
        }

        fn suspend(&mut self, suspend_cb: PipelineStatusCallback) {
            let mut log = self.log.borrow_mut();
            log.calls.push(Call::Suspend);
            log.status_cbs.push_back(suspend_cb);
        }

        fn resume(&mut self, timestamp: TimeDelta, seek_cb: PipelineStatusCallback) {
            let mut log = self.log.borrow_mut();
            log.calls.push(Call::Resume(timestamp));
            log.status_cbs.push_back(seek_cb);
        }

        fn is_running(&self) -> bool {
            true
        }

        fn is_suspended(&self) -> bool {
            self.log.borrow().is_suspended
        }

        fn get_playback_rate(&self) -> f64 {
            1.0
        }

        fn set_playback_rate(&mut self, _playback_rate: f64) {}

        fn get_volume(&self) -> f32 {
            1.0
        }

        fn set_volume(&mut self, _volume: f32) {}

        fn set_latency_hint(&mut self, _latency_hint: Option<TimeDelta>) {}

        fn set_preserves_pitch(&mut self, preserves_pitch: bool) {
            self.log
                .borrow_mut()
                .calls
                .push(Call::SetPreservesPitch(preserves_pitch));
        }

        fn set_was_played_with_user_activation_and_high_media_engagement(&mut self, _: bool) {}

        fn get_media_time(&self) -> TimeDelta {
            let mut log = self.log.borrow_mut();
            log.media_time_calls += 1;
            log.media_time
        }

        fn get_buffered_time_ranges(&self) -> Ranges<TimeDelta> {
            Ranges::default()
        }

        fn get_media_duration(&self) -> TimeDelta {
            TimeDelta::ZERO
        }

        fn did_loading_progress(&mut self) -> bool {
            false
        }

        fn get_statistics(&self) -> PipelineStatistics {
            PipelineStatistics::default()
        }

        fn set_cdm(&mut self, _cdm_context: &mut dyn CdmContext, cdm_attached_cb: CdmAttachedCb) {
            cdm_attached_cb(true);
        }
    }

    /// A stream of the fake demuxer. It is never read.
    struct FakeStream;

    impl DemuxerStream for FakeStream {
        type DecoderBuffer = ();
        type AudioDecoderConfig = ();
        type VideoDecoderConfig = ();

        fn read(&mut self, _count: u32, _read_cb: ReadCb<()>) {}

        fn audio_decoder_config(&mut self) {}

        fn video_decoder_config(&mut self) {}

        fn stream_type(&self) -> DemuxerStreamType {
            DemuxerStreamType::Audio
        }

        fn liveness(&self) -> StreamLiveness {
            StreamLiveness::Recorded
        }

        fn supports_config_changes(&mut self) -> bool {
            false
        }
    }

    /// One call made to the fake demuxer.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum DemuxCall {
        StartWaitingForSeek(TimeDelta),
        CancelPendingSeek(TimeDelta),
    }

    #[derive(Default)]
    struct FakeDemuxer {
        calls: Vec<DemuxCall>,
    }

    impl MediaResource for FakeDemuxer {
        type Stream = FakeStream;

        fn get_all_streams(&mut self) -> Vec<&mut FakeStream> {
            Vec::new()
        }
    }

    impl Demuxer for FakeDemuxer {
        fn get_display_name(&self) -> String {
            "FakeDemuxer".to_string()
        }

        fn get_demuxer_type(&self) -> DemuxerType {
            DemuxerType::UnknownDemuxer
        }

        fn initialize(
            &mut self,
            _host: Rc<RefCell<dyn DemuxerHost>>,
            _status_cb: PipelineStatusCallback,
        ) {
        }

        fn abort_pending_reads(&mut self) {}

        fn start_waiting_for_seek(&mut self, seek_time: TimeDelta) {
            self.calls.push(DemuxCall::StartWaitingForSeek(seek_time));
        }

        fn cancel_pending_seek(&mut self, seek_time: TimeDelta) {
            self.calls.push(DemuxCall::CancelPendingSeek(seek_time));
        }

        fn seek(&mut self, _time: TimeDelta, _status_cb: PipelineStatusCallback) {}

        fn is_seekable(&self) -> bool {
            true
        }

        fn set_playback_rate(&mut self, _rate: f64) {}

        fn stop(&mut self) {}

        fn get_start_time(&self) -> TimeDelta {
            TimeDelta::ZERO
        }

        fn get_timeline_offset(&self) -> chromium_base::time::Time {
            chromium_base::time::Time::default()
        }

        fn get_memory_usage(&self) -> i64 {
            0
        }

        fn get_container_for_metrics(&self) -> Option<MediaContainerName> {
            None
        }

        fn on_tracks_changed(
            &mut self,
            _track_type: DemuxerStreamType,
            _track_id: Option<MediaTrackId>,
            _curr_time: TimeDelta,
            change_completed_cb: TrackChangeCb<FakeStream>,
        ) {
            change_completed_cb(None);
        }
    }

    /// What the test saw through the callbacks of the controller.
    #[derive(Default)]
    struct Seen {
        was_started: bool,
        was_seeked: bool,
        last_seeked_time_updated: bool,
        was_suspended: bool,
        was_resuming: bool,
        was_resumed: bool,
    }

    struct Fixture {
        pipeline: Rc<RefCell<PipelineLog>>,
        demuxer: Rc<RefCell<FakeDemuxer>>,
        controller: PipelineController<FakeDemuxer>,
        seen: Rc<RefCell<Seen>>,
    }

    fn ok() -> PipelineStatus {
        PipelineStatus::default()
    }

    impl Fixture {
        fn new() -> Self {
            let pipeline = Rc::new(RefCell::new(PipelineLog::default()));
            let seen = Rc::new(RefCell::new(Seen::default()));
            let started = Rc::clone(&seen);
            let seeked = Rc::clone(&seen);
            let suspended = Rc::clone(&seen);
            let before_resume = Rc::clone(&seen);
            let resumed = Rc::clone(&seen);
            let controller = PipelineController::new(
                Box::new(FakePipeline {
                    log: Rc::clone(&pipeline),
                }),
                Rc::new(move |_status| started.borrow_mut().was_started = true),
                Rc::new(move |time_updated| {
                    let mut seen = seeked.borrow_mut();
                    seen.was_seeked = true;
                    seen.last_seeked_time_updated = time_updated;
                }),
                Rc::new(move || suspended.borrow_mut().was_suspended = true),
                Rc::new(move || before_resume.borrow_mut().was_resuming = true),
                Rc::new(move || resumed.borrow_mut().was_resumed = true),
                Rc::new(|_status| panic!("unexpected pipeline error")),
            );
            Self {
                pipeline,
                demuxer: Rc::new(RefCell::new(FakeDemuxer::default())),
                controller,
                seen,
            }
        }

        fn demux_calls(&self) -> Vec<DemuxCall> {
            self.demuxer.borrow().calls.clone()
        }

        fn clear_demux_calls(&self) {
            self.demuxer.borrow_mut().calls.clear();
        }

        fn calls(&self) -> Vec<Call> {
            self.pipeline.borrow().calls.clone()
        }

        fn clear_calls(&self) {
            self.pipeline.borrow_mut().calls.clear();
        }

        fn last_resume_time(&self) -> TimeDelta {
            self.calls()
                .iter()
                .rev()
                .find_map(|c| match c {
                    Call::Resume(t) => Some(*t),
                    _ => None,
                })
                .expect("a resume was called")
        }

        fn take_status_cb(&self) -> PipelineStatusCallback {
            self.pipeline
                .borrow_mut()
                .status_cbs
                .pop_front()
                .expect("a status callback is pending")
        }

        /// Runs a callback with success, as the pipeline does.
        fn complete(&self, cb: PipelineStatusCallback) {
            cb(ok());
        }

        fn start_pipeline_with(
            &self,
            start_type: StartType,
            is_streaming: bool,
            is_static: bool,
        ) -> PipelineStatusCallback {
            assert!(!self.controller.is_stable());
            let demuxer = Rc::clone(&self.demuxer);
            let mut client = NullClient;
            self.controller
                .start(start_type, demuxer, &mut client, is_streaming, is_static);
            assert!(self.calls().contains(&Call::Start(start_type)));
            self.clear_calls();
            self.pipeline.borrow_mut().is_suspended = false;
            assert!(!self.controller.is_stable());
            self.take_status_cb()
        }

        fn start_pipeline(&self) -> PipelineStatusCallback {
            self.start_pipeline_with(StartType::Normal, false, true)
        }

        fn start_pipeline_with_dynamic_data(&self) -> PipelineStatusCallback {
            self.start_pipeline_with(StartType::Normal, false, false)
        }

        fn start_pipeline_with_streaming_data(&self) -> PipelineStatusCallback {
            self.start_pipeline_with(StartType::Normal, true, false)
        }

        fn seek_pipeline(&self, time: TimeDelta) -> PipelineStatusCallback {
            assert!(self.controller.is_stable());
            self.controller.seek(time, true);
            assert!(self.calls().contains(&Call::Seek(time)));
            self.clear_calls();
            assert!(!self.controller.is_stable());
            self.take_status_cb()
        }

        fn suspend_pipeline(&self) -> PipelineStatusCallback {
            assert!(self.controller.is_stable());
            self.controller.suspend();
            assert!(self.calls().contains(&Call::Suspend));
            self.clear_calls();
            self.pipeline.borrow_mut().is_suspended = true;
            assert!(self.controller.is_suspended());
            assert!(!self.controller.is_stable());
            assert!(!self.controller.is_pipeline_suspended());
            self.take_status_cb()
        }

        fn resume_pipeline(&self) -> PipelineStatusCallback {
            assert!(self.controller.is_pipeline_suspended());
            self.pipeline.borrow_mut().media_time = TimeDelta::ZERO;
            self.controller.resume();
            self.pipeline.borrow_mut().is_suspended = false;
            assert!(!self.controller.is_suspended());
            assert!(!self.controller.is_stable());
            assert!(!self.controller.is_pipeline_suspended());
            self.take_status_cb()
        }
    }

    /// A pipeline client that ignores every event.
    struct NullClient;

    impl PipelineClient for NullClient {
        fn on_error(&mut self, _status: PipelineStatus) {}
        fn on_fallback(&mut self, _status: PipelineStatus) {}
        fn on_ended(&mut self) {}
        fn on_metadata(&mut self, _metadata: &media_base_s10::pipeline_metadata::PipelineMetadata) {
        }
        fn on_buffering_state_change(
            &mut self,
            _state: media_base_s2::buffering_state::BufferingState,
            _reason: media_base_s2::buffering_state::BufferingStateChangeReason,
        ) {
        }
        fn on_duration_change(&mut self) {}
        fn on_waiting(&mut self, _reason: media_base_s2::waiting::WaitingReason) {}
        fn on_video_natural_size_change(&mut self, _size: ui_gfx_s1::geometry::size::Size) {}
        fn on_video_opacity_change(&mut self, _opaque: bool) {}
        fn on_video_average_keyframe_distance_update(&mut self) {}
        fn on_audio_config_change(&mut self, _config: &AudioDecoderConfig) {}
        fn on_video_config_change(&mut self, _config: &VideoDecoderConfig) {}
        fn on_audio_pipeline_info_change(&mut self, _info: &AudioPipelineInfo) {}
        fn on_video_pipeline_info_change(&mut self, _info: &VideoPipelineInfo) {}
        fn on_video_frame_rate_change(&mut self, _fps: Option<i32>) {}
        fn on_renderer_switch_required(&mut self) {}
    }

    /// A seek or resume with one status callback and one call.
    #[test]
    fn startup() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline();
        assert!(!f.seen.borrow().was_started);
        assert!(!f.seen.borrow().was_seeked);
        f.complete(start_cb);
        let seen = f.seen.borrow();
        assert!(seen.was_started);
        assert!(seen.was_seeked);
        assert!(!seen.last_seeked_time_updated);
        assert!(!seen.was_suspended);
        drop(seen);
        assert!(f.controller.is_stable());
    }

    #[test]
    fn start_suspended_seek_and_resume() {
        let f = Fixture::new();
        assert!(!f.controller.is_stable());
        let mut client = NullClient;
        f.controller.start(
            StartType::SuspendAfterMetadata,
            Rc::clone(&f.demuxer),
            &mut client,
            false,
            true,
        );
        let start_cb = f.take_status_cb();
        f.clear_calls();

        let seek_time = s(5);
        f.controller.seek(seek_time, true);
        // The seek waits until the start ends in the suspended state.
        assert!(f.demux_calls().is_empty());
        assert!(!f.seen.borrow().was_started);
        assert!(!f.seen.borrow().was_seeked);

        f.pipeline.borrow_mut().is_suspended = true;
        f.pipeline.borrow_mut().media_time = TimeDelta::ZERO;
        assert!(!f.controller.is_stable());
        f.complete(start_cb);
        assert_eq!(
            vec![DemuxCall::StartWaitingForSeek(seek_time)],
            f.demux_calls()
        );
        assert!(f.seen.borrow().was_started);
        assert!(!f.seen.borrow().was_seeked);
        assert!(!f.controller.is_stable());
        assert!(!f.controller.is_pipeline_suspended());
        assert!(!f.controller.is_suspended());

        // The start ends suspended, so the pending seek resumes at once.
        let resume_cb = f.take_status_cb();
        assert_eq!(Call::Resume(seek_time), *f.calls().last().expect("a call"));
        f.pipeline.borrow_mut().is_suspended = false;
        f.complete(resume_cb);
        assert!(f.seen.borrow().was_seeked);
        f.seen.borrow_mut().was_seeked = false;
        assert!(f.controller.is_stable());
        assert!(!f.controller.is_pipeline_suspended());
        assert!(!f.controller.is_suspended());
    }

    #[test]
    fn start_suspended_and_resume() {
        let f = Fixture::new();
        assert!(!f.controller.is_stable());
        let mut client = NullClient;
        f.controller.start(
            StartType::SuspendAfterMetadata,
            Rc::clone(&f.demuxer),
            &mut client,
            false,
            true,
        );
        let start_cb = f.take_status_cb();
        f.pipeline.borrow_mut().is_suspended = true;
        assert!(!f.controller.is_stable());
        assert!(!f.seen.borrow().was_started);
        f.complete(start_cb);
        {
            let mut seen = f.seen.borrow_mut();
            assert!(seen.was_started);
            assert!(seen.was_seeked);
            seen.was_started = false;
            seen.was_seeked = false;
        }
        assert!(!f.controller.is_stable());
        assert!(f.controller.is_pipeline_suspended());
        assert!(f.controller.is_suspended());

        f.pipeline.borrow_mut().is_suspended = false;
        let resume_cb = f.resume_pipeline();
        assert!(f.seen.borrow().was_resuming);
        assert!(!f.seen.borrow().was_resumed);
        f.complete(resume_cb);
        let seen = f.seen.borrow();
        assert!(seen.was_resumed);
        assert!(f.controller.is_stable());
        assert!(!seen.was_started);
        assert!(!seen.was_seeked);
    }

    #[test]
    fn suspend_resume() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline();
        f.complete(start_cb);
        {
            let mut seen = f.seen.borrow_mut();
            assert!(seen.was_started);
            assert!(seen.was_seeked);
            seen.was_started = false;
            seen.was_seeked = false;
        }

        let suspend_cb = f.suspend_pipeline();
        f.complete(suspend_cb);
        assert!(f.seen.borrow().was_suspended);
        assert!(!f.controller.is_stable());

        let resume_cb = f.resume_pipeline();
        assert!(f.seen.borrow().was_resuming);
        assert!(!f.seen.borrow().was_resumed);
        f.complete(resume_cb);
        let seen = f.seen.borrow();
        assert!(seen.was_resumed);
        assert!(f.controller.is_stable());
        assert!(!seen.was_started);
        assert!(!seen.was_seeked);
    }

    #[test]
    fn seek() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline();
        f.complete(start_cb);
        f.seen.borrow_mut().was_seeked = false;

        let seek_time = s(5);
        let seek_cb = f.seek_pipeline(seek_time);
        assert_eq!(
            vec![DemuxCall::StartWaitingForSeek(seek_time)],
            f.demux_calls()
        );
        assert!(!f.seen.borrow().was_seeked);
        f.complete(seek_cb);
        assert!(f.seen.borrow().was_seeked);
        assert!(f.controller.is_stable());
    }

    #[test]
    fn decoder_state_lost() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline();
        f.complete(start_cb);
        let current_media_time = s(7);
        f.pipeline.borrow_mut().media_time = current_media_time;
        f.controller.on_decoder_state_lost();
        assert_eq!(
            vec![DemuxCall::StartWaitingForSeek(current_media_time)],
            f.demux_calls()
        );
        assert!(f.calls().contains(&Call::Seek(current_media_time)));
    }

    #[test]
    fn decoder_state_lost_during_pending_seek() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline();
        f.complete(start_cb);
        let seek_time = s(5);
        let seek_cb = f.seek_pipeline(seek_time);
        f.clear_demux_calls();
        f.clear_calls();

        // The media time is not asked for while a seek is in progress, so no
        // new seek is made.
        f.pipeline.borrow_mut().media_time_calls = 0;
        f.controller.on_decoder_state_lost();
        assert_eq!(0, f.pipeline.borrow().media_time_calls);
        assert!(f.calls().is_empty());
        assert!(f.demux_calls().is_empty());
        f.complete(seek_cb);
    }

    #[test]
    fn suspend_resume_time() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline();
        f.complete(start_cb);
        let suspend_cb = f.suspend_pipeline();
        f.complete(suspend_cb);

        let seek_time = s(5);
        f.controller.seek(seek_time, true);
        let resume_cb = f.resume_pipeline();
        assert_eq!(seek_time, f.last_resume_time());
        f.complete(resume_cb);
    }

    #[test]
    fn suspend_resume_time_with_streaming_data() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline_with_streaming_data();
        f.complete(start_cb);
        let suspend_cb = f.suspend_pipeline();
        f.complete(suspend_cb);

        let seek_time = s(5);
        f.controller.seek(seek_time, true);
        let resume_cb = f.resume_pipeline();
        // A streaming source resumes at the start.
        assert_eq!(TimeDelta::ZERO, f.last_resume_time());
        f.complete(resume_cb);
    }

    #[test]
    fn seek_aborted() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline();
        f.complete(start_cb);

        let seek_time_1 = s(5);
        let seek_cb_1 = f.seek_pipeline(seek_time_1);
        assert_eq!(
            vec![DemuxCall::StartWaitingForSeek(seek_time_1)],
            f.demux_calls()
        );
        f.clear_demux_calls();

        let seek_time_2 = s(10);
        f.controller.seek(seek_time_2, true);
        assert_eq!(
            vec![DemuxCall::CancelPendingSeek(seek_time_2)],
            f.demux_calls()
        );
        f.clear_demux_calls();

        // Completing the first seek starts the second one.
        f.complete(seek_cb_1);
        assert_eq!(
            vec![DemuxCall::StartWaitingForSeek(seek_time_2)],
            f.demux_calls()
        );
        assert!(f.calls().contains(&Call::Seek(seek_time_2)));
    }

    #[test]
    fn pending_suspend() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline();
        f.complete(start_cb);

        let seek_time = s(5);
        let seek_cb = f.seek_pipeline(seek_time);
        f.controller.suspend();
        // The seek is cancelled, so the demuxer hears about it.
        assert_eq!(
            vec![
                DemuxCall::StartWaitingForSeek(seek_time),
                DemuxCall::CancelPendingSeek(seek_time),
            ],
            f.demux_calls()
        );
        f.clear_calls();

        f.complete(seek_cb);
        assert!(f.calls().contains(&Call::Suspend));
    }

    #[test]
    fn seek_merges_with_resume() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline();
        f.complete(start_cb);
        let suspend_cb = f.suspend_pipeline();
        f.complete(suspend_cb);
        f.seen.borrow_mut().was_seeked = false;

        let seek_time = s(5);
        f.controller.seek(seek_time, true);
        assert!(!f.seen.borrow().was_seeked);

        let resume_cb = f.resume_pipeline();
        assert_eq!(seek_time, f.last_resume_time());
        f.complete(resume_cb);
        assert!(f.seen.borrow().last_seeked_time_updated);
    }

    #[test]
    fn seek_merges_with_seek() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline();
        f.complete(start_cb);

        let seek_time_1 = s(5);
        let seek_cb_1 = f.seek_pipeline(seek_time_1);
        f.controller.seek(s(10), true);
        f.controller.seek(s(15), true);

        f.clear_calls();
        f.complete(seek_cb_1);
        assert!(f.calls().contains(&Call::Seek(s(15))));
        assert!(!f.calls().contains(&Call::Seek(s(10))));
    }

    #[test]
    fn seek_to_seek_time_elided() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline();
        f.complete(start_cb);

        let seek_time = s(5);
        let seek_cb_1 = f.seek_pipeline(seek_time);
        f.clear_demux_calls();
        f.controller.seek(seek_time, true);
        // A repeat of the seek in progress, on a static source, is elided.
        assert!(f.demux_calls().is_empty());
        assert!(f.calls().is_empty());
        f.complete(seek_cb_1);
        assert!(f.controller.is_stable());
    }

    #[test]
    fn seek_to_seek_time_not_elided() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline_with_dynamic_data();
        f.complete(start_cb);

        let seek_time = s(5);
        let seek_cb_1 = f.seek_pipeline(seek_time);
        f.controller.seek(seek_time, true);
        f.clear_calls();
        f.complete(seek_cb_1);
        assert!(f.calls().contains(&Call::Seek(seek_time)));
    }

    #[test]
    fn seek_to_seek_time_not_elided_after_cancel() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline();
        f.complete(start_cb);
        f.seen.borrow_mut().was_seeked = false;

        let seek_time_1 = s(5);
        let seek_cb_1 = f.seek_pipeline(seek_time_1);
        assert_eq!(
            vec![DemuxCall::StartWaitingForSeek(seek_time_1)],
            f.demux_calls()
        );
        f.clear_demux_calls();

        let seek_time_2 = s(10);
        f.controller.seek(seek_time_2, true);
        assert_eq!(
            vec![DemuxCall::CancelPendingSeek(seek_time_2)],
            f.demux_calls()
        );
        f.clear_demux_calls();

        // The seek to the first time is not elided, since it was cancelled.
        f.controller.seek(seek_time_1, true);
        assert!(f.demux_calls().is_empty());

        f.clear_calls();
        f.complete(seek_cb_1);
        assert_eq!(
            vec![DemuxCall::StartWaitingForSeek(seek_time_1)],
            f.demux_calls()
        );
        assert!(f.calls().contains(&Call::Seek(seek_time_1)));
        assert!(!f.seen.borrow().was_seeked);
        assert!(!f.controller.is_stable());
        assert!(f.controller.is_pending_seek());

        let seek_cb_2 = f.take_status_cb();
        f.complete(seek_cb_2);
        let seen = f.seen.borrow();
        assert!(seen.was_seeked);
        assert!(seen.last_seeked_time_updated);
        drop(seen);
        assert!(f.controller.is_stable());
        assert!(!f.controller.is_pending_seek());
    }

    #[test]
    fn seek_to_resume_time_not_elided_after_cancel() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline();
        f.complete(start_cb);
        let suspend_cb = f.suspend_pipeline();
        f.complete(suspend_cb);
        f.seen.borrow_mut().was_seeked = false;

        let seek_time_1 = s(5);
        f.controller.seek(seek_time_1, true);
        let resume_cb = f.resume_pipeline();
        assert_eq!(seek_time_1, f.last_resume_time());
        assert_eq!(
            vec![DemuxCall::StartWaitingForSeek(seek_time_1)],
            f.demux_calls()
        );
        f.clear_demux_calls();

        let seek_time_2 = s(10);
        f.controller.seek(seek_time_2, true);
        assert_eq!(
            vec![DemuxCall::CancelPendingSeek(seek_time_2)],
            f.demux_calls()
        );
        f.clear_demux_calls();

        f.controller.seek(seek_time_1, true);
        assert!(f.demux_calls().is_empty());

        f.clear_calls();
        f.complete(resume_cb);
        assert_eq!(
            vec![DemuxCall::StartWaitingForSeek(seek_time_1)],
            f.demux_calls()
        );
        assert!(f.calls().contains(&Call::Seek(seek_time_1)));
        assert!(!f.seen.borrow().was_seeked);
        assert!(!f.controller.is_stable());
        assert!(f.controller.is_pending_seek());

        let seek_cb = f.take_status_cb();
        f.complete(seek_cb);
        let seen = f.seen.borrow();
        assert!(seen.was_seeked);
        assert!(seen.last_seeked_time_updated);
        drop(seen);
        assert!(f.controller.is_stable());
        assert!(!f.controller.is_pending_seek());
    }

    #[test]
    fn video_track_change_while_suspending() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline();
        f.complete(start_cb);
        f.clear_calls();
        f.controller.suspend();
        f.controller.on_selected_video_track_changed(None);
        assert_eq!(vec![Call::Suspend], f.calls());
    }

    #[test]
    fn audio_track_change_while_suspending() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline();
        f.complete(start_cb);
        f.clear_calls();
        f.controller.suspend();
        f.controller.on_enabled_audio_tracks_changed(None);
        assert_eq!(vec![Call::Suspend], f.calls());
    }

    #[test]
    fn audio_track_change_during_video_track_change() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline();
        f.complete(start_cb);
        f.clear_calls();
        f.controller.on_selected_video_track_changed(None);
        assert_eq!(vec![Call::OnSelectedVideoTrackChanged(None)], f.calls());
        f.controller.on_enabled_audio_tracks_changed(None);

        // The video change completes, and the queued audio change starts.
        f.clear_calls();
        f.controller
            .fire_on_track_change_complete_for_testing(State::Playing);
        assert_eq!(vec![Call::OnEnabledAudioTracksChanged(None)], f.calls());

        f.clear_calls();
        f.controller
            .fire_on_track_change_complete_for_testing(State::Playing);
        assert!(f.calls().is_empty());
    }

    #[test]
    fn suspend_during_video_track_change() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline();
        f.complete(start_cb);
        f.clear_calls();
        f.seen.borrow_mut().was_resumed = false;
        f.controller.on_selected_video_track_changed(None);
        f.controller.suspend();
        assert_eq!(vec![Call::OnSelectedVideoTrackChanged(None)], f.calls());
        f.clear_calls();

        f.controller
            .fire_on_track_change_complete_for_testing(State::Playing);
        assert_eq!(vec![Call::Suspend], f.calls());
        assert!(!f.seen.borrow().was_resumed);
    }

    #[test]
    fn suspend_during_audio_track_change() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline();
        f.complete(start_cb);
        f.clear_calls();
        f.seen.borrow_mut().was_resumed = false;
        f.controller.on_enabled_audio_tracks_changed(None);
        f.controller.suspend();
        assert_eq!(vec![Call::OnEnabledAudioTracksChanged(None)], f.calls());
        f.clear_calls();

        f.controller
            .fire_on_track_change_complete_for_testing(State::Playing);
        assert_eq!(vec![Call::Suspend], f.calls());
        assert!(!f.seen.borrow().was_resumed);
    }

    #[test]
    fn resume_playback_during_switching_tracks_state() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline();
        f.complete(start_cb);
        let suspend_cb = f.suspend_pipeline();
        f.complete(suspend_cb);
        f.clear_calls();

        f.controller.on_selected_video_track_changed(None);
        f.controller.resume();
        assert_eq!(vec![Call::OnSelectedVideoTrackChanged(None)], f.calls());
        f.clear_calls();

        // The track change ends while suspended, so the pending resume runs.
        f.pipeline.borrow_mut().media_time = TimeDelta::ZERO;
        f.pipeline.borrow_mut().media_time_calls = 0;
        f.controller
            .fire_on_track_change_complete_for_testing(State::Suspended);
        assert_eq!(1, f.pipeline.borrow().media_time_calls);
        assert_eq!(
            1,
            f.calls()
                .iter()
                .filter(|c| matches!(c, Call::Resume(_)))
                .count()
        );
    }

    /// The resumed callback suspends the pipeline, and the pipeline completes
    /// that suspend at once. As in the C++, the suspended callback then follows
    /// the state after the resumed callback, so it runs for the nested suspend
    /// and once more for the outer call.
    #[test]
    fn suspend_completed_inside_resumed_callback() {
        let log = Rc::new(RefCell::new(PipelineLog::default()));
        let suspended_count = Rc::new(RefCell::new(0u32));
        let controller_slot: Rc<RefCell<Option<Weak<PipelineController<FakeDemuxer>>>>> =
            Rc::new(RefCell::new(None));

        let slot = Rc::clone(&controller_slot);
        let resumed_log = Rc::clone(&log);
        let suspended_counter = Rc::clone(&suspended_count);
        let controller = Rc::new(PipelineController::new(
            Box::new(FakePipeline {
                log: Rc::clone(&log),
            }),
            Rc::new(|_status: PipelineStatus| {}),
            Rc::new(|_time_updated: bool| {}),
            Rc::new(move || *suspended_counter.borrow_mut() += 1),
            Rc::new(|| {}),
            Rc::new(move || {
                let controller = slot.borrow().as_ref().and_then(Weak::upgrade);
                if let Some(controller) = controller {
                    controller.suspend();
                }
                let cb = resumed_log.borrow_mut().status_cbs.pop_front();
                if let Some(cb) = cb {
                    resumed_log.borrow_mut().is_suspended = true;
                    cb(ok());
                }
            }),
            Rc::new(|_status: PipelineStatus| panic!("unexpected pipeline error")),
        ));
        *controller_slot.borrow_mut() = Some(Rc::downgrade(&controller));

        let mut client = NullClient;
        controller.start(
            StartType::Normal,
            Rc::new(RefCell::new(FakeDemuxer::default())),
            &mut client,
            false,
            true,
        );
        let start_cb = log.borrow_mut().status_cbs.pop_front().expect("start");
        ok_cb(start_cb);

        controller.suspend();
        let suspend_cb = log.borrow_mut().status_cbs.pop_front().expect("suspend");
        log.borrow_mut().is_suspended = true;
        ok_cb(suspend_cb);
        assert_eq!(1, *suspended_count.borrow());
        *suspended_count.borrow_mut() = 0;

        controller.resume();
        let resume_cb = log.borrow_mut().status_cbs.pop_front().expect("resume");
        log.borrow_mut().is_suspended = false;
        ok_cb(resume_cb);

        assert_eq!(2, *suspended_count.borrow());
        assert!(controller.is_pipeline_suspended());
        assert!(controller.is_suspended());
    }

    /// Runs a pipeline callback with success.
    fn ok_cb(cb: PipelineStatusCallback) {
        cb(ok());
    }

    #[test]
    fn preserves_pitch() {
        let f = Fixture::new();
        let start_cb = f.start_pipeline();
        f.complete(start_cb);
        f.clear_calls();
        f.controller.set_preserves_pitch(false);
        assert_eq!(vec![Call::SetPreservesPitch(false)], f.calls());
        f.clear_calls();
        f.controller.set_preserves_pitch(true);
        assert_eq!(vec![Call::SetPreservesPitch(true)], f.calls());
    }
}
