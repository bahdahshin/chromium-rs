// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/pipewire_mouse_cursor_capturer.h` and `.cc`.
//!
//! The capturer keeps the latest cursor shape and position of the PipeWire
//! streams. Its `Observer`s are told when either changes. The webrtc types
//! that it uses are small local types in this file: [`DesktopFrame`],
//! [`SharedDesktopFrame`] and [`MouseCursor`]. The pixels are a type
//! parameter, since the pixel buffers are not ported.
//!
//! The C++ subscriptions and the `WeakPtr` to the capturer cannot be made in
//! Rust without a shared handle to the capturer. The methods that handle the
//! events take the stream, or the monitor, as an argument instead, and the
//! wiring is missing. See the crate documentation.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::observers::{ObserverList, Subscription};
use chromium_proto::remoting::proto::coordinates::FractionalCoordinate;
use remoting_base_s1::constants::DEFAULT_DPI;
use remoting_base_s2::protocol::coordinate_conversion::to_fractional_coordinate;
use remoting_host_s1::desktop_display_info::{DesktopDisplayInfo, PixelType};
use remoting_host_s1::desktop_display_info_monitor::DesktopDisplayInfoMonitor;
use remoting_host_s1::webrtc_types::{DesktopSize, DesktopVector, ScreenId};
use remoting_host_s5::linux::capture_stream::CaptureStream;

/// `webrtc::DesktopFrame`: an image with its size and DPI. The pixels are `P`.
#[derive(Clone, Debug, PartialEq)]
pub struct DesktopFrame<P> {
    pixels: P,
    size: DesktopSize,
    dpi: DesktopVector,
}

impl<P> DesktopFrame<P> {
    /// `BasicDesktopFrame(size)`. The DPI is zero until it is set.
    pub fn new(size: DesktopSize, pixels: P) -> Self {
        Self {
            pixels,
            size,
            dpi: DesktopVector::default(),
        }
    }

    /// `size()`.
    pub fn size(&self) -> DesktopSize {
        self.size
    }

    /// `dpi()`.
    pub fn dpi(&self) -> DesktopVector {
        self.dpi
    }

    /// `set_dpi()`.
    pub fn set_dpi(&mut self, dpi: DesktopVector) {
        self.dpi = dpi;
    }

    /// The pixels of the frame.
    pub fn pixels(&self) -> &P {
        &self.pixels
    }
}

/// `webrtc::SharedDesktopFrame`: a frame that copies share. A DPI set on one
/// copy is seen by all of them, as the frame is the same object.
#[derive(Debug)]
pub struct SharedDesktopFrame<P> {
    frame: Rc<RefCell<DesktopFrame<P>>>,
}

impl<P> Clone for SharedDesktopFrame<P> {
    fn clone(&self) -> Self {
        Self {
            frame: Rc::clone(&self.frame),
        }
    }
}

impl<P> SharedDesktopFrame<P> {
    /// `SharedDesktopFrame::Wrap()`: takes ownership of `frame`.
    pub fn wrap(frame: DesktopFrame<P>) -> Self {
        Self {
            frame: Rc::new(RefCell::new(frame)),
        }
    }

    /// `Share()`: a new copy that shares this frame.
    pub fn share(&self) -> Self {
        self.clone()
    }

    /// `size()`.
    pub fn size(&self) -> DesktopSize {
        self.frame.borrow().size()
    }

    /// `dpi()`.
    pub fn dpi(&self) -> DesktopVector {
        self.frame.borrow().dpi()
    }

    /// `set_dpi()`.
    pub fn set_dpi(&self, dpi: DesktopVector) {
        self.frame.borrow_mut().set_dpi(dpi);
    }
}

/// `webrtc::MouseCursor`: the image of a cursor, and its hotspot.
#[derive(Debug)]
pub struct MouseCursor<P> {
    image: SharedDesktopFrame<P>,
    hotspot: DesktopVector,
}

impl<P> MouseCursor<P> {
    /// `MouseCursor(image, hotspot)`. The image is shared, so a copy of the
    /// cursor shares it.
    pub fn new(image: SharedDesktopFrame<P>, hotspot: DesktopVector) -> Self {
        Self { image, hotspot }
    }

    /// `image()`.
    pub fn image(&self) -> &SharedDesktopFrame<P> {
        &self.image
    }

    /// The image of the cursor, which the C++ `TakeImage()` takes out.
    pub fn into_image(self) -> SharedDesktopFrame<P> {
        self.image
    }

    /// `hotspot()`.
    pub fn hotspot(&self) -> DesktopVector {
        self.hotspot
    }
}

/// `PipewireMouseCursorCapturer::MonitorInfo`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct MonitorInfo {
    scale: f64,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

/// `PipewireMouseCursorCapturer::Observer`: told when the cursor shape or
/// position changes. Both methods do nothing by default.
pub trait Observer<P> {
    /// Called when the cursor shape changes.
    fn on_cursor_shape_changed(&self, _capturer: &PipewireMouseCursorCapturer<P>) {}

    /// Called when the cursor position changes.
    fn on_cursor_position_changed(&self, _capturer: &PipewireMouseCursorCapturer<P>) {}
}

/// `PipewireMouseCursorCapturer`.
pub struct PipewireMouseCursorCapturer<P> {
    observers: ObserverList<dyn Observer<P>>,
    latest_cursor_frame: Option<SharedDesktopFrame<P>>,
    latest_cursor_hotspot: DesktopVector,
    latest_global_cursor_position: Option<DesktopVector>,
    latest_fractional_cursor_position: Option<FractionalCoordinate>,
    display_info_monitor: Option<Box<dyn DesktopDisplayInfoMonitor>>,
    /// The subscriptions to the cursor events of each stream.
    stream_subscriptions: BTreeMap<ScreenId, Subscription>,
    monitors: BTreeMap<ScreenId, MonitorInfo>,
    pixel_type: PixelType,
}

impl<P> PipewireMouseCursorCapturer<P> {
    /// `PipewireMouseCursorCapturer(display_info_monitor, stream_manager)`,
    /// without the stream manager and without the callback subscription. The
    /// monitor is started, if there is one.
    pub fn new(display_info_monitor: Option<Box<dyn DesktopDisplayInfoMonitor>>) -> Self {
        let mut capturer = Self {
            observers: ObserverList::default(),
            latest_cursor_frame: None,
            latest_cursor_hotspot: DesktopVector::default(),
            latest_global_cursor_position: None,
            latest_fractional_cursor_position: None,
            display_info_monitor,
            stream_subscriptions: BTreeMap::new(),
            monitors: BTreeMap::new(),
            pixel_type: PixelType::Physical,
        };
        if let Some(monitor) = capturer.display_info_monitor.as_mut() {
            monitor.start();
        }
        capturer
    }

    /// `AddObserver()`, without the subscription that removes the observer.
    /// Call [`Self::remove_observer`] to remove it.
    pub fn add_observer(&self, observer: &Rc<dyn Observer<P>>) {
        self.observers.add(observer);
    }

    /// Removes an observer that was added with [`Self::add_observer`].
    pub fn remove_observer(&self, observer: &Rc<dyn Observer<P>>) {
        self.observers.remove(observer);
    }

    /// `GetLatestCursor()`: a shared copy of the latest cursor, or `None`.
    pub fn get_latest_cursor(&self) -> Option<MouseCursor<P>> {
        let frame = self.latest_cursor_frame.as_ref()?;
        Some(MouseCursor::new(frame.share(), self.latest_cursor_hotspot))
    }

    /// `GetLatestGlobalCursorPosition()`.
    pub fn get_latest_global_cursor_position(&self) -> Option<&DesktopVector> {
        self.latest_global_cursor_position.as_ref()
    }

    /// `GetLatestFractionalCursorPosition()`.
    pub fn get_latest_fractional_cursor_position(&self) -> Option<&FractionalCoordinate> {
        self.latest_fractional_cursor_position.as_ref()
    }

    /// `OnPipewireCaptureStreamAdded()`, with the subscription that the
    /// stream returned from `AddCursorObserver()`.
    pub fn on_pipewire_capture_stream_added(
        &mut self,
        screen_id: ScreenId,
        subscription: Subscription,
    ) {
        self.stream_subscriptions.insert(screen_id, subscription);
    }

    /// `OnPipewireCaptureStreamRemoved()`.
    pub fn on_pipewire_capture_stream_removed(&mut self, screen_id: ScreenId) {
        self.stream_subscriptions.remove(&screen_id);
    }

    /// `OnCursorShapeChanged(stream)`. A stream that has no cursor leaves the
    /// latest cursor as it is, since the stream the cursor enters reports it.
    pub fn on_cursor_shape_changed<S>(&mut self, stream: &mut S)
    where
        S: CaptureStream<MouseCursor = MouseCursor<P>> + ?Sized,
    {
        let Some(cursor) = stream.capture_cursor() else {
            return;
        };
        let cursor = *cursor;
        let hotspot = cursor.hotspot();
        // The C++ takes the image out of the cursor, and wraps it. The image
        // is already a shared frame here, and the cursor is not used again.
        let frame = cursor.into_image();
        if let Some(monitor) = self.monitors.get(&stream.screen_id()) {
            let dpi = (f64::from(DEFAULT_DPI) * monitor.scale) as i32;
            frame.set_dpi(DesktopVector::new(dpi, dpi));
        }
        self.latest_cursor_frame = Some(frame);
        self.latest_cursor_hotspot = hotspot;
        let this: &Self = self;
        this.observers
            .notify(|observer| observer.on_cursor_shape_changed(this));
    }

    /// `OnCursorPositionChanged(stream)`. A stream that has no position leaves
    /// the latest position as it is. Positions that are the same as the last
    /// one are ignored.
    pub fn on_cursor_position_changed<S>(&mut self, stream: &S)
    where
        S: CaptureStream + ?Sized,
    {
        let Some(physical_cursor_position) = stream.capture_cursor_position() else {
            return;
        };
        let screen_id = stream.screen_id();
        let Some(monitor) = self.monitors.get(&screen_id).copied() else {
            return;
        };
        // PipeWire returns cursor positions in physical pixels, so they need
        // to be scaled to DIPs if the pixel type is logical.
        let physical_size_multiplier = match self.pixel_type {
            PixelType::Logical => monitor.scale,
            PixelType::Physical => 1.0,
        };
        let new_local_cursor_position = DesktopVector::new(
            (f64::from(physical_cursor_position.x()) / physical_size_multiplier) as i32,
            (f64::from(physical_cursor_position.y()) / physical_size_multiplier) as i32,
        );
        let new_global_cursor_position = DesktopVector::new(
            new_local_cursor_position.x().wrapping_add(monitor.left),
            new_local_cursor_position.y().wrapping_add(monitor.top),
        );
        // CaptureStream sometimes calls OnCursorPositionChanged() even if the
        // position has not changed, so these bogus events are ignored.
        if self
            .latest_global_cursor_position
            .is_some_and(|latest| latest.equals(&new_global_cursor_position))
        {
            return;
        }
        self.latest_global_cursor_position = Some(new_global_cursor_position);

        // Fractional coordinates are always based on physical pixels.
        let physical_size = DesktopSize::new(
            (f64::from(monitor.width) * physical_size_multiplier) as i32,
            (f64::from(monitor.height) * physical_size_multiplier) as i32,
        );
        self.latest_fractional_cursor_position = Some(to_fractional_coordinate(
            screen_id,
            (physical_size.width(), physical_size.height()),
            (physical_cursor_position.x(), physical_cursor_position.y()),
        ));
        let this: &Self = self;
        this.observers
            .notify(|observer| observer.on_cursor_position_changed(this));
    }

    /// `OnDisplayInfo()`: reads the monitors of the latest display info. Does
    /// nothing until the info is available.
    pub fn on_display_info(&mut self) {
        let Some(display_info) = self
            .display_info_monitor
            .as_ref()
            .and_then(|monitor| monitor.get_latest_display_info())
        else {
            return;
        };
        self.monitors = monitors_of(display_info);
        self.pixel_type = display_info.pixel_type().unwrap_or(PixelType::Physical);
    }
}

/// The monitors of a display info, by screen ID.
fn monitors_of(display_info: &DesktopDisplayInfo) -> BTreeMap<ScreenId, MonitorInfo> {
    display_info
        .displays()
        .iter()
        .map(|display| {
            let scale = f64::from(display.dpi) / f64::from(DEFAULT_DPI);
            (
                display.id,
                MonitorInfo {
                    scale,
                    left: display.x,
                    top: display.y,
                    width: display.width as i32,
                    height: display.height as i32,
                },
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::observers::CallbackList;
    use remoting_host_s1::desktop_display_info::DisplayGeometry;
    use remoting_host_s5::linux::capture_stream::CursorObserver;
    use std::cell::Cell;
    use std::rc::Weak;

    /// `DesktopDisplayInfoMonitor` with a fixed display info.
    struct FakeMonitor {
        info: Option<DesktopDisplayInfo>,
    }

    impl DesktopDisplayInfoMonitor for FakeMonitor {
        fn start(&mut self) {}

        fn is_started(&self) -> bool {
            true
        }

        fn get_latest_display_info(&self) -> Option<&DesktopDisplayInfo> {
            self.info.as_ref()
        }

        fn add_callback(&mut self, _callback: Rc<dyn Fn()>) -> Subscription {
            CallbackList::<()>::default().add(|_: &()| {})
        }
    }

    /// A capture stream with a cursor and a position that the test sets.
    struct FakeStream {
        screen_id: ScreenId,
        cursor: Option<MouseCursor<()>>,
        position: Option<DesktopVector>,
        resolution: DesktopSize,
        mapping_id: String,
    }

    impl FakeStream {
        fn new(screen_id: ScreenId, resolution: DesktopSize) -> Self {
            Self {
                screen_id,
                cursor: None,
                position: None,
                resolution,
                mapping_id: String::new(),
            }
        }
    }

    impl CaptureStream for FakeStream {
        type SharedMemoryFactory = ();
        type Callback = ();
        type MouseCursor = MouseCursor<()>;

        fn set_pipewire_stream(
            &mut self,
            _pipewire_node: u32,
            initial_resolution: DesktopSize,
            mapping_id: &str,
            _pipewire_fd: i32,
        ) {
            self.resolution = initial_resolution;
            self.mapping_id = mapping_id.to_owned();
        }

        fn start_video_capture(&mut self) {}

        fn stop_video_capture(&mut self) {}

        fn set_callback(&mut self, _callback: Weak<()>) {}

        fn set_use_damage_region(&mut self, _use_damage_region: bool) {}

        fn set_resolution(&mut self, new_resolution: DesktopSize) {
            self.resolution = new_resolution;
        }

        fn set_max_frame_rate(&mut self, _frame_rate: u32) {}

        fn set_shared_memory_factory(&mut self, _factory: Box<()>) {}

        fn capture_cursor(&mut self) -> Option<Box<MouseCursor<()>>> {
            self.cursor.take().map(Box::new)
        }

        fn capture_cursor_position(&self) -> Option<DesktopVector> {
            self.position
        }

        fn add_cursor_observer(&mut self, _observer: Rc<dyn CursorObserver<Self>>) -> Subscription {
            CallbackList::<()>::default().add(|_: &()| {})
        }

        fn mapping_id(&self) -> &str {
            &self.mapping_id
        }

        fn resolution(&self) -> DesktopSize {
            self.resolution
        }

        fn set_screen_id(&mut self, screen_id: ScreenId) {
            self.screen_id = screen_id;
        }

        fn screen_id(&self) -> ScreenId {
            self.screen_id
        }
    }

    /// Counts the events that the observer receives.
    #[derive(Default)]
    struct CountingObserver {
        shape_changes: Cell<u32>,
        position_changes: Cell<u32>,
    }

    impl Observer<()> for CountingObserver {
        fn on_cursor_shape_changed(&self, _capturer: &PipewireMouseCursorCapturer<()>) {
            self.shape_changes.set(self.shape_changes.get() + 1);
        }

        fn on_cursor_position_changed(&self, _capturer: &PipewireMouseCursorCapturer<()>) {
            self.position_changes.set(self.position_changes.get() + 1);
        }
    }

    const SCREEN_ID_1: ScreenId = 12345;
    const SCREEN_ID_2: ScreenId = 67890;

    fn display(id: ScreenId, x: i32, y: i32, width: u32, height: u32, dpi: u32) -> DisplayGeometry {
        DisplayGeometry::new(id, x, y, width, height, dpi, 32, true, String::new())
    }

    /// A capturer whose monitors are loaded from `info`.
    fn capturer_with(info: DesktopDisplayInfo) -> PipewireMouseCursorCapturer<()> {
        let monitor = FakeMonitor { info: Some(info) };
        let mut capturer = PipewireMouseCursorCapturer::new(Some(Box::new(monitor)));
        capturer.on_display_info();
        capturer
    }

    /// The fixture of the C++ test: two monitors, the second one with a DPI
    /// that is twice the default, and logical pixels.
    fn fixture() -> PipewireMouseCursorCapturer<()> {
        let mut info = DesktopDisplayInfo::default();
        info.set_pixel_type(Some(PixelType::Logical));
        info.add_display(display(SCREEN_ID_1, 0, 0, 100, 100, 96));
        info.add_display(display(SCREEN_ID_2, 100, 0, 100, 100, 192));
        capturer_with(info)
    }

    fn cursor_of(size: i32, hotspot: i32) -> MouseCursor<()> {
        let frame = DesktopFrame::new(DesktopSize::new(size, size), ());
        MouseCursor::new(
            SharedDesktopFrame::wrap(frame),
            DesktopVector::new(hotspot, hotspot),
        )
    }

    #[test]
    fn on_cursor_shape_changed_first_monitor_low_dpi() {
        let mut capturer = fixture();
        let observer = Rc::new(CountingObserver::default());
        let observer_dyn: Rc<dyn Observer<()>> = observer.clone();
        capturer.add_observer(&observer_dyn);

        let mut stream_1 = FakeStream::new(SCREEN_ID_1, DesktopSize::new(100, 100));
        stream_1.cursor = Some(cursor_of(10, 5));
        capturer.on_cursor_shape_changed(&mut stream_1);

        assert_eq!(observer.shape_changes.get(), 1);
        let latest = capturer.get_latest_cursor();
        let Some(latest) = latest else {
            panic!("the cursor must be set");
        };
        assert_eq!(latest.image().size(), DesktopSize::new(10, 10));
        assert_eq!(latest.image().dpi(), DesktopVector::new(96, 96));
        assert_eq!(latest.hotspot(), DesktopVector::new(5, 5));
    }

    #[test]
    fn on_cursor_shape_changed_second_monitor_high_dpi() {
        let mut capturer = fixture();
        let observer = Rc::new(CountingObserver::default());
        let observer_dyn: Rc<dyn Observer<()>> = observer.clone();
        capturer.add_observer(&observer_dyn);
        let mut stream_1 = FakeStream::new(SCREEN_ID_1, DesktopSize::new(100, 100));
        let mut stream_2 = FakeStream::new(SCREEN_ID_2, DesktopSize::new(100, 100));
        stream_2.cursor = Some(cursor_of(20, 10));

        // Simulate that the cursor has moved from stream 1 to stream 2.
        capturer.on_cursor_shape_changed(&mut stream_1);
        capturer.on_cursor_shape_changed(&mut stream_2);

        assert_eq!(observer.shape_changes.get(), 1);
        let Some(latest) = capturer.get_latest_cursor() else {
            panic!("the cursor must be set");
        };
        assert_eq!(latest.image().size(), DesktopSize::new(20, 20));
        assert_eq!(latest.image().dpi(), DesktopVector::new(192, 192));
        assert_eq!(latest.hotspot(), DesktopVector::new(10, 10));
    }

    #[test]
    fn on_cursor_position_changed_first_monitor_low_dpi() {
        let mut capturer = fixture();
        let observer = Rc::new(CountingObserver::default());
        let observer_dyn: Rc<dyn Observer<()>> = observer.clone();
        capturer.add_observer(&observer_dyn);

        let mut stream_1 = FakeStream::new(SCREEN_ID_1, DesktopSize::new(100, 100));
        stream_1.position = Some(DesktopVector::new(50, 80));
        capturer.on_cursor_position_changed(&stream_1);

        assert_eq!(observer.position_changes.get(), 1);
        let Some(global) = capturer.get_latest_global_cursor_position() else {
            panic!("the position must be set");
        };
        assert_eq!(*global, DesktopVector::new(50, 80));
        let Some(fractional) = capturer.get_latest_fractional_cursor_position() else {
            panic!("the fractional position must be set");
        };
        assert!((fractional.x() - 50.0 / 99.0).abs() < 0.0001);
        assert!((fractional.y() - 80.0 / 99.0).abs() < 0.0001);
        assert_eq!(fractional.screen_id(), SCREEN_ID_1);
    }

    #[test]
    fn on_cursor_position_changed_second_monitor_high_dpi() {
        let mut capturer = fixture();
        let observer = Rc::new(CountingObserver::default());
        let observer_dyn: Rc<dyn Observer<()>> = observer.clone();
        capturer.add_observer(&observer_dyn);
        let stream_1 = FakeStream::new(SCREEN_ID_1, DesktopSize::new(100, 100));
        let mut stream_2 = FakeStream::new(SCREEN_ID_2, DesktopSize::new(100, 100));
        stream_2.position = Some(DesktopVector::new(50, 80));

        // Simulate that the cursor has moved from stream 1 to stream 2.
        capturer.on_cursor_position_changed(&stream_1);
        capturer.on_cursor_position_changed(&stream_2);

        assert_eq!(observer.position_changes.get(), 1);
        let Some(global) = capturer.get_latest_global_cursor_position() else {
            panic!("the position must be set");
        };
        assert_eq!(*global, DesktopVector::new(100 + 50 / 2, 80 / 2));
        let Some(fractional) = capturer.get_latest_fractional_cursor_position() else {
            panic!("the fractional position must be set");
        };
        assert!((fractional.x() - 50.0 / 199.0).abs() < 0.0001);
        assert!((fractional.y() - 80.0 / 199.0).abs() < 0.0001);
        assert_eq!(fractional.screen_id(), SCREEN_ID_2);
    }

    #[test]
    fn on_cursor_position_changed_physical_pixels() {
        let mut info = DesktopDisplayInfo::default();
        info.set_pixel_type(Some(PixelType::Physical));
        info.add_display(display(SCREEN_ID_1, 0, 0, 200, 200, 192));
        info.add_display(display(SCREEN_ID_2, 200, 0, 100, 100, 192));
        let mut capturer = capturer_with(info);
        let observer = Rc::new(CountingObserver::default());
        let observer_dyn: Rc<dyn Observer<()>> = observer.clone();
        capturer.add_observer(&observer_dyn);

        let stream_1 = FakeStream::new(SCREEN_ID_1, DesktopSize::new(200, 200));
        let mut stream_2 = FakeStream::new(SCREEN_ID_2, DesktopSize::new(100, 100));
        stream_2.position = Some(DesktopVector::new(50, 80));

        // Simulate that the cursor has moved from stream 1 to stream 2.
        capturer.on_cursor_position_changed(&stream_1);
        capturer.on_cursor_position_changed(&stream_2);

        assert_eq!(observer.position_changes.get(), 1);
        let Some(global) = capturer.get_latest_global_cursor_position() else {
            panic!("the position must be set");
        };
        assert_eq!(*global, DesktopVector::new(200 + 50, 80));
        let Some(fractional) = capturer.get_latest_fractional_cursor_position() else {
            panic!("the fractional position must be set");
        };
        assert!((fractional.x() - 50.0 / 99.0).abs() < 0.0001);
        assert!((fractional.y() - 80.0 / 99.0).abs() < 0.0001);
        assert_eq!(fractional.screen_id(), SCREEN_ID_2);
    }

    #[test]
    fn repeated_position_is_ignored() {
        let mut capturer = fixture();
        let observer = Rc::new(CountingObserver::default());
        let observer_dyn: Rc<dyn Observer<()>> = observer.clone();
        capturer.add_observer(&observer_dyn);

        let mut stream_1 = FakeStream::new(SCREEN_ID_1, DesktopSize::new(100, 100));
        stream_1.position = Some(DesktopVector::new(50, 80));
        capturer.on_cursor_position_changed(&stream_1);
        capturer.on_cursor_position_changed(&stream_1);

        assert_eq!(observer.position_changes.get(), 1);
    }

    /// `CaptureStreamRemoved_Unsubscribe`: the subscriptions of the streams
    /// are kept while the streams exist, and erased when they are removed.
    #[test]
    fn capture_stream_removed_unsubscribes() {
        let mut capturer = fixture();
        let subscription = || CallbackList::<()>::default().add(|_: &()| {});
        capturer.on_pipewire_capture_stream_added(SCREEN_ID_1, subscription());
        capturer.on_pipewire_capture_stream_added(SCREEN_ID_2, subscription());
        assert!(!capturer.stream_subscriptions.is_empty());

        capturer.on_pipewire_capture_stream_removed(SCREEN_ID_1);
        capturer.on_pipewire_capture_stream_removed(SCREEN_ID_2);
        assert!(capturer.stream_subscriptions.is_empty());
    }

    #[test]
    fn removed_observer_is_not_notified() {
        let mut capturer = fixture();
        let observer = Rc::new(CountingObserver::default());
        let observer_dyn: Rc<dyn Observer<()>> = observer.clone();
        capturer.add_observer(&observer_dyn);
        capturer.remove_observer(&observer_dyn);

        // The capturer still stores the values, which are read with the getters.
        let mut stream_1 = FakeStream::new(SCREEN_ID_1, DesktopSize::new(100, 100));
        stream_1.cursor = Some(cursor_of(10, 5));
        stream_1.position = Some(DesktopVector::new(50, 80));
        capturer.on_cursor_shape_changed(&mut stream_1);
        capturer.on_cursor_position_changed(&stream_1);

        assert_eq!(observer.shape_changes.get(), 0);
        assert_eq!(observer.position_changes.get(), 0);
        assert!(capturer.get_latest_global_cursor_position().is_some());
    }
}
