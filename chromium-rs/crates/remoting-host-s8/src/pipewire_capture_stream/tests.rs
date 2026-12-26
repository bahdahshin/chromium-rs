// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`PipewireCaptureStream`]. Each test checks the calls that the
//! stream makes on the mock screen-cast stream, the frames that the callback
//! gets, and the calls of the frame-rate callback, in the same order as the
//! C++ `gmock` expectations of `pipewire_capture_stream_unittest.cc`.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::observers::Subscription;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use remoting_host_s1::webrtc_types::{DesktopSize, DesktopVector, ScreenId};
use remoting_host_s5::linux::capture_stream::{CaptureStream, CursorObserver};

use super::*;

const TEST_NODE_ID: u32 = 42;
const TEST_MAPPING_ID: &str = "test-mapping";
const DEFAULT_SIZE: DesktopSize = DesktopSize::new(1920, 1080);
const BOUNCED_SIZE: DesktopSize = DesktopSize::new(1918, 1080);

/// A frame of `size` whose damage is `dirty`, as the C++ `CreateFrame()`.
fn create_frame(size: DesktopSize, dirty: DesktopRect) -> Box<DesktopFrame> {
    let mut frame = Box::new(DesktopFrame::new(size));
    frame.mutable_updated_region().set_rect(dirty);
    frame
}

/// A frame with the default damage of `CreateFrame()`.
fn default_frame(size: DesktopSize) -> Box<DesktopFrame> {
    create_frame(size, DesktopRect::make_xywh(0, 0, 10, 10))
}

/// A call on the mock screen-cast stream.
#[derive(Clone, Debug, PartialEq)]
enum Call {
    Start {
        node: u32,
        fd: i32,
        width: u32,
        height: u32,
        cursor_embedded: bool,
    },
    Stop,
    UpdateResolution(u32, u32),
    UpdateFrameRate(u32),
    SetUseDamageRegion(bool),
    /// `SetObserver()`, with `true` for a non-null observer.
    SetObserver(bool),
    SetSharedMemoryFactory,
    CaptureFrame,
    CaptureCursor,
    CaptureCursorPosition,
}

/// The state of the mock, shared with the test that owns it.
struct MockState {
    calls: Vec<Call>,
    /// What `StartScreenCastStream()` returns.
    start_result: bool,
    /// What `CaptureFrame()` returns, in order. `None` once the queue is empty.
    frames: VecDeque<Option<Box<DesktopFrame>>>,
    callback: Option<Rc<dyn DesktopCapturerCallback>>,
    observer: Option<Rc<dyn SharedScreenCastStreamObserver>>,
    /// Runs inside `StopScreenCastStream()`, as a test needs.
    stop_hook: Option<Rc<dyn Fn()>>,
    /// Runs once inside `StartScreenCastStream()`, before it returns.
    start_hook: Option<Rc<dyn Fn()>>,
}

impl Default for MockState {
    fn default() -> Self {
        Self {
            calls: Vec::new(),
            start_result: true,
            frames: VecDeque::new(),
            callback: None,
            observer: None,
            stop_hook: None,
            start_hook: None,
        }
    }
}

/// The mock of `PipewireCaptureStream::ScreenCastStream`.
struct MockScreenCastStream(Rc<RefCell<MockState>>);

impl MockScreenCastStream {
    fn record(&self, call: Call) {
        self.0.borrow_mut().calls.push(call);
    }
}

impl ScreenCastStream for MockScreenCastStream {
    fn start_screen_cast_stream(
        &mut self,
        stream_node_id: u32,
        fd: i32,
        width: u32,
        height: u32,
        is_cursor_embedded: bool,
        callback: Rc<dyn DesktopCapturerCallback>,
    ) -> bool {
        self.record(Call::Start {
            node: stream_node_id,
            fd,
            width,
            height,
            cursor_embedded: is_cursor_embedded,
        });
        let (result, hook) = {
            let mut state = self.0.borrow_mut();
            state.callback = Some(callback);
            (state.start_result, state.start_hook.take())
        };
        if let Some(hook) = hook {
            hook();
        }
        result
    }

    fn stop_screen_cast_stream(&mut self) {
        self.record(Call::Stop);
        let hook = self.0.borrow().stop_hook.clone();
        if let Some(hook) = hook {
            hook();
        }
    }

    fn update_screen_cast_stream_resolution(&mut self, width: u32, height: u32) {
        self.record(Call::UpdateResolution(width, height));
    }

    fn update_screen_cast_stream_frame_rate(&mut self, frame_rate: u32) {
        self.record(Call::UpdateFrameRate(frame_rate));
    }

    fn set_use_damage_region(&mut self, use_damage_region: bool) {
        self.record(Call::SetUseDamageRegion(use_damage_region));
    }

    fn set_observer(&mut self, observer: Option<Rc<dyn SharedScreenCastStreamObserver>>) {
        self.record(Call::SetObserver(observer.is_some()));
        self.0.borrow_mut().observer = observer;
    }

    fn set_shared_memory_factory(&mut self, _shared_memory_factory: Box<dyn SharedMemoryFactory>) {
        self.record(Call::SetSharedMemoryFactory);
    }

    fn capture_frame(&mut self) -> Option<Box<DesktopFrame>> {
        self.record(Call::CaptureFrame);
        let mut state = self.0.borrow_mut();
        state.frames.pop_front().flatten()
    }

    fn capture_cursor(&mut self) -> Option<Box<MouseCursor>> {
        self.record(Call::CaptureCursor);
        None
    }

    fn capture_cursor_position(&mut self) -> Option<DesktopVector> {
        self.record(Call::CaptureCursorPosition);
        None
    }
}

/// What the callback of the stream received.
#[derive(Clone, Debug, PartialEq)]
enum CallbackEvent {
    FrameCaptureStart,
    /// The result, and the size and damage of the frame, if there is one.
    CaptureResult(CaptureResult, Option<(DesktopSize, DesktopRegion)>),
}

/// The fake of `webrtc::DesktopCapturer::Callback`.
#[derive(Default)]
struct FakeCallback {
    events: RefCell<Vec<CallbackEvent>>,
    /// Runs once, after the next `OnFrameCaptureStart()` is recorded. It lets a
    /// test change the stream from inside the callback.
    start_hook: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl DesktopCapturerCallback for FakeCallback {
    fn on_frame_capture_start(&self) {
        self.events
            .borrow_mut()
            .push(CallbackEvent::FrameCaptureStart);
        let hook = self.start_hook.borrow_mut().take();
        if let Some(hook) = hook {
            hook();
        }
    }

    fn on_capture_result(&self, result: CaptureResult, frame: Option<Box<DesktopFrame>>) {
        let summary = frame.map(|frame| (frame.size(), frame.updated_region().clone()));
        self.events
            .borrow_mut()
            .push(CallbackEvent::CaptureResult(result, summary));
    }
}

/// The fake of `CaptureStream::CursorObserver`, which records the events.
#[derive(Default)]
struct FakeCursorObserver {
    events: RefCell<Vec<&'static str>>,
}

impl CursorObserver<PipewireCaptureStream> for FakeCursorObserver {
    fn on_cursor_position_changed(&self, _stream: &PipewireCaptureStream) {
        self.events.borrow_mut().push("position");
    }

    fn on_cursor_shape_changed(&self, _stream: &PipewireCaptureStream) {
        self.events.borrow_mut().push("shape");
    }
}

/// The calls of the frame-rate callback: the screen ID and the expected size.
type FrameRateCalls = Rc<RefCell<Vec<(ScreenId, Option<DesktopSize>)>>>;

/// The fixture of `PipewireCaptureStreamTest`.
struct Fixture {
    queue: TaskQueue,
    mock: Rc<RefCell<MockState>>,
    stream: Option<PipewireCaptureStream>,
    callback: Rc<FakeCallback>,
    frame_rate_calls: FrameRateCalls,
}

impl Fixture {
    fn new() -> Self {
        Self {
            queue: TaskQueue::default(),
            mock: Rc::new(RefCell::new(MockState::default())),
            stream: None,
            callback: Rc::new(FakeCallback::default()),
            frame_rate_calls: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// The stream of the test.
    fn stream(&mut self) -> &mut PipewireCaptureStream {
        self.stream.as_mut().expect("the stream was created")
    }

    /// The calls on the mock since the last call of this function.
    fn take_calls(&self) -> Vec<Call> {
        std::mem::take(&mut self.mock.borrow_mut().calls)
    }

    /// The events of the callback since the last call of this function.
    fn take_events(&self) -> Vec<CallbackEvent> {
        std::mem::take(&mut self.callback.events.borrow_mut())
    }

    /// The frame-rate callback calls since the last call of this function.
    fn take_frame_rate_calls(&self) -> Vec<(ScreenId, Option<DesktopSize>)> {
        std::mem::take(&mut self.frame_rate_calls.borrow_mut())
    }

    /// The stream of the mock's observer, which the proxy is.
    fn observer(&self) -> Rc<dyn SharedScreenCastStreamObserver> {
        self.mock
            .borrow()
            .observer
            .clone()
            .expect("the stream set its observer")
    }

    /// The callback that the stream gave to the mock.
    fn proxy_callback(&self) -> Rc<dyn DesktopCapturerCallback> {
        self.mock
            .borrow()
            .callback
            .clone()
            .expect("the stream started")
    }

    /// `CreateStream()`: makes the stream, and checks that it set its observer
    /// and then the PipeWire stream.
    fn create_stream(
        &mut self,
        mode: FrameRateUpdateMode,
        initial_resolution: DesktopSize,
        on_frame_rate_change: Option<FrameRateChangeCallback>,
    ) {
        let stream = PipewireCaptureStream::create_for_testing(
            self.queue.clone(),
            Box::new(MockScreenCastStream(Rc::clone(&self.mock))),
            mode,
            on_frame_rate_change,
        );
        self.stream = Some(stream);
        assert_eq!(self.take_calls(), vec![Call::SetObserver(true)]);
        self.stream().set_pipewire_stream(
            TEST_NODE_ID,
            initial_resolution,
            TEST_MAPPING_ID,
            INVALID_PIPEWIRE_FD,
        );
        assert!(self.take_calls().is_empty());
    }

    /// A stream with the default mode and no frame-rate callback.
    fn create_default_stream(&mut self) {
        self.create_stream(FrameRateUpdateMode::InPlace, DEFAULT_SIZE, None);
    }

    /// `StartCaptureWithCallback()`: sets the callback and starts capture.
    fn start_capture_with_callback(&mut self) {
        let callback: Weak<dyn DesktopCapturerCallback> =
            Rc::downgrade(&self.callback) as Weak<dyn DesktopCapturerCallback>;
        self.stream().set_callback(callback);
        assert!(self.take_calls().is_empty());
        self.stream().start_video_capture();
        let size = self.stream().resolution();
        assert_eq!(
            self.take_calls(),
            vec![Call::Start {
                node: TEST_NODE_ID,
                fd: INVALID_PIPEWIRE_FD,
                width: size.width() as u32,
                height: size.height() as u32,
                cursor_embedded: false,
            }]
        );
    }

    /// Runs the tasks that are due now, as `FlushPostedTasks()` does.
    fn flush_posted_tasks(&self) {
        self.queue.run_until_idle();
    }

    /// `EmitFrameFromPipeWire()`: the proxy gets a frame, and the tasks run.
    fn emit_frame_from_pipewire(&self, frame: Box<DesktopFrame>) {
        let proxy = self.proxy_callback();
        proxy.on_frame_capture_start();
        proxy.on_capture_result(CaptureResult::Success, Some(frame));
        self.flush_posted_tasks();
    }

    /// `ConsumeInitialDirtyFrame()`: the first full-dirty frame after start.
    fn consume_initial_dirty_frame(&mut self) {
        self.emit_frame_from_pipewire(default_frame(DEFAULT_SIZE));
        let events = self.take_events();
        assert_eq!(
            events,
            vec![
                CallbackEvent::FrameCaptureStart,
                CallbackEvent::CaptureResult(
                    CaptureResult::Success,
                    Some((
                        DEFAULT_SIZE,
                        DesktopRegion::from_rect(DesktopRect::make_size(DEFAULT_SIZE))
                    )),
                ),
            ]
        );
    }

    /// `EmitAndExpectFrame()`: a frame is delivered with `size`. If `dirty` is
    /// given, the damage of the frame must be that rectangle.
    fn emit_and_expect_frame(&self, frame: Box<DesktopFrame>, dirty: Option<DesktopRect>) {
        let size = frame.size();
        self.emit_frame_from_pipewire(frame);
        let events = self.take_events();
        assert_eq!(events.len(), 2, "events: {events:?}");
        assert_eq!(events[0], CallbackEvent::FrameCaptureStart);
        match &events[1] {
            CallbackEvent::CaptureResult(CaptureResult::Success, Some((delivered, region))) => {
                assert_eq!(*delivered, size);
                if let Some(rect) = dirty {
                    assert!(
                        region.equals(&DesktopRegion::from_rect(rect)),
                        "region: {region:?}"
                    );
                }
            }
            other => panic!("unexpected event {other:?}"),
        }
    }

    /// `EmitAndExpectDroppedBounceFrame()`: a frame at the bounce size is
    /// dropped with a temporary error.
    fn emit_and_expect_dropped_bounce_frame(&self) {
        self.emit_frame_from_pipewire(default_frame(BOUNCED_SIZE));
        assert_eq!(
            self.take_events(),
            vec![
                CallbackEvent::FrameCaptureStart,
                CallbackEvent::CaptureResult(CaptureResult::ErrorTemporary, None),
            ]
        );
    }

    /// `SetRateWhileStopped()`: the rate is forwarded while capture is stopped.
    fn set_rate_while_stopped(&mut self, frame_rate: u32) {
        self.stream().set_max_frame_rate(frame_rate);
        assert_eq!(self.take_calls(), vec![Call::UpdateFrameRate(frame_rate)]);
    }

    /// `StopStream()`.
    fn stop_stream(&mut self) {
        self.stream().stop_video_capture();
        assert_eq!(self.take_calls(), vec![Call::Stop]);
    }

    /// `EmitFormatChanged()`: a format change, with the optional frame rate
    /// that the proxy gets first.
    fn emit_format_changed(
        &self,
        size: DesktopSize,
        max_frame_rate: Option<u32>,
        fixed_frame_rate: u32,
    ) {
        let observer = self.observer();
        if let Some(rate) = max_frame_rate {
            observer.on_frame_rate_changed(rate);
        }
        observer.on_format_changed(
            0,
            size.width() as u32,
            size.height() as u32,
            fixed_frame_rate,
            0,
        );
        self.flush_posted_tasks();
    }

    /// `TriggerBounce()` with the default bounce size.
    fn trigger_bounce(&mut self, frame_rate: u32) {
        self.trigger_bounce_to(frame_rate, BOUNCED_SIZE);
    }

    /// `TriggerBounce()`: a frame rate change that starts a resolution bounce.
    fn trigger_bounce_to(&mut self, frame_rate: u32, bounced_size: DesktopSize) {
        self.stream().set_max_frame_rate(frame_rate);
        assert_eq!(
            self.take_calls(),
            vec![
                Call::UpdateFrameRate(frame_rate),
                Call::UpdateResolution(bounced_size.width() as u32, bounced_size.height() as u32),
            ]
        );
    }

    /// `ConfirmBounce()` with the default sizes.
    fn confirm_bounce(&mut self, frame_rate: u32) {
        self.confirm_bounce_to(frame_rate, BOUNCED_SIZE, DEFAULT_SIZE);
    }

    /// `ConfirmBounce()`: PipeWire confirms the bounce format, and the stream
    /// restores the target size.
    fn confirm_bounce_to(
        &mut self,
        frame_rate: u32,
        bounced_size: DesktopSize,
        target_size: DesktopSize,
    ) {
        self.emit_format_changed(bounced_size, Some(frame_rate), 0);
        assert_eq!(
            self.take_calls(),
            vec![Call::UpdateResolution(
                target_size.width() as u32,
                target_size.height() as u32
            )]
        );
    }

    /// `ExpectFallbackRestore()`: after `delay`, the fallback restores the
    /// target size.
    fn expect_fallback_restore(&mut self, delay: TimeDelta, target_size: DesktopSize) {
        self.queue.fast_forward_by(delay);
        assert_eq!(
            self.take_calls(),
            vec![Call::UpdateResolution(
                target_size.width() as u32,
                target_size.height() as u32
            )]
        );
    }

    /// A frame-rate callback that records its calls in `frame_rate_calls`.
    fn recording_frame_rate_callback(&self) -> FrameRateChangeCallback {
        let calls = Rc::clone(&self.frame_rate_calls);
        Rc::new(move |screen_id, expected| calls.borrow_mut().push((screen_id, expected)))
    }

    /// Adds a cursor observer and keeps its subscription.
    fn add_cursor_observer(&mut self, observer: &Rc<FakeCursorObserver>) -> Subscription {
        let as_observer: Rc<dyn CursorObserver<PipewireCaptureStream>> = observer.clone();
        self.stream().add_cursor_observer(as_observer)
    }
}

// The tests follow.

/// `Weak` to nothing: the callback that is set to null.
fn null_callback() -> Weak<dyn DesktopCapturerCallback> {
    Weak::<FakeCallback>::new()
}

impl Fixture {
    /// `SetCallback(callback_.GetWeakPtr())`.
    fn set_callback_to_fake(&mut self) {
        let callback = Rc::downgrade(&self.callback) as Weak<dyn DesktopCapturerCallback>;
        self.stream().set_callback(callback);
    }
}

#[test]
fn validates_updated_region_bounds() {
    struct Case {
        name: &'static str,
        rect: DesktopRect,
        expect_fully_dirty: bool,
    }
    let cases = [
        Case {
            name: "InteriorRect",
            rect: DesktopRect::make_xywh(5, 10, 20, 30),
            expect_fully_dirty: false,
        },
        Case {
            name: "ExactTopLeftEdge",
            rect: DesktopRect::make_xywh(0, 0, 10, 10),
            expect_fully_dirty: false,
        },
        Case {
            name: "ExactBottomRightEdge",
            rect: DesktopRect::make_ltrb(1900, 1060, 1920, 1080),
            expect_fully_dirty: false,
        },
        Case {
            name: "NegativeLeft",
            rect: DesktopRect::make_ltrb(-1, 0, 10, 10),
            expect_fully_dirty: true,
        },
        Case {
            name: "NegativeTop",
            rect: DesktopRect::make_ltrb(0, -1, 10, 10),
            expect_fully_dirty: true,
        },
        Case {
            name: "ExceedsWidth",
            rect: DesktopRect::make_xywh(1900, 0, 50, 10),
            expect_fully_dirty: true,
        },
        Case {
            name: "ExceedsHeight",
            rect: DesktopRect::make_xywh(0, 1070, 10, 20),
            expect_fully_dirty: true,
        },
    ];
    for case in cases {
        let mut f = Fixture::new();
        f.create_default_stream();
        f.start_capture_with_callback();
        f.consume_initial_dirty_frame();

        let expected = if case.expect_fully_dirty {
            DesktopRegion::from_rect(DesktopRect::make_size(DEFAULT_SIZE))
        } else {
            DesktopRegion::from_rect(case.rect)
        };
        f.emit_frame_from_pipewire(create_frame(DEFAULT_SIZE, case.rect));
        assert_eq!(
            f.take_events(),
            vec![
                CallbackEvent::FrameCaptureStart,
                CallbackEvent::CaptureResult(
                    CaptureResult::Success,
                    Some((DEFAULT_SIZE, expected))
                ),
            ],
            "case {}",
            case.name
        );
    }
}

#[test]
fn set_callback_null_suppresses_frames_and_reattach_recaptures_dirty() {
    let mut f = Fixture::new();
    f.create_default_stream();
    f.start_capture_with_callback();
    let observer = Rc::new(FakeCursorObserver::default());
    let _subscription = f.add_cursor_observer(&observer);
    assert!(f.take_events().is_empty());

    // An unpaired OnFrameCaptureStart() is queued, then the callback is
    // detached. It must not leave `is_capturing_frame` set.
    let proxy = f.proxy_callback();
    proxy.on_frame_capture_start();
    f.stream().set_callback(null_callback());
    // The same while the callback is null.
    proxy.on_frame_capture_start();

    // Cursor notifications continue while the callback is detached.
    let shared_observer = f.observer();
    shared_observer.on_cursor_position_changed();
    shared_observer.on_cursor_shape_changed();
    f.flush_posted_tasks();
    assert_eq!(*observer.events.borrow(), vec!["position", "shape"]);
    observer.events.borrow_mut().clear();

    // SetUseDamageRegion() while the callback is null forwards without a
    // recapture.
    f.stream().set_use_damage_region(false);
    assert_eq!(f.take_calls(), vec![Call::SetUseDamageRegion(false)]);

    // Reattaching recaptures the latest frame as fully dirty, synchronously.
    f.mock.borrow_mut().frames.push_back(Some(create_frame(
        DEFAULT_SIZE,
        DesktopRect::make_xywh(1, 2, 3, 4),
    )));
    f.set_callback_to_fake();
    assert_eq!(f.take_calls(), vec![Call::CaptureFrame]);
    assert_eq!(
        f.take_events(),
        vec![
            CallbackEvent::FrameCaptureStart,
            CallbackEvent::CaptureResult(
                CaptureResult::Success,
                Some((
                    DEFAULT_SIZE,
                    DesktopRegion::from_rect(DesktopRect::make_size(DEFAULT_SIZE))
                )),
            ),
        ]
    );

    // A stale OnCaptureResult() is queued, then the callback is detached and
    // reattached without a flush. The stale frame is dropped when the tasks run.
    proxy.on_capture_result(CaptureResult::Success, Some(default_frame(DEFAULT_SIZE)));
    f.stream().set_callback(null_callback());
    f.mock.borrow_mut().frames.push_back(Some(create_frame(
        DEFAULT_SIZE,
        DesktopRect::make_xywh(1, 2, 3, 4),
    )));
    f.set_callback_to_fake();
    f.flush_posted_tasks();
    assert_eq!(f.take_calls(), vec![Call::CaptureFrame]);
    assert_eq!(
        f.take_events(),
        vec![
            CallbackEvent::FrameCaptureStart,
            CallbackEvent::CaptureResult(
                CaptureResult::Success,
                Some((
                    DEFAULT_SIZE,
                    DesktopRegion::from_rect(DesktopRect::make_size(DEFAULT_SIZE))
                )),
            ),
        ]
    );

    // Live frames are still delivered after reattaching.
    f.emit_and_expect_frame(default_frame(DEFAULT_SIZE), None);
}

/// A shared memory factory, for `SetSharedMemoryFactory()`.
struct FakeSharedMemoryFactory;

impl SharedMemoryFactory for FakeSharedMemoryFactory {}

fn fake_factory() -> Box<dyn SharedMemoryFactory> {
    Box::new(FakeSharedMemoryFactory)
}

#[test]
fn forwards_resolution_and_frame_rate() {
    let mut f = Fixture::new();
    f.create_default_stream();
    f.start_capture_with_callback();
    f.take_calls();

    let new_size = DesktopSize::new(1280, 720);
    f.stream().set_resolution(new_size);
    assert!(f.stream().resolution().equals(&new_size));
    assert_eq!(f.take_calls(), vec![Call::UpdateResolution(1280, 720)]);

    f.stream().set_max_frame_rate(30);
    assert_eq!(f.take_calls(), vec![Call::UpdateFrameRate(30)]);
}

#[test]
fn set_use_damage_region_recaptures_latest_frame() {
    let mut f = Fixture::new();
    f.create_default_stream();
    f.start_capture_with_callback();
    f.mock.borrow_mut().frames.push_back(Some(create_frame(
        DEFAULT_SIZE,
        DesktopRect::make_xywh(2, 2, 8, 8),
    )));

    f.stream().set_use_damage_region(false);
    assert_eq!(
        f.take_calls(),
        vec![Call::SetUseDamageRegion(false), Call::CaptureFrame]
    );
    assert_eq!(
        f.take_events(),
        vec![
            CallbackEvent::FrameCaptureStart,
            CallbackEvent::CaptureResult(
                CaptureResult::Success,
                Some((
                    DEFAULT_SIZE,
                    DesktopRegion::from_rect(DesktopRect::make_size(DEFAULT_SIZE))
                )),
            ),
        ]
    );
}

#[test]
fn set_shared_memory_factory_restarts_active_stream() {
    let mut f = Fixture::new();
    f.create_default_stream();
    f.start_capture_with_callback();

    f.stream().set_shared_memory_factory(fake_factory());
    assert_eq!(
        f.take_calls(),
        vec![
            Call::Stop,
            Call::SetSharedMemoryFactory,
            Call::Start {
                node: TEST_NODE_ID,
                fd: INVALID_PIPEWIRE_FD,
                width: 1920,
                height: 1080,
                cursor_embedded: false,
            },
        ]
    );
}

#[test]
fn set_shared_memory_factory_while_stopped_does_not_start_stream() {
    let mut f = Fixture::new();
    f.create_default_stream();

    f.stream().set_shared_memory_factory(fake_factory());
    assert_eq!(f.take_calls(), vec![Call::SetSharedMemoryFactory]);
}

#[test]
fn stale_session_token_callbacks_are_dropped_across_restart() {
    let mut f = Fixture::new();
    f.create_default_stream();
    f.start_capture_with_callback();

    let observer = Rc::new(FakeCursorObserver::default());
    let _subscription = f.add_cursor_observer(&observer);

    // Callbacks of session 1 are queued without a flush.
    let proxy = f.proxy_callback();
    let shared_observer = f.observer();
    proxy.on_frame_capture_start();
    proxy.on_capture_result(CaptureResult::Success, Some(default_frame(DEFAULT_SIZE)));
    shared_observer.on_cursor_position_changed();
    shared_observer.on_cursor_shape_changed();

    // Restarting moves the stream to session 2.
    f.stream().stop_video_capture();
    f.stream().start_video_capture();
    assert_eq!(
        f.take_calls(),
        vec![
            Call::Stop,
            Call::Start {
                node: TEST_NODE_ID,
                fd: INVALID_PIPEWIRE_FD,
                width: 1920,
                height: 1080,
                cursor_embedded: false,
            },
        ]
    );

    // The queued session 1 tasks notify neither the callback nor the observers.
    f.flush_posted_tasks();
    assert!(f.take_events().is_empty());
    assert!(observer.events.borrow().is_empty());
}

#[test]
fn idle_frame_timer_emits_empty_damage_frame() {
    let mut f = Fixture::new();
    f.create_default_stream();
    f.start_capture_with_callback();
    f.consume_initial_dirty_frame();

    f.mock
        .borrow_mut()
        .frames
        .push_back(Some(default_frame(DEFAULT_SIZE)));
    f.queue.fast_forward_by(TimeDelta::from_secs(1));
    assert_eq!(f.take_calls(), vec![Call::CaptureFrame]);
    assert_eq!(
        f.take_events(),
        vec![
            CallbackEvent::FrameCaptureStart,
            CallbackEvent::CaptureResult(
                CaptureResult::Success,
                Some((DEFAULT_SIZE, DesktopRegion::new())),
            ),
        ]
    );
}

#[test]
fn cursor_observer_receives_notifications() {
    let mut f = Fixture::new();
    f.create_default_stream();
    f.start_capture_with_callback();

    let observer = Rc::new(FakeCursorObserver::default());
    let subscription = f.add_cursor_observer(&observer);

    let shared_observer = f.observer();
    shared_observer.on_cursor_position_changed();
    shared_observer.on_cursor_shape_changed();
    f.flush_posted_tasks();
    assert_eq!(*observer.events.borrow(), vec!["position", "shape"]);
    observer.events.borrow_mut().clear();

    // Dropping the subscription removes the observer.
    drop(subscription);
    shared_observer.on_cursor_position_changed();
    shared_observer.on_cursor_shape_changed();
    f.flush_posted_tasks();
    assert!(observer.events.borrow().is_empty());
}

#[test]
fn clamps_zero_frame_rate_and_forwards_while_stopped() {
    let mut f = Fixture::new();
    f.create_default_stream();

    // While stopped, the rate is clamped to at least 1 FPS and forwarded.
    f.stream().set_max_frame_rate(0);
    assert_eq!(f.take_calls(), vec![Call::UpdateFrameRate(1)]);
    f.set_rate_while_stopped(30);
}

#[test]
fn set_resolution_defers_when_stopped_and_skips_unchanged() {
    let mut f = Fixture::new();
    f.create_default_stream();

    // While stopped, the new size is recorded without calling the stream.
    let new_size = DesktopSize::new(1280, 720);
    f.stream().set_resolution(new_size);
    assert!(f.stream().resolution().equals(&new_size));
    assert!(f.take_calls().is_empty());

    f.stream().start_video_capture();
    assert_eq!(
        f.take_calls(),
        vec![Call::Start {
            node: TEST_NODE_ID,
            fd: INVALID_PIPEWIRE_FD,
            width: 1280,
            height: 720,
            cursor_embedded: false,
        }]
    );

    // The same resolution while active is a no-op.
    f.stream().set_resolution(new_size);
    assert!(f.take_calls().is_empty());
}

#[test]
fn proxy_drops_callbacks_before_start_and_after_stop_video_capture() {
    let mut f = Fixture::new();
    f.create_default_stream();

    // A callback set before the start: frames are dropped until the stream
    // is active.
    f.set_callback_to_fake();
    let observer = Rc::new(FakeCursorObserver::default());
    let _subscription = f.add_cursor_observer(&observer);
    let shared_observer = f.observer();
    shared_observer.on_cursor_position_changed();
    shared_observer.on_cursor_shape_changed();
    f.flush_posted_tasks();
    assert!(observer.events.borrow().is_empty());

    f.stream().start_video_capture();
    assert_eq!(
        f.take_calls(),
        vec![Call::Start {
            node: TEST_NODE_ID,
            fd: INVALID_PIPEWIRE_FD,
            width: 1920,
            height: 1080,
            cursor_embedded: false,
        }]
    );

    // Callbacks are queued in flight, then the stream stops without restart.
    let proxy = f.proxy_callback();
    proxy.on_frame_capture_start();
    proxy.on_capture_result(CaptureResult::Success, Some(default_frame(DEFAULT_SIZE)));
    shared_observer.on_cursor_position_changed();
    shared_observer.on_cursor_shape_changed();

    // Callbacks sent while the PipeWire stream stops post no tasks, since the
    // proxy is stopped before the stream.
    let proxy_for_hook = f.proxy_callback();
    let observer_for_hook = f.observer();
    let queue_for_hook = f.queue.clone();
    let hook: Rc<dyn Fn()> = Rc::new(move || {
        let pending = queue_for_hook.pending_count();
        proxy_for_hook.on_frame_capture_start();
        proxy_for_hook.on_capture_result(CaptureResult::Success, Some(default_frame(DEFAULT_SIZE)));
        observer_for_hook.on_cursor_position_changed();
        observer_for_hook.on_cursor_shape_changed();
        assert_eq!(queue_for_hook.pending_count(), pending);
    });
    f.mock.borrow_mut().stop_hook = Some(hook);
    f.stream().stop_video_capture();
    assert_eq!(f.take_calls(), vec![Call::Stop]);
    f.mock.borrow_mut().stop_hook = None;

    // Events after the stop, before a flush, are also dropped.
    proxy.on_frame_capture_start();
    proxy.on_capture_result(CaptureResult::Success, Some(default_frame(DEFAULT_SIZE)));
    shared_observer.on_cursor_position_changed();
    shared_observer.on_cursor_shape_changed();
    f.flush_posted_tasks();
    assert!(f.take_events().is_empty());
    assert!(observer.events.borrow().is_empty());
}

#[test]
fn start_video_capture_before_set_callback_delivers_subsequent_frames() {
    let mut f = Fixture::new();
    f.create_default_stream();

    // Starting first marks the proxy active, so a callback set later gets live
    // frames.
    f.stream().start_video_capture();
    assert_eq!(
        f.take_calls(),
        vec![Call::Start {
            node: TEST_NODE_ID,
            fd: INVALID_PIPEWIRE_FD,
            width: 1920,
            height: 1080,
            cursor_embedded: false,
        }]
    );

    // The recapture finds no frame.
    f.set_callback_to_fake();
    assert_eq!(f.take_calls(), vec![Call::CaptureFrame]);
    assert_eq!(
        f.take_events(),
        vec![
            CallbackEvent::FrameCaptureStart,
            CallbackEvent::CaptureResult(CaptureResult::ErrorTemporary, None),
        ]
    );

    // The first frame after the start is fully dirty.
    let small_dirty = DesktopRect::make_xywh(5, 5, 10, 10);
    f.emit_and_expect_frame(
        create_frame(DEFAULT_SIZE, small_dirty),
        Some(DesktopRect::make_size(DEFAULT_SIZE)),
    );

    // Afterwards, the damage region of a frame is kept.
    f.emit_and_expect_frame(create_frame(DEFAULT_SIZE, small_dirty), Some(small_dirty));
}

#[test]
fn handles_callback_emitted_during_start_screen_cast_stream() {
    for start_succeeds in [true, false] {
        let mut f = Fixture::new();
        f.create_default_stream();
        f.set_callback_to_fake();

        let observer = Rc::new(FakeCursorObserver::default());
        let _subscription = f.add_cursor_observer(&observer);

        // PipeWire emits a callback before StartScreenCastStream() returns.
        f.mock.borrow_mut().start_result = start_succeeds;
        let proxy_slot: Rc<RefCell<Option<Rc<dyn DesktopCapturerCallback>>>> =
            Rc::new(RefCell::new(None));
        let start_hook: Rc<dyn Fn()> = {
            let mock = Rc::clone(&f.mock);
            Rc::new(move || {
                let proxy = mock.borrow().callback.clone();
                if let Some(proxy) = proxy {
                    proxy.on_frame_capture_start();
                }
                *proxy_slot.borrow_mut() = None;
            })
        };
        f.mock.borrow_mut().start_hook = Some(start_hook);
        if !start_succeeds {
            // The failure cleanup emits callbacks, which post no tasks.
            let mock = Rc::clone(&f.mock);
            let observer_for_stop = f.observer();
            let pending = Rc::new(Cell::new(0usize));
            let queue = f.queue.clone();
            let pending_for_stop = Rc::clone(&pending);
            let stop_hook: Rc<dyn Fn()> = Rc::new(move || {
                let proxy = mock.borrow().callback.clone();
                let before = queue.pending_count();
                pending_for_stop.set(before);
                if let Some(proxy) = proxy {
                    proxy.on_frame_capture_start();
                }
                observer_for_stop.on_cursor_position_changed();
                assert_eq!(queue.pending_count(), before);
            });
            f.mock.borrow_mut().stop_hook = Some(stop_hook);
        }

        f.stream().start_video_capture();
        let mut calls = f.take_calls();
        assert_eq!(
            calls.remove(0),
            Call::Start {
                node: TEST_NODE_ID,
                fd: INVALID_PIPEWIRE_FD,
                width: 1920,
                height: 1080,
                cursor_embedded: false,
            }
        );
        if start_succeeds {
            assert!(calls.is_empty());
            // The callback posted during the start is delivered.
            f.flush_posted_tasks();
            assert_eq!(f.take_events(), vec![CallbackEvent::FrameCaptureStart]);
        } else {
            assert_eq!(calls, vec![Call::Stop]);
            f.mock.borrow_mut().stop_hook = None;
            // The callbacks of the failed start are dropped, and the idle timer
            // does not fire.
            let proxy = f.proxy_callback();
            proxy.on_frame_capture_start();
            f.observer().on_cursor_position_changed();
            f.flush_posted_tasks();
            f.queue.fast_forward_by(TimeDelta::from_secs(2));
            assert!(f.take_events().is_empty());
            assert!(f.take_calls().is_empty());
            assert!(observer.events.borrow().is_empty());

            // A retry succeeds.
            f.mock.borrow_mut().start_result = true;
            f.stream().start_video_capture();
            assert_eq!(
                f.take_calls(),
                vec![Call::Start {
                    node: TEST_NODE_ID,
                    fd: INVALID_PIPEWIRE_FD,
                    width: 1920,
                    height: 1080,
                    cursor_embedded: false,
                }]
            );
        }
    }
}

#[test]
fn start_video_capture_marks_first_frame_fully_dirty_after_resume() {
    let mut f = Fixture::new();
    f.create_default_stream();
    f.start_capture_with_callback();
    let small_dirty = DesktopRect::make_xywh(5, 5, 10, 10);
    f.emit_and_expect_frame(
        create_frame(DEFAULT_SIZE, small_dirty),
        Some(DesktopRect::make_size(DEFAULT_SIZE)),
    );

    // A steady-state frame keeps its damage region.
    f.emit_and_expect_frame(create_frame(DEFAULT_SIZE, small_dirty), Some(small_dirty));

    // Pausing and resuming makes the next frame fully dirty again.
    f.stream().stop_video_capture();
    assert_eq!(f.take_calls(), vec![Call::Stop]);
    f.stream().start_video_capture();
    assert_eq!(
        f.take_calls(),
        vec![Call::Start {
            node: TEST_NODE_ID,
            fd: INVALID_PIPEWIRE_FD,
            width: 1920,
            height: 1080,
            cursor_embedded: false,
        }]
    );

    // A temporary error before the first real frame does not clear the flag.
    let proxy = f.proxy_callback();
    proxy.on_frame_capture_start();
    proxy.on_capture_result(CaptureResult::ErrorTemporary, None);
    f.flush_posted_tasks();
    assert_eq!(
        f.take_events(),
        vec![
            CallbackEvent::FrameCaptureStart,
            CallbackEvent::CaptureResult(CaptureResult::ErrorTemporary, None),
        ]
    );

    f.emit_and_expect_frame(
        create_frame(DEFAULT_SIZE, small_dirty),
        Some(DesktopRect::make_size(DEFAULT_SIZE)),
    );
}

#[test]
fn stopped_stream_skips_recapture_on_set_callback_and_set_use_damage_region() {
    let mut f = Fixture::new();
    f.create_default_stream();

    // Before the start, neither call captures a frame or emits a callback.
    f.set_callback_to_fake();
    assert!(f.take_calls().is_empty());
    f.stream().set_use_damage_region(false);
    assert_eq!(f.take_calls(), vec![Call::SetUseDamageRegion(false)]);

    // After a start and a stop, the same calls skip the recapture.
    f.stream().start_video_capture();
    f.take_calls();
    f.stream().stop_video_capture();
    assert_eq!(f.take_calls(), vec![Call::Stop]);

    f.stream().set_use_damage_region(true);
    assert_eq!(f.take_calls(), vec![Call::SetUseDamageRegion(true)]);
    f.set_callback_to_fake();
    assert!(f.take_calls().is_empty());
    assert!(f.take_events().is_empty());
}

#[test]
fn set_callback_detaching_reentrantly_during_recapture_stays_disabled() {
    let mut f = Fixture::new();
    f.create_default_stream();
    f.start_capture_with_callback();

    // A stale frame is queued. SetCallback(nullptr) is then called from
    // OnFrameCaptureStart() during the recapture.
    let proxy = f.proxy_callback();
    proxy.on_capture_result(CaptureResult::Success, Some(default_frame(DEFAULT_SIZE)));
    let shared = Rc::clone(&f.stream().inner);
    *f.callback.start_hook.borrow_mut() = Some(Box::new(move || {
        set_callback(&shared, null_callback());
    }));
    f.set_callback_to_fake();
    // The hook detached the callback before the recapture could capture.
    assert!(f.take_calls().is_empty());
    assert_eq!(f.take_events(), vec![CallbackEvent::FrameCaptureStart]);

    // The stale frame, the live frames and the idle timer stay silent.
    f.flush_posted_tasks();
    f.emit_frame_from_pipewire(default_frame(DEFAULT_SIZE));
    f.queue.fast_forward_by(TimeDelta::from_secs(2));
    assert!(f.take_events().is_empty());
    assert!(f.take_calls().is_empty());
}

#[test]
fn set_callback_invalidated_during_recapture_stays_disabled() {
    let mut f = Fixture::new();
    f.create_default_stream();
    f.start_capture_with_callback();

    // The callback is destroyed during the recapture, so frames stay off.
    let ephemeral = Rc::new(FakeCallback::default());
    let weak = Rc::downgrade(&ephemeral);
    let slot: Rc<RefCell<Option<Rc<FakeCallback>>>> = Rc::new(RefCell::new(Some(ephemeral)));
    {
        let slot_for_hook = Rc::clone(&slot);
        let borrowed = slot.borrow();
        let object = borrowed.as_ref().expect("the callback is in the slot");
        *object.start_hook.borrow_mut() = Some(Box::new(move || {
            slot_for_hook.borrow_mut().take();
        }));
    }
    f.mock.borrow_mut().frames.push_back(None);
    f.stream()
        .set_callback(weak as Weak<dyn DesktopCapturerCallback>);
    assert_eq!(f.take_calls(), vec![Call::CaptureFrame]);
    assert!(slot.borrow().is_none());

    let pending = f.queue.pending_count();
    let proxy = f.proxy_callback();
    proxy.on_frame_capture_start();
    proxy.on_capture_result(CaptureResult::Success, Some(default_frame(DEFAULT_SIZE)));
    assert_eq!(f.queue.pending_count(), pending);
    f.queue.fast_forward_by(TimeDelta::from_secs(2));
    assert!(f.take_calls().is_empty());
}

impl Fixture {
    /// `ExpectFallbackRestore()` with the default delay and target.
    fn expect_fallback_restore_default(&mut self) {
        self.expect_fallback_restore(TimeDelta::from_millis(500), DEFAULT_SIZE);
    }
}

#[test]
fn handles_active_frame_rate_change_and_notification() {
    for mode in [
        FrameRateUpdateMode::InPlace,
        FrameRateUpdateMode::ResolutionBounce,
    ] {
        let bounces = mode == FrameRateUpdateMode::ResolutionBounce;
        let screen_id: ScreenId = 9;
        let mut f = Fixture::new();
        let callback = f.recording_frame_rate_callback();
        f.create_stream(mode, DEFAULT_SIZE, Some(callback));
        f.stream().set_screen_id(screen_id);
        f.start_capture_with_callback();

        // The default rate of a fresh stream is a no-op.
        f.stream().set_max_frame_rate(60);
        assert!(f.take_calls().is_empty());
        assert!(f.take_frame_rate_calls().is_empty());

        f.stream().set_max_frame_rate(30);
        let expected = bounces.then_some(DEFAULT_SIZE);
        assert_eq!(f.take_frame_rate_calls(), vec![(screen_id, expected)]);
        if bounces {
            assert_eq!(
                f.take_calls(),
                vec![
                    Call::UpdateFrameRate(30),
                    Call::UpdateResolution(1918, 1080),
                ]
            );
            f.confirm_bounce(30);
        } else {
            assert_eq!(f.take_calls(), vec![Call::UpdateFrameRate(30)]);
            // Advancing past the fallback timer issues no resolution update.
            f.queue.fast_forward_by(TimeDelta::from_millis(600));
            assert!(f.take_calls().is_empty());
        }

        // A duplicate rate is a no-op.
        f.stream().set_max_frame_rate(30);
        assert!(f.take_calls().is_empty());
        assert!(f.take_frame_rate_calls().is_empty());

        // 0 FPS clamps to 1 FPS, which is a change, so it notifies and forwards.
        f.stream().set_max_frame_rate(1);
        assert_eq!(f.take_frame_rate_calls(), vec![(screen_id, expected)]);
        if bounces {
            assert_eq!(
                f.take_calls(),
                vec![Call::UpdateFrameRate(1), Call::UpdateResolution(1918, 1080),]
            );
        } else {
            assert_eq!(f.take_calls(), vec![Call::UpdateFrameRate(1)]);
        }
        f.stream().set_max_frame_rate(0);
        assert!(f.take_frame_rate_calls().is_empty());
        if bounces {
            f.confirm_bounce(1);
        }
    }
}

#[test]
fn skips_frame_rate_notification_while_stopped_or_unassigned_screen_id() {
    let mut f = Fixture::new();
    let callback = f.recording_frame_rate_callback();
    f.create_stream(FrameRateUpdateMode::InPlace, DEFAULT_SIZE, Some(callback));

    // While stopped, the rate is forwarded without a notification.
    f.set_rate_while_stopped(30);
    assert!(f.take_frame_rate_calls().is_empty());
    // A duplicate stopped rate is a no-op.
    f.stream().set_max_frame_rate(30);
    assert!(f.take_calls().is_empty());

    // An active stream with an unassigned screen ID does not notify either.
    f.start_capture_with_callback();
    f.stream().set_max_frame_rate(20);
    assert_eq!(f.take_calls(), vec![Call::UpdateFrameRate(20)]);
    assert!(f.take_frame_rate_calls().is_empty());

    f.stream().set_screen_id(INVALID_SCREEN_ID);
    f.stream().set_max_frame_rate(15);
    assert_eq!(f.take_calls(), vec![Call::UpdateFrameRate(15)]);
    assert!(f.take_frame_rate_calls().is_empty());
}

#[test]
fn rapid_frame_rate_change_mid_bounce_extends_timer_and_ignores_stale_events() {
    let mut f = Fixture::new();
    f.create_stream(FrameRateUpdateMode::ResolutionBounce, DEFAULT_SIZE, None);
    f.start_capture_with_callback();

    f.trigger_bounce(30);
    f.queue.fast_forward_by(TimeDelta::from_millis(300));

    // A new rate mid-bounce forwards the rate and restarts the 500 ms fallback,
    // without the bounce resolution again.
    f.stream().set_max_frame_rate(20);
    assert_eq!(f.take_calls(), vec![Call::UpdateFrameRate(20)]);

    // A stale format confirmation of 30 FPS, and a bounce-sized frame, do not
    // restore early.
    f.emit_format_changed(BOUNCED_SIZE, Some(30), 0);
    assert!(f.take_calls().is_empty());
    f.emit_and_expect_dropped_bounce_frame();
    assert!(f.take_calls().is_empty());

    // 250 ms later the restore is still pending. 250 ms after that it fires.
    f.queue.fast_forward_by(TimeDelta::from_millis(250));
    assert!(f.take_calls().is_empty());
    f.expect_fallback_restore(TimeDelta::from_millis(250), DEFAULT_SIZE);

    // A new bounce at 30 FPS, then a change to 20 FPS while the restore is
    // pending, forwards only the rate. Confirming 20 FPS restores the size.
    f.trigger_bounce(30);
    f.stream().set_max_frame_rate(20);
    assert_eq!(f.take_calls(), vec![Call::UpdateFrameRate(20)]);
    f.confirm_bounce(20);
}

#[test]
fn restores_only_on_matching_bounce_format() {
    struct Case {
        name: &'static str,
        first_rate_report: Option<u32>,
        second_rate_report: Option<u32>,
        emit_prior_format_before_bounce: bool,
        fixed_frame_rate: u32,
        expect_restore: bool,
    }
    let cases = [
        Case {
            name: "MatchingNegotiatedRate",
            first_rate_report: Some(30),
            second_rate_report: None,
            emit_prior_format_before_bounce: false,
            fixed_frame_rate: 0,
            expect_restore: true,
        },
        Case {
            name: "MismatchedNegotiatedRate",
            first_rate_report: Some(20),
            second_rate_report: None,
            emit_prior_format_before_bounce: false,
            fixed_frame_rate: 0,
            expect_restore: false,
        },
        Case {
            name: "NegotiatedRateTakesPrecedenceOverFixed",
            first_rate_report: Some(30),
            second_rate_report: None,
            emit_prior_format_before_bounce: false,
            fixed_frame_rate: 20,
            expect_restore: true,
        },
        Case {
            name: "FixedFrameRateFallbackMatches",
            first_rate_report: None,
            second_rate_report: None,
            emit_prior_format_before_bounce: false,
            fixed_frame_rate: 30,
            expect_restore: true,
        },
        Case {
            name: "FixedFrameRateFallbackMismatches",
            first_rate_report: None,
            second_rate_report: None,
            emit_prior_format_before_bounce: false,
            fixed_frame_rate: 20,
            expect_restore: false,
        },
        Case {
            name: "ZeroNegotiatedRateResetsPriorRate",
            first_rate_report: Some(20),
            second_rate_report: Some(0),
            emit_prior_format_before_bounce: false,
            fixed_frame_rate: 30,
            expect_restore: true,
        },
        Case {
            name: "NulloptRateAccepted",
            first_rate_report: None,
            second_rate_report: None,
            emit_prior_format_before_bounce: false,
            fixed_frame_rate: 0,
            expect_restore: true,
        },
        Case {
            name: "PriorTargetFormatKeepsBouncePending",
            first_rate_report: None,
            second_rate_report: None,
            emit_prior_format_before_bounce: true,
            fixed_frame_rate: 0,
            expect_restore: true,
        },
        Case {
            name: "PriorFormatConsumesNegotiatedRate",
            first_rate_report: Some(30),
            second_rate_report: None,
            emit_prior_format_before_bounce: true,
            fixed_frame_rate: 20,
            expect_restore: false,
        },
    ];
    for case in cases {
        let mut f = Fixture::new();
        f.create_stream(FrameRateUpdateMode::ResolutionBounce, DEFAULT_SIZE, None);
        f.start_capture_with_callback();
        f.trigger_bounce(30);

        let observer = f.observer();
        if let Some(rate) = case.first_rate_report {
            observer.on_frame_rate_changed(rate);
        }
        if let Some(rate) = case.second_rate_report {
            observer.on_frame_rate_changed(rate);
        }
        if case.emit_prior_format_before_bounce {
            // A non-bounce format consumes the negotiated rate.
            observer.on_format_changed(
                0,
                DEFAULT_SIZE.width() as u32,
                DEFAULT_SIZE.height() as u32,
                0,
                0,
            );
        }
        observer.on_format_changed(
            0,
            BOUNCED_SIZE.width() as u32,
            BOUNCED_SIZE.height() as u32,
            case.fixed_frame_rate,
            0,
        );
        f.flush_posted_tasks();
        let expected = if case.expect_restore {
            vec![Call::UpdateResolution(1920, 1080)]
        } else {
            vec![]
        };
        assert_eq!(f.take_calls(), expected, "case {}", case.name);
    }
}

#[test]
fn restart_after_rate_changed_while_stopped_bounces_and_notifies() {
    let mut f = Fixture::new();
    let screen_id: ScreenId = 11;
    let callback = f.recording_frame_rate_callback();
    f.create_stream(
        FrameRateUpdateMode::ResolutionBounce,
        DEFAULT_SIZE,
        Some(callback),
    );
    f.stream().set_screen_id(screen_id);
    f.start_capture_with_callback();

    f.stream().stop_video_capture();
    f.take_calls();
    f.set_rate_while_stopped(30);

    f.stream().start_video_capture();
    assert_eq!(
        f.take_frame_rate_calls(),
        vec![(screen_id, Some(DEFAULT_SIZE))]
    );
    assert_eq!(
        f.take_calls(),
        vec![Call::Start {
            node: TEST_NODE_ID,
            fd: INVALID_PIPEWIRE_FD,
            width: 1918,
            height: 1080,
            cursor_embedded: false,
        }]
    );
    f.confirm_bounce(30);
}

#[test]
fn restart_after_rate_reverted_while_stopped_skips_bounce_and_notification() {
    let mut f = Fixture::new();
    let screen_id: ScreenId = 11;
    let callback = f.recording_frame_rate_callback();
    f.create_stream(
        FrameRateUpdateMode::ResolutionBounce,
        DEFAULT_SIZE,
        Some(callback),
    );
    f.stream().set_screen_id(screen_id);
    f.start_capture_with_callback();

    f.trigger_bounce(30);
    assert_eq!(
        f.take_frame_rate_calls(),
        vec![(screen_id, Some(DEFAULT_SIZE))]
    );
    f.confirm_bounce(30);
    assert!(f.take_frame_rate_calls().is_empty());

    f.stream().stop_video_capture();
    f.take_calls();
    f.set_rate_while_stopped(60);
    f.set_rate_while_stopped(30);

    f.stream().start_video_capture();
    assert!(f.take_frame_rate_calls().is_empty());
    assert_eq!(
        f.take_calls(),
        vec![Call::Start {
            node: TEST_NODE_ID,
            fd: INVALID_PIPEWIRE_FD,
            width: 1920,
            height: 1080,
            cursor_embedded: false,
        }]
    );
    f.queue.fast_forward_by(TimeDelta::from_millis(600));
    assert!(f.take_calls().is_empty());
}

#[test]
fn restart_after_rate_and_resolution_changed_while_stopped_notifies_without_bounce() {
    let mut f = Fixture::new();
    let screen_id: ScreenId = 11;
    let callback = f.recording_frame_rate_callback();
    f.create_stream(
        FrameRateUpdateMode::ResolutionBounce,
        DEFAULT_SIZE,
        Some(callback),
    );
    f.stream().set_screen_id(screen_id);
    f.start_capture_with_callback();

    f.stream().stop_video_capture();
    f.take_calls();
    f.set_rate_while_stopped(30);
    let new_size = DesktopSize::new(1280, 720);
    f.stream().set_resolution(new_size);
    assert!(f.take_calls().is_empty());

    f.stream().start_video_capture();
    assert_eq!(f.take_frame_rate_calls(), vec![(screen_id, Some(new_size))]);
    assert_eq!(
        f.take_calls(),
        vec![Call::Start {
            node: TEST_NODE_ID,
            fd: INVALID_PIPEWIRE_FD,
            width: 1280,
            height: 720,
            cursor_embedded: false,
        }]
    );
    f.queue.fast_forward_by(TimeDelta::from_millis(600));
    assert!(f.take_calls().is_empty());
}

#[test]
fn restart_after_stop_during_pending_bounce_rebounces_and_notifies() {
    let mut f = Fixture::new();
    let screen_id: ScreenId = 11;
    let callback = f.recording_frame_rate_callback();
    f.create_stream(
        FrameRateUpdateMode::ResolutionBounce,
        DEFAULT_SIZE,
        Some(callback),
    );
    f.stream().set_screen_id(screen_id);
    f.start_capture_with_callback();

    f.trigger_bounce(30);
    assert_eq!(
        f.take_frame_rate_calls(),
        vec![(screen_id, Some(DEFAULT_SIZE))]
    );

    f.stop_stream();
    f.stream().start_video_capture();
    assert_eq!(
        f.take_frame_rate_calls(),
        vec![(screen_id, Some(DEFAULT_SIZE))]
    );
    assert_eq!(
        f.take_calls(),
        vec![Call::Start {
            node: TEST_NODE_ID,
            fd: INVALID_PIPEWIRE_FD,
            width: 1918,
            height: 1080,
            cursor_embedded: false,
        }]
    );
    f.confirm_bounce(30);
}

#[test]
fn restart_after_rate_reverted_during_pending_bounce_cancels_timer_and_skips_bounce() {
    let mut f = Fixture::new();
    let screen_id: ScreenId = 11;
    let callback = f.recording_frame_rate_callback();
    f.create_stream(
        FrameRateUpdateMode::ResolutionBounce,
        DEFAULT_SIZE,
        Some(callback),
    );
    f.stream().set_screen_id(screen_id);
    f.start_capture_with_callback();

    f.trigger_bounce(30);
    assert_eq!(
        f.take_frame_rate_calls(),
        vec![(screen_id, Some(DEFAULT_SIZE))]
    );

    f.stop_stream();
    f.set_rate_while_stopped(60);

    f.stream().start_video_capture();
    assert!(f.take_frame_rate_calls().is_empty());
    assert_eq!(
        f.take_calls(),
        vec![Call::Start {
            node: TEST_NODE_ID,
            fd: INVALID_PIPEWIRE_FD,
            width: 1920,
            height: 1080,
            cursor_embedded: false,
        }]
    );
    f.queue.fast_forward_by(TimeDelta::from_millis(600));
    assert!(f.take_calls().is_empty());
}

#[test]
fn restart_after_rate_changed_with_unassigned_screen_id_bounces_without_notify() {
    let mut f = Fixture::new();
    let callback = f.recording_frame_rate_callback();
    f.create_stream(
        FrameRateUpdateMode::ResolutionBounce,
        DEFAULT_SIZE,
        Some(callback),
    );
    f.start_capture_with_callback();

    f.stop_stream();
    f.set_rate_while_stopped(30);

    f.stream().start_video_capture();
    assert!(f.take_frame_rate_calls().is_empty());
    assert_eq!(
        f.take_calls(),
        vec![Call::Start {
            node: TEST_NODE_ID,
            fd: INVALID_PIPEWIRE_FD,
            width: 1918,
            height: 1080,
            cursor_embedded: false,
        }]
    );
    f.confirm_bounce(30);
}

#[test]
fn set_shared_memory_factory_during_pending_bounce_rebounces_and_drops_stale_format() {
    let mut f = Fixture::new();
    let screen_id: ScreenId = 12;
    let callback = f.recording_frame_rate_callback();
    f.create_stream(
        FrameRateUpdateMode::ResolutionBounce,
        DEFAULT_SIZE,
        Some(callback),
    );
    f.stream().set_screen_id(screen_id);
    f.start_capture_with_callback();

    f.trigger_bounce(30);
    assert_eq!(
        f.take_frame_rate_calls(),
        vec![(screen_id, Some(DEFAULT_SIZE))]
    );

    // A matching bounce format from session 1 is queued without a flush.
    let observer = f.observer();
    observer.on_frame_rate_changed(30);
    observer.on_format_changed(0, 1918, 1080, 0, 0);

    f.stream().set_shared_memory_factory(fake_factory());
    assert_eq!(
        f.take_frame_rate_calls(),
        vec![(screen_id, Some(DEFAULT_SIZE))]
    );
    assert_eq!(
        f.take_calls(),
        vec![
            Call::Stop,
            Call::SetSharedMemoryFactory,
            Call::Start {
                node: TEST_NODE_ID,
                fd: INVALID_PIPEWIRE_FD,
                width: 1918,
                height: 1080,
                cursor_embedded: false,
            },
        ]
    );

    // The stale format of session 1 does not restore session 2.
    f.flush_posted_tasks();
    assert!(f.take_calls().is_empty());

    f.confirm_bounce(30);
}

#[test]
fn start_failure_preserves_pending_bounce_and_notifies_before_each_attempt() {
    let mut f = Fixture::new();
    let screen_id: ScreenId = 15;
    let callback = f.recording_frame_rate_callback();
    f.create_stream(
        FrameRateUpdateMode::ResolutionBounce,
        DEFAULT_SIZE,
        Some(callback),
    );
    f.stream().set_screen_id(screen_id);
    f.start_capture_with_callback();
    f.stop_stream();
    f.set_rate_while_stopped(30);

    // The first attempt notifies, starts the bounce, and fails. It cleans up
    // without arming the restore timer.
    f.mock.borrow_mut().start_result = false;
    f.stream().start_video_capture();
    assert_eq!(
        f.take_frame_rate_calls(),
        vec![(screen_id, Some(DEFAULT_SIZE))]
    );
    assert_eq!(
        f.take_calls(),
        vec![
            Call::Start {
                node: TEST_NODE_ID,
                fd: INVALID_PIPEWIRE_FD,
                width: 1918,
                height: 1080,
                cursor_embedded: false,
            },
            Call::Stop,
        ]
    );

    // The retry notifies again, succeeds, and bounces.
    f.mock.borrow_mut().start_result = true;
    f.stream().start_video_capture();
    assert_eq!(
        f.take_frame_rate_calls(),
        vec![(screen_id, Some(DEFAULT_SIZE))]
    );
    assert_eq!(
        f.take_calls(),
        vec![Call::Start {
            node: TEST_NODE_ID,
            fd: INVALID_PIPEWIRE_FD,
            width: 1918,
            height: 1080,
            cursor_embedded: false,
        }]
    );
    f.confirm_bounce(30);

    // A failed bounce start does not arm a stale restore timer, which would
    // fire during a later non-bounce start within 500 ms.
    f.stop_stream();
    f.set_rate_while_stopped(20);
    f.mock.borrow_mut().start_result = false;
    f.stream().start_video_capture();
    assert_eq!(
        f.take_frame_rate_calls(),
        vec![(screen_id, Some(DEFAULT_SIZE))]
    );
    assert_eq!(
        f.take_calls(),
        vec![
            Call::Start {
                node: TEST_NODE_ID,
                fd: INVALID_PIPEWIRE_FD,
                width: 1918,
                height: 1080,
                cursor_embedded: false,
            },
            Call::Stop,
        ]
    );

    f.set_rate_while_stopped(30);
    f.mock.borrow_mut().start_result = true;
    f.stream().start_video_capture();
    assert!(f.take_frame_rate_calls().is_empty());
    assert_eq!(
        f.take_calls(),
        vec![Call::Start {
            node: TEST_NODE_ID,
            fd: INVALID_PIPEWIRE_FD,
            width: 1920,
            height: 1080,
            cursor_embedded: false,
        }]
    );
    f.queue.fast_forward_by(TimeDelta::from_millis(600));
    assert!(f.take_calls().is_empty());
}

#[test]
fn on_format_changed_before_set_callback_still_restores_bounce() {
    let mut f = Fixture::new();
    f.create_stream(FrameRateUpdateMode::ResolutionBounce, DEFAULT_SIZE, None);

    f.stream().start_video_capture();
    assert_eq!(f.take_calls().len(), 1);
    f.stop_stream();
    f.set_rate_while_stopped(30);

    // The start without a callback still bounces, and the confirmation restores.
    f.stream().start_video_capture();
    assert_eq!(
        f.take_calls(),
        vec![Call::Start {
            node: TEST_NODE_ID,
            fd: INVALID_PIPEWIRE_FD,
            width: 1918,
            height: 1080,
            cursor_embedded: false,
        }]
    );
    f.confirm_bounce(30);
}

#[test]
fn drops_bounce_frames_marks_next_frame_dirty_and_clears_filter_after_target_frame() {
    let mut f = Fixture::new();
    f.create_stream(FrameRateUpdateMode::ResolutionBounce, DEFAULT_SIZE, None);
    // A valid screen ID with no frame-rate callback exercises the null guard.
    f.stream().set_screen_id(7);
    f.start_capture_with_callback();
    f.consume_initial_dirty_frame();

    f.trigger_bounce(30);
    f.confirm_bounce(30);

    // A bounce-sized frame is dropped with a temporary error, and no restore is
    // sent again.
    f.emit_and_expect_dropped_bounce_frame();
    assert!(f.take_calls().is_empty());

    // The next target-sized frame is marked fully dirty, to recover damage lost
    // with the dropped frame.
    let small = DesktopRect::make_xywh(5, 5, 10, 10);
    f.emit_and_expect_frame(
        create_frame(DEFAULT_SIZE, small),
        Some(DesktopRect::make_size(DEFAULT_SIZE)),
    );

    // A restored target format keeps the filter armed across a temporary
    // null-frame error, until the first non-bounce frame arrives.
    f.emit_format_changed(DEFAULT_SIZE, Some(30), 0);
    let proxy = f.proxy_callback();
    proxy.on_frame_capture_start();
    proxy.on_capture_result(CaptureResult::ErrorTemporary, None);
    f.flush_posted_tasks();
    assert_eq!(
        f.take_events(),
        vec![
            CallbackEvent::FrameCaptureStart,
            CallbackEvent::CaptureResult(CaptureResult::ErrorTemporary, None),
        ]
    );

    f.emit_and_expect_dropped_bounce_frame();
    f.emit_and_expect_frame(
        create_frame(DEFAULT_SIZE, DesktopRect::make_xywh(2, 2, 6, 6)),
        Some(DesktopRect::make_size(DEFAULT_SIZE)),
    );
    f.emit_and_expect_frame(default_frame(BOUNCED_SIZE), None);
}

#[test]
fn start_path_bounce_drops_bounce_frames_then_full_dirty() {
    let mut f = Fixture::new();
    f.create_stream(FrameRateUpdateMode::ResolutionBounce, DEFAULT_SIZE, None);
    f.start_capture_with_callback();
    f.consume_initial_dirty_frame();

    f.stop_stream();
    f.set_rate_while_stopped(30);
    f.stream().start_video_capture();
    assert_eq!(
        f.take_calls(),
        vec![Call::Start {
            node: TEST_NODE_ID,
            fd: INVALID_PIPEWIRE_FD,
            width: 1918,
            height: 1080,
            cursor_embedded: false,
        }]
    );

    // Bounce-sized frames are dropped before and after the confirmation.
    f.emit_and_expect_dropped_bounce_frame();
    f.confirm_bounce(30);
    f.emit_and_expect_dropped_bounce_frame();

    // The first target-sized frame is fully dirty. Later frames keep damage.
    let rect = DesktopRect::make_xywh(1, 1, 4, 4);
    f.emit_and_expect_frame(
        create_frame(DEFAULT_SIZE, rect),
        Some(DesktopRect::make_size(DEFAULT_SIZE)),
    );
    f.emit_and_expect_frame(create_frame(DEFAULT_SIZE, rect), Some(rect));
}

#[test]
fn new_bounce_after_restored_format_keeps_restore_pending() {
    let mut f = Fixture::new();
    f.create_stream(FrameRateUpdateMode::ResolutionBounce, DEFAULT_SIZE, None);
    f.start_capture_with_callback();
    f.consume_initial_dirty_frame();

    f.trigger_bounce(30);
    f.confirm_bounce(30);
    f.emit_format_changed(DEFAULT_SIZE, Some(30), 0);

    // A new bounce starts before any target-sized frame arrives. The frame of
    // the earlier cycle does not clear the new filter or the restore.
    f.trigger_bounce(20);
    f.emit_and_expect_frame(default_frame(DEFAULT_SIZE), None);
    f.emit_and_expect_dropped_bounce_frame();
    f.confirm_bounce(20);
}

#[test]
fn stop_and_restart_bounce_after_restored_format_keeps_restore_pending() {
    let mut f = Fixture::new();
    f.create_stream(FrameRateUpdateMode::ResolutionBounce, DEFAULT_SIZE, None);
    f.start_capture_with_callback();
    f.consume_initial_dirty_frame();

    f.trigger_bounce(30);
    f.confirm_bounce(30);
    f.emit_format_changed(DEFAULT_SIZE, Some(30), 0);

    // Stopping clears the restored flag, so a non-bounce frame after a start
    // bounce does not cancel the new bounce.
    f.stop_stream();
    f.set_rate_while_stopped(20);
    f.stream().start_video_capture();
    assert_eq!(
        f.take_calls(),
        vec![Call::Start {
            node: TEST_NODE_ID,
            fd: INVALID_PIPEWIRE_FD,
            width: 1918,
            height: 1080,
            cursor_embedded: false,
        }]
    );
    f.emit_and_expect_frame(default_frame(DEFAULT_SIZE), None);
    f.emit_and_expect_dropped_bounce_frame();
    f.confirm_bounce(20);
}

#[test]
fn stuck_bounce_filter_clears_after_deadline_and_resets_compositor_rate() {
    let mut f = Fixture::new();
    f.create_stream(FrameRateUpdateMode::ResolutionBounce, DEFAULT_SIZE, None);
    f.start_capture_with_callback();
    f.consume_initial_dirty_frame();

    f.trigger_bounce(30);
    f.confirm_bounce(30);

    // Bounce-sized frames within the 2 s deadline are dropped. The steps stay
    // under the 1 s idle timer.
    f.emit_and_expect_dropped_bounce_frame();
    f.queue.fast_forward_by(TimeDelta::from_millis(950));
    f.emit_and_expect_dropped_bounce_frame();
    f.queue.fast_forward_by(TimeDelta::from_millis(950));
    f.emit_and_expect_dropped_bounce_frame();

    // At 2 s after the restore, the filter clears and the frame is fully dirty.
    f.queue.fast_forward_by(TimeDelta::from_millis(100));
    let small = DesktopRect::make_xywh(1, 1, 4, 4);
    f.emit_and_expect_frame(
        create_frame(BOUNCED_SIZE, small),
        Some(DesktopRect::make_size(BOUNCED_SIZE)),
    );
    // The next bounce-sized frame keeps its own damage.
    f.emit_and_expect_frame(create_frame(BOUNCED_SIZE, small), Some(small));

    // The compositor rate is unknown (0), so restarting at 30 FPS bounces again.
    f.stop_stream();
    f.stream().start_video_capture();
    assert_eq!(
        f.take_calls(),
        vec![Call::Start {
            node: TEST_NODE_ID,
            fd: INVALID_PIPEWIRE_FD,
            width: 1918,
            height: 1080,
            cursor_embedded: false,
        }]
    );
}

#[test]
fn stuck_bounce_filter_recovers_via_idle_frame_timer() {
    let mut f = Fixture::new();
    f.create_stream(FrameRateUpdateMode::ResolutionBounce, DEFAULT_SIZE, None);
    f.start_capture_with_callback();
    f.consume_initial_dirty_frame();

    f.trigger_bounce(30);
    f.confirm_bounce(30);

    // On a static desktop the 1 s idle tick skips the cached bounce frame.
    f.mock
        .borrow_mut()
        .frames
        .push_back(Some(default_frame(BOUNCED_SIZE)));
    f.queue.fast_forward_by(TimeDelta::from_secs(1));
    assert_eq!(f.take_calls(), vec![Call::CaptureFrame]);
    assert!(f.take_events().is_empty());

    // At 2 s the filter clears, and the cached frame is sent fully dirty.
    f.mock
        .borrow_mut()
        .frames
        .push_back(Some(default_frame(BOUNCED_SIZE)));
    f.queue.fast_forward_by(TimeDelta::from_secs(1));
    assert_eq!(f.take_calls(), vec![Call::CaptureFrame]);
    assert_eq!(
        f.take_events(),
        vec![
            CallbackEvent::FrameCaptureStart,
            CallbackEvent::CaptureResult(
                CaptureResult::Success,
                Some((
                    BOUNCED_SIZE,
                    DesktopRegion::from_rect(DesktopRect::make_size(BOUNCED_SIZE))
                )),
            ),
        ]
    );
}

#[test]
fn stuck_bounce_filter_after_restored_format_preserves_compositor_mode() {
    let mut f = Fixture::new();
    let screen_id: ScreenId = 19;
    let callback = f.recording_frame_rate_callback();
    f.create_stream(
        FrameRateUpdateMode::ResolutionBounce,
        DEFAULT_SIZE,
        Some(callback),
    );
    f.stream().set_screen_id(screen_id);
    f.start_capture_with_callback();
    f.consume_initial_dirty_frame();

    f.trigger_bounce(30);
    assert_eq!(
        f.take_frame_rate_calls(),
        vec![(screen_id, Some(DEFAULT_SIZE))]
    );
    f.confirm_bounce(30);
    f.emit_format_changed(DEFAULT_SIZE, Some(30), 0);

    // No target-sized buffer arrives before the deadline. The idle tick skips
    // at 1 s, and clears the filter at 2 s.
    f.mock
        .borrow_mut()
        .frames
        .push_back(Some(default_frame(BOUNCED_SIZE)));
    f.queue.fast_forward_by(TimeDelta::from_secs(1));
    assert_eq!(f.take_calls(), vec![Call::CaptureFrame]);
    assert!(f.take_events().is_empty());

    f.mock
        .borrow_mut()
        .frames
        .push_back(Some(default_frame(BOUNCED_SIZE)));
    f.queue.fast_forward_by(TimeDelta::from_secs(1));
    assert_eq!(f.take_calls(), vec![Call::CaptureFrame]);
    let events = f.take_events();
    assert_eq!(events.len(), 2, "events: {events:?}");
    assert_eq!(events[0], CallbackEvent::FrameCaptureStart);

    // The restored format was confirmed, so the compositor mode is valid, and
    // a restart at 30 FPS skips the bounce and the notification.
    f.stop_stream();
    f.stream().start_video_capture();
    assert_eq!(
        f.take_calls(),
        vec![Call::Start {
            node: TEST_NODE_ID,
            fd: INVALID_PIPEWIRE_FD,
            width: 1920,
            height: 1080,
            cursor_embedded: false,
        }]
    );
    assert!(f.take_frame_rate_calls().is_empty());
}

#[test]
fn set_resolution_mid_bounce_clears_filter_after_deadline() {
    let mut f = Fixture::new();
    f.create_stream(FrameRateUpdateMode::ResolutionBounce, DEFAULT_SIZE, None);
    f.start_capture_with_callback();
    f.consume_initial_dirty_frame();

    f.trigger_bounce(30);

    let new_size = DesktopSize::new(1280, 720);
    f.stream().set_resolution(new_size);
    assert_eq!(f.take_calls(), vec![Call::UpdateResolution(1280, 720)]);

    // Stale bounce-sized frames are dropped within 2 s of the resize, and then
    // pass once the deadline has elapsed.
    f.queue.fast_forward_by(TimeDelta::from_millis(950));
    f.emit_and_expect_dropped_bounce_frame();
    f.queue.fast_forward_by(TimeDelta::from_millis(950));
    f.emit_and_expect_dropped_bounce_frame();
    f.queue.fast_forward_by(TimeDelta::from_millis(100));
    f.emit_and_expect_frame(
        create_frame(BOUNCED_SIZE, DesktopRect::make_xywh(1, 1, 4, 4)),
        Some(DesktopRect::make_size(BOUNCED_SIZE)),
    );
}

#[test]
fn fallback_timer_restores_and_filters_late_bounce_frames() {
    let mut f = Fixture::new();
    f.create_stream(FrameRateUpdateMode::ResolutionBounce, DEFAULT_SIZE, None);
    f.start_capture_with_callback();
    f.consume_initial_dirty_frame();

    f.trigger_bounce(30);

    // No bounce format arrives within 500 ms, so the fallback restores.
    f.expect_fallback_restore_default();

    // A target-size format before the bounce is observed does not clear the
    // filter.
    f.emit_format_changed(DEFAULT_SIZE, Some(30), 0);
    assert!(f.take_calls().is_empty());

    // A target-sized frame arrives first and is delivered.
    f.emit_and_expect_frame(default_frame(DEFAULT_SIZE), None);

    // A late bounce-sized frame is filtered, with no second restore.
    f.emit_and_expect_dropped_bounce_frame();
    assert!(f.take_calls().is_empty());

    // The next target-sized frame is fully dirty.
    f.emit_and_expect_frame(
        create_frame(DEFAULT_SIZE, DesktopRect::make_xywh(1, 1, 4, 4)),
        Some(DesktopRect::make_size(DEFAULT_SIZE)),
    );
}

#[test]
fn fallback_timer_filters_late_bounce_frames_after_prior_confirmed_bounce() {
    let mut f = Fixture::new();
    f.create_stream(FrameRateUpdateMode::ResolutionBounce, DEFAULT_SIZE, None);
    f.start_capture_with_callback();
    f.consume_initial_dirty_frame();

    f.trigger_bounce(30);
    f.confirm_bounce(30);

    // A new bounce at 20 FPS resets the bounce-format observation.
    f.trigger_bounce(20);
    f.expect_fallback_restore_default();

    // A target-size format before the bounce does not clear the filter.
    f.emit_format_changed(DEFAULT_SIZE, Some(20), 0);
    f.emit_and_expect_frame(default_frame(DEFAULT_SIZE), None);

    assert!(f.take_calls().is_empty());
    f.emit_and_expect_dropped_bounce_frame();
    assert!(f.take_calls().is_empty());

    f.emit_and_expect_frame(
        create_frame(DEFAULT_SIZE, DesktopRect::make_xywh(1, 1, 4, 4)),
        Some(DesktopRect::make_size(DEFAULT_SIZE)),
    );
}

#[test]
fn idle_frame_timer_rearms_during_pending_restore_and_on_bounce_cached_frame() {
    let mut f = Fixture::new();
    f.create_stream(FrameRateUpdateMode::ResolutionBounce, DEFAULT_SIZE, None);
    f.start_capture_with_callback();
    f.consume_initial_dirty_frame();

    // The idle timer fires inside the restore window of a bounce.
    f.queue.fast_forward_by(TimeDelta::from_millis(950));
    f.trigger_bounce(30);

    // At 1000 ms the restore is pending, so the idle tick emits nothing and
    // re-arms itself.
    f.queue.fast_forward_by(TimeDelta::from_millis(50));
    assert!(f.take_calls().is_empty());
    assert!(f.take_events().is_empty());

    // At 1450 ms the fallback restores the size.
    f.expect_fallback_restore(TimeDelta::from_millis(450), DEFAULT_SIZE);

    // At 2000 ms the cached frame is still bounce-sized, so it is dropped and
    // the tick re-arms.
    f.mock
        .borrow_mut()
        .frames
        .push_back(Some(default_frame(BOUNCED_SIZE)));
    f.queue.fast_forward_by(TimeDelta::from_millis(550));
    assert_eq!(f.take_calls(), vec![Call::CaptureFrame]);
    assert!(f.take_events().is_empty());

    // At 3000 ms a target-sized frame is sent with an empty damage region.
    f.mock
        .borrow_mut()
        .frames
        .push_back(Some(default_frame(DEFAULT_SIZE)));
    f.queue.fast_forward_by(TimeDelta::from_secs(1));
    assert_eq!(f.take_calls(), vec![Call::CaptureFrame]);
    assert_eq!(
        f.take_events(),
        vec![
            CallbackEvent::FrameCaptureStart,
            CallbackEvent::CaptureResult(
                CaptureResult::Success,
                Some((DEFAULT_SIZE, DesktopRegion::new())),
            ),
        ]
    );
}

#[test]
fn recapture_filters_cached_bounce_frame() {
    let mut f = Fixture::new();
    f.create_stream(FrameRateUpdateMode::ResolutionBounce, DEFAULT_SIZE, None);
    f.start_capture_with_callback();
    f.consume_initial_dirty_frame();

    f.trigger_bounce(30);
    f.confirm_bounce(30);

    // A recapture of a bounce-sized cached frame is converted to a temporary
    // error.
    f.mock
        .borrow_mut()
        .frames
        .push_back(Some(default_frame(BOUNCED_SIZE)));
    f.stream().set_use_damage_region(false);
    assert_eq!(
        f.take_calls(),
        vec![Call::SetUseDamageRegion(false), Call::CaptureFrame]
    );
    assert_eq!(
        f.take_events(),
        vec![
            CallbackEvent::FrameCaptureStart,
            CallbackEvent::CaptureResult(CaptureResult::ErrorTemporary, None),
        ]
    );

    // The next delivered frame is fully dirty.
    f.emit_and_expect_frame(
        create_frame(DEFAULT_SIZE, DesktopRect::make_xywh(2, 2, 8, 8)),
        Some(DesktopRect::make_size(DEFAULT_SIZE)),
    );
}

#[test]
fn set_pipewire_stream_resets_bounce_state() {
    let mut f = Fixture::new();
    f.create_stream(FrameRateUpdateMode::ResolutionBounce, DEFAULT_SIZE, None);
    f.start_capture_with_callback();
    f.trigger_bounce(30);

    // Rebinding cancels the fallback timer and clears the bounce filter, and
    // clears the compositor mode.
    const NEW_NODE_ID: u32 = 99;
    f.stream().set_pipewire_stream(
        NEW_NODE_ID,
        DEFAULT_SIZE,
        "new-mapping",
        INVALID_PIPEWIRE_FD,
    );
    f.queue.fast_forward_by(TimeDelta::from_millis(600));
    assert!(f.take_calls().is_empty());

    f.emit_and_expect_frame(default_frame(BOUNCED_SIZE), None);

    f.stop_stream();
    f.stream().start_video_capture();
    assert_eq!(
        f.take_calls(),
        vec![Call::Start {
            node: NEW_NODE_ID,
            fd: INVALID_PIPEWIRE_FD,
            width: 1920,
            height: 1080,
            cursor_embedded: false,
        }]
    );

    // The rebound stream has no bounce filter.
    f.emit_and_expect_frame(default_frame(BOUNCED_SIZE), None);
}

#[test]
fn dropping_bounce_frame_rearms_idle_frame_timer() {
    let mut f = Fixture::new();
    f.create_stream(FrameRateUpdateMode::ResolutionBounce, DEFAULT_SIZE, None);
    f.start_capture_with_callback();
    f.consume_initial_dirty_frame();

    f.trigger_bounce(30);
    f.confirm_bounce(30);

    // A capture starts just before the idle tick, so the tick returns early
    // while the capture is in progress.
    f.queue.fast_forward_by(TimeDelta::from_millis(950));
    f.proxy_callback().on_frame_capture_start();
    f.flush_posted_tasks();
    assert_eq!(f.take_events(), vec![CallbackEvent::FrameCaptureStart]);

    f.queue.fast_forward_by(TimeDelta::from_millis(50));
    assert!(f.take_calls().is_empty());

    // Dropping the bounce frame re-arms the idle timer.
    f.proxy_callback()
        .on_capture_result(CaptureResult::Success, Some(default_frame(BOUNCED_SIZE)));
    f.flush_posted_tasks();
    assert_eq!(
        f.take_events(),
        vec![CallbackEvent::CaptureResult(
            CaptureResult::ErrorTemporary,
            None
        )]
    );

    // A second later the idle tick sends a fully dirty frame.
    f.mock
        .borrow_mut()
        .frames
        .push_back(Some(default_frame(DEFAULT_SIZE)));
    f.queue.fast_forward_by(TimeDelta::from_secs(1));
    assert_eq!(f.take_calls(), vec![Call::CaptureFrame]);
    assert_eq!(
        f.take_events(),
        vec![
            CallbackEvent::FrameCaptureStart,
            CallbackEvent::CaptureResult(
                CaptureResult::Success,
                Some((
                    DEFAULT_SIZE,
                    DesktopRegion::from_rect(DesktopRect::make_size(DEFAULT_SIZE))
                )),
            ),
        ]
    );
}

#[test]
fn reverting_rate_mid_bounce_still_notifies_with_target_resolution_and_restores() {
    let mut f = Fixture::new();
    let screen_id: ScreenId = 13;
    let callback = f.recording_frame_rate_callback();
    f.create_stream(
        FrameRateUpdateMode::ResolutionBounce,
        DEFAULT_SIZE,
        Some(callback),
    );
    f.stream().set_screen_id(screen_id);
    f.start_capture_with_callback();

    f.trigger_bounce(30);
    assert_eq!(
        f.take_frame_rate_calls(),
        vec![(screen_id, Some(DEFAULT_SIZE))]
    );

    // Reverting to 60 FPS while the restore is pending still gives the target
    // resolution to the resizer, and only the rate is forwarded.
    f.stream().set_max_frame_rate(60);
    assert_eq!(
        f.take_frame_rate_calls(),
        vec![(screen_id, Some(DEFAULT_SIZE))]
    );
    assert_eq!(f.take_calls(), vec![Call::UpdateFrameRate(60)]);

    f.confirm_bounce(60);
}

#[test]
fn narrow_resolution_bounces_width_upward() {
    let mut f = Fixture::new();
    let narrow = DesktopSize::new(2, 100);
    f.create_stream(FrameRateUpdateMode::ResolutionBounce, narrow, None);

    f.stream().start_video_capture();
    assert_eq!(
        f.take_calls(),
        vec![Call::Start {
            node: TEST_NODE_ID,
            fd: INVALID_PIPEWIRE_FD,
            width: 2,
            height: 100,
            cursor_embedded: false,
        }]
    );

    // A width of 2 or less grows by 2 px, not shrinks.
    f.trigger_bounce_to(30, DesktopSize::new(4, 100));
}

#[test]
fn set_resolution_updates_compositor_mode_for_subsequent_frame_rate_bounce() {
    let mut f = Fixture::new();
    f.create_stream(FrameRateUpdateMode::ResolutionBounce, DEFAULT_SIZE, None);
    f.start_capture_with_callback();

    let resized = DesktopSize::new(1280, 720);
    f.stream().set_resolution(resized);
    assert_eq!(f.take_calls(), vec![Call::UpdateResolution(1280, 720)]);

    // A later rate change bounces relative to the new size.
    f.trigger_bounce_to(30, DesktopSize::new(1278, 720));
    f.confirm_bounce_to(30, DesktopSize::new(1278, 720), resized);
}

#[test]
fn set_resolution_mid_bounce_cancels_restore_timer() {
    let mut f = Fixture::new();
    f.create_stream(FrameRateUpdateMode::ResolutionBounce, DEFAULT_SIZE, None);
    f.start_capture_with_callback();

    f.trigger_bounce(30);

    // The unchanged target size is a no-op, and the bounce completes.
    f.stream().set_resolution(DEFAULT_SIZE);
    assert!(f.take_calls().is_empty());
    f.confirm_bounce(30);

    // A resize mid-bounce cancels the restore timer, so it does not revert the
    // new size.
    f.trigger_bounce(60);
    let new_size = DesktopSize::new(1280, 720);
    f.stream().set_resolution(new_size);
    assert_eq!(f.take_calls(), vec![Call::UpdateResolution(1280, 720)]);

    f.queue.fast_forward_by(TimeDelta::from_millis(600));
    assert!(f.take_calls().is_empty());

    // Late bounce-sized frames are still filtered, until a resize to the bounce
    // size clears the filter.
    f.emit_and_expect_dropped_bounce_frame();
    f.stream().set_resolution(BOUNCED_SIZE);
    assert_eq!(f.take_calls(), vec![Call::UpdateResolution(1918, 1080)]);
    f.emit_and_expect_frame(default_frame(BOUNCED_SIZE), None);
}

#[test]
fn stop_video_capture_mid_bounce_cancels_restore_timer() {
    let mut f = Fixture::new();
    f.create_stream(FrameRateUpdateMode::ResolutionBounce, DEFAULT_SIZE, None);
    f.start_capture_with_callback();

    f.trigger_bounce(30);
    f.stop_stream();

    // The restore timer does not fire after the capture stops.
    f.queue.fast_forward_by(TimeDelta::from_millis(600));
    assert!(f.take_calls().is_empty());
}

#[test]
fn fallback_unconfirmed_mode_triggers_rebounce_until_late_confirmation() {
    let mut f = Fixture::new();
    f.create_stream(FrameRateUpdateMode::ResolutionBounce, DEFAULT_SIZE, None);
    f.start_capture_with_callback();

    f.trigger_bounce(30);
    f.confirm_bounce(30);

    // 120 FPS is requested, but PipeWire reports 60 FPS, so the confirmation
    // does not match and the restore stays pending.
    f.trigger_bounce(120);
    f.emit_format_changed(BOUNCED_SIZE, Some(60), 0);

    // A target-size format while the restore is pending does not clear the
    // bounce filter, even after a mismatched bounce format.
    f.emit_format_changed(DEFAULT_SIZE, Some(120), 0);
    f.emit_and_expect_dropped_bounce_frame();

    // The fallback restores the target width, and marks the rate unknown.
    f.expect_fallback_restore_default();

    // A restart at 120 FPS still bounces, since 120 FPS was not confirmed.
    f.stop_stream();
    f.stream().start_video_capture();
    assert_eq!(
        f.take_calls(),
        vec![Call::Start {
            node: TEST_NODE_ID,
            fd: INVALID_PIPEWIRE_FD,
            width: 1918,
            height: 1080,
            cursor_embedded: false,
        }]
    );

    // The fallback restores again. A late matching confirmation commits 120 FPS,
    // without a second resolution update.
    f.expect_fallback_restore_default();
    f.emit_format_changed(BOUNCED_SIZE, Some(120), 0);
    assert!(f.take_calls().is_empty());

    // A restart at 120 FPS now starts at the target size.
    f.stop_stream();
    f.stream().start_video_capture();
    assert_eq!(
        f.take_calls(),
        vec![Call::Start {
            node: TEST_NODE_ID,
            fd: INVALID_PIPEWIRE_FD,
            width: 1920,
            height: 1080,
            cursor_embedded: false,
        }]
    );

    // A bounce to 20 FPS falls back unconfirmed, and then reverting to 120 FPS
    // still bounces, since the rate was marked unknown.
    f.trigger_bounce(20);
    f.expect_fallback_restore_default();
    f.trigger_bounce(120);
    f.confirm_bounce(120);
}

#[test]
fn recapture_filters_cached_bounce_frame_after_restored_format() {
    let mut f = Fixture::new();
    f.create_stream(FrameRateUpdateMode::ResolutionBounce, DEFAULT_SIZE, None);
    f.start_capture_with_callback();
    f.consume_initial_dirty_frame();

    f.trigger_bounce(30);
    f.confirm_bounce(30);
    f.emit_format_changed(DEFAULT_SIZE, Some(30), 0);

    // The cached frame is still bounce-sized until a target-sized buffer arrives,
    // so a recapture must filter it.
    f.mock
        .borrow_mut()
        .frames
        .push_back(Some(default_frame(BOUNCED_SIZE)));
    f.stream().set_use_damage_region(false);
    assert_eq!(
        f.take_calls(),
        vec![Call::SetUseDamageRegion(false), Call::CaptureFrame]
    );
    assert_eq!(
        f.take_events(),
        vec![
            CallbackEvent::FrameCaptureStart,
            CallbackEvent::CaptureResult(CaptureResult::ErrorTemporary, None),
        ]
    );

    // A delivered target-sized frame recovers the full damage.
    f.emit_and_expect_frame(
        create_frame(DEFAULT_SIZE, DesktopRect::make_xywh(2, 2, 8, 8)),
        Some(DesktopRect::make_size(DEFAULT_SIZE)),
    );
}
