// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/pipewire_capture_stream.h` and `.cc`.
//!
//! [`PipewireCaptureStream`] wraps one PipeWire capture stream that represents
//! a logical monitor. The C++ class runs its frame callbacks on another thread
//! and posts them back to its own sequence. Here the sequence is a
//! [`TaskQueue`] of `chromium-base`, which is single-threaded and has mock
//! time. The idle frame timer and the resolution restore timer are tasks of
//! that queue, and each timer keeps its task so that it can be reset.
//!
//! The webrtc screen-cast stream is behind the trait [`ScreenCastStream`], as
//! in the C++ seam. The real `DefaultScreenCastStream`, which wraps
//! `webrtc::SharedScreenCastStream`, is not ported: webrtc is not in the source
//! tree. The stream is always given by the caller.
//!
//! The C++ `WeakPtr`s of the class are `Weak` pointers to its shared state,
//! and the state is in an `Rc<RefCell<_>>`. A borrow of that state is never
//! held while a callback runs, since callbacks may call back into the stream.
//!
//! See the crate documentation for the differences from the C++.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::{CallbackList, Subscription};
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use remoting_host_s1::webrtc_types::{
    DesktopSize, DesktopVector, ScreenId, FULL_DESKTOP_SCREEN_ID,
};
use remoting_host_s5::linux::capture_stream::{CaptureStream, CursorObserver};

use crate::pipewire_mouse_cursor_capturer::MouseCursor as CursorImage;

/// `webrtc::kInvalidScreenId`. Its value (-1) is taken from the webrtc header,
/// which is not in the source tree, and it is not compared.
pub const INVALID_SCREEN_ID: ScreenId = -1;

/// `webrtc::DesktopCapturer::Result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureResult {
    Success,
    ErrorPermanent,
    ErrorTemporary,
}

/// `webrtc::DesktopRect`: the rectangle from `left` to `right` and from `top`
/// to `bottom`, with the right and bottom edges excluded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct DesktopRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl DesktopRect {
    /// `DesktopRect::MakeXYWH()`. The edges are saturated, where the C++ adds
    /// the two values.
    pub fn make_xywh(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            left: x,
            top: y,
            right: x.saturating_add(width),
            bottom: y.saturating_add(height),
        }
    }

    /// `DesktopRect::MakeLTRB()`.
    pub fn make_ltrb(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// `DesktopRect::MakeSize()`: the rectangle at the origin of `size`.
    pub fn make_size(size: DesktopSize) -> Self {
        Self::make_xywh(0, 0, size.width(), size.height())
    }

    pub fn left(&self) -> i32 {
        self.left
    }

    pub fn top(&self) -> i32 {
        self.top
    }

    pub fn right(&self) -> i32 {
        self.right
    }

    pub fn bottom(&self) -> i32 {
        self.bottom
    }

    /// `is_empty()`: the left edge is not left of the right edge, or the top
    /// edge is not above the bottom edge.
    pub fn is_empty(&self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }
}

/// `webrtc::DesktopRegion`, for the damage of a frame. The rectangles are kept
/// as they were given, so [`DesktopRegion::equals`] compares them in order. The
/// webrtc region merges them, which this port does not do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DesktopRegion {
    rects: Vec<DesktopRect>,
}

impl DesktopRegion {
    /// `DesktopRegion()`: an empty region.
    pub fn new() -> Self {
        Self::default()
    }

    /// `DesktopRegion(rect)`.
    pub fn from_rect(rect: DesktopRect) -> Self {
        let mut region = Self::new();
        region.set_rect(rect);
        region
    }

    /// `SetRect()`: the region becomes `rect`, or is empty if `rect` is empty.
    pub fn set_rect(&mut self, rect: DesktopRect) {
        self.clear();
        if !rect.is_empty() {
            self.rects.push(rect);
        }
    }

    /// `Clear()`.
    pub fn clear(&mut self) {
        self.rects.clear();
    }

    /// `is_empty()`.
    pub fn is_empty(&self) -> bool {
        self.rects.is_empty()
    }

    /// The rectangles of the region, as `DesktopRegion::Iterator` gives them.
    pub fn rects(&self) -> &[DesktopRect] {
        &self.rects
    }

    /// `Equals()`, on the rectangles as they were given.
    pub fn equals(&self, other: &DesktopRegion) -> bool {
        self == other
    }
}

/// `webrtc::DesktopFrame`, without its pixels. The pixel buffer is not used by
/// the logic of this file, which only reads the size and the damage region,
/// and it is passed on unchanged. This frame has the size and the damage only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopFrame {
    size: DesktopSize,
    updated_region: DesktopRegion,
}

impl DesktopFrame {
    /// `BasicDesktopFrame(size)`: the damage region starts empty.
    pub fn new(size: DesktopSize) -> Self {
        Self {
            size,
            updated_region: DesktopRegion::new(),
        }
    }

    /// `size()`.
    pub fn size(&self) -> DesktopSize {
        self.size
    }

    /// `updated_region()`.
    pub fn updated_region(&self) -> &DesktopRegion {
        &self.updated_region
    }

    /// `mutable_updated_region()`.
    pub fn mutable_updated_region(&mut self) -> &mut DesktopRegion {
        &mut self.updated_region
    }
}

/// `webrtc::MouseCursor`, as the stream returns it. It is the cursor of the
/// mouse capturer, with no pixels.
pub type MouseCursor = CursorImage<()>;

/// `webrtc::SharedMemoryFactory`. Its interface is not ported: this file only
/// passes the factory on to the stream.
pub trait SharedMemoryFactory {}

/// `webrtc::DesktopCapturer::Callback`: receives each captured frame. It is
/// called on the sequence of the stream, and it may call back into the stream.
pub trait DesktopCapturerCallback {
    /// `OnFrameCaptureStart()`.
    fn on_frame_capture_start(&self);

    /// `OnCaptureResult()`. The frame is `None` on an error.
    fn on_capture_result(&self, result: CaptureResult, frame: Option<Box<DesktopFrame>>);
}

/// `webrtc::SharedScreenCastStream::Observer`. Every method does nothing by
/// default, as the C++ proxy does for the ones it does not use.
pub trait SharedScreenCastStreamObserver {
    /// `OnCursorPositionChanged()`.
    fn on_cursor_position_changed(&self) {}

    /// `OnCursorShapeChanged()`.
    fn on_cursor_shape_changed(&self) {}

    /// `OnDesktopFrameChanged()`.
    fn on_desktop_frame_changed(&self) {}

    /// `OnFailedToProcessBuffer()`.
    fn on_failed_to_process_buffer(&self) {}

    /// `OnBufferCorruptedMetadata()`.
    fn on_buffer_corrupted_metadata(&self) {}

    /// `OnBufferCorruptedData()`.
    fn on_buffer_corrupted_data(&self) {}

    /// `OnEmptyBuffer()`.
    fn on_empty_buffer(&self) {}

    /// `OnStreamConfigured()`.
    fn on_stream_configured(&self) {}

    /// `OnFrameRateChanged()`.
    fn on_frame_rate_changed(&self, _frame_rate: u32) {}

    /// `OnFormatChanged()`.
    fn on_format_changed(
        &self,
        _format: u32,
        _width: u32,
        _height: u32,
        _frame_rate: u32,
        _modifier: u64,
    ) {
    }
}

/// `PipewireCaptureStream::ScreenCastStream`: the seam around
/// `webrtc::SharedScreenCastStream`, so that tests can run the class without a
/// PipeWire daemon. The C++ class is the nested class of the same name.
pub trait ScreenCastStream {
    /// `StartScreenCastStream()`. `callback` must outlive active capture, until
    /// [`ScreenCastStream::stop_screen_cast_stream`] or the stream is dropped.
    fn start_screen_cast_stream(
        &mut self,
        stream_node_id: u32,
        fd: i32,
        width: u32,
        height: u32,
        is_cursor_embedded: bool,
        callback: Rc<dyn DesktopCapturerCallback>,
    ) -> bool;

    /// `StopScreenCastStream()`.
    fn stop_screen_cast_stream(&mut self);

    /// `UpdateScreenCastStreamResolution()`.
    fn update_screen_cast_stream_resolution(&mut self, width: u32, height: u32);

    /// `UpdateScreenCastStreamFrameRate()`.
    fn update_screen_cast_stream_frame_rate(&mut self, frame_rate: u32);

    /// `SetUseDamageRegion()`.
    fn set_use_damage_region(&mut self, use_damage_region: bool);

    /// `SetObserver()`. `None` clears the observer.
    fn set_observer(&mut self, observer: Option<Rc<dyn SharedScreenCastStreamObserver>>);

    /// `SetSharedMemoryFactory()`.
    fn set_shared_memory_factory(&mut self, shared_memory_factory: Box<dyn SharedMemoryFactory>);

    /// `CaptureFrame()`: the latest frame, if there is one. It does not capture
    /// a new frame.
    fn capture_frame(&mut self) -> Option<Box<DesktopFrame>>;

    /// `CaptureCursor()`.
    fn capture_cursor(&mut self) -> Option<Box<MouseCursor>>;

    /// `CaptureCursorPosition()`.
    fn capture_cursor_position(&mut self) -> Option<DesktopVector>;
}

/// `PipewireCaptureStream::FrameRateUpdateMode`. The C++ nested enum is a
/// module-level enum here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameRateUpdateMode {
    /// Forward frame-rate updates directly to PipeWire.
    InPlace,
    /// Briefly adjust the stream width by 2px, so that GNOME Mutter recreates
    /// the virtual monitor CRTC mode with the updated refresh rate.
    ResolutionBounce,
}

/// `PipewireCaptureStream::FrameRateChangeCallback`: called before PipeWire
/// renegotiates the frame rate. `expected_resolution` is `None` for an in-place
/// update.
pub type FrameRateChangeCallback = Rc<dyn Fn(ScreenId, Option<DesktopSize>)>;

/// `kIdleFrameInterval`.
const IDLE_FRAME_INTERVAL: TimeDelta = TimeDelta::from_secs(1);
/// `kResolutionRestoreFallbackDelay`: the restore after a bounce, if PipeWire
/// does not confirm the bounce format.
const RESOLUTION_RESTORE_FALLBACK_DELAY: TimeDelta = TimeDelta::from_millis(500);
/// `kBounceFilterMaxDuration`.
const BOUNCE_FILTER_MAX_DURATION: TimeDelta = TimeDelta::from_secs(2);
/// `kBounceWidthDelta`.
const BOUNCE_WIDTH_DELTA: i32 = 2;
/// `kDefaultFrameRate`, as the webrtc stream starts at 60 FPS.
const DEFAULT_FRAME_RATE: u32 = 60;

/// `ComputeBounceResolution()`: the width is 2px smaller, or 2px larger if it
/// is 2px or less.
fn compute_bounce_resolution(resolution: DesktopSize) -> DesktopSize {
    let temp_width = if resolution.width() > BOUNCE_WIDTH_DELTA {
        resolution.width() - BOUNCE_WIDTH_DELTA
    } else {
        resolution.width().saturating_add(BOUNCE_WIDTH_DELTA)
    };
    DesktopSize::new(temp_width, resolution.height())
}

/// `PipewireCaptureStream::CompositorMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CompositorMode {
    resolution: DesktopSize,
    frame_rate: u32,
}

/// What a cursor observer is told: the C++ `OnCursorPositionChanged()` or
/// `OnCursorShapeChanged()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CursorEvent {
    Position,
    Shape,
}

/// The timers of the C++ class. A one-shot timer forgets its task when it
/// fires, and a retaining one keeps it, so that [`Timer::reset`] can run it
/// again.
#[derive(Default)]
struct TimerState {
    delay: TimeDelta,
    task: Option<Rc<dyn Fn()>>,
    scheduled: Option<TaskId>,
}

/// `base::OneShotTimer` or `base::RetainingOneShotTimer`, as tasks of a
/// [`TaskQueue`].
struct Timer {
    queue: TaskQueue,
    retaining: bool,
    state: Rc<RefCell<TimerState>>,
}

impl Timer {
    fn new(queue: TaskQueue, retaining: bool) -> Self {
        Self {
            queue,
            retaining,
            state: Rc::new(RefCell::new(TimerState::default())),
        }
    }

    /// `Start()`: runs `task` after `delay`, and keeps it for [`Timer::reset`].
    fn start(&mut self, delay: TimeDelta, task: Rc<dyn Fn()>) {
        self.stop();
        {
            let mut state = self.state.borrow_mut();
            state.delay = delay;
            state.task = Some(task);
        }
        self.schedule(delay);
    }

    /// `Reset()`: runs the task again after the delay of `start()`, from now.
    /// Nothing happens if the timer has no task.
    fn reset(&mut self) {
        let (task_set, delay) = {
            let state = self.state.borrow();
            (state.task.is_some(), state.delay)
        };
        if !task_set {
            return;
        }
        self.stop();
        self.schedule(delay);
    }

    /// `Stop()`: the task does not run. A retaining timer keeps its task.
    fn stop(&mut self) {
        let scheduled = self.state.borrow_mut().scheduled.take();
        if let Some(id) = scheduled {
            self.queue.cancel(id);
        }
    }

    fn schedule(&mut self, delay: TimeDelta) {
        let state = Rc::clone(&self.state);
        let retaining = self.retaining;
        let id = self.queue.post_delayed(delay, move || {
            let task = {
                let mut state = state.borrow_mut();
                state.scheduled = None;
                if retaining {
                    state.task.clone()
                } else {
                    state.task.take()
                }
            };
            if let Some(task) = task {
                task();
            }
        });
        self.state.borrow_mut().scheduled = Some(id);
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The state of the class that the callback proxy and the timers reach through
/// a `Weak`.
type Shared = Rc<RefCell<Inner>>;

/// `PipewireCaptureStream`'s members.
struct Inner {
    /// The sequence that runs the callbacks and the timers.
    queue: TaskQueue,
    /// The `WeakPtr` of this state, for the timers and the proxy.
    self_weak: Weak<RefCell<Inner>>,
    /// Set when the owning [`PipewireCaptureStream`] is dropped.
    owner_dropped: bool,

    frame_rate_update_mode: FrameRateUpdateMode,
    on_frame_rate_change: Option<FrameRateChangeCallback>,

    pipewire_fd: i32,
    pipewire_node: u32,

    resolution: DesktopSize,
    max_frame_rate: u32,
    /// Workaround state for dynamic frame-rate changes on virtual monitors.
    compositor_mode: Option<CompositorMode>,
    bounce_resolution: Option<DesktopSize>,
    bounce_format_observed: bool,
    /// Set once PipeWire confirms the restored target format.
    restored_format_observed: bool,
    pending_resolution_restore: bool,
    /// The time the target resolution was requested; null when no recovery
    /// deadline is armed.
    bounce_restore_requested_time: TimeTicks,
    resolution_restore_timer: Timer,
    video_capture_started: bool,

    idle_frame_timer: Timer,

    capture_session_token: i32,
    callback_session_token: i32,

    mapping_id: String,
    screen_id: ScreenId,
    /// The callback that receives the frames. It is a `WeakPtr` in C++, and a
    /// `None` here is a null one.
    callback: Option<Weak<dyn DesktopCapturerCallback>>,
    callback_proxy: Rc<CallbackProxy>,
    stream: Box<dyn ScreenCastStream>,
    /// The cursor observers. Each subscription is an entry of this list.
    cursor_observers: Rc<CallbackList<CursorEvent>>,
    is_capturing_frame: bool,
    should_mark_current_frame_dirty: bool,
}

impl Inner {
    /// `CaptureStream::CursorObserver`'s list is an entry of
    /// `cursor_observers`. Returns the callback of the live one, if any.
    fn live_callback(&self) -> Option<Rc<dyn DesktopCapturerCallback>> {
        self.callback.as_ref()?.upgrade()
    }

    /// `ShouldBounceResolutionForFrameRate()`.
    fn should_bounce_resolution_for_frame_rate(&self) -> bool {
        self.frame_rate_update_mode == FrameRateUpdateMode::ResolutionBounce
            && !self.resolution.is_empty()
            && self.compositor_mode.is_some_and(|mode| {
                mode.frame_rate != self.max_frame_rate && mode.resolution.equals(&self.resolution)
            })
    }

    /// `BeginResolutionBounce()`.
    fn begin_resolution_bounce(&mut self) {
        let bounce = compute_bounce_resolution(self.resolution);
        self.bounce_resolution = Some(bounce);
        self.bounce_format_observed = false;
        self.restored_format_observed = false;
        self.pending_resolution_restore = true;
        self.stream
            .update_screen_cast_stream_resolution(bounce.width() as u32, bounce.height() as u32);
        self.start_resolution_restore_timer();
    }

    /// `CancelResolutionBounce()`.
    fn cancel_resolution_bounce(&mut self, clear_bounce_resolution: bool) {
        self.resolution_restore_timer.stop();
        self.pending_resolution_restore = false;
        self.restored_format_observed = false;
        if clear_bounce_resolution {
            self.bounce_resolution = None;
            self.bounce_format_observed = false;
            self.bounce_restore_requested_time = TimeTicks::default();
        } else if self.bounce_resolution.is_some() {
            self.bounce_restore_requested_time = self.queue.now_ticks();
        }
    }

    /// `StartResolutionRestoreTimer()`.
    fn start_resolution_restore_timer(&mut self) {
        let weak = self.self_weak.clone();
        self.resolution_restore_timer.start(
            RESOLUTION_RESTORE_FALLBACK_DELAY,
            Rc::new(move || {
                if let Some(shared) = weak.upgrade() {
                    restore_resolution_after_frame_rate_change(&shared, false);
                }
            }),
        );
    }

    /// `ShouldDropBounceFrame()`. If bounce-sized frames continue past the
    /// deadline, the filter is cleared and the frame is not dropped.
    fn should_drop_bounce_frame(&mut self, frame: &DesktopFrame) -> bool {
        let Some(bounce) = self.bounce_resolution else {
            return false;
        };
        if !frame.size().equals(&bounce) {
            return false;
        }
        if !self.pending_resolution_restore
            && !self.bounce_restore_requested_time.is_null()
            && self.queue.now_ticks() - self.bounce_restore_requested_time
                >= BOUNCE_FILTER_MAX_DURATION
        {
            // With the target format confirmed, only the cached frame is stale,
            // and the compositor mode is still known. Otherwise the refresh
            // rate is unknown.
            if !self.restored_format_observed {
                if let Some(mode) = self.compositor_mode.as_mut() {
                    mode.frame_rate = 0;
                }
            }
            self.cancel_resolution_bounce(true);
            self.should_mark_current_frame_dirty = true;
            return false;
        }
        true
    }
}

/// `PipewireCaptureStream::CallbackProxy`: receives the callbacks of the
/// stream, and posts them to the sequence of the capture stream.
struct CallbackProxy {
    queue: TaskQueue,
    parent: Weak<RefCell<Inner>>,
    /// The state that the C++ `lock_` guards.
    state: RefCell<ProxyState>,
}

#[derive(Default)]
struct ProxyState {
    stream_active: bool,
    callbacks_enabled: bool,
    capture_session_token: i32,
    callback_session_token: i32,
    negotiated_frame_rate: Option<u32>,
}

impl CallbackProxy {
    fn new(parent: Weak<RefCell<Inner>>, queue: TaskQueue) -> Self {
        Self {
            queue,
            parent,
            state: RefCell::new(ProxyState::default()),
        }
    }

    /// Posts `task` to the sequence, to run on the capture stream if it is
    /// still alive.
    fn post(&self, task: impl FnOnce(&Shared) + 'static) {
        let parent = self.parent.clone();
        self.queue.post(move || {
            if let Some(shared) = parent.upgrade() {
                task(&shared);
            }
        });
    }

    fn start_stream(&self, capture_session_token: i32) {
        let mut state = self.state.borrow_mut();
        state.stream_active = true;
        state.capture_session_token = capture_session_token;
        state.negotiated_frame_rate = None;
    }

    fn stop_stream(&self) {
        let mut state = self.state.borrow_mut();
        state.stream_active = false;
        state.negotiated_frame_rate = None;
    }

    fn set_callbacks_enabled(&self, enabled: bool, callback_session_token: i32) {
        let mut state = self.state.borrow_mut();
        state.callbacks_enabled = enabled;
        state.callback_session_token = callback_session_token;
    }
}

impl DesktopCapturerCallback for CallbackProxy {
    fn on_frame_capture_start(&self) {
        let (ok, capture, callback) = {
            let state = self.state.borrow();
            (
                state.stream_active && state.callbacks_enabled,
                state.capture_session_token,
                state.callback_session_token,
            )
        };
        if !ok {
            return;
        }
        self.post(move |shared| frame_capture_start(shared, capture, callback));
    }

    fn on_capture_result(&self, result: CaptureResult, frame: Option<Box<DesktopFrame>>) {
        let (ok, capture, callback) = {
            let state = self.state.borrow();
            (
                state.stream_active && state.callbacks_enabled,
                state.capture_session_token,
                state.callback_session_token,
            )
        };
        if !ok {
            return;
        }
        self.post(move |shared| capture_result(shared, capture, callback, result, frame));
    }
}

impl SharedScreenCastStreamObserver for CallbackProxy {
    fn on_cursor_position_changed(&self) {
        let (ok, capture) = {
            let state = self.state.borrow();
            (state.stream_active, state.capture_session_token)
        };
        if ok {
            self.post(move |shared| cursor_position_changed(shared, capture));
        }
    }

    fn on_cursor_shape_changed(&self) {
        let (ok, capture) = {
            let state = self.state.borrow();
            (state.stream_active, state.capture_session_token)
        };
        if ok {
            self.post(move |shared| cursor_shape_changed(shared, capture));
        }
    }

    fn on_desktop_frame_changed(&self) {}

    fn on_failed_to_process_buffer(&self) {}

    fn on_buffer_corrupted_metadata(&self) {}

    fn on_buffer_corrupted_data(&self) {}

    fn on_empty_buffer(&self) {}

    fn on_stream_configured(&self) {}

    fn on_frame_rate_changed(&self, frame_rate: u32) {
        let mut state = self.state.borrow_mut();
        if !state.stream_active {
            return;
        }
        state.negotiated_frame_rate = (frame_rate > 0).then_some(frame_rate);
    }

    fn on_format_changed(
        &self,
        _format: u32,
        width: u32,
        height: u32,
        frame_rate: u32,
        _modifier: u64,
    ) {
        let (capture, effective_frame_rate) = {
            let mut state = self.state.borrow_mut();
            if !state.stream_active {
                return;
            }
            let mut effective = state.negotiated_frame_rate.take();
            if effective.is_none() && frame_rate > 0 {
                effective = Some(frame_rate);
            }
            (state.capture_session_token, effective)
        };
        let size = DesktopSize::new(width as i32, height as i32);
        self.post(move |shared| stream_format_changed(shared, capture, size, effective_frame_rate));
    }
}

/// `PipewireCaptureStream`: a PipeWire capture stream for one logical monitor.
///
/// Its methods are the `CaptureStream` trait. A value of this type owns the
/// state. The cursor observers get a view of the stream, which does not stop
/// the capture when it is dropped.
pub struct PipewireCaptureStream {
    inner: Shared,
    /// The mapping ID of the stream. It is kept here, not in `inner`, since
    /// [`CaptureStream::mapping_id`] returns a borrow of it.
    mapping_id: String,
    /// False for the views that the cursor observers get.
    is_owner: bool,
}

impl PipewireCaptureStream {
    /// `PipewireCaptureStream(mode, on_frame_rate_change)` with the stream and
    /// the sequence given. The C++ constructor makes a `DefaultScreenCastStream`
    /// and uses the current sequence, which is not ported.
    ///
    /// The stream gets this stream as its observer.
    pub fn new(
        queue: TaskQueue,
        mut stream: Box<dyn ScreenCastStream>,
        frame_rate_update_mode: FrameRateUpdateMode,
        on_frame_rate_change: Option<FrameRateChangeCallback>,
    ) -> Self {
        let inner = Rc::new_cyclic(|weak: &Weak<RefCell<Inner>>| {
            let callback_proxy = Rc::new(CallbackProxy::new(weak.clone(), queue.clone()));
            let observer: Rc<dyn SharedScreenCastStreamObserver> = callback_proxy.clone();
            stream.set_observer(Some(observer));
            RefCell::new(Inner {
                queue: queue.clone(),
                self_weak: weak.clone(),
                owner_dropped: false,
                frame_rate_update_mode,
                on_frame_rate_change,
                pipewire_fd: INVALID_PIPEWIRE_FD,
                pipewire_node: 0,
                resolution: DesktopSize::default(),
                max_frame_rate: DEFAULT_FRAME_RATE,
                compositor_mode: None,
                bounce_resolution: None,
                bounce_format_observed: false,
                restored_format_observed: false,
                pending_resolution_restore: false,
                bounce_restore_requested_time: TimeTicks::default(),
                resolution_restore_timer: Timer::new(queue.clone(), false),
                video_capture_started: false,
                idle_frame_timer: Timer::new(queue.clone(), true),
                capture_session_token: 0,
                callback_session_token: 0,
                mapping_id: String::new(),
                screen_id: INVALID_SCREEN_ID,
                callback: None,
                callback_proxy,
                stream,
                cursor_observers: Rc::new(CallbackList::default()),
                is_capturing_frame: false,
                should_mark_current_frame_dirty: false,
            })
        });
        Self {
            inner,
            mapping_id: String::new(),
            is_owner: true,
        }
    }

    /// `CreateForTesting()`: the same as [`PipewireCaptureStream::new`].
    pub fn create_for_testing(
        queue: TaskQueue,
        stream: Box<dyn ScreenCastStream>,
        frame_rate_update_mode: FrameRateUpdateMode,
        on_frame_rate_change: Option<FrameRateChangeCallback>,
    ) -> Self {
        Self::new(queue, stream, frame_rate_update_mode, on_frame_rate_change)
    }

    /// A view of this stream for the cursor observers. It does not own the
    /// state: dropping it does not stop the capture.
    fn view(shared: &Shared) -> Self {
        let mapping_id = shared.borrow().mapping_id.clone();
        Self {
            inner: Rc::clone(shared),
            mapping_id,
            is_owner: false,
        }
    }
}

/// `kInvalidPipeWireFd`, as used by [`CaptureStream::set_pipewire_stream_default`].
const INVALID_PIPEWIRE_FD: i32 = remoting_host_s5::linux::capture_stream::INVALID_PIPEWIRE_FD;

impl Drop for PipewireCaptureStream {
    /// `~PipewireCaptureStream()`: stops the capture, then clears the observer
    /// of the stream.
    fn drop(&mut self) {
        if !self.is_owner {
            return;
        }
        stop_video_capture(&self.inner);
        let mut inner = self.inner.borrow_mut();
        inner.stream.set_observer(None);
        inner.owner_dropped = true;
    }
}

/// `SetCallback()`. A callback that is null, or dead, disables the frames. The
/// stream may be called back from the callback, as the C++ is, so this takes
/// the shared state and holds no borrow while the callback runs.
fn set_callback(shared: &Shared, callback: Weak<dyn DesktopCapturerCallback>) {
    {
        let mut inner = shared.borrow_mut();
        inner.callback = Some(callback);
        inner.callback_session_token += 1;
        inner.is_capturing_frame = false;
        let token = inner.callback_session_token;
        inner.callback_proxy.set_callbacks_enabled(false, token);
        if inner.live_callback().is_none() {
            inner.idle_frame_timer.stop();
            return;
        }
    }
    // The latest frame is recaptured before the proxy is enabled, since
    // enabling it starts the frames again.
    recapture_latest_frame_as_dirty(shared);
    // The callback may have deleted the stream, or set a null callback.
    if owner_gone(shared) {
        return;
    }
    let mut inner = shared.borrow_mut();
    if inner.live_callback().is_some() {
        if inner.video_capture_started {
            inner.idle_frame_timer.reset();
        }
        let token = inner.callback_session_token;
        inner.callback_proxy.set_callbacks_enabled(true, token);
    }
}

/// `StartVideoCapture()`.
fn start_video_capture(shared: &Shared) {
    let (should_bounce, initial_size, notify) = {
        let mut inner = shared.borrow_mut();
        if inner.video_capture_started {
            return;
        }
        inner.capture_session_token += 1;
        let token = inner.capture_session_token;
        inner.callback_proxy.start_stream(token);
        let should_bounce = inner.should_bounce_resolution_for_frame_rate();
        let rate_changed_since_last_start = inner
            .compositor_mode
            .is_some_and(|mode| mode.frame_rate != inner.max_frame_rate);
        let initial_size = if should_bounce {
            compute_bounce_resolution(inner.resolution)
        } else {
            inner.resolution
        };
        let notify = rate_changed_since_last_start
            .then(|| (!inner.resolution.is_empty()).then_some(inner.resolution));
        (should_bounce, initial_size, notify)
    };
    if let Some(expected) = notify {
        notify_frame_rate_change(shared, expected);
    }
    let started = {
        let mut inner = shared.borrow_mut();
        let node = inner.pipewire_node;
        let fd = inner.pipewire_fd;
        let proxy: Rc<dyn DesktopCapturerCallback> = inner.callback_proxy.clone();
        inner.stream.start_screen_cast_stream(
            node,
            fd,
            initial_size.width() as u32,
            initial_size.height() as u32,
            false,
            proxy,
        )
    };
    let mut inner = shared.borrow_mut();
    if !started {
        // "Failed to start PipeWire screencast stream."
        inner.capture_session_token += 1;
        inner.callback_proxy.stop_stream();
        inner.stream.stop_screen_cast_stream();
        return;
    }
    inner.video_capture_started = true;
    inner.should_mark_current_frame_dirty = true;
    if should_bounce {
        inner.bounce_resolution = Some(initial_size);
        inner.bounce_format_observed = false;
        inner.pending_resolution_restore = true;
        inner.start_resolution_restore_timer();
    } else {
        inner.compositor_mode = Some(CompositorMode {
            resolution: inner.resolution,
            frame_rate: inner.max_frame_rate,
        });
    }
    let weak = inner.self_weak.clone();
    inner.idle_frame_timer.start(
        IDLE_FRAME_INTERVAL,
        Rc::new(move || {
            if let Some(shared) = weak.upgrade() {
                on_idle_frame_timer(&shared);
            }
        }),
    );
}

/// `StopVideoCapture()`.
fn stop_video_capture(shared: &Shared) {
    let mut inner = shared.borrow_mut();
    if !inner.video_capture_started {
        return;
    }
    inner.idle_frame_timer.stop();
    inner.cancel_resolution_bounce(true);
    inner.capture_session_token += 1;
    inner.callback_proxy.stop_stream();
    inner.stream.stop_screen_cast_stream();
    inner.is_capturing_frame = false;
    inner.video_capture_started = false;
}

/// `NotifyFrameRateChange()`. The callback runs with no borrow held.
fn notify_frame_rate_change(shared: &Shared, expected_resolution: Option<DesktopSize>) {
    let (callback, screen_id) = {
        let inner = shared.borrow();
        (inner.on_frame_rate_change.clone(), inner.screen_id)
    };
    if screen_id != INVALID_SCREEN_ID && screen_id != FULL_DESKTOP_SCREEN_ID {
        if let Some(callback) = callback {
            callback(screen_id, expected_resolution);
        }
    }
}

/// `RestoreResolutionAfterFrameRateChange()`.
fn restore_resolution_after_frame_rate_change(shared: &Shared, bounce_confirmed: bool) {
    restore_resolution_locked(&mut shared.borrow_mut(), bounce_confirmed);
}

/// `RestoreResolutionAfterFrameRateChange()` for a caller that holds the
/// borrow of the state.
fn restore_resolution_locked(inner: &mut Inner, bounce_confirmed: bool) {
    inner.resolution_restore_timer.stop();
    if !inner.pending_resolution_restore {
        return;
    }
    inner.pending_resolution_restore = false;
    if inner.video_capture_started && !inner.resolution.is_empty() {
        inner.bounce_restore_requested_time = inner.queue.now_ticks();
        let resolution = inner.resolution;
        inner.stream.update_screen_cast_stream_resolution(
            resolution.width() as u32,
            resolution.height() as u32,
        );
        if bounce_confirmed {
            inner.compositor_mode = Some(CompositorMode {
                resolution,
                frame_rate: inner.max_frame_rate,
            });
        } else if let Some(mode) = inner.compositor_mode.as_mut() {
            // Mutter may not have applied the requested rate, so the rate is
            // unknown (0). A revert to the earlier rate then still bounces.
            mode.frame_rate = 0;
        }
    }
}

/// `RecaptureLatestFrameAsDirty()`.
fn recapture_latest_frame_as_dirty(shared: &Shared) {
    let (stream_token, callback_token) = {
        let mut inner = shared.borrow_mut();
        if !inner.video_capture_started || inner.live_callback().is_none() {
            return;
        }
        if inner.is_capturing_frame {
            inner.should_mark_current_frame_dirty = true;
            return;
        }
        (inner.capture_session_token, inner.callback_session_token)
    };
    frame_capture_start(shared, stream_token, callback_token);
    // The callback may have deleted the stream, or changed the session.
    if owner_gone(shared) || !tokens_match(shared, stream_token, callback_token) {
        return;
    }
    // CaptureFrame() returns the latest frame, not a new one.
    let frame = shared.borrow_mut().stream.capture_frame();
    match frame {
        Some(mut frame) => {
            let rect = DesktopRect::make_size(frame.size());
            frame.mutable_updated_region().set_rect(rect);
            capture_result(
                shared,
                stream_token,
                callback_token,
                CaptureResult::Success,
                Some(frame),
            );
        }
        None => capture_result(
            shared,
            stream_token,
            callback_token,
            CaptureResult::ErrorTemporary,
            None,
        ),
    }
}

/// True if the owning stream was dropped, which is the C++ `!self`.
fn owner_gone(shared: &Shared) -> bool {
    shared.borrow().owner_dropped
}

fn tokens_match(shared: &Shared, capture: i32, callback: i32) -> bool {
    let inner = shared.borrow();
    inner.capture_session_token == capture && inner.callback_session_token == callback
}

/// `OnFrameCaptureStart()`, the stream method that the proxy posts.
fn frame_capture_start(shared: &Shared, capture: i32, callback: i32) {
    let live = {
        let mut inner = shared.borrow_mut();
        if capture != inner.capture_session_token || callback != inner.callback_session_token {
            return;
        }
        inner.is_capturing_frame = true;
        inner.live_callback()
    };
    if let Some(live) = live {
        live.on_frame_capture_start();
    }
}

/// `OnCaptureResult()`, the stream method that the proxy posts.
fn capture_result(
    shared: &Shared,
    capture: i32,
    callback: i32,
    mut result: CaptureResult,
    mut frame: Option<Box<DesktopFrame>>,
) {
    let live = {
        let mut inner = shared.borrow_mut();
        if capture != inner.capture_session_token || callback != inner.callback_session_token {
            return;
        }
        inner.is_capturing_frame = false;

        let drop_frame = match frame.as_deref() {
            Some(frame) => inner.should_drop_bounce_frame(frame),
            None => false,
        };
        if drop_frame {
            // The damage of the dropped frame is lost, so the next frame is
            // marked fully dirty. The restore is driven by the format change,
            // not by frames.
            inner.should_mark_current_frame_dirty = true;
            result = CaptureResult::ErrorTemporary;
            frame = None;
        } else if frame.is_some() && inner.restored_format_observed {
            // The first non-bounce frame since the restored format was
            // confirmed, so no cached bounce frame remains.
            inner.cancel_resolution_bounce(true);
        }

        if let Some(frame) = frame.as_mut() {
            if !inner.should_mark_current_frame_dirty {
                // A region outside the frame is invalid, so the entire frame is
                // marked dirty.
                let size = frame.size();
                let outside = frame.updated_region().rects().iter().any(|rect| {
                    rect.left() < 0
                        || rect.top() < 0
                        || rect.right() > size.width()
                        || rect.bottom() > size.height()
                });
                if outside {
                    inner.should_mark_current_frame_dirty = true;
                }
            }
            if inner.should_mark_current_frame_dirty {
                let rect = DesktopRect::make_size(frame.size());
                frame.mutable_updated_region().set_rect(rect);
                inner.should_mark_current_frame_dirty = false;
            }
        }

        let live = inner.live_callback();
        if inner.video_capture_started && live.is_some() {
            inner.idle_frame_timer.reset();
        }
        live
    };
    if let Some(live) = live {
        live.on_capture_result(result, frame);
    }
}

/// `OnIdleFrameTimer()`: sends an empty frame when nothing else arrives.
fn on_idle_frame_timer(shared: &Shared) {
    let (frame, capture, callback) = {
        let mut inner = shared.borrow_mut();
        if !inner.video_capture_started
            || inner.live_callback().is_none()
            || inner.is_capturing_frame
        {
            return;
        }
        if inner.pending_resolution_restore {
            inner.idle_frame_timer.reset();
            return;
        }
        let Some(mut frame) = inner.stream.capture_frame() else {
            return;
        };
        if inner.should_drop_bounce_frame(&frame) {
            inner.idle_frame_timer.reset();
            return;
        }
        // An empty damage region says that nothing on the screen changed.
        frame.mutable_updated_region().clear();
        (
            frame,
            inner.capture_session_token,
            inner.callback_session_token,
        )
    };
    frame_capture_start(shared, capture, callback);
    if owner_gone(shared) || !tokens_match(shared, capture, callback) {
        return;
    }
    capture_result(
        shared,
        capture,
        callback,
        CaptureResult::Success,
        Some(frame),
    );
}

/// The proxy's posted `OnCursorPositionChanged()`.
fn cursor_position_changed(shared: &Shared, capture: i32) {
    notify_cursor(shared, capture, CursorEvent::Position);
}

/// The proxy's posted `OnCursorShapeChanged()`.
fn cursor_shape_changed(shared: &Shared, capture: i32) {
    notify_cursor(shared, capture, CursorEvent::Shape);
}

/// `cursor_observers_.Notify()`. The observers run with no borrow held.
fn notify_cursor(shared: &Shared, capture: i32, event: CursorEvent) {
    let observers = {
        let inner = shared.borrow();
        if inner.capture_session_token != capture {
            return;
        }
        Rc::clone(&inner.cursor_observers)
    };
    observers.notify(&event);
}

/// `OnStreamFormatChanged()`.
fn stream_format_changed(
    shared: &Shared,
    capture: i32,
    size: DesktopSize,
    max_frame_rate: Option<u32>,
) {
    let mut inner = shared.borrow_mut();
    let Some(bounce) = inner.bounce_resolution else {
        return;
    };
    if !inner.video_capture_started || capture != inner.capture_session_token {
        return;
    }
    if size.equals(&bounce) {
        inner.bounce_format_observed = true;
        if max_frame_rate.is_none_or(|rate| rate == inner.max_frame_rate) {
            if inner.pending_resolution_restore {
                restore_resolution_locked(&mut inner, true);
            } else if !inner.resolution.is_empty() {
                // The fallback restore was sent before this confirmation, so
                // the compositor mode is the restored one.
                let mode = CompositorMode {
                    resolution: inner.resolution,
                    frame_rate: inner.max_frame_rate,
                };
                inner.compositor_mode = Some(mode);
            }
        }
    } else if !inner.pending_resolution_restore
        && inner.bounce_format_observed
        && !inner.resolution.is_empty()
        && size.equals(&inner.resolution)
    {
        // The target format is confirmed after the bounce format was seen. The
        // bounce stays armed until the next non-bounce frame, so that a cached
        // bounce frame is not served.
        inner.restored_format_observed = true;
    }
}

impl CaptureStream for PipewireCaptureStream {
    type SharedMemoryFactory = dyn SharedMemoryFactory;
    type Callback = dyn DesktopCapturerCallback;
    type MouseCursor = MouseCursor;

    fn set_pipewire_stream(
        &mut self,
        pipewire_node: u32,
        initial_resolution: DesktopSize,
        mapping_id: &str,
        pipewire_fd: i32,
    ) {
        self.mapping_id = mapping_id.to_owned();
        let mut inner = self.inner.borrow_mut();
        inner.cancel_resolution_bounce(true);
        inner.compositor_mode = None;
        inner.pipewire_node = pipewire_node;
        inner.resolution = initial_resolution;
        inner.mapping_id = mapping_id.to_owned();
        inner.pipewire_fd = pipewire_fd;
    }

    fn start_video_capture(&mut self) {
        start_video_capture(&self.inner);
    }

    fn stop_video_capture(&mut self) {
        stop_video_capture(&self.inner);
    }

    fn set_callback(&mut self, callback: Weak<dyn DesktopCapturerCallback>) {
        set_callback(&self.inner, callback);
    }

    fn set_use_damage_region(&mut self, use_damage_region: bool) {
        self.inner
            .borrow_mut()
            .stream
            .set_use_damage_region(use_damage_region);
        recapture_latest_frame_as_dirty(&self.inner);
    }

    fn set_resolution(&mut self, new_resolution: DesktopSize) {
        let mut inner = self.inner.borrow_mut();
        if inner.resolution.equals(&new_resolution) {
            return;
        }
        let clear = inner
            .bounce_resolution
            .is_some_and(|bounce| bounce.equals(&new_resolution));
        inner.cancel_resolution_bounce(clear);
        inner.resolution = new_resolution;
        if inner.video_capture_started {
            inner.stream.update_screen_cast_stream_resolution(
                new_resolution.width() as u32,
                new_resolution.height() as u32,
            );
            inner.compositor_mode = Some(CompositorMode {
                resolution: new_resolution,
                frame_rate: inner.max_frame_rate,
            });
        }
    }

    fn set_max_frame_rate(&mut self, frame_rate: u32) {
        // Mutter's minimum is 1 FPS, and 0 FPS fails format filtering. Capture
        // is paused by a null callback instead.
        let frame_rate = frame_rate.max(1);
        let shared = Rc::clone(&self.inner);
        let notify = {
            let mut inner = shared.borrow_mut();
            if inner.max_frame_rate == frame_rate {
                return;
            }
            inner.max_frame_rate = frame_rate;
            if inner.video_capture_started {
                let will_bounce = inner.pending_resolution_restore
                    || inner.should_bounce_resolution_for_frame_rate();
                Some(will_bounce.then_some(inner.resolution))
            } else {
                None
            }
        };
        if let Some(expected) = notify {
            notify_frame_rate_change(&shared, expected);
        }
        let mut inner = shared.borrow_mut();
        // The stream caches the rate while stopped, so the next start uses it.
        inner
            .stream
            .update_screen_cast_stream_frame_rate(frame_rate);
        if !inner.video_capture_started {
            return;
        }
        if inner.pending_resolution_restore {
            // A bounce is in progress. Its fallback restarts, so that Mutter has
            // time to process the new rate before the restore.
            inner.start_resolution_restore_timer();
            return;
        }
        // Mutter returns early when the size is unchanged, so the bounce is
        // needed to update the refresh rate of the virtual monitor.
        if inner.should_bounce_resolution_for_frame_rate() {
            inner.begin_resolution_bounce();
        } else {
            inner.compositor_mode = Some(CompositorMode {
                resolution: inner.resolution,
                frame_rate: inner.max_frame_rate,
            });
        }
    }

    fn set_shared_memory_factory(&mut self, shared_memory_factory: Box<dyn SharedMemoryFactory>) {
        let shared = Rc::clone(&self.inner);
        let was_started = shared.borrow().video_capture_started;
        if was_started {
            // The buffers are recreated with the new factory.
            stop_video_capture(&shared);
        }
        shared
            .borrow_mut()
            .stream
            .set_shared_memory_factory(shared_memory_factory);
        if was_started {
            start_video_capture(&shared);
        }
    }

    fn capture_cursor(&mut self) -> Option<Box<MouseCursor>> {
        self.inner.borrow_mut().stream.capture_cursor()
    }

    fn capture_cursor_position(&self) -> Option<DesktopVector> {
        self.inner.borrow_mut().stream.capture_cursor_position()
    }

    fn add_cursor_observer(&mut self, observer: Rc<dyn CursorObserver<Self>>) -> Subscription
    where
        Self: 'static,
    {
        let list = Rc::clone(&self.inner.borrow().cursor_observers);
        let weak_inner = Rc::downgrade(&self.inner);
        list.add(move |event: &CursorEvent| {
            let Some(shared) = weak_inner.upgrade() else {
                return;
            };
            let view = PipewireCaptureStream::view(&shared);
            match event {
                CursorEvent::Position => observer.on_cursor_position_changed(&view),
                CursorEvent::Shape => observer.on_cursor_shape_changed(&view),
            }
        })
    }

    fn mapping_id(&self) -> &str {
        &self.mapping_id
    }

    fn resolution(&self) -> DesktopSize {
        self.inner.borrow().resolution
    }

    fn set_screen_id(&mut self, screen_id: ScreenId) {
        self.inner.borrow_mut().screen_id = screen_id;
    }

    fn screen_id(&self) -> ScreenId {
        self.inner.borrow().screen_id
    }
}

#[cfg(test)]
mod tests;
