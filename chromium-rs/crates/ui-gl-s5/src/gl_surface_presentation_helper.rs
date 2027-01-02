// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gl_surface_presentation_helper.h` and `.cc`: runs the presentation
//! callbacks of a GL surface, from the GPU timers, fences or EGL timestamps
//! of its swaps and the VSync of the display.
//!
//! The C++ class is used from one thread and keeps its state in members. Here
//! the state is in an `Rc<RefCell<...>>`, so that the tasks that the helper
//! posts hold a `Weak` and do not keep it alive. Presentation callbacks run
//! with no borrow of the state held, so they may call the helper again.
//!
//! The C++ asks for the current task runner, the GPU timing client of the
//! context and `GLFence::IsSupported()`, `GLFence::Create()` as globals. Here
//! the first two are in the [`PresentationEnvironment`] and the queue given to
//! [`GlSurfacePresentationHelper::new`], and the fence calls are in the same
//! trait.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use ui_gfx_s1::presentation_feedback::{flags, PresentationFeedback};
use ui_gfx_s1::vsync_provider::VSyncProvider;
use ui_gfx_s3::swap_result::SwapResult;
use ui_gl_s1::gl_context::{GlContext, GlSurface as ContextGlSurface};
use ui_gl_s1::gpu_timing::{GpuTimer, GpuTimingClient};
use ui_gl_s2::gl_surface::{as_weak_ptr, GlSurface, GlSurfaceWeakPtr, PresentationCallback};
use ui_gl_s3::gl_fence::GlFence;

/// The surface as the context sees it. The context takes the smaller
/// `GlSurface` trait of `ui-gl-s1`, which has the methods that it calls. Its
/// identity is the address of the surface.
struct ContextSurfaceBridge(Rc<dyn GlSurface>);

impl ContextGlSurface for ContextSurfaceBridge {
    fn is_offscreen(&self) -> bool {
        self.0.is_offscreen()
    }

    fn is_current(&self) -> bool {
        self.0.is_current()
    }

    fn on_make_current(&self, context: &GlContext) -> bool {
        self.0.on_make_current(context)
    }

    fn surface_id(&self) -> usize {
        Rc::as_ptr(&self.0) as *const () as usize
    }
}

/// The context-side handle of `surface`.
fn context_surface(surface: &Rc<dyn GlSurface>) -> Rc<dyn ContextGlSurface> {
    Rc::new(ContextSurfaceBridge(surface.clone()))
}

/// The GL and platform calls that the helper makes on the context and on the
/// fence support, which are globals in C++.
pub trait PresentationEnvironment {
    /// `context->CreateGPUTimingClient()`. `None` when the context has no
    /// timing client.
    fn create_gpu_timing_client(&self, context: &GlContext) -> Option<Rc<GpuTimingClient>>;

    /// `GLFence::IsSupported()`.
    fn fence_supported(&self) -> bool;

    /// `GLFence::Create()`: a fence for the commands issued so far.
    fn create_fence(&self) -> Option<Box<dyn GlFence>>;
}

/// `gl::GLSurfacePresentationHelper::ScopedSwapBuffers`: calls
/// `PreSwapBuffers` when made, and `PostSwapBuffers` with the result when
/// dropped.
pub struct ScopedSwapBuffers<'a> {
    helper: Option<&'a GlSurfacePresentationHelper>,
    result: SwapResult,
}

impl<'a> ScopedSwapBuffers<'a> {
    /// `ScopedSwapBuffers(helper, callback)`: the frame id is -1.
    pub fn new(
        helper: Option<&'a GlSurfacePresentationHelper>,
        callback: PresentationCallback,
    ) -> Self {
        Self::with_frame_id(helper, callback, -1)
    }

    /// `ScopedSwapBuffers(helper, callback, frame_id)`.
    pub fn with_frame_id(
        helper: Option<&'a GlSurfacePresentationHelper>,
        callback: PresentationCallback,
        frame_id: i32,
    ) -> Self {
        if let Some(helper) = helper {
            helper.pre_swap_buffers(callback, frame_id);
        }
        ScopedSwapBuffers {
            helper,
            result: SwapResult::SwapAck,
        }
    }

    pub fn set_result(&mut self, result: SwapResult) {
        self.result = result;
    }

    pub fn result(&self) -> SwapResult {
        self.result
    }
}

impl Drop for ScopedSwapBuffers<'_> {
    fn drop(&mut self) {
        if let Some(helper) = self.helper {
            helper.post_swap_buffers(self.result);
        }
    }
}

/// `GLSurfacePresentationHelper::Frame`: a swap that waits for its
/// presentation.
struct Frame {
    // GPU timer, if the context has timer queries.
    timer: Option<GpuTimer>,
    // CPU time at which `timer` was queued. The GPU can't execute the
    // timestamp query before it's issued, so a GPU timestamp earlier than this
    // indicates the GPU clock is out of sync with the CPU clock.
    timer_issue_time: TimeTicks,
    // GLFence is used only if gpu timers are not available.
    fence: Option<Box<dyn GlFence>>,
    frame_id: i32,
    // `None` once the callback has run.
    callback: Option<PresentationCallback>,
    result: SwapResult,
}

impl Frame {
    fn new(frame_id: i32, callback: PresentationCallback) -> Self {
        Frame {
            timer: None,
            timer_issue_time: TimeTicks::default(),
            fence: None,
            frame_id,
            callback: Some(callback),
            result: SwapResult::SwapAck,
        }
    }

    fn with_timer(timer: GpuTimer, callback: PresentationCallback) -> Self {
        Frame {
            timer: Some(timer),
            frame_id: -1,
            ..Frame::new(-1, callback)
        }
    }

    fn with_fence(fence: Box<dyn GlFence>, callback: PresentationCallback) -> Self {
        Frame {
            fence: Some(fence),
            ..Frame::new(-1, callback)
        }
    }

    /// `Frame::Destroy(has_context)`: releases the timer or the fence, and
    /// runs the callback with a failure.
    fn destroy(&mut self, clock: &dyn Clock, has_context: bool) {
        if let Some(timer) = self.timer.as_mut() {
            timer.destroy(has_context);
        } else if self.fence.is_some() {
            if has_context {
                self.fence = None;
            } else if let Some(fence) = self.fence.as_ref() {
                fence.invalidate();
            }
        }
        if let Some(callback) = self.callback.take() {
            callback(&PresentationFeedback::failure(clock));
        }
    }
}

struct State {
    queue: Rc<TaskQueue>,
    environment: Rc<dyn PresentationEnvironment>,
    vsync_provider: Option<Rc<dyn VSyncProvider>>,
    gl_context: Option<Rc<GlContext>>,
    surface: Option<GlSurfaceWeakPtr>,
    gpu_timing_client: Option<Rc<GpuTimingClient>>,
    pending_frames: VecDeque<Frame>,
    vsync_timebase: TimeTicks,
    vsync_interval: TimeDelta,
    check_pending_frame_scheduled: bool,
    gl_fence_supported: bool,
    // Whether the surface gave an EGL timestamp client. The client is looked
    // up from the surface when it is used.
    has_egl_timestamp_client: bool,
    update_vsync_pending: bool,
}

/// `gl::GLSurfacePresentationHelper`.
pub struct GlSurfacePresentationHelper {
    inner: Rc<RefCell<State>>,
}

impl GlSurfacePresentationHelper {
    /// Makes a helper that gets the VSync from `vsync_provider`, which may be
    /// `None`, and posts its tasks to `queue`.
    pub fn new(
        vsync_provider: Option<Rc<dyn VSyncProvider>>,
        queue: Rc<TaskQueue>,
        environment: Rc<dyn PresentationEnvironment>,
    ) -> Self {
        Self::make(State {
            queue,
            environment,
            vsync_provider,
            gl_context: None,
            surface: None,
            gpu_timing_client: None,
            pending_frames: VecDeque::new(),
            vsync_timebase: TimeTicks::default(),
            vsync_interval: TimeDelta::default(),
            check_pending_frame_scheduled: false,
            gl_fence_supported: false,
            has_egl_timestamp_client: false,
            update_vsync_pending: false,
        })
    }

    /// For using a fixed VSync provider: the VSync is `timebase` plus a
    /// multiple of `interval`.
    pub fn with_fixed_vsync(
        timebase: TimeTicks,
        interval: TimeDelta,
        queue: Rc<TaskQueue>,
        environment: Rc<dyn PresentationEnvironment>,
    ) -> Self {
        Self::make(State {
            queue,
            environment,
            vsync_provider: None,
            gl_context: None,
            surface: None,
            gpu_timing_client: None,
            pending_frames: VecDeque::new(),
            vsync_timebase: timebase,
            vsync_interval: interval,
            check_pending_frame_scheduled: false,
            gl_fence_supported: false,
            has_egl_timestamp_client: false,
            update_vsync_pending: false,
        })
    }

    fn make(state: State) -> Self {
        GlSurfacePresentationHelper {
            inner: Rc::new(RefCell::new(state)),
        }
    }

    /// `OnMakeCurrent(context, surface)`.
    ///
    /// # Panics
    ///
    /// Panics if the helper was made for another surface that is still
    /// current, as the `DCHECK` of C++ requires one surface only.
    pub fn on_make_current(&self, context: &Rc<GlContext>, surface: &Rc<dyn GlSurface>) {
        {
            let st = self.inner.borrow();
            let same_surface = st
                .surface
                .as_ref()
                .and_then(|weak| weak.get())
                .is_some_and(|current| Rc::ptr_eq(&current, surface));
            debug_assert!(same_surface || st.surface.as_ref().and_then(|w| w.get()).is_none());
            if st
                .gl_context
                .as_ref()
                .is_some_and(|c| Rc::ptr_eq(c, context))
            {
                return;
            }
        }

        let frames = {
            let mut st = self.inner.borrow_mut();
            st.surface = Some(as_weak_ptr(surface));
            // If context is changed, we assume SwapBuffers issued for previous
            // context will be discarded.
            st.gpu_timing_client = None;
            std::mem::take(&mut st.pending_frames)
        };
        let clock = self.clock();
        for mut frame in frames {
            frame.destroy(clock.as_ref(), false);
        }

        let environment = {
            let mut st = self.inner.borrow_mut();
            st.gl_context = Some(context.clone());
            st.environment.clone()
        };

        // Get an egl timestamp client. If there is one and EGL timestamps are
        // supported, there is no need to use a gpu timestamp client or fence.
        let egl_supported = surface
            .get_egl_timestamp_client()
            .map(|client| client.is_egl_timestamp_supported());
        if let Some(supported) = egl_supported {
            if supported {
                self.inner.borrow_mut().has_egl_timestamp_client = true;
                return;
            }
        }
        // (Also when the surface has a client that does not support EGL
        // timestamps, that client is dropped.)

        let timing_client = environment
            .create_gpu_timing_client(context)
            .filter(|client| client.is_available());
        // The GL fence is disabled on Android, and this helper is built for
        // Linux and ChromeOS, so the fence is checked here.
        let fence_supported = environment.fence_supported();
        let mut st = self.inner.borrow_mut();
        st.has_egl_timestamp_client = false;
        st.gpu_timing_client = timing_client;
        st.gl_fence_supported = fence_supported;
    }

    fn clock(&self) -> Rc<dyn Clock> {
        clock_of(&self.inner)
    }

    /// `PreSwapBuffers(callback, frame_id)`.
    pub fn pre_swap_buffers(&self, callback: PresentationCallback, frame_id: i32) {
        let mut st = self.inner.borrow_mut();
        if st.has_egl_timestamp_client {
            st.pending_frames.push_back(Frame::new(frame_id, callback));
        } else if let Some(client) = st.gpu_timing_client.clone() {
            let timer = client.create_gpu_timer(false /* prefer_elapsed_time */);
            let issue_time = st.queue.now_ticks();
            timer.query_time_stamp();
            let mut frame = Frame::with_timer(timer, callback);
            frame.timer_issue_time = issue_time;
            st.pending_frames.push_back(frame);
        } else if st.gl_fence_supported {
            let fence = st.environment.create_fence();
            let frame = match fence {
                Some(fence) => Frame::with_fence(fence, callback),
                None => Frame::new(-1, callback),
            };
            st.pending_frames.push_back(frame);
        } else {
            st.pending_frames.push_back(Frame::new(-1, callback));
        }
    }

    /// `PostSwapBuffers(result)`.
    ///
    /// # Panics
    ///
    /// Panics if there is no pending frame, as the `DCHECK` of C++ requires.
    pub fn post_swap_buffers(&self, result: SwapResult) {
        {
            let mut st = self.inner.borrow_mut();
            let frame = st.pending_frames.back_mut();
            let frame = frame.expect("PostSwapBuffers needs a pending frame");
            frame.result = result;
        }
        schedule_check_pending_frames(&self.inner, false /* align_with_next_vsync */);
    }

    /// `GetFrameTimestampInfoIfAvailable`: the presentation time of `frame`,
    /// if it is known. Returns false while the frame is not done.
    fn get_frame_timestamp_info_if_available(
        st: &State,
        frame: &Frame,
    ) -> Option<(TimeTicks, TimeDelta, TimeTicks, u32)> {
        let now = st.queue.now_ticks();
        let mut timestamp;
        let mut interval;
        let mut writes_done;
        let mut flags_out: u32;
        if st.has_egl_timestamp_client {
            let surface = st.surface.as_ref().and_then(|weak| weak.get())?;
            let client = surface.get_egl_timestamp_client()?;
            timestamp = TimeTicks::default();
            interval = TimeDelta::default();
            writes_done = TimeTicks::default();
            flags_out = 0;
            let result = client.get_frame_timestamp_info_if_available(
                &mut timestamp,
                &mut interval,
                &mut writes_done,
                &mut flags_out,
                frame.frame_id,
            );
            // Workaround null timestamp by setting it to TimeTicks::Now()
            // snapped to the next vsync interval.
            if result && timestamp.is_null() {
                timestamp = now;
                interval = st.vsync_interval;
                flags_out = 0;
                if st.vsync_interval != TimeDelta::ZERO {
                    timestamp =
                        snapped_to_next_tick(timestamp, st.vsync_timebase, st.vsync_interval);
                    flags_out = flags::VSYNC;
                }
            }
            if !result {
                return None;
            }
            return Some((timestamp, interval, writes_done, flags_out));
        } else if let Some(timer) = frame.timer.as_ref() {
            if !timer.is_available() {
                return None;
            }
            let (start, _end) = timer.get_start_end_timestamps();
            timestamp = TimeTicks::from_origin(TimeDelta::from_micros(start));
            // GPUTiming converts GPU timestamps to CPU time using an offset.
            // Some drivers drift apart from the timestamp queries, so a
            // timestamp outside [issue time, now] falls back to now, as for
            // fences.
            if timestamp < frame.timer_issue_time || timestamp > now {
                timestamp = now;
            }
        } else {
            let fence = frame.fence.as_ref()?;
            if !fence.has_completed() {
                return None;
            }
            timestamp = now;
        }

        // The logic that computes the final timestamp, interval and flags when
        // a timer or a fence is used.
        let fixed_vsync = st.vsync_provider.is_none();
        let hw_clock = st
            .vsync_provider
            .as_ref()
            .is_some_and(|provider| provider.is_hw_clock());
        interval = st.vsync_interval;
        flags_out = 0;
        writes_done = TimeTicks::default();
        if st.vsync_interval == TimeDelta::ZERO || fixed_vsync {
            // If VSync parameters are fixed or not available, we just run
            // presentation callbacks with timestamp from GPUTimers.
            return Some((timestamp, interval, writes_done, flags_out));
        } else if timestamp < st.vsync_timebase {
            // We got a VSync whose timestamp is after GPU finished rendering
            // this back buffer.
            flags_out = flags::VSYNC | flags::HW_COMPLETION;
            let delta = st.vsync_timebase - timestamp;
            if delta < st.vsync_interval {
                // The vsync_timebase_ is the closest VSync's timestamp after
                // the GPU finished rendering.
                timestamp = st.vsync_timebase;
                if hw_clock {
                    flags_out |= flags::HW_CLOCK;
                }
            } else {
                // The vsync_timebase_ isn't the closest VSync's timestamp after
                // the GPU finished rendering. Compute the closest VSync's
                // timestamp.
                timestamp = snapped_to_next_tick(timestamp, st.vsync_timebase, st.vsync_interval);
            }
        } else {
            // The vsync_timebase_ is earlier than timestamp: compute the next
            // VSync's timestamp and use it to run callback.
            timestamp = snapped_to_next_tick(timestamp, st.vsync_timebase, st.vsync_interval);
            flags_out = flags::VSYNC;
        }
        Some((timestamp, interval, writes_done, flags_out))
    }
}

/// `CheckPendingFrames()`: runs the presentation callbacks of the frames
/// that are done.
fn check_pending_frames(inner: &Rc<RefCell<State>>) {
    let queue = inner.borrow().queue.clone();
    let clock: Rc<dyn Clock> = Rc::new(queue.as_ref().clone());

    // Update the VSync parameters from a provider that answers at once.
    {
        let mut st = inner.borrow_mut();
        let provider = st.vsync_provider.clone();
        if let Some(provider) = provider {
            if provider.support_get_vsync_parameters_if_available() {
                let mut timebase = TimeTicks::default();
                let mut interval = TimeDelta::default();
                if provider.get_vsync_parameters_if_available(&mut timebase, &mut interval) {
                    st.vsync_timebase = timebase;
                    st.vsync_interval = interval;
                } else {
                    st.vsync_timebase = TimeTicks::default();
                    st.vsync_interval = TimeDelta::default();
                }
            }
        }
    }

    if inner.borrow().pending_frames.is_empty() {
        return;
    }

    let (context, surface) = {
        let st = inner.borrow();
        (
            st.gl_context.clone(),
            st.surface.as_ref().and_then(|w| w.get()),
        )
    };
    let made_current = match (context.as_ref(), surface.as_ref()) {
        (Some(context), Some(surface)) => context.make_current(&context_surface(surface)),
        _ => false,
    };
    if !made_current {
        let frames = {
            let mut st = inner.borrow_mut();
            st.gl_context = None;
            st.has_egl_timestamp_client = false;
            st.gpu_timing_client = None;
            std::mem::take(&mut st.pending_frames)
        };
        for mut frame in frames {
            frame.destroy(clock.as_ref(), false);
        }
        return;
    }

    let (disjoint_occurred, no_timing) = {
        let st = inner.borrow();
        let disjoint = st
            .gpu_timing_client
            .as_ref()
            .is_some_and(|client| client.check_and_reset_timer_errors());
        let no_timing = !st.has_egl_timestamp_client
            && st.gpu_timing_client.is_none()
            && !st.gl_fence_supported;
        (disjoint, no_timing)
    };
    if disjoint_occurred || no_timing {
        // If EGLTimestamps, GPUTimer and GLFence are not available or a
        // disjoint occurred, compute the next VSync's timestamp and use it
        // to run the presentation callbacks.
        let (timestamp, vsync_flags, interval) = {
            let st = inner.borrow();
            let mut timestamp = st.queue.now_ticks();
            let mut vsync_flags = 0;
            if st.vsync_interval != TimeDelta::ZERO {
                timestamp = snapped_to_next_tick(timestamp, st.vsync_timebase, st.vsync_interval);
                vsync_flags = flags::VSYNC;
            }
            (timestamp, vsync_flags, st.vsync_interval)
        };
        let feedback = PresentationFeedback::new(timestamp, interval, vsync_flags);
        let frames: Vec<Frame> = {
            let mut st = inner.borrow_mut();
            std::mem::take(&mut st.pending_frames).into()
        };
        for mut frame in frames {
            if let Some(timer) = frame.timer.as_mut() {
                timer.destroy(true /* has_context */);
            }
            let result = frame.result;
            if let Some(callback) = frame.callback.take() {
                if result == SwapResult::SwapAck {
                    callback(&feedback);
                } else {
                    callback(&PresentationFeedback::failure(clock.as_ref()));
                }
            }
        }
    }

    loop {
        // Take the front frame out, so that the callback runs without a
        // borrow of the state.
        let (mut frame, ready) = {
            let mut st = inner.borrow_mut();
            let front = match st.pending_frames.pop_front() {
                Some(front) => front,
                None => break,
            };
            if front.result != SwapResult::SwapAck {
                (front, None)
            } else {
                let info =
                    GlSurfacePresentationHelper::get_frame_timestamp_info_if_available(&st, &front);
                match info {
                    Some(info) => (front, Some(info)),
                    None => {
                        // Not done yet: keep it at the front.
                        st.pending_frames.push_front(front);
                        break;
                    }
                }
            }
        };
        match ready {
            None => {
                // The frame has failed to swap.
                if let Some(timer) = frame.timer.as_mut() {
                    timer.destroy(true /* has_context */);
                }
                if let Some(callback) = frame.callback.take() {
                    callback(&PresentationFeedback::failure(clock.as_ref()));
                }
            }
            Some((timestamp, interval, writes_done, vsync_flags)) => {
                if let Some(timer) = frame.timer.as_mut() {
                    timer.destroy(true /* has_context */);
                }
                let mut feedback = PresentationFeedback::new(timestamp, interval, vsync_flags);
                feedback.writes_done_timestamp = writes_done;
                if let Some(callback) = frame.callback.take() {
                    callback(&feedback);
                }
            }
        }
    }

    if !inner.borrow().pending_frames.is_empty() {
        schedule_check_pending_frames(inner, true /* align_with_next_vsync */);
    }
}

/// `ScheduleCheckPendingFrames(align_with_next_vsync)`.
fn schedule_check_pending_frames(inner: &Rc<RefCell<State>>, align_with_next_vsync: bool) {
    // Always get the VSync parameters to minimize clock-skew in
    // vsync_timebase_.
    let mut vsync_provider_schedules_check = false;
    let provider_request = {
        let mut st = inner.borrow_mut();
        match st.vsync_provider.clone() {
            Some(provider)
                if !provider.support_get_vsync_parameters_if_available()
                    && !st.update_vsync_pending =>
            {
                st.update_vsync_pending = true;
                vsync_provider_schedules_check =
                    !st.check_pending_frame_scheduled && !align_with_next_vsync;
                Some(provider)
            }
            _ => None,
        }
    };
    if let Some(provider) = provider_request {
        let weak = Rc::downgrade(inner);
        let should_check = vsync_provider_schedules_check;
        provider.get_vsync_parameters(Box::new(move |timebase, interval| {
            update_vsync_callback(&weak, should_check, timebase, interval);
        }));
    }

    {
        let mut st = inner.borrow_mut();
        if st.check_pending_frame_scheduled {
            return;
        }
        st.check_pending_frame_scheduled = true;
    }

    if vsync_provider_schedules_check {
        return;
    }

    let weak = Rc::downgrade(inner);
    if !align_with_next_vsync {
        let queue = inner.borrow().queue.clone();
        queue.post(move || check_pending_frames_callback(&weak));
        return;
    }

    // If the vsync provider cannot notify us of the next VSync
    // asynchronously, compute the next VSync time and post a delayed task
    // so we can check the VSync later.
    let (queue, delay) = {
        let st = inner.borrow();
        let interval = if st.vsync_interval == TimeDelta::ZERO {
            TimeDelta::from_micros(1_000_000 / 60)
        } else {
            st.vsync_interval
        };
        let now = st.queue.now_ticks();
        let next_vsync = snapped_to_next_tick(now, st.vsync_timebase, interval);
        (st.queue.clone(), next_vsync - now)
    };
    queue.post_delayed(delay, move || check_pending_frames_callback(&weak));
}

impl Drop for GlSurfacePresentationHelper {
    fn drop(&mut self) {
        // Discard the pending frames and run their presentation callbacks with
        // an empty feedback.
        let has_context = {
            let st = self.inner.borrow();
            let surface = st.surface.as_ref().and_then(|w| w.get());
            match st.gl_context.as_ref() {
                Some(context) => {
                    let bridged = surface.as_ref().map(context_surface);
                    context.is_current(bridged.as_ref())
                }
                None => false,
            }
        };
        let frames: Vec<Frame> = {
            let mut st = self.inner.borrow_mut();
            std::mem::take(&mut st.pending_frames).into()
        };
        let clock = self.clock();
        for mut frame in frames {
            frame.destroy(clock.as_ref(), has_context);
        }
    }
}

/// The shared state as a helper, for the steps that need it.
fn clock_of(inner: &Rc<RefCell<State>>) -> Rc<dyn Clock> {
    let queue: TaskQueue = inner.borrow().queue.as_ref().clone();
    Rc::new(queue)
}

/// `CheckPendingFramesCallback`, run by a posted task.
fn check_pending_frames_callback(weak: &Weak<RefCell<State>>) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    {
        let mut st = inner.borrow_mut();
        debug_assert!(st.check_pending_frame_scheduled);
        st.check_pending_frame_scheduled = false;
    }
    check_pending_frames(&inner);
}

/// `UpdateVSyncCallback`, run by the VSync provider.
fn update_vsync_callback(
    weak: &Weak<RefCell<State>>,
    should_check_pending_frames: bool,
    timebase: TimeTicks,
    interval: TimeDelta,
) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    {
        let mut st = inner.borrow_mut();
        debug_assert!(st.update_vsync_pending);
        st.update_vsync_pending = false;
        st.vsync_timebase = timebase;
        st.vsync_interval = interval;
        if should_check_pending_frames {
            debug_assert!(st.check_pending_frame_scheduled);
            st.check_pending_frame_scheduled = false;
        }
    }
    if should_check_pending_frames {
        check_pending_frames(&inner);
    }
}

/// `base::TimeTicks::SnappedToNextTick(tick_phase, tick_interval)` of `this`.
fn snapped_to_next_tick(
    this: TimeTicks,
    tick_phase: TimeTicks,
    tick_interval: TimeDelta,
) -> TimeTicks {
    // The offset from `this` to the next multiple of `tick_interval` after
    // `tick_phase`, possibly negative if in the past.
    let interval_micros = tick_interval.in_micros();
    let mut interval_offset_micros = (tick_phase - this).in_micros() % interval_micros;
    // If `this` is exactly on the interval, don't adjust. Otherwise, if
    // `tick_phase` was in the past, adjust forward to the next tick after
    // `this`.
    if interval_offset_micros != 0 && tick_phase < this {
        interval_offset_micros += interval_micros;
    }
    this + TimeDelta::from_micros(interval_offset_micros)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapping_matches_the_tick_grid() {
        let phase = TimeTicks::from_origin(TimeDelta::from_micros(1000));
        let interval = TimeDelta::from_micros(100);
        // On the grid: unchanged.
        let on = TimeTicks::from_origin(TimeDelta::from_micros(1300));
        assert_eq!(on, snapped_to_next_tick(on, phase, interval));
        // Between ticks: the next tick.
        let between = TimeTicks::from_origin(TimeDelta::from_micros(1250));
        assert_eq!(
            TimeTicks::from_origin(TimeDelta::from_micros(1300)),
            snapped_to_next_tick(between, phase, interval)
        );
        // Before the phase: the next tick is the phase itself.
        let before = TimeTicks::from_origin(TimeDelta::from_micros(950));
        assert_eq!(
            TimeTicks::from_origin(TimeDelta::from_micros(1000)),
            snapped_to_next_tick(before, phase, interval)
        );
    }
}

/// `gl_surface_presentation_helper_unittest.cc`: `UsesGPUTimestamp` and
/// `GPUTimestampClockDrift`. The C++ GL mock, context stub and surface stub are
/// fakes here. The GPU timer queries use the fake GL of `gpu_timing_unittest.cc`.
/// The sleeps of the C++ test are moves of the mock clock of the task queue.
#[cfg(test)]
mod gpu_timestamp_tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::{BTreeMap, BTreeSet};

    use chromium_base::command_line::CommandLine;
    use ui_gfx_s1::extension_set::ExtensionSet;
    use ui_gfx_s1::frame_data::FrameData;
    use ui_gfx_s1::geometry::Size;
    use ui_gl_s1::gl_bindings::{DriverGlBindings, GlApi, GlGetProcAddressProc, RealGlApi};
    use ui_gl_s1::gl_context::{GlContextImpl, GlImplementation, GlPlatform, OwnedExtensions};
    use ui_gl_s1::gl_surface_format::GlSurfaceFormat;
    use ui_gl_s1::gl_version_info::GlVersionInfo;
    use ui_gl_s1::gpu_timing::{create_gpu_timing, GpuTimingGl, GpuTimingImpl};
    use ui_gl_s2::gl_surface::GlSurfaceBase;

    /// The C++ `base::Time::kNanosecondsPerMicrosecond`.
    const NANOSECONDS_PER_MICROSECOND: i64 = 1000;

    /// What a query recorded, as `GPUTimingFake::QueryResult` does.
    #[derive(Clone, Copy)]
    enum FakeResult {
        TimeStamp { value: i64 },
        Elapsed { begin: i64, value: i64 },
    }

    /// The fake GL of `GPUTimingFake`: the GL time moves with the fake CPU time,
    /// plus the offset set by `SetCPUGLOffset`, and the queries record the GL time
    /// when they run.
    struct FakeGl {
        fake_cpu_time: Rc<Cell<i64>>,
        current_gl_time: Cell<i64>,
        gl_cpu_time_offset: Cell<i64>,
        next_query_id: Cell<u32>,
        allocated_queries: RefCell<BTreeSet<u32>>,
        query_results: RefCell<BTreeMap<u32, FakeResult>>,
        current_elapsed: RefCell<Option<(u32, i64)>>,
    }

    impl FakeGl {
        fn new(fake_cpu_time: Rc<Cell<i64>>) -> Self {
            Self {
                fake_cpu_time,
                current_gl_time: Cell::new(0),
                gl_cpu_time_offset: Cell::new(0),
                next_query_id: Cell::new(23),
                allocated_queries: RefCell::new(BTreeSet::new()),
                query_results: RefCell::new(BTreeMap::new()),
                current_elapsed: RefCell::new(None),
            }
        }

        /// `SetCPUGLOffset`.
        fn set_cpu_gl_offset(&self, offset: i64) {
            self.gl_cpu_time_offset.set(offset);
        }

        /// `SetCurrentCPUTime`: the CPU time moves, and the GL time moves with it.
        fn set_current_cpu_time(&self, current_time: i64) {
            self.fake_cpu_time.set(current_time);
            self.current_gl_time
                .set((current_time + self.gl_cpu_time_offset.get()) * NANOSECONDS_PER_MICROSECOND);
        }
    }

    impl GpuTimingGl for FakeGl {
        fn gen_query(&self) -> u32 {
            let id = self.next_query_id.get();
            self.next_query_id.set(id + 1);
            self.allocated_queries.borrow_mut().insert(id);
            id
        }

        fn delete_query(&self, id: u32) {
            self.allocated_queries.borrow_mut().remove(&id);
            self.query_results.borrow_mut().remove(&id);
            let mut elapsed = self.current_elapsed.borrow_mut();
            if elapsed.is_some_and(|(query_id, _)| query_id == id) {
                *elapsed = None;
            }
        }

        fn begin_time_elapsed_query(&self, id: u32) {
            *self.current_elapsed.borrow_mut() = Some((id, self.current_gl_time.get()));
        }

        fn end_time_elapsed_query(&self) {
            if let Some((id, begin)) = self.current_elapsed.borrow_mut().take() {
                let value = self.current_gl_time.get();
                self.query_results
                    .borrow_mut()
                    .insert(id, FakeResult::Elapsed { begin, value });
            }
        }

        fn query_counter_timestamp(&self, id: u32) {
            let value = self.current_gl_time.get();
            self.query_results
                .borrow_mut()
                .insert(id, FakeResult::TimeStamp { value });
        }

        fn query_result_available(&self, id: u32) -> bool {
            match self.query_results.borrow().get(&id) {
                Some(FakeResult::TimeStamp { value }) | Some(FakeResult::Elapsed { value, .. }) => {
                    *value <= self.current_gl_time.get()
                }
                None => false,
            }
        }

        fn query_result_nanoseconds(&self, id: u32) -> u64 {
            match self.query_results.borrow().get(&id) {
                Some(FakeResult::TimeStamp { value }) => *value as u64,
                Some(FakeResult::Elapsed { begin, value }) => value.wrapping_sub(*begin) as u64,
                None => 0,
            }
        }

        fn query_timestamp_bits(&self) -> i32 {
            64
        }

        fn gpu_disjoint(&self) -> i32 {
            0
        }

        fn gpu_timestamp_nanoseconds(&self) -> i64 {
            self.current_gl_time.get()
        }
    }

    /// The environment of the helper: its GPU timing client is the timing state
    /// of the fake context. No fence is supported, as in the C++ fixture's
    /// `GLFence::IsSupported()` on a stub.
    struct FakeEnvironment {
        timing: Rc<GpuTimingImpl>,
    }

    impl PresentationEnvironment for FakeEnvironment {
        fn create_gpu_timing_client(&self, _context: &GlContext) -> Option<Rc<GpuTimingClient>> {
            Some(self.timing.create_gpu_timing_client())
        }

        fn fence_supported(&self) -> bool {
            false
        }

        fn create_fence(&self) -> Option<Box<dyn GlFence>> {
            None
        }
    }

    /// `GLSurfaceStub`: an offscreen surface.
    struct FakeSurface {
        base: GlSurfaceBase,
    }

    impl GlSurface for FakeSurface {
        fn surface_base(&self) -> &GlSurfaceBase {
            &self.base
        }

        fn destroy(&self) {}

        fn is_offscreen(&self) -> bool {
            true
        }

        fn swap_buffers(&self, callback: PresentationCallback, _data: FrameData) -> SwapResult {
            // The tests call the helper directly, so a swap is not made here.
            drop(callback);
            SwapResult::SwapAck
        }

        fn get_size(&self) -> Size {
            Size::new(1, 1)
        }

        fn get_handle(&self) -> Option<usize> {
            None
        }

        fn get_format(&self) -> GlSurfaceFormat {
            GlSurfaceFormat::default()
        }
    }

    /// The driver bindings do nothing.
    struct FakeDriver;

    impl DriverGlBindings for FakeDriver {
        fn initialize_static_bindings(&self, _get_proc_address: GlGetProcAddressProc) {}

        fn initialize_dynamic_bindings(
            &self,
            _get_proc_address: GlGetProcAddressProc,
            _version: &GlVersionInfo,
            _extensions: &ExtensionSet<'_>,
        ) {
        }

        fn clear_bindings(&self) {}
    }

    /// A real API that reports no version, so that the context has no version
    /// info. The helper does not read it.
    struct FakeRealApi;

    impl GlApi for FakeRealApi {
        fn get_string(&self, _name: u32) -> Option<String> {
            None
        }

        fn current_extensions_string(&self) -> String {
            String::new()
        }

        fn get_integerv(&self, _name: u32) -> i32 {
            0
        }

        fn pixel_storei(&self, _name: u32, _value: i32) {}
    }

    impl RealGlApi for FakeRealApi {
        fn set_disabled_extensions(&self, _disabled: &str) {}

        fn initialize(&self, _driver: &dyn DriverGlBindings) {}

        fn clear_cached_gl_extensions(&self) {}

        fn set_version(&self, _version: GlVersionInfo) {}
    }

    struct FakePlatform {
        command_line: CommandLine,
    }

    impl GlPlatform for FakePlatform {
        fn command_line(&self) -> &CommandLine {
            &self.command_line
        }

        fn get_gl_proc_address(&self) -> GlGetProcAddressProc {
            |_name| None
        }

        fn create_driver(&self) -> Box<dyn DriverGlBindings> {
            Box::new(FakeDriver)
        }

        fn create_real_gl_api(&self) -> Rc<dyn RealGlApi> {
            Rc::new(FakeRealApi)
        }

        fn create_trace_api(&self, api: Box<dyn GlApi>) -> Box<dyn GlApi> {
            api
        }

        fn create_log_api(&self, api: Box<dyn GlApi>) -> Box<dyn GlApi> {
            api
        }

        fn current_implementation(&self) -> GlImplementation {
            GlImplementation::MockGl
        }

        fn record_boolean_histogram(&self, _name: &str, _sample: bool) {}
    }

    /// The platform part of the context: it makes the context current by the
    /// base class's own work, and reports a handle.
    struct FakeImpl;

    impl GlContextImpl for FakeImpl {
        fn release_current(
            &self,
            _context: &GlContext,
            _surface: Option<&Rc<dyn ContextGlSurface>>,
        ) {
        }

        fn is_current(
            &self,
            context: &GlContext,
            _surface: Option<&Rc<dyn ContextGlSurface>>,
        ) -> bool {
            GlContext::get_current()
                .is_some_and(|current| std::ptr::eq(Rc::as_ptr(&current), context))
        }

        fn get_handle(&self, _context: &GlContext) -> Option<usize> {
            Some(1)
        }

        fn get_extensions(&self, _context: &GlContext) -> OwnedExtensions {
            ["GL_EXT_disjoint_timer_query".to_owned()]
                .into_iter()
                .collect()
        }

        fn reset_extensions(&self, _context: &GlContext) {}

        fn make_current_impl(
            &self,
            context: &GlContext,
            surface: &Rc<dyn ContextGlSurface>,
        ) -> bool {
            context.set_current(Some(surface));
            true
        }

        fn initialize_impl(
            &self,
            _context: &GlContext,
            _compatible_surface: &Rc<dyn ContextGlSurface>,
            _attribs: &ui_gl_s1::gl_context::GlContextAttribs,
        ) -> bool {
            true
        }
    }

    fn now_micros(queue: &TaskQueue) -> i64 {
        queue.now_ticks().since_origin().in_micros()
    }

    /// The C++ fixture of `GLSurfacePresentationHelperTest`.
    struct Fixture {
        // Dropped first, so that the helper drops its weak pointer to the
        // surface before the surface itself.
        helper: GlSurfacePresentationHelper,
        feedback: Rc<Cell<Option<PresentationFeedback>>>,
        gl: Rc<FakeGl>,
        queue: TaskQueue,
        context: Rc<GlContext>,
        surface: Rc<dyn GlSurface>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let gl = Rc::new(FakeGl::new(Rc::new(Cell::new(0))));
            gl.set_current_cpu_time(now_micros(&queue));
            let timing = create_gpu_timing(
                Rc::clone(&gl) as Rc<dyn GpuTimingGl>,
                Rc::new(queue.clone()) as Rc<dyn Clock>,
                true,
                true,
            );
            // GPUTiming is shared by all clients of the context, so the helper's
            // timing uses the fake CPU clock too.
            let fake_cpu_time = Rc::clone(&gl.fake_cpu_time);
            timing.set_cpu_time_for_testing(Rc::new(move || fake_cpu_time.get()));

            let platform: Rc<dyn GlPlatform> = Rc::new(FakePlatform {
                command_line: CommandLine::from_argv(["test"]),
            });
            let context = GlContext::new(None, platform, Box::new(FakeImpl));
            let surface: Rc<dyn GlSurface> = Rc::new(FakeSurface {
                base: GlSurfaceBase::new(),
            });
            assert!(context.make_current(&context_surface(&surface)));

            let helper = GlSurfacePresentationHelper::new(
                None,
                Rc::new(queue.clone()),
                Rc::new(FakeEnvironment { timing }),
            );
            helper.on_make_current(&context, &surface);
            Self {
                helper,
                feedback: Rc::new(Cell::new(None)),
                gl,
                queue,
                context,
                surface,
            }
        }

        /// `base::TimeTicks::Now()` of the test.
        fn now(&self) -> TimeTicks {
            self.queue.now_ticks()
        }

        /// The first half of `Swap(gpu_time)`: the GPU runs the timestamp query
        /// at `gpu_time`, which is a CPU time in microseconds.
        fn pre_swap(&self, gpu_time_micros: i64) {
            self.gl.set_current_cpu_time(gpu_time_micros);
            self.feedback.set(None);
            let sink = Rc::clone(&self.feedback);
            self.helper.pre_swap_buffers(
                Box::new(move |feedback: &PresentationFeedback| sink.set(Some(*feedback))),
                -1,
            );
        }

        /// The C++ `WaitForFeedback()`, with the `PostSwapBuffers` of `Swap`. The
        /// sleep of 5 ms is a move of the mock clock, made before the check is
        /// posted, so the check runs after the CPU time is set to now.
        fn wait_for_feedback(&self) {
            self.queue.fast_forward_by(TimeDelta::from_micros(5_000));
            self.gl.set_current_cpu_time(now_micros(&self.queue));
            self.helper.post_swap_buffers(SwapResult::SwapAck);
            self.queue.run_until_idle();
            assert!(
                self.feedback.get().is_some(),
                "the presentation callback did not run"
            );
        }

        fn feedback(&self) -> PresentationFeedback {
            self.feedback.get().expect("the presentation callback ran")
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            self.context.release_current(None);
            let _ = (&self.surface, &self.gl);
        }
    }

    /// When the GPU and CPU clocks agree, the GPU timestamp is reported as-is.
    #[test]
    fn uses_gpu_timestamp() {
        let fixture = Fixture::new();
        let gpu_time = fixture.now() + TimeDelta::from_micros(1_000);
        fixture.pre_swap(gpu_time.since_origin().in_micros());
        fixture.wait_for_feedback();

        let feedback = fixture.feedback();
        assert!(!feedback.failed());
        assert_eq!(gpu_time, feedback.timestamp);
    }

    /// With a GL clock that drifts from the CPU clock, the reported timestamp is
    /// still within [swap, now].
    #[test]
    fn gpu_timestamp_clock_drift() {
        let fixture = Fixture::new();
        let swap_time = fixture.now();
        fixture.pre_swap(
            (swap_time + TimeDelta::from_micros(1_000))
                .since_origin()
                .in_micros(),
        );

        // GL_TIMESTAMP now reads 100ms ahead of the clock used by the query.
        fixture.gl.set_cpu_gl_offset(100_000);
        fixture.wait_for_feedback();

        let feedback = fixture.feedback();
        assert!(!feedback.failed());
        assert!(feedback.timestamp >= swap_time);
        assert!(feedback.timestamp <= fixture.now());
    }
}
