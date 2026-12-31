// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `pipewire_desktop_capturer`, ported from
//! `pipewire_desktop_capturer_unittest.cc`.
//!
//! The C++ tests use a strict mock of the stream. Each step checks the exact
//! calls that the stream received, in the order they were made.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::Subscription;
use remoting_base_s2::protocol::desktop_capturer::DesktopCapturer;
use remoting_host_s1::webrtc_types::{DesktopSize, DesktopVector, ScreenId};
use remoting_host_s5::linux::capture_stream::{CaptureStream, CursorObserver};
use remoting_host_s8::pipewire_capture_stream::{
    CaptureResult, DesktopCapturerCallback, DesktopFrame, SharedMemoryFactory,
};

use super::PipewireDesktopCapturer;

/// A call that the stream received.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Call {
    /// `SetCallback()`. `alive` is true when the callback is not null.
    SetCallback {
        alive: bool,
    },
    StartVideoCapture,
    StopVideoCapture,
    SetSharedMemoryFactory,
    SetMaxFrameRate(u32),
}

/// The fake of `FakeCaptureStream`. It records the calls. Any call that the
/// capturer does not make panics, as a strict mock does.
#[derive(Default)]
struct FakeCaptureStream {
    calls: Vec<Call>,
}

impl CaptureStream for FakeCaptureStream {
    type SharedMemoryFactory = dyn SharedMemoryFactory;
    type Callback = dyn DesktopCapturerCallback;
    type MouseCursor = ();

    fn set_pipewire_stream(
        &mut self,
        _pipewire_node: u32,
        _initial_resolution: DesktopSize,
        _mapping_id: &str,
        _pipewire_fd: i32,
    ) {
        panic!("unexpected call: set_pipewire_stream");
    }

    fn start_video_capture(&mut self) {
        self.calls.push(Call::StartVideoCapture);
    }

    fn stop_video_capture(&mut self) {
        self.calls.push(Call::StopVideoCapture);
    }

    fn set_callback(&mut self, callback: Weak<dyn DesktopCapturerCallback>) {
        self.calls.push(Call::SetCallback {
            alive: callback.upgrade().is_some(),
        });
    }

    fn set_use_damage_region(&mut self, _use_damage_region: bool) {
        panic!("unexpected call: set_use_damage_region");
    }

    fn set_resolution(&mut self, _new_resolution: DesktopSize) {
        panic!("unexpected call: set_resolution");
    }

    fn set_max_frame_rate(&mut self, frame_rate: u32) {
        self.calls.push(Call::SetMaxFrameRate(frame_rate));
    }

    fn set_shared_memory_factory(&mut self, _shared_memory_factory: Box<dyn SharedMemoryFactory>) {
        self.calls.push(Call::SetSharedMemoryFactory);
    }

    fn capture_cursor(&mut self) -> Option<Box<()>> {
        panic!("unexpected call: capture_cursor");
    }

    fn capture_cursor_position(&self) -> Option<DesktopVector> {
        panic!("unexpected call: capture_cursor_position");
    }

    fn add_cursor_observer(&mut self, _observer: Rc<dyn CursorObserver<Self>>) -> Subscription
    where
        Self: 'static,
    {
        panic!("unexpected call: add_cursor_observer");
    }

    fn mapping_id(&self) -> &str {
        panic!("unexpected call: mapping_id");
    }

    fn resolution(&self) -> DesktopSize {
        panic!("unexpected call: resolution");
    }

    fn set_screen_id(&mut self, _screen_id: ScreenId) {
        panic!("unexpected call: set_screen_id");
    }

    fn screen_id(&self) -> ScreenId {
        panic!("unexpected call: screen_id");
    }
}

/// `MockCapturerCallback`. The tests deliver no frames, so it does nothing.
struct MockCapturerCallback;

impl DesktopCapturerCallback for MockCapturerCallback {
    fn on_frame_capture_start(&self) {}

    fn on_capture_result(&self, _result: CaptureResult, _frame: Option<Box<DesktopFrame>>) {}
}

fn new_callback() -> Box<dyn DesktopCapturerCallback> {
    Box::new(MockCapturerCallback)
}

/// Takes the calls that the stream has received since the last call.
fn take_calls(stream: &RefCell<FakeCaptureStream>) -> Vec<Call> {
    std::mem::take(&mut stream.borrow_mut().calls)
}

/// The calls of `ExpectTeardown()`: the callback is cleared, the capture is
/// stopped and the shared memory factory is reset.
fn teardown_calls() -> Vec<Call> {
    vec![
        Call::SetCallback { alive: false },
        Call::StopVideoCapture,
        Call::SetSharedMemoryFactory,
    ]
}

/// Creates a stream that stays alive, and a capturer over it.
fn new_capturer() -> (
    Rc<RefCell<FakeCaptureStream>>,
    PipewireDesktopCapturer<FakeCaptureStream>,
) {
    let stream = Rc::new(RefCell::new(FakeCaptureStream::default()));
    let capturer = PipewireDesktopCapturer::new(Rc::downgrade(&stream));
    (stream, capturer)
}

#[test]
fn redundant_unpause_is_no_op() {
    let (stream, mut capturer) = new_capturer();

    capturer.start(new_callback());
    assert_eq!(
        take_calls(&stream),
        vec![Call::SetCallback { alive: true }, Call::StartVideoCapture]
    );

    // Redundant Pause(false) on startup should be a no-op (no spurious 60 FPS
    // renegotiation).
    capturer.pause(false);
    assert_eq!(take_calls(&stream), vec![]);

    drop(capturer);
    assert_eq!(take_calls(&stream), teardown_calls());
}

#[test]
fn forwards_max_frame_rate_while_paused() {
    let (stream, mut capturer) = new_capturer();

    capturer.start(new_callback());
    assert_eq!(
        take_calls(&stream),
        vec![Call::SetCallback { alive: true }, Call::StartVideoCapture]
    );

    capturer.pause(true);
    assert_eq!(
        take_calls(&stream),
        vec![Call::SetCallback { alive: false }]
    );

    // Frame-rate updates must still be forwarded while paused so the stream
    // carries the new rate without replaying a cached rate on resume.
    capturer.set_max_frame_rate(15);
    assert_eq!(take_calls(&stream), vec![Call::SetMaxFrameRate(15)]);

    capturer.pause(false);
    assert_eq!(take_calls(&stream), vec![Call::SetCallback { alive: true }]);

    drop(capturer);
    assert_eq!(take_calls(&stream), teardown_calls());
}

#[test]
fn pause_and_resume_detaches_and_reattaches_callback() {
    let (stream, mut capturer) = new_capturer();

    capturer.start(new_callback());
    assert_eq!(
        take_calls(&stream),
        vec![Call::SetCallback { alive: true }, Call::StartVideoCapture]
    );

    // Pausing detaches the frame callback while keeping the PipeWire stream
    // active for resizes and cursor/local-input metadata.
    capturer.pause(true);
    capturer.pause(true);
    assert_eq!(
        take_calls(&stream),
        vec![Call::SetCallback { alive: false }]
    );

    capturer.pause(false);
    assert_eq!(take_calls(&stream), vec![Call::SetCallback { alive: true }]);

    drop(capturer);
    assert_eq!(take_calls(&stream), teardown_calls());
}

#[test]
fn pause_before_start_starts_stream_without_attaching_callback() {
    let (stream, mut capturer) = new_capturer();

    capturer.pause(true);
    assert_eq!(take_calls(&stream), vec![]);

    // Start() starts the PipeWire stream so resizes and local-input monitoring
    // remain active, but defers attaching the frame callback until resumed.
    capturer.start(new_callback());
    assert_eq!(take_calls(&stream), vec![Call::StartVideoCapture]);

    capturer.pause(false);
    assert_eq!(take_calls(&stream), vec![Call::SetCallback { alive: true }]);

    drop(capturer);
    assert_eq!(take_calls(&stream), teardown_calls());
}

#[test]
fn resume_before_start_does_not_attach_callback() {
    let (stream, mut capturer) = new_capturer();

    capturer.pause(true);
    // No callback yet, so pausing and resuming before Start() are no-ops on the
    // stream.
    capturer.pause(false);
    assert_eq!(take_calls(&stream), vec![]);

    capturer.start(new_callback());
    assert_eq!(
        take_calls(&stream),
        vec![Call::SetCallback { alive: true }, Call::StartVideoCapture]
    );

    drop(capturer);
    assert_eq!(take_calls(&stream), teardown_calls());
}

#[test]
fn calls_after_stream_destroyed_are_no_ops() {
    let stream = Rc::new(RefCell::new(FakeCaptureStream::default()));
    let mut capturer = PipewireDesktopCapturer::new(Rc::downgrade(&stream));
    drop(stream);

    // Every call finds that the stream is gone, so none of them panics. The
    // stream is not called, since it no longer exists.
    capturer.pause(true);
    capturer.pause(false);
    capturer.start(new_callback());
    capturer.set_max_frame_rate(30);
    drop(capturer);
}
