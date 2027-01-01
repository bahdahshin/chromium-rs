// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/viz/host/client_frame_sink_video_capturer.{h,cc}`.
//!
//! The capturer keeps the latest argument of each setting, so that the settings
//! can be sent again when the connection to viz is re-established. The messages
//! are queued on the [`TaskQueue`] that the capturer is given, as the mojo
//! pipes of `chromium-mojom` do.

use crate::video_capture_target::{VideoCaptureSubTarget, VideoCaptureTarget};
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_base::token::Token;
use chromium_mojom::bindings::{self, PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::media::capture::mojom::video_capture_buffer::{
    VideoBufferHandle, VideoFrameInfo,
};
use chromium_mojom::media::mojo::mojom::media_types::{
    CaptureVersion, VideoPixelFormat as MojomPixelFormat,
};
use chromium_mojom::mojo::public::mojom::base::token::Token as MojomToken;
use chromium_mojom::services::viz::privileged::mojom::compositing::frame_sink_video_capture as mojom;
use chromium_mojom::services::viz::public::mojom::compositing::frame_sink_id::FrameSinkId as MojomFrameSinkId;
use chromium_mojom::services::viz::public::mojom::compositing::subtree_capture_id::SubtreeCaptureId as MojomSubtreeCaptureId;
use chromium_mojom::skia::public::mojom::bitmap::BitmapN32;
use chromium_mojom::skia::public::mojom::image_info::{AlphaType, BitmapN32ImageInfo};
use chromium_mojom::ui::gfx::geometry::mojom::geometry as mojom_geometry;
use media_base_s4::video_types::VideoPixelFormat;
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use ui_gfx_codec_s1::skia::{SkAlphaType, SkBitmap};
use ui_gfx_s1::geometry::point::Point;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect_f::RectF;

/// `kReEstablishConnectionDelay`.
const RE_ESTABLISH_CONNECTION_DELAY: TimeDelta = TimeDelta::from_millis(100);

/// `ClientFrameSinkVideoCapturer::EstablishConnectionCallback`: creates the
/// connection to viz and gives its receiver end to the callback.
pub type EstablishConnectionCallback =
    Rc<dyn Fn(PendingReceiver<dyn mojom::FrameSinkVideoCapturer>)>;

/// `ClientFrameSinkVideoCapturer::ResolutionConstraints`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ResolutionConstraints {
    min_size: Size,
    max_size: Size,
    use_fixed_aspect_ratio: bool,
}

/// The overlay state that the capturer and the [`Overlay`] share.
struct OverlayState {
    /// Unset when the overlay is disconnected for good.
    client_capturer: Option<Weak<Inner>>,
    /// The connection to viz, if the capturer has one.
    overlay: Option<Remote<dyn mojom::FrameSinkVideoCaptureOverlay>>,
    /// The image as it is sent to viz. Unset for the null bitmap.
    image: Option<BitmapN32>,
    bounds: RectF,
}

/// An entry of `overlays_`. The overlay is owned by its caller.
struct OverlayEntry {
    stacking_index: i32,
    state: Weak<RefCell<OverlayState>>,
}

/// `ClientFrameSinkVideoCapturer::Overlay`: a re-connectable overlay. It is
/// made by [`ClientFrameSinkVideoCapturer::create_overlay`].
pub struct Overlay {
    stacking_index: i32,
    state: Rc<RefCell<OverlayState>>,
}

struct State {
    format: Option<VideoPixelFormat>,
    min_capture_period: Option<TimeDelta>,
    min_size_change_period: Option<TimeDelta>,
    resolution_constraints: Option<ResolutionConstraints>,
    auto_throttling_enabled: Option<bool>,
    is_secure: Option<bool>,
    target: Option<VideoCaptureTarget>,
    animated_content_sampler_enabled: Option<bool>,
    majority_damaged_pixel_min_ratio: Option<f32>,
    sub_capture_version: u32,
    /// `overlays_`: the overlays that their callers own.
    overlays: Vec<OverlayEntry>,
    is_started: bool,
    buffer_format_preference: mojom::BufferFormatPreference,
    /// `consumer_`: the consumer is owned by its user, so it is held weakly.
    consumer: Option<Weak<dyn mojom::FrameSinkVideoConsumer>>,
    capturer_remote: Option<Remote<dyn mojom::FrameSinkVideoCapturer>>,
    consumer_receiver: Option<Receiver<dyn mojom::FrameSinkVideoConsumer>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            format: None,
            min_capture_period: None,
            min_size_change_period: None,
            resolution_constraints: None,
            auto_throttling_enabled: None,
            is_secure: None,
            target: None,
            animated_content_sampler_enabled: None,
            majority_damaged_pixel_min_ratio: None,
            sub_capture_version: 0,
            overlays: Vec::new(),
            is_started: false,
            buffer_format_preference: mojom::BufferFormatPreference::kDefault,
            consumer: None,
            capturer_remote: None,
            consumer_receiver: None,
        }
    }
}

struct Inner {
    queue: TaskQueue,
    establish_connection_callback: EstablishConnectionCallback,
    state: RefCell<State>,
}

/// `viz::ClientFrameSinkVideoCapturer`: a capturer that survives the restart
/// of viz, and keeps its settings and its overlays.
///
/// The connection is made by the callback. When it is lost, the capturer waits
/// 100 ms and makes a new one.
pub struct ClientFrameSinkVideoCapturer {
    inner: Rc<Inner>,
}

/// Receives the messages of the consumer for the capturer, and passes them on to
/// the consumer that the capturer was started with. It holds the capturer weakly.
struct ConsumerTarget {
    inner: Weak<Inner>,
}

impl ConsumerTarget {
    /// The consumer, if the capturer and the consumer are both still there.
    fn consumer(&self) -> Option<Rc<dyn mojom::FrameSinkVideoConsumer>> {
        let inner = self.inner.upgrade()?;
        let consumer = inner
            .state
            .borrow()
            .consumer
            .as_ref()
            .and_then(Weak::upgrade);
        consumer
    }
}

impl mojom::FrameSinkVideoConsumer for ConsumerTarget {
    fn on_frame_captured(
        &self,
        data: VideoBufferHandle,
        info: VideoFrameInfo,
        content_rect: mojom_geometry::Rect,
        callbacks: PendingRemote<dyn mojom::FrameSinkVideoConsumerFrameCallbacks>,
    ) {
        if let Some(consumer) = self.consumer() {
            consumer.on_frame_captured(data, info, content_rect, callbacks);
        }
    }

    fn on_new_capture_version(&self, capture_version: CaptureVersion) {
        if let Some(consumer) = self.consumer() {
            consumer.on_new_capture_version(capture_version);
        }
    }

    fn on_frame_with_empty_region_capture(&self) {
        if let Some(consumer) = self.consumer() {
            consumer.on_frame_with_empty_region_capture();
        }
    }

    fn on_stopped(&self) {
        if let Some(consumer) = self.consumer() {
            consumer.on_stopped();
        }
    }

    fn on_log(&self, message: String) {
        if let Some(consumer) = self.consumer() {
            consumer.on_log(message);
        }
    }
}

impl Inner {
    /// Posts `call` to viz, if there is a connection.
    fn send(&self, call: impl FnOnce(&(dyn mojom::FrameSinkVideoCapturer + 'static)) + 'static) {
        if let Some(remote) = &self.state.borrow().capturer_remote {
            remote.call(call);
        }
    }
}

impl ClientFrameSinkVideoCapturer {
    /// Creates the capturer and connects it to viz with `callback`.
    pub fn new(queue: TaskQueue, callback: EstablishConnectionCallback) -> Self {
        let inner = Rc::new(Inner {
            queue,
            establish_connection_callback: callback,
            state: RefCell::new(State::default()),
        });
        establish_connection(&inner);
        Self { inner }
    }

    /// `SetFormat(format)`.
    pub fn set_format(&self, format: VideoPixelFormat) {
        self.inner.state.borrow_mut().format = Some(format);
        self.inner
            .send(move |capturer| capturer.set_format(pixel_format_to_mojom(format)));
    }

    /// `GetFormat()`: the format of the last call to [`Self::set_format`], or
    /// `None` if there was none.
    pub fn get_format(&self) -> Option<VideoPixelFormat> {
        self.inner.state.borrow().format
    }

    /// `SetMinCapturePeriod(min_capture_period)`.
    pub fn set_min_capture_period(&self, min_capture_period: TimeDelta) {
        self.inner.state.borrow_mut().min_capture_period = Some(min_capture_period);
        self.inner
            .send(move |capturer| capturer.set_min_capture_period(min_capture_period));
    }

    /// `SetMinSizeChangePeriod(min_period)`.
    pub fn set_min_size_change_period(&self, min_period: TimeDelta) {
        self.inner.state.borrow_mut().min_size_change_period = Some(min_period);
        self.inner
            .send(move |capturer| capturer.set_min_size_change_period(min_period));
    }

    /// `SetResolutionConstraints(min_size, max_size, use_fixed_aspect_ratio)`.
    pub fn set_resolution_constraints(
        &self,
        min_size: Size,
        max_size: Size,
        use_fixed_aspect_ratio: bool,
    ) {
        self.inner.state.borrow_mut().resolution_constraints = Some(ResolutionConstraints {
            min_size,
            max_size,
            use_fixed_aspect_ratio,
        });
        self.inner.send(move |capturer| {
            capturer.set_resolution_constraints(
                size_to_mojom(min_size),
                size_to_mojom(max_size),
                use_fixed_aspect_ratio,
            )
        });
    }

    /// `SetAutoThrottlingEnabled(enabled)`.
    pub fn set_auto_throttling_enabled(&self, enabled: bool) {
        self.inner.state.borrow_mut().auto_throttling_enabled = Some(enabled);
        self.inner
            .send(move |capturer| capturer.set_auto_throttling_enabled(enabled));
    }

    /// `SetAnimationFpsLockIn(enabled, majority_damaged_pixel_min_ratio)`.
    pub fn set_animation_fps_lock_in(&self, enabled: bool, majority_damaged_pixel_min_ratio: f32) {
        {
            let mut state = self.inner.state.borrow_mut();
            state.animated_content_sampler_enabled = Some(enabled);
            state.majority_damaged_pixel_min_ratio = Some(majority_damaged_pixel_min_ratio);
        }
        self.inner.send(move |capturer| {
            capturer.set_animation_fps_lock_in(enabled, majority_damaged_pixel_min_ratio)
        });
    }

    /// `ChangeTarget(target)`: uses the sub capture version that was set last.
    pub fn change_target(&self, target: Option<VideoCaptureTarget>) {
        let version = self.inner.state.borrow().sub_capture_version;
        self.change_target_with_version(target, version);
    }

    /// `ChangeTarget(target, sub_capture_version)`.
    pub fn change_target_with_version(
        &self,
        target: Option<VideoCaptureTarget>,
        sub_capture_version: u32,
    ) {
        {
            let mut state = self.inner.state.borrow_mut();
            state.target = target;
            state.sub_capture_version = sub_capture_version;
        }
        self.inner.send(move |capturer| {
            capturer.change_target(target.map(target_to_mojom), sub_capture_version)
        });
    }

    /// `SetIsSecure(is_secure)`.
    pub fn set_is_secure(&self, is_secure: bool) {
        self.inner.state.borrow_mut().is_secure = Some(is_secure);
        self.inner
            .send(move |capturer| capturer.set_is_secure(is_secure));
    }

    /// `Stop()`.
    pub fn stop(&self) {
        {
            let mut state = self.inner.state.borrow_mut();
            state.is_started = false;
            state.buffer_format_preference = mojom::BufferFormatPreference::kDefault;
        }
        self.inner.send(|capturer| capturer.stop());
    }

    /// `Start(consumer, buffer_format_preference)`. The consumer must outlive
    /// the capture, or be stopped first.
    pub fn start(
        &self,
        consumer: Weak<dyn mojom::FrameSinkVideoConsumer>,
        buffer_format_preference: mojom::BufferFormatPreference,
    ) {
        {
            let mut state = self.inner.state.borrow_mut();
            state.is_started = true;
            state.buffer_format_preference = buffer_format_preference;
            state.consumer = Some(consumer);
        }
        start_internal(&self.inner);
    }

    /// `StopAndResetConsumer()`: stops, and also drops the consumer at once, so
    /// that no further message reaches it, not even `OnStopped()`.
    pub fn stop_and_reset_consumer(&self) {
        self.stop();
        let receiver = {
            let mut state = self.inner.state.borrow_mut();
            state.consumer = None;
            state.consumer_receiver.take()
        };
        drop(receiver);
    }

    /// `RequestRefreshFrame()`.
    pub fn request_refresh_frame(&self) {
        self.inner.send(|capturer| capturer.request_refresh_frame());
    }

    /// `InvalidateBuffers()`.
    pub fn invalidate_buffers(&self) {
        self.inner.send(|capturer| capturer.invalidate_buffers());
    }

    /// `CreateOverlay(stacking_index)`. An overlay with the same index is
    /// disconnected for good and forgotten. The returned overlay is owned by the
    /// caller.
    pub fn create_overlay(&self, stacking_index: i32) -> Box<Overlay> {
        let replaced = {
            let mut state = self.inner.state.borrow_mut();
            state
                .overlays
                .iter()
                .position(|entry| entry.stacking_index == stacking_index)
                .map(|position| state.overlays.remove(position))
        };
        if let Some(replaced) = replaced {
            if let Some(overlay) = replaced.state.upgrade() {
                disconnect_permanently(&mut overlay.borrow_mut());
            }
        }

        let state = Rc::new(RefCell::new(OverlayState {
            client_capturer: Some(Rc::downgrade(&self.inner)),
            overlay: None,
            image: None,
            bounds: RectF::default(),
        }));
        self.inner.state.borrow_mut().overlays.push(OverlayEntry {
            stacking_index,
            state: Rc::downgrade(&state),
        });
        {
            let inner_state = self.inner.state.borrow();
            if let Some(capturer) = &inner_state.capturer_remote {
                establish_overlay(
                    &self.inner.queue,
                    &mut state.borrow_mut(),
                    stacking_index,
                    capturer,
                );
            }
        }
        Box::new(Overlay {
            stacking_index,
            state,
        })
    }
}

/// `EstablishConnection()`: connects to viz, and sends the settings that the
/// capturer has, the overlays included. Then it starts again, if it was started.
fn establish_connection(inner: &Rc<Inner>) {
    // `capturer_remote_.reset()`.
    let old = inner.state.borrow_mut().capturer_remote.take();
    drop(old);

    let (pending_remote, pending_receiver) =
        bindings::pipe::<dyn mojom::FrameSinkVideoCapturer>(&inner.queue);
    let remote = pending_remote.bind();
    (inner.establish_connection_callback)(pending_receiver);

    let weak = Rc::downgrade(inner);
    remote.set_disconnect_handler(move || {
        if let Some(inner) = weak.upgrade() {
            on_connection_error(&inner);
        }
    });
    inner.state.borrow_mut().capturer_remote = Some(remote);

    let is_started = {
        let state = inner.state.borrow();
        if let Some(capturer) = &state.capturer_remote {
            replay_settings(&state, capturer);
            for entry in &state.overlays {
                if let Some(overlay) = entry.state.upgrade() {
                    establish_overlay(
                        &inner.queue,
                        &mut overlay.borrow_mut(),
                        entry.stacking_index,
                        capturer,
                    );
                }
            }
        }
        state.is_started
    };
    if is_started {
        start_internal(inner);
    }
}

/// Sends each setting that the capturer has, in the order of its methods.
fn replay_settings(state: &State, capturer: &Remote<dyn mojom::FrameSinkVideoCapturer>) {
    if let Some(format) = state.format {
        capturer.call(move |c| c.set_format(pixel_format_to_mojom(format)));
    }
    if let Some(min_capture_period) = state.min_capture_period {
        capturer.call(move |c| c.set_min_capture_period(min_capture_period));
    }
    if let Some(min_period) = state.min_size_change_period {
        capturer.call(move |c| c.set_min_size_change_period(min_period));
    }
    if let (Some(ratio), Some(enabled)) = (
        state.majority_damaged_pixel_min_ratio,
        state.animated_content_sampler_enabled,
    ) {
        capturer.call(move |c| c.set_animation_fps_lock_in(enabled, ratio));
    }
    if let Some(constraints) = state.resolution_constraints {
        capturer.call(move |c| {
            c.set_resolution_constraints(
                size_to_mojom(constraints.min_size),
                size_to_mojom(constraints.max_size),
                constraints.use_fixed_aspect_ratio,
            )
        });
    }
    if let Some(enabled) = state.auto_throttling_enabled {
        capturer.call(move |c| c.set_auto_throttling_enabled(enabled));
    }
    if let Some(is_secure) = state.is_secure {
        capturer.call(move |c| c.set_is_secure(is_secure));
    }
    if let Some(target) = state.target {
        let version = state.sub_capture_version;
        capturer.call(move |c| c.change_target(Some(target_to_mojom(target)), version));
    }
}

/// `OnConnectionError()`: the connection is lost. Connects again after a delay.
fn on_connection_error(inner: &Rc<Inner>) {
    let weak = Rc::downgrade(inner);
    inner
        .queue
        .post_delayed(RE_ESTABLISH_CONNECTION_DELAY, move || {
            if let Some(inner) = weak.upgrade() {
                establish_connection(&inner);
            }
        });
}

/// `StartInternal()`: starts the capture on viz, with a new consumer pipe.
fn start_internal(inner: &Rc<Inner>) {
    let (pending_remote, pending_receiver) =
        bindings::pipe::<dyn mojom::FrameSinkVideoConsumer>(&inner.queue);
    let target: Rc<dyn mojom::FrameSinkVideoConsumer> = Rc::new(ConsumerTarget {
        inner: Rc::downgrade(inner),
    });
    let receiver = pending_receiver.bind(target);
    // `consumer_receiver_.reset()` before the new pipe. The old one is dropped
    // outside the borrow.
    let old = inner.state.borrow_mut().consumer_receiver.replace(receiver);
    drop(old);

    let state = inner.state.borrow();
    if let Some(capturer) = &state.capturer_remote {
        let preference = state.buffer_format_preference;
        capturer.call(move |c| c.start(pending_remote, preference));
    }
}

/// `Overlay::DisconnectPermanently()`.
fn disconnect_permanently(state: &mut OverlayState) {
    state.client_capturer = None;
    state.overlay = None;
    state.image = None;
}

/// `Overlay::EstablishConnection(capturer)`: creates the overlay on viz, and
/// sends the image that it has.
fn establish_overlay(
    queue: &TaskQueue,
    state: &mut OverlayState,
    stacking_index: i32,
    capturer: &Remote<dyn mojom::FrameSinkVideoCapturer>,
) {
    debug_assert!(state.client_capturer.is_some());
    // `overlay_.reset()`.
    state.overlay = None;
    let (pending_remote, pending_receiver) =
        bindings::pipe::<dyn mojom::FrameSinkVideoCaptureOverlay>(queue);
    let overlay = pending_remote.bind();
    capturer.call(move |c| c.create_overlay(stacking_index, pending_receiver));
    if let Some(image) = &state.image {
        let image = image.clone();
        let bounds = rect_f_to_mojom(state.bounds);
        overlay.call(move |o| o.set_image_and_bounds(image, bounds));
    }
    state.overlay = Some(overlay);
}

impl Overlay {
    /// `stacking_index()`.
    pub fn stacking_index(&self) -> i32 {
        self.stacking_index
    }

    /// `SetImageAndBounds(image, bounds)`. The image must not be the null bitmap.
    pub fn set_image_and_bounds(&self, image: &SkBitmap, bounds: RectF) {
        debug_assert!(!image.is_null());
        let mut state = self.state.borrow_mut();
        if !client_is_alive(&state) {
            return;
        }
        let image = bitmap_to_mojom(image);
        state.image = Some(image.clone());
        state.bounds = bounds;
        if let Some(overlay) = &state.overlay {
            overlay.call(move |o| o.set_image_and_bounds(image, rect_f_to_mojom(bounds)));
        }
    }

    /// `SetBounds(bounds)`.
    pub fn set_bounds(&self, bounds: RectF) {
        let mut state = self.state.borrow_mut();
        if !client_is_alive(&state) {
            return;
        }
        state.bounds = bounds;
        if let Some(overlay) = &state.overlay {
            overlay.call(move |o| o.set_bounds(rect_f_to_mojom(bounds)));
        }
    }

    /// `OnCapturedMouseEvent(coordinates)`. It does nothing yet, as in the C++,
    /// whose coordinates are not passed on.
    pub fn on_captured_mouse_event(&self, _coordinates: Point) {}
}

/// Whether the capturer that this overlay belongs to still exists.
fn client_is_alive(state: &OverlayState) -> bool {
    state
        .client_capturer
        .as_ref()
        .is_some_and(|client| client.upgrade().is_some())
}

impl Drop for Overlay {
    /// `~Overlay()`: tells the capturer that the overlay is gone.
    fn drop(&mut self) {
        let client = self
            .state
            .borrow()
            .client_capturer
            .as_ref()
            .and_then(Weak::upgrade);
        if let Some(client) = client {
            on_overlay_destroyed(&client, &self.state);
        }
    }
}

/// `OnOverlayDestroyed(overlay)`.
fn on_overlay_destroyed(inner: &Inner, overlay: &Rc<RefCell<OverlayState>>) {
    let mut state = inner.state.borrow_mut();
    let position = state
        .overlays
        .iter()
        .position(|entry| std::ptr::eq(entry.state.as_ptr(), Rc::as_ptr(overlay)));
    // `CHECK(it != overlays_.end())`.
    let Some(position) = position else {
        panic!("an overlay that is not registered was destroyed");
    };
    state.overlays.remove(position);
}

fn pixel_format_to_mojom(format: VideoPixelFormat) -> MojomPixelFormat {
    MojomPixelFormat(format as i32)
}

fn size_to_mojom(size: Size) -> mojom_geometry::Size {
    mojom_geometry::Size {
        width: size.width(),
        height: size.height(),
    }
}

fn rect_f_to_mojom(rect: RectF) -> mojom_geometry::RectF {
    mojom_geometry::RectF {
        x: rect.x(),
        y: rect.y(),
        width: rect.width(),
        height: rect.height(),
    }
}

fn token_to_mojom(token: Token) -> MojomToken {
    MojomToken {
        high: token.high,
        low: token.low,
    }
}

/// The mojom form of `viz::VideoCaptureTarget`. The entire tab is the unset
/// sub target.
fn target_to_mojom(target: VideoCaptureTarget) -> mojom::VideoCaptureTarget {
    let frame_sink_id = target.frame_sink_id;
    let sub_target = match target.sub_target {
        VideoCaptureSubTarget::EntireTab => None,
        VideoCaptureSubTarget::Subtree(capture_id) => Some(
            mojom::VideoCaptureSubTarget::SubtreeCaptureId(MojomSubtreeCaptureId {
                subtree_id: token_to_mojom(*capture_id.subtree_id()),
            }),
        ),
        VideoCaptureSubTarget::Region(crop_id) => Some(
            mojom::VideoCaptureSubTarget::RegionCaptureCropId(token_to_mojom(crop_id)),
        ),
    };
    mojom::VideoCaptureTarget {
        frame_sink_id: MojomFrameSinkId {
            client_id: frame_sink_id.client_id(),
            sink_id: frame_sink_id.sink_id(),
        },
        sub_target,
    }
}

/// The mojom form of a bitmap, with its image info and its pixels, which are
/// tightly packed. The color space, if any, is sent as its transfer function
/// and its matrix to XYZ D50.
///
/// # Panics
///
/// Panics for an unknown alpha type, which the C++ does not send either.
fn bitmap_to_mojom(image: &SkBitmap) -> BitmapN32 {
    let info = image.info();
    let color_space = info.color_space();
    let color_transfer_function = color_space.map(|space| {
        let t = space.transfer;
        [t.g, t.a, t.b, t.c, t.d, t.e, t.f]
    });
    let color_to_xyz_matrix = color_space.map(|space| {
        let rows = space.to_xyz_d50.0;
        [
            rows[0][0], rows[0][1], rows[0][2], rows[1][0], rows[1][1], rows[1][2], rows[2][0],
            rows[2][1], rows[2][2],
        ]
    });
    let alpha_type = match info.alpha_type() {
        SkAlphaType::Opaque => AlphaType::ALPHA_TYPE_OPAQUE,
        SkAlphaType::Premul => AlphaType::PREMUL,
        SkAlphaType::Unpremul => AlphaType::UNPREMUL,
        SkAlphaType::Unknown => panic!("an unknown alpha type is not sent"),
    };
    BitmapN32 {
        image_info: BitmapN32ImageInfo {
            alpha_type,
            width: u32::try_from(info.width()).unwrap_or_default(),
            height: u32::try_from(info.height()).unwrap_or_default(),
            color_transfer_function,
            color_to_xyz_matrix,
        },
        pixel_data: image
            .peek_pixels()
            .map(|pixmap| pixmap.pixels().to_vec())
            .unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subtree_capture_id::SubtreeCaptureId;
    use crate::video_capture_target::VideoCaptureSubTarget;
    use chromium_mojom::skia::public::mojom::bitmap::BitmapN32 as MojomBitmap;
    use chromium_mojom::ui::gfx::geometry::mojom::geometry::{
        Point as MojomPoint, RectF as MojomRectF,
    };
    use components_viz_s2::frame_sink_id::FrameSinkId;

    /// The calls that the fakes received, in order.
    type Log = Rc<RefCell<Vec<String>>>;

    #[derive(Default)]
    struct Events {
        log: Log,
        /// The consumer pipe that the capturer started with.
        consumer: RefCell<Option<Remote<dyn mojom::FrameSinkVideoConsumer>>>,
        /// The overlay pipes that viz received, kept open until the test ends.
        overlay_receivers: RefCell<Vec<Receiver<dyn mojom::FrameSinkVideoCaptureOverlay>>>,
    }

    impl Events {
        fn push(&self, text: String) {
            self.log.borrow_mut().push(text);
        }

        fn take(&self) -> Vec<String> {
            std::mem::take(&mut *self.log.borrow_mut())
        }
    }

    /// Receives the calls of the capturer, as viz does.
    struct FakeCapturer {
        events: Rc<Events>,
    }

    /// Receives the calls of an overlay that viz created.
    struct FakeOverlay {
        log: Log,
    }

    impl mojom::FrameSinkVideoCaptureOverlay for FakeOverlay {
        fn set_image_and_bounds(&self, image: MojomBitmap, bounds: MojomRectF) {
            self.log.borrow_mut().push(format!(
                "overlay image {}x{} bounds {}",
                image.image_info.width, image.image_info.height, bounds.width
            ));
        }

        fn set_bounds(&self, bounds: MojomRectF) {
            self.log
                .borrow_mut()
                .push(format!("overlay bounds {}", bounds.width));
        }

        fn on_captured_mouse_event(&self, _coordinates: MojomPoint) {}
    }

    impl mojom::FrameSinkVideoCapturer for FakeCapturer {
        fn set_format(&self, format: MojomPixelFormat) {
            self.events.push(format!("format {}", format.0));
        }

        fn set_min_capture_period(&self, min_period: TimeDelta) {
            self.events
                .push(format!("min_capture_period {}", min_period.in_millis()));
        }

        fn set_min_size_change_period(&self, min_period: TimeDelta) {
            self.events
                .push(format!("min_size_change_period {}", min_period.in_millis()));
        }

        fn set_resolution_constraints(
            &self,
            min_size: mojom_geometry::Size,
            max_size: mojom_geometry::Size,
            use_fixed_aspect_ratio: bool,
        ) {
            self.events.push(format!(
                "resolution {}x{} {}x{} {}",
                min_size.width,
                min_size.height,
                max_size.width,
                max_size.height,
                use_fixed_aspect_ratio
            ));
        }

        fn set_auto_throttling_enabled(&self, enabled: bool) {
            self.events.push(format!("auto_throttling {enabled}"));
        }

        fn set_animation_fps_lock_in(&self, enabled: bool, majority_damaged_pixel_min_ratio: f32) {
            self.events.push(format!(
                "fps_lock_in {enabled} {majority_damaged_pixel_min_ratio}"
            ));
        }

        fn set_is_secure(&self, secure: bool) {
            self.events.push(format!("secure {secure}"));
        }

        fn change_target(
            &self,
            target: Option<mojom::VideoCaptureTarget>,
            sub_capture_version: u32,
        ) {
            let text = match target {
                None => "target none".to_string(),
                Some(target) => {
                    let sub = match target.sub_target {
                        None => "entire".to_string(),
                        Some(mojom::VideoCaptureSubTarget::SubtreeCaptureId(id)) => {
                            format!("subtree {}/{}", id.subtree_id.high, id.subtree_id.low)
                        }
                        Some(mojom::VideoCaptureSubTarget::RegionCaptureCropId(crop)) => {
                            format!("region {}/{}", crop.high, crop.low)
                        }
                    };
                    format!(
                        "target {}/{} {sub} version {sub_capture_version}",
                        target.frame_sink_id.client_id, target.frame_sink_id.sink_id
                    )
                }
            };
            self.events.push(text);
        }

        fn start(
            &self,
            consumer: PendingRemote<dyn mojom::FrameSinkVideoConsumer>,
            buffer_format_preference: mojom::BufferFormatPreference,
        ) {
            self.events
                .push(format!("start {buffer_format_preference:?}"));
            *self.events.consumer.borrow_mut() = Some(consumer.bind());
        }

        fn stop(&self) {
            self.events.push("stop".to_string());
        }

        fn request_refresh_frame(&self) {
            self.events.push("refresh".to_string());
        }

        fn invalidate_buffers(&self) {
            self.events.push("invalidate".to_string());
        }

        fn create_overlay(
            &self,
            stacking_index: i32,
            receiver: PendingReceiver<dyn mojom::FrameSinkVideoCaptureOverlay>,
        ) {
            self.events.push(format!("create_overlay {stacking_index}"));
            let target: Rc<dyn mojom::FrameSinkVideoCaptureOverlay> = Rc::new(FakeOverlay {
                log: self.events.log.clone(),
            });
            self.events
                .overlay_receivers
                .borrow_mut()
                .push(receiver.bind(target));
        }
    }

    /// Receives the frames and the messages of the consumer.
    #[derive(Default)]
    struct FakeConsumer {
        log: RefCell<Vec<String>>,
    }

    impl mojom::FrameSinkVideoConsumer for FakeConsumer {
        fn on_frame_captured(
            &self,
            _data: VideoBufferHandle,
            _info: VideoFrameInfo,
            _content_rect: mojom_geometry::Rect,
            _callbacks: PendingRemote<dyn mojom::FrameSinkVideoConsumerFrameCallbacks>,
        ) {
            self.log.borrow_mut().push("frame".to_string());
        }

        fn on_new_capture_version(&self, _capture_version: CaptureVersion) {
            self.log.borrow_mut().push("version".to_string());
        }

        fn on_frame_with_empty_region_capture(&self) {
            self.log.borrow_mut().push("empty".to_string());
        }

        fn on_stopped(&self) {
            self.log.borrow_mut().push("stopped".to_string());
        }

        fn on_log(&self, message: String) {
            self.log.borrow_mut().push(format!("log {message}"));
        }
    }

    struct Harness {
        queue: TaskQueue,
        events: Rc<Events>,
        /// The capturer end of each connection that the callback made.
        receivers: Rc<RefCell<Vec<Receiver<dyn mojom::FrameSinkVideoCapturer>>>>,
        callback: EstablishConnectionCallback,
    }

    impl Harness {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let events = Rc::new(Events::default());
            let receivers: Rc<RefCell<Vec<Receiver<dyn mojom::FrameSinkVideoCapturer>>>> =
                Rc::default();
            let callback: EstablishConnectionCallback = {
                let events = events.clone();
                let receivers = receivers.clone();
                Rc::new(move |receiver| {
                    let target: Rc<dyn mojom::FrameSinkVideoCapturer> = Rc::new(FakeCapturer {
                        events: events.clone(),
                    });
                    receivers.borrow_mut().push(receiver.bind(target));
                })
            };
            Self {
                queue,
                events,
                receivers,
                callback,
            }
        }

        /// Makes viz drop the connection, then lets the queue run.
        fn lose_connection(&self) {
            let receiver = self.receivers.borrow_mut().remove(0);
            drop(receiver);
            self.queue.run_until_idle();
        }
    }

    fn pixel_frame_sink_id() -> FrameSinkId {
        FrameSinkId::new(1, 2)
    }

    #[test]
    fn settings_are_sent_in_the_order_they_were_set() {
        let h = Harness::new();
        let capturer = ClientFrameSinkVideoCapturer::new(h.queue.clone(), h.callback.clone());
        capturer.set_format(VideoPixelFormat::I420);
        capturer.set_min_capture_period(TimeDelta::from_millis(16));
        capturer.set_auto_throttling_enabled(true);
        h.queue.run_until_idle();
        assert_eq!(
            h.events.take(),
            ["format 1", "min_capture_period 16", "auto_throttling true"]
        );
        assert_eq!(capturer.get_format(), Some(VideoPixelFormat::I420));
    }

    #[test]
    fn settings_are_sent_again_after_the_connection_is_lost() {
        let h = Harness::new();
        let capturer = ClientFrameSinkVideoCapturer::new(h.queue.clone(), h.callback.clone());
        capturer.set_format(VideoPixelFormat::I420);
        capturer.set_is_secure(true);
        capturer.set_animation_fps_lock_in(true, 0.5);
        capturer.set_resolution_constraints(Size::new(1, 2), Size::new(3, 4), false);
        h.queue.run_until_idle();
        assert_eq!(h.events.take().len(), 4);

        h.lose_connection();
        assert!(h.events.take().is_empty(), "the reconnect waits 100 ms");
        h.queue.fast_forward_by(TimeDelta::from_millis(100));
        assert_eq!(
            h.events.take(),
            [
                "format 1",
                "fps_lock_in true 0.5",
                "resolution 1x2 3x4 false",
                "secure true",
            ]
        );
    }

    #[test]
    fn target_is_sent_with_its_sub_capture_version() {
        let h = Harness::new();
        let capturer = ClientFrameSinkVideoCapturer::new(h.queue.clone(), h.callback.clone());
        let id = SubtreeCaptureId::new(Token { high: 3, low: 4 });
        capturer.change_target_with_version(
            Some(VideoCaptureTarget::with_sub_target(
                pixel_frame_sink_id(),
                VideoCaptureSubTarget::Subtree(id),
            )),
            7,
        );
        capturer.change_target(Some(VideoCaptureTarget::new(pixel_frame_sink_id())));
        capturer.change_target(None);
        h.queue.run_until_idle();
        assert_eq!(
            h.events.take(),
            [
                "target 1/2 subtree 3/4 version 7",
                "target 1/2 entire version 7",
                "target none",
            ]
        );
    }

    #[test]
    fn region_target_is_sent_as_a_crop_id() {
        let h = Harness::new();
        let capturer = ClientFrameSinkVideoCapturer::new(h.queue.clone(), h.callback.clone());
        capturer.change_target_with_version(
            Some(VideoCaptureTarget::with_sub_target(
                pixel_frame_sink_id(),
                VideoCaptureSubTarget::Region(Token { high: 5, low: 6 }),
            )),
            0,
        );
        h.queue.run_until_idle();
        assert_eq!(h.events.take(), ["target 1/2 region 5/6 version 0"]);
    }

    #[test]
    fn start_forwards_the_consumer_messages_and_stop_drops_them() {
        let h = Harness::new();
        let capturer = ClientFrameSinkVideoCapturer::new(h.queue.clone(), h.callback.clone());
        let consumer = Rc::new(FakeConsumer::default());
        let consumer_weak: Weak<dyn mojom::FrameSinkVideoConsumer> = Rc::downgrade(&consumer) as _;
        capturer.start(
            consumer_weak,
            mojom::BufferFormatPreference::kPreferMappableSharedImage,
        );
        h.queue.run_until_idle();
        assert_eq!(h.events.take(), ["start kPreferMappableSharedImage"]);

        // The capturer's pipe to the consumer is the one that viz uses.
        let pipe = h.events.consumer.borrow();
        if let Some(remote) = pipe.as_ref() {
            remote.call(|c| c.on_stopped());
            remote.call(|c| c.on_log("hello".to_string()));
        }
        drop(pipe);
        h.queue.run_until_idle();
        assert_eq!(*consumer.log.borrow(), ["stopped", "log hello"]);

        capturer.stop_and_reset_consumer();
        h.queue.run_until_idle();
        assert_eq!(h.events.take(), ["stop"]);
        let pipe = h.events.consumer.borrow();
        if let Some(remote) = pipe.as_ref() {
            remote.call(|c| c.on_stopped());
        }
        drop(pipe);
        h.queue.run_until_idle();
        assert_eq!(*consumer.log.borrow(), ["stopped", "log hello"]);
    }

    #[test]
    fn started_capturer_starts_again_after_reconnect() {
        let h = Harness::new();
        let capturer = ClientFrameSinkVideoCapturer::new(h.queue.clone(), h.callback.clone());
        let consumer = Rc::new(FakeConsumer::default());
        let consumer_weak: Weak<dyn mojom::FrameSinkVideoConsumer> = Rc::downgrade(&consumer) as _;
        capturer.start(consumer_weak, mojom::BufferFormatPreference::kDefault);
        h.queue.run_until_idle();
        assert_eq!(h.events.take(), ["start kDefault"]);

        h.lose_connection();
        h.queue.fast_forward_by(TimeDelta::from_millis(100));
        assert_eq!(h.events.take(), ["start kDefault"]);
    }

    #[test]
    fn overlay_is_created_on_viz_with_its_image() {
        let h = Harness::new();
        let capturer = ClientFrameSinkVideoCapturer::new(h.queue.clone(), h.callback.clone());
        let overlay = capturer.create_overlay(3);
        assert_eq!(overlay.stacking_index(), 3);
        h.queue.run_until_idle();
        assert_eq!(h.events.take(), ["create_overlay 3"]);

        let image = SkBitmap::try_alloc_n32_pixels(2, 1, true).expect("a small bitmap");
        overlay.set_image_and_bounds(&image, RectF::from_xywh(0.0, 0.0, 8.0, 4.0));
        overlay.set_bounds(RectF::from_xywh(1.0, 1.0, 9.0, 5.0));
        h.queue.run_until_idle();
        assert_eq!(
            h.events.take(),
            ["overlay image 2x1 bounds 8", "overlay bounds 9"]
        );

        // After a reconnect the overlay is created again, with its image.
        h.lose_connection();
        h.queue.fast_forward_by(TimeDelta::from_millis(100));
        assert_eq!(
            h.events.take(),
            ["create_overlay 3", "overlay image 2x1 bounds 9"]
        );
    }

    #[test]
    fn overlay_is_forgotten_when_dropped() {
        let h = Harness::new();
        let capturer = ClientFrameSinkVideoCapturer::new(h.queue.clone(), h.callback.clone());
        let overlay = capturer.create_overlay(1);
        drop(overlay);
        h.lose_connection();
        h.queue.fast_forward_by(TimeDelta::from_millis(100));
        assert!(h.events.take().is_empty());
    }

    #[test]
    fn overlay_with_the_same_index_is_replaced() {
        let h = Harness::new();
        let capturer = ClientFrameSinkVideoCapturer::new(h.queue.clone(), h.callback.clone());
        let first = capturer.create_overlay(1);
        let second = capturer.create_overlay(1);
        // The first one is disconnected for good, so dropping it does nothing.
        // The second one is the one that is kept.
        drop(first);
        h.queue.run_until_idle();
        assert_eq!(h.events.take(), ["create_overlay 1", "create_overlay 1"]);
        h.lose_connection();
        h.queue.fast_forward_by(TimeDelta::from_millis(100));
        assert_eq!(h.events.take(), ["create_overlay 1"]);
        drop(second);
    }

    #[test]
    fn request_refresh_and_invalidate_are_forwarded() {
        let h = Harness::new();
        let capturer = ClientFrameSinkVideoCapturer::new(h.queue.clone(), h.callback.clone());
        capturer.request_refresh_frame();
        capturer.invalidate_buffers();
        h.queue.run_until_idle();
        assert_eq!(h.events.take(), ["refresh", "invalidate"]);
    }
}
