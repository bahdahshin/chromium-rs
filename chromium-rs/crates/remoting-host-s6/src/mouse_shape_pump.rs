// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Captures the mouse cursor shape and sends it to a cursor shape stub. Ports
//! `remoting/host/mouse_shape_pump.{h,cc}`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use chromium_proto::remoting::proto::control::{CursorShapeInfo, HostCursorPosition};
use chromium_proto::remoting::proto::coordinates::FractionalCoordinate;
use remoting_base_s2::protocol::cursor_shape_stub::CursorShapeStub;
use remoting_base_s2::protocol::mouse_cursor_monitor::{MouseCursorCallback, MouseCursorMonitor};

/// `webrtc::DesktopFrame::kBytesPerPixel`, the size of an ARGB pixel.
const BYTES_PER_PIXEL: usize = 4;

/// The image of a cursor, as `webrtc::DesktopFrame` describes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CursorImage<'a> {
    /// `size().width()` and `size().height()` of the image.
    pub width: i32,
    pub height: i32,
    /// The number of bytes from one row to the next.
    pub stride: i32,
    /// Whether the pixel format is `webrtc::FOURCC_ARGB`.
    pub is_argb: bool,
    /// `dpi().x()` of the image.
    pub dpi_x: i32,
    /// The pixels, or `None` if the image has no data (`data()` is null).
    pub data: Option<&'a [u8]>,
}

/// A cursor, which is `webrtc::MouseCursor` in C++.
pub trait MouseCursorData {
    /// The image of the cursor, or `None` if there is none.
    fn image(&self) -> Option<CursorImage<'_>>;
    /// The hotspot of the cursor, `hotspot().x()`.
    fn hotspot_x(&self) -> i32;
    /// The hotspot of the cursor, `hotspot().y()`.
    fn hotspot_y(&self) -> i32;
}

/// The state that the monitor's callback and the pump share.
struct Shared {
    /// The stub that receives the cursor. `None` if there is no stub.
    cursor_shape_stub: Option<Rc<RefCell<dyn CursorShapeStub>>>,
    send_cursor_position_to_client: bool,
}

/// The callback that the monitor calls. It holds the shared state, because the
/// monitor owns the callback.
struct Callback {
    shared: Rc<RefCell<Shared>>,
}

/// `MouseShapePump` is responsible for capturing mouse shape using
/// `MouseCursorMonitor` and sending it to a `CursorShapeStub`.
///
/// The cursor shape stub is shared with the caller through `Rc<RefCell<_>>`
/// instead of a raw pointer. The stub must not be borrowed while the pump
/// delivers a cursor, as that would panic.
pub struct MouseShapePump<M: MouseCursorMonitor>
where
    M::Cursor: MouseCursorData,
{
    mouse_cursor_monitor: M,
    shared: Rc<RefCell<Shared>>,
}

impl<M: MouseCursorMonitor> MouseShapePump<M>
where
    M::Cursor: MouseCursorData + Sized,
{
    /// Creates the pump and starts the monitor with the pump as its callback.
    pub fn new(
        mut mouse_cursor_monitor: M,
        cursor_shape_stub: Option<Rc<RefCell<dyn CursorShapeStub>>>,
    ) -> Self {
        let shared = Rc::new(RefCell::new(Shared {
            cursor_shape_stub,
            send_cursor_position_to_client: false,
        }));
        mouse_cursor_monitor.init(Box::new(Callback {
            shared: Rc::clone(&shared),
        }));
        Self {
            mouse_cursor_monitor,
            shared,
        }
    }

    /// Sets the preferred interval between two cursor captures.
    pub fn set_cursor_capture_interval(&mut self, new_interval: TimeDelta) {
        self.mouse_cursor_monitor
            .set_preferred_capture_interval(new_interval);
    }

    /// Turns on or off the sending of the cursor position to the client. When
    /// it is turned off, an empty `HostCursorPosition` is sent, to disable
    /// rendering of the host's cursor and revert to tracking the cursor position
    /// locally.
    pub fn set_send_cursor_position_to_client(&mut self, send_cursor_position_to_client: bool) {
        // The borrow of the shared state ends before the stub is called.
        let stub = {
            let mut shared = self.shared.borrow_mut();
            if send_cursor_position_to_client == shared.send_cursor_position_to_client {
                return;
            }
            shared.send_cursor_position_to_client = send_cursor_position_to_client;
            if send_cursor_position_to_client {
                None
            } else {
                shared.cursor_shape_stub.clone()
            }
        };
        if let Some(stub) = stub {
            let position = HostCursorPosition::default();
            stub.borrow_mut().set_host_cursor_position(&position);
        }
    }
}

/// Converts a cursor into the `CursorShapeInfo` that is sent to the client.
///
/// # Panics
///
/// Panics if the pixel format is not ARGB, or if the stride, the width or the
/// height is negative. The C++ code checks these with `CHECK`.
pub fn cursor_shape_info(cursor: &impl MouseCursorData) -> CursorShapeInfo {
    let mut cursor_proto = CursorShapeInfo {
        data: Some(Vec::new()),
        ..CursorShapeInfo::default()
    };
    match cursor.image() {
        Some(image) if image.data.is_some() => {
            cursor_proto.width = Some(image.width);
            cursor_proto.height = Some(image.height);
            cursor_proto.hotspot_x = Some(cursor.hotspot_x());
            cursor_proto.hotspot_y = Some(cursor.hotspot_y());
            if image.dpi_x > 0 {
                cursor_proto.dpi = Some(image.dpi_x);
            }
            // `CHECK_EQ(pixel_format, FOURCC_ARGB)` in C++. The pixel format is a
            // flag here, as only ARGB is accepted.
            assert!(image.is_argb, "the cursor image must be ARGB");
            assert!(image.stride >= 0, "the cursor stride must not be negative");
            assert!(image.height >= 0, "the cursor height must not be negative");
            assert!(image.width >= 0, "the cursor width must not be negative");
            let stride = usize::try_from(image.stride).unwrap_or(0);
            let height = usize::try_from(image.height).unwrap_or(0);
            let width = usize::try_from(image.width).unwrap_or(0);
            let row_size = width * BYTES_PER_PIXEL;
            let pixels = image.data.unwrap_or(&[]);
            let data = cursor_proto.data.get_or_insert_with(Vec::new);
            let mut offset = 0usize;
            for _ in 0..height {
                // A row that is not in the buffer is left out, so that the pump never
                // reads past the end of the pixels.
                let Some(row) = pixels.get(offset..).and_then(|rest| rest.get(..row_size)) else {
                    break;
                };
                data.extend_from_slice(row);
                offset += stride;
            }
        }
        _ => {
            cursor_proto.width = Some(0);
            cursor_proto.height = Some(0);
            cursor_proto.hotspot_x = Some(0);
            cursor_proto.hotspot_y = Some(0);
        }
    }
    cursor_proto
}

impl<C: MouseCursorData> MouseCursorCallback<C> for Callback {
    fn on_mouse_cursor(&mut self, cursor: Box<C>) {
        // The borrow of the shared state ends before the stub is called.
        let stub = self.shared.borrow().cursor_shape_stub.clone();
        let Some(stub) = stub else {
            return;
        };
        let cursor_proto = cursor_shape_info(cursor.as_ref());
        stub.borrow_mut().set_cursor_shape(&cursor_proto);
    }

    fn on_mouse_cursor_fractional_position(&mut self, fractional_position: &FractionalCoordinate) {
        let stub = {
            let shared = self.shared.borrow();
            if !shared.send_cursor_position_to_client {
                return;
            }
            shared.cursor_shape_stub.clone()
        };
        if let Some(stub) = stub {
            let position = HostCursorPosition {
                fractional_coordinate: Some(fractional_position.clone()),
                ..HostCursorPosition::default()
            };
            stub.borrow_mut().set_host_cursor_position(&position);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use chromium_proto::remoting::proto::control::{CursorShapeInfo, HostCursorPosition};
    use chromium_proto::remoting::proto::coordinates::FractionalCoordinate;
    use std::cell::RefCell;
    use std::rc::Rc;

    const CURSOR_WIDTH: i32 = 64;
    const CURSOR_HEIGHT: i32 = 32;
    const HOTSPOT_X: i32 = 11;
    const HOTSPOT_Y: i32 = 12;

    /// A cursor of `CURSOR_WIDTH` by `CURSOR_HEIGHT` ARGB pixels, which is the
    /// `webrtc::MouseCursor` that the C++ test makes from a `BasicDesktopFrame`.
    struct TestCursor {
        pixels: Vec<u8>,
    }

    impl TestCursor {
        fn new() -> Self {
            let stride = CURSOR_WIDTH as usize * BYTES_PER_PIXEL;
            Self {
                pixels: vec![0; stride * CURSOR_HEIGHT as usize],
            }
        }
    }

    impl MouseCursorData for TestCursor {
        fn image(&self) -> Option<CursorImage<'_>> {
            Some(CursorImage {
                width: CURSOR_WIDTH,
                height: CURSOR_HEIGHT,
                stride: CURSOR_WIDTH * BYTES_PER_PIXEL as i32,
                is_argb: true,
                dpi_x: 0,
                data: Some(&self.pixels),
            })
        }
        fn hotspot_x(&self) -> i32 {
            HOTSPOT_X
        }
        fn hotspot_y(&self) -> i32 {
            HOTSPOT_Y
        }
    }

    /// The state of the monitor. The test keeps a handle to it, since the pump
    /// owns the monitor.
    #[derive(Default)]
    struct MonitorState {
        callback: Option<Box<dyn MouseCursorCallback<TestCursor>>>,
        capture_interval: TimeDelta,
    }

    #[derive(Clone, Default)]
    struct TestMouseCursorMonitor {
        state: Rc<RefCell<MonitorState>>,
    }

    impl MouseCursorMonitor for TestMouseCursorMonitor {
        type Cursor = TestCursor;

        fn init(&mut self, callback: Box<dyn MouseCursorCallback<TestCursor>>) {
            let mut state = self.state.borrow_mut();
            assert!(state.callback.is_none(), "init is called once");
            state.callback = Some(callback);
        }

        fn set_preferred_capture_interval(&mut self, interval: TimeDelta) {
            self.state.borrow_mut().capture_interval = interval;
        }
    }

    impl TestMouseCursorMonitor {
        /// Runs `f` on the callback. The callback is taken out of the state while
        /// `f` runs, so that the state is not borrowed then.
        fn with_callback(&self, f: impl FnOnce(&mut dyn MouseCursorCallback<TestCursor>)) {
            let callback = self.state.borrow_mut().callback.take();
            let Some(mut callback) = callback else {
                panic!("the monitor has no callback");
            };
            f(callback.as_mut());
            self.state.borrow_mut().callback = Some(callback);
        }

        fn send_mouse_cursor(&self) {
            self.with_callback(|callback| {
                callback.on_mouse_cursor(Box::new(TestCursor::new()));
            });
        }

        fn send_fractional_cursor_position(&self, position: &FractionalCoordinate) {
            self.with_callback(|callback| {
                callback.on_mouse_cursor_fractional_position(position);
            });
        }

        fn capture_interval(&self) -> TimeDelta {
            self.state.borrow().capture_interval
        }
    }

    /// A stub that records what the pump sends.
    #[derive(Default)]
    struct RecordingStub {
        cursor_shapes: Vec<CursorShapeInfo>,
        cursor_positions: Vec<HostCursorPosition>,
    }

    impl CursorShapeStub for RecordingStub {
        fn set_cursor_shape(&mut self, cursor_shape: &CursorShapeInfo) {
            self.cursor_shapes.push(cursor_shape.clone());
        }
        fn set_host_cursor_position(&mut self, position: &HostCursorPosition) {
            self.cursor_positions.push(position.clone());
        }
    }

    fn position(screen_id: i64, x: f32, y: f32) -> FractionalCoordinate {
        FractionalCoordinate {
            screen_id: Some(screen_id),
            x: Some(x),
            y: Some(y),
            ..FractionalCoordinate::default()
        }
    }

    fn make_pump(
        monitor: &TestMouseCursorMonitor,
        stub: &Rc<RefCell<RecordingStub>>,
    ) -> MouseShapePump<TestMouseCursorMonitor> {
        let shared_stub: Rc<RefCell<dyn CursorShapeStub>> = stub.clone();
        MouseShapePump::new(monitor.clone(), Some(shared_stub))
    }

    #[test]
    fn on_mouse_cursor_sends_cursor_shape() {
        let monitor = TestMouseCursorMonitor::default();
        let stub = Rc::new(RefCell::new(RecordingStub::default()));
        let _pump = make_pump(&monitor, &stub);
        monitor.send_mouse_cursor();

        let stub = stub.borrow();
        assert_eq!(stub.cursor_shapes.len(), 1);
        let Some(cursor_shape) = stub.cursor_shapes.first() else {
            panic!("no cursor shape was sent");
        };
        assert_eq!(cursor_shape.width, Some(CURSOR_WIDTH));
        assert_eq!(cursor_shape.height, Some(CURSOR_HEIGHT));
        assert_eq!(cursor_shape.hotspot_x, Some(HOTSPOT_X));
        assert_eq!(cursor_shape.hotspot_y, Some(HOTSPOT_Y));
        assert_eq!(
            cursor_shape.data.as_ref().map(Vec::len),
            Some((CURSOR_WIDTH * CURSOR_HEIGHT) as usize * BYTES_PER_PIXEL)
        );
    }

    #[test]
    fn on_mouse_cursor_fractional_position_sends_position_to_client() {
        let monitor = TestMouseCursorMonitor::default();
        let stub = Rc::new(RefCell::new(RecordingStub::default()));
        let mut pump = make_pump(&monitor, &stub);
        pump.set_send_cursor_position_to_client(true);

        monitor.send_fractional_cursor_position(&position(1, 0.5, 0.5));

        let stub = stub.borrow();
        assert_eq!(stub.cursor_positions.len(), 1);
        let Some(captured) = stub.cursor_positions.first() else {
            panic!("no cursor position was sent");
        };
        let Some(coordinate) = &captured.fractional_coordinate else {
            panic!("the position has no fractional coordinate");
        };
        assert_eq!(coordinate.screen_id, Some(1));
        assert_eq!(coordinate.x, Some(0.5));
        assert_eq!(coordinate.y, Some(0.5));
    }

    #[test]
    fn on_mouse_cursor_fractional_position_disabled_does_not_send_position() {
        let monitor = TestMouseCursorMonitor::default();
        let stub = Rc::new(RefCell::new(RecordingStub::default()));
        let mut pump = make_pump(&monitor, &stub);
        pump.set_send_cursor_position_to_client(false);

        monitor.send_fractional_cursor_position(&position(1, 0.5, 0.5));

        assert!(stub.borrow().cursor_positions.is_empty());
    }

    #[test]
    fn set_send_cursor_position_to_client_from_true_to_false_sends_empty_position() {
        let monitor = TestMouseCursorMonitor::default();
        let stub = Rc::new(RefCell::new(RecordingStub::default()));
        let mut pump = make_pump(&monitor, &stub);

        pump.set_send_cursor_position_to_client(true);
        assert!(stub.borrow().cursor_positions.is_empty());
        pump.set_send_cursor_position_to_client(false);

        let stub = stub.borrow();
        assert_eq!(stub.cursor_positions.len(), 1);
        let Some(captured) = stub.cursor_positions.first() else {
            panic!("no cursor position was sent");
        };
        assert!(captured.fractional_coordinate.is_none());
    }

    #[test]
    fn set_cursor_capture_interval_is_passed_to_the_monitor() {
        let monitor = TestMouseCursorMonitor::default();
        let stub = Rc::new(RefCell::new(RecordingStub::default()));
        let mut pump = make_pump(&monitor, &stub);
        pump.set_cursor_capture_interval(TimeDelta::from_millis(250));
        assert_eq!(monitor.capture_interval(), TimeDelta::from_millis(250));
    }
}
