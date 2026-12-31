// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/webrtc_mouse_cursor_monitor_adaptor.{h,cc}`.
//!
//! The adaptor turns the callbacks of a webrtc cursor monitor into the
//! callbacks of [`MouseCursorMonitor`]. `webrtc::MouseCursorMonitor` is not
//! ported, so it is the trait [`WebrtcMouseCursorMonitor`] here. The C++ timer
//! is a task of the [`TaskQueue`] of the adaptor.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use remoting_base_s2::protocol::mouse_cursor_monitor::{MouseCursorCallback, MouseCursorMonitor};
use remoting_host_s1::desktop_display_info_monitor::DesktopDisplayInfoMonitor;
use remoting_host_s1::webrtc_types::DesktopVector;

/// Poll mouse shape at least 10 times a second.
const K_MAX_CURSOR_CAPTURE_INTERVAL: TimeDelta = TimeDelta::from_millis(100);
/// Poll mouse shape at most 100 times a second.
const K_MIN_CURSOR_CAPTURE_INTERVAL: TimeDelta = TimeDelta::from_millis(10);

/// `WebrtcMouseCursorMonitorAdaptor::GetDefaultCaptureInterval()`.
pub fn get_default_capture_interval() -> TimeDelta {
    K_MAX_CURSOR_CAPTURE_INTERVAL
}

/// `webrtc::MouseCursorMonitor::Mode`. The adaptor always asks for the shape
/// and the position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    ShapeAndPosition,
}

/// `webrtc::MouseCursorMonitor::Callback`.
pub trait WebrtcMouseCursorCallback<Cursor> {
    /// Called when the cursor shape has changed. The callee owns the cursor.
    fn on_mouse_cursor(&mut self, cursor: Box<Cursor>);

    /// Called with the global absolute position of the cursor.
    fn on_mouse_cursor_position(&mut self, position: &DesktopVector);
}

/// `webrtc::MouseCursorMonitor`: polls the cursor and reports it to the
/// callback given to [`Self::init`] when [`Self::capture`] runs.
pub trait WebrtcMouseCursorMonitor {
    /// `webrtc::MouseCursor`.
    type Cursor;

    /// Starts the monitor with `callback`. The monitor keeps the callback.
    fn init(&mut self, callback: Box<dyn WebrtcMouseCursorCallback<Self::Cursor>>, mode: Mode);

    /// Captures the cursor now, and reports what has changed.
    fn capture(&mut self);
}

/// The state that the webrtc callbacks and the adaptor share. It is kept apart
/// from the cursor monitor, so that a callback can run while the monitor is
/// capturing.
struct Shared<Cursor> {
    /// The callback set by `init`. Taken out while it runs, so that the
    /// `RefCell` is not borrowed during the call.
    callback: Option<Box<dyn MouseCursorCallback<Cursor>>>,
    display_info_monitor: Box<dyn DesktopDisplayInfoMonitor>,
}

/// The webrtc callback of the adaptor. It forwards to [`Shared`].
struct CallbackForwarder<Cursor> {
    shared: Rc<RefCell<Shared<Cursor>>>,
}

impl<Cursor> WebrtcMouseCursorCallback<Cursor> for CallbackForwarder<Cursor> {
    fn on_mouse_cursor(&mut self, cursor: Box<Cursor>) {
        let callback = self.shared.borrow_mut().callback.take();
        if let Some(mut callback) = callback {
            callback.on_mouse_cursor(cursor);
            self.shared.borrow_mut().callback = Some(callback);
        }
    }

    fn on_mouse_cursor_position(&mut self, position: &DesktopVector) {
        let fractional_position = {
            let shared = self.shared.borrow();
            let Some(display_info) = shared.display_info_monitor.get_latest_display_info() else {
                return;
            };
            // If the position is in no display, the C++ logs an error. Logging
            // is left out of the port.
            display_info.to_fractional_coordinate(position)
        };
        let Some(fractional_position) = fractional_position else {
            return;
        };
        let callback = self.shared.borrow_mut().callback.take();
        if let Some(mut callback) = callback {
            callback.on_mouse_cursor_fractional_position(&fractional_position);
            self.shared.borrow_mut().callback = Some(callback);
        }
    }
}

/// The capture timer. Starting it again cancels the earlier one. A capture
/// that restarts the timer is not followed by the capture of the old timer.
#[derive(Default)]
struct CaptureTimer {
    generation: Cell<u64>,
    task: Cell<Option<TaskId>>,
}

/// Posts a capture of `monitor` after `interval`, which posts the next one
/// while the timer keeps `generation`.
fn schedule_capture<M>(
    task_queue: &TaskQueue,
    monitor: Rc<RefCell<M>>,
    timer: Rc<CaptureTimer>,
    generation: u64,
    interval: TimeDelta,
) where
    M: WebrtcMouseCursorMonitor + 'static,
{
    let id = task_queue.post_delayed(interval, {
        let task_queue = task_queue.clone();
        let monitor = monitor.clone();
        let timer = timer.clone();
        move || {
            if timer.generation.get() != generation {
                return;
            }
            timer.task.set(None);
            monitor.borrow_mut().capture();
            // A callback may have restarted the timer, which keeps its own
            // generation. Then this one must not repeat.
            if timer.generation.get() == generation {
                schedule_capture(&task_queue, monitor, timer, generation, interval);
            }
        }
    });
    timer.task.set(Some(id));
}

/// Adapts a [`WebrtcMouseCursorMonitor`] to [`MouseCursorMonitor`].
pub struct WebrtcMouseCursorMonitorAdaptor<M>
where
    M: WebrtcMouseCursorMonitor + 'static,
{
    task_queue: TaskQueue,
    cursor_monitor: Rc<RefCell<M>>,
    shared: Rc<RefCell<Shared<M::Cursor>>>,
    capture_timer: Rc<CaptureTimer>,
}

impl<M> WebrtcMouseCursorMonitorAdaptor<M>
where
    M: WebrtcMouseCursorMonitor + 'static,
{
    /// The timer runs on `task_queue`, which the caller drives.
    pub fn new(
        task_queue: TaskQueue,
        cursor_monitor: M,
        display_info_monitor: Box<dyn DesktopDisplayInfoMonitor>,
    ) -> Self {
        Self {
            task_queue,
            cursor_monitor: Rc::new(RefCell::new(cursor_monitor)),
            shared: Rc::new(RefCell::new(Shared {
                callback: None,
                display_info_monitor,
            })),
            capture_timer: Rc::new(CaptureTimer::default()),
        }
    }

    /// Starts the capture timer with `interval`, and cancels the one that runs.
    fn start_capture_timer(&self, interval: TimeDelta) {
        if let Some(id) = self.capture_timer.task.take() {
            self.task_queue.cancel(id);
        }
        let generation = self.capture_timer.generation.get().wrapping_add(1);
        self.capture_timer.generation.set(generation);
        schedule_capture(
            &self.task_queue,
            self.cursor_monitor.clone(),
            self.capture_timer.clone(),
            generation,
            interval,
        );
    }
}

impl<M> Drop for WebrtcMouseCursorMonitorAdaptor<M>
where
    M: WebrtcMouseCursorMonitor + 'static,
{
    fn drop(&mut self) {
        if let Some(id) = self.capture_timer.task.take() {
            self.task_queue.cancel(id);
        }
    }
}

impl<M> MouseCursorMonitor for WebrtcMouseCursorMonitorAdaptor<M>
where
    M: WebrtcMouseCursorMonitor + 'static,
{
    type Cursor = M::Cursor;

    fn init(&mut self, callback: Box<dyn MouseCursorCallback<M::Cursor>>) {
        self.shared.borrow_mut().callback = Some(callback);
        self.cursor_monitor.borrow_mut().init(
            Box::new(CallbackForwarder {
                shared: self.shared.clone(),
            }),
            Mode::ShapeAndPosition,
        );
        self.shared.borrow_mut().display_info_monitor.start();
        self.start_capture_timer(get_default_capture_interval());
    }

    fn set_preferred_capture_interval(&mut self, interval: TimeDelta) {
        let interval = if interval < K_MIN_CURSOR_CAPTURE_INTERVAL {
            K_MIN_CURSOR_CAPTURE_INTERVAL
        } else if interval > K_MAX_CURSOR_CAPTURE_INTERVAL {
            K_MAX_CURSOR_CAPTURE_INTERVAL
        } else {
            interval
        };
        self.start_capture_timer(interval);
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::observers::Subscription;
    use chromium_proto::remoting::proto::coordinates::FractionalCoordinate;

    use remoting_host_s1::desktop_display_info::{DesktopDisplayInfo, DisplayGeometry};

    use super::*;

    const K_FAKE_SCREEN_ID: i64 = 123;
    const K_FAKE_DISPLAY_WIDTH: i32 = 1920;
    const K_FAKE_DISPLAY_HEIGHT: i32 = 1080;

    /// The cursor type of the fake webrtc monitor: the image size and the
    /// hotspot, as `webrtc::MouseCursor` has them.
    #[derive(Clone, Debug, PartialEq)]
    struct TestCursor {
        image_size: (i32, i32),
        hotspot: DesktopVector,
    }

    /// Records what the protocol callback receives.
    #[derive(Default)]
    struct RecordingCallback {
        cursors: Rc<RefCell<Vec<TestCursor>>>,
        positions: Rc<RefCell<Vec<FractionalCoordinate>>>,
    }

    impl MouseCursorCallback<TestCursor> for RecordingCallback {
        fn on_mouse_cursor(&mut self, cursor: Box<TestCursor>) {
            self.cursors.borrow_mut().push(*cursor);
        }

        fn on_mouse_cursor_fractional_position(
            &mut self,
            fractional_position: &FractionalCoordinate,
        ) {
            self.positions
                .borrow_mut()
                .push(fractional_position.clone());
        }
    }

    /// The fake webrtc monitor. It sends what the test sets, when it captures.
    #[derive(Default)]
    struct FakeMouseCursorMonitor {
        callback: Option<Box<dyn WebrtcMouseCursorCallback<TestCursor>>>,
        mode: Option<Mode>,
        capture_call_count: usize,
        cursor_to_send: Option<TestCursor>,
        position_to_send: Option<DesktopVector>,
    }

    impl WebrtcMouseCursorMonitor for FakeMouseCursorMonitor {
        type Cursor = TestCursor;

        fn init(&mut self, callback: Box<dyn WebrtcMouseCursorCallback<TestCursor>>, mode: Mode) {
            assert!(self.callback.is_none());
            self.callback = Some(callback);
            self.mode = Some(mode);
        }

        fn capture(&mut self) {
            self.capture_call_count += 1;
            if let (Some(cursor), Some(callback)) =
                (self.cursor_to_send.take(), self.callback.as_mut())
            {
                callback.on_mouse_cursor(Box::new(cursor));
            }
            if let (Some(position), Some(callback)) =
                (self.position_to_send.take(), self.callback.as_mut())
            {
                callback.on_mouse_cursor_position(&position);
            }
        }
    }

    /// The fake display info monitor, with one display.
    struct FakeDesktopDisplayInfoMonitor {
        started: bool,
        info: Option<DesktopDisplayInfo>,
    }

    impl FakeDesktopDisplayInfoMonitor {
        fn with_display() -> Self {
            let mut info = DesktopDisplayInfo::default();
            info.add_display(DisplayGeometry::new(
                K_FAKE_SCREEN_ID,
                0,
                0,
                K_FAKE_DISPLAY_WIDTH as u32,
                K_FAKE_DISPLAY_HEIGHT as u32,
                96,
                32,
                true,
                String::new(),
            ));
            Self {
                started: false,
                info: Some(info),
            }
        }
    }

    impl DesktopDisplayInfoMonitor for FakeDesktopDisplayInfoMonitor {
        fn start(&mut self) {
            self.started = true;
        }

        fn is_started(&self) -> bool {
            self.started
        }

        fn get_latest_display_info(&self) -> Option<&DesktopDisplayInfo> {
            self.info.as_ref()
        }

        fn add_callback(&mut self, _callback: Rc<dyn Fn()>) -> Subscription {
            unreachable!("the adaptor does not add callbacks")
        }
    }

    /// The fixture of the C++ test.
    struct Fixture {
        task_queue: TaskQueue,
        callback: RecordingCallback,
        adaptor: WebrtcMouseCursorMonitorAdaptor<FakeMouseCursorMonitor>,
    }

    impl Fixture {
        fn new() -> Self {
            Self::with_display_info(FakeDesktopDisplayInfoMonitor::with_display())
        }

        fn with_display_info(display_info: FakeDesktopDisplayInfoMonitor) -> Self {
            let task_queue = TaskQueue::default();
            let adaptor = WebrtcMouseCursorMonitorAdaptor::new(
                task_queue.clone(),
                FakeMouseCursorMonitor::default(),
                Box::new(display_info),
            );
            Self {
                task_queue,
                callback: RecordingCallback::default(),
                adaptor,
            }
        }

        fn init(&mut self) {
            let callback = RecordingCallback {
                cursors: self.callback.cursors.clone(),
                positions: self.callback.positions.clone(),
            };
            self.adaptor.init(Box::new(callback));
        }

        fn fast_forward_by(&self, delta: TimeDelta) {
            self.task_queue.fast_forward_by(delta);
        }

        fn capture_call_count(&self) -> usize {
            self.adaptor.cursor_monitor.borrow().capture_call_count
        }

        fn display_info_started(&self) -> bool {
            self.adaptor
                .shared
                .borrow()
                .display_info_monitor
                .is_started()
        }
    }

    #[test]
    fn capture_cursor_shape() {
        let mut fixture = Fixture::new();
        fixture.adaptor.cursor_monitor.borrow_mut().cursor_to_send = Some(TestCursor {
            image_size: (64, 32),
            hotspot: DesktopVector::new(11, 12),
        });
        fixture.init();
        fixture.fast_forward_by(get_default_capture_interval());
        let cursors = fixture.callback.cursors.borrow();
        assert_eq!(cursors.len(), 1);
        assert_eq!(cursors[0].image_size, (64, 32));
        assert_eq!(cursors[0].hotspot, DesktopVector::new(11, 12));
    }

    #[test]
    fn capture_cursor_position_no_display_info_does_not_report_fractional_position() {
        let mut display_info = FakeDesktopDisplayInfoMonitor::with_display();
        display_info.info = None;
        let mut fixture = Fixture::with_display_info(display_info);
        fixture.adaptor.cursor_monitor.borrow_mut().position_to_send = Some(DesktopVector::new(
            K_FAKE_DISPLAY_WIDTH - 1,
            K_FAKE_DISPLAY_HEIGHT - 1,
        ));
        fixture.init();
        fixture.fast_forward_by(get_default_capture_interval());
        assert!(fixture.display_info_started());
        assert!(fixture.callback.positions.borrow().is_empty());
        assert_eq!(fixture.capture_call_count(), 1);
    }

    #[test]
    fn capture_cursor_position_cursor_not_in_display_does_not_report_fractional_position() {
        let mut fixture = Fixture::new();
        fixture.adaptor.cursor_monitor.borrow_mut().position_to_send = Some(DesktopVector::new(
            K_FAKE_DISPLAY_WIDTH + 1,
            K_FAKE_DISPLAY_HEIGHT + 1,
        ));
        fixture.init();
        fixture.fast_forward_by(get_default_capture_interval());
        assert!(fixture.display_info_started());
        assert!(fixture.callback.positions.borrow().is_empty());
        assert_eq!(fixture.capture_call_count(), 1);
    }

    #[test]
    fn capture_cursor_position_cursor_in_display_reports_fractional_position() {
        let mut fixture = Fixture::new();
        fixture.adaptor.cursor_monitor.borrow_mut().position_to_send = Some(DesktopVector::new(
            K_FAKE_DISPLAY_WIDTH - 1,
            K_FAKE_DISPLAY_HEIGHT - 1,
        ));
        fixture.init();
        fixture.fast_forward_by(get_default_capture_interval());
        assert!(fixture.display_info_started());
        let positions = fixture.callback.positions.borrow();
        assert_eq!(positions.len(), 1);
        assert_eq!(positions[0].screen_id, Some(K_FAKE_SCREEN_ID));
        assert_eq!(positions[0].x, Some(1.0));
        assert_eq!(positions[0].y, Some(1.0));
    }

    #[test]
    fn default_capture_interval() {
        let mut fixture = Fixture::new();
        fixture.init();
        assert_eq!(fixture.capture_call_count(), 0);
        fixture.fast_forward_by(get_default_capture_interval() - TimeDelta::from_millis(1));
        assert_eq!(fixture.capture_call_count(), 0);
        fixture.fast_forward_by(TimeDelta::from_millis(1));
        assert_eq!(fixture.capture_call_count(), 1);
        fixture.fast_forward_by(get_default_capture_interval());
        assert_eq!(fixture.capture_call_count(), 2);
    }

    #[test]
    fn set_preferred_capture_interval() {
        let mut fixture = Fixture::new();
        fixture.init();
        let test_capture_interval = TimeDelta::from_millis(15);
        fixture
            .adaptor
            .set_preferred_capture_interval(test_capture_interval);
        assert_eq!(fixture.capture_call_count(), 0);
        fixture.fast_forward_by(test_capture_interval - TimeDelta::from_millis(1));
        assert_eq!(fixture.capture_call_count(), 0);
        fixture.fast_forward_by(TimeDelta::from_millis(2));
        assert_eq!(fixture.capture_call_count(), 1);
        fixture.fast_forward_by(test_capture_interval);
        assert_eq!(fixture.capture_call_count(), 2);
    }
}
