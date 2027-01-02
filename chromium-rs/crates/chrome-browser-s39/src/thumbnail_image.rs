// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/thumbnails/thumbnail_image.{h,cc}`.
//!
//! The JPEG encoder and decoder are `gfx::JPEGCodec`, which needs Skia. They
//! are the trait [`ThumbnailCodec`], which the caller supplies. The C++ thread
//! pool is a background `std::thread`: the work runs there, and the result is
//! sent back with a [`RemotePoster`]. The reply runs on the thread of the
//! [`TaskQueue`], which is also where the `ThumbnailImage` lives.
//!
//! The replies wait in a thread-local table, because the reply must be `Send`
//! and the image is not. A `static` of this table would not compile, since the
//! boxed replies are not `Send`. Each thread has its own table, which is the
//! same as C++, where the objects belong to one sequence.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromium_base::task::{RemotePoster, TaskQueue};
use chromium_base::token::{SystemRandom, Token, UnguessableToken};
use third_party_api::skia::{Bitmap, ImageInfo};
use ui_gfx_s1::geometry::Size;
use ui_gfx_s1::image_skia::ImageSkia;

/// The JPEG quality of `CompressBitmap`.
const COMPRESSION_QUALITY: i32 = 97;

/// Describes the readiness of the source page for thumbnail capture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum CaptureReadiness {
    /// The page is not ready for capturing.
    #[default]
    NotReady = 0,
    /// Thumbnails can be captured, but the page might change. Captured frames
    /// should not be used as the final thumbnail.
    ReadyForInitialCapture = 1,
    /// The page is fully loaded and a thumbnail can be captured that should be
    /// representative of the page's final state.
    ReadyForFinalCapture = 2,
}

/// Compressed thumbnail data in JPEG format. The data is shared, and never
/// changed. `None` is the null pointer of C++.
pub type CompressedThumbnailData = Option<Arc<Vec<u8>>>;

/// The JPEG encoder and decoder, which the caller supplies. It runs on a
/// background thread, so it is `Send + Sync`.
pub trait ThumbnailCodec: Send + Sync {
    /// `gfx::JPEGCodec::Encode(bitmap, quality)`. Returns `None` on failure,
    /// for example for a bitmap without pixels.
    fn encode(&self, bitmap: &Bitmap, quality: i32) -> Option<Vec<u8>>;

    /// `gfx::JPEGCodec::Decode(data)`. Returns the null bitmap on failure.
    fn decode(&self, data: &[u8]) -> Bitmap;
}

/// The slot that a [`Delegate`] holds for the image that is bound to it. A
/// delegate is bound to at most one image.
#[derive(Default)]
pub struct DelegateSlot {
    thumbnail: RefCell<Weak<ThumbnailImage>>,
}

/// The endpoint of a [`ThumbnailImage`]. It keeps a [`DelegateSlot`] for the
/// image bound to it.
pub trait Delegate {
    /// Called whenever the thumbnail starts or stops being observed.
    fn thumbnail_image_being_observed_changed(&self, is_being_observed: bool);

    /// Requests the backing tab's capture readiness from the delegate. The
    /// default is `NotReady`.
    fn get_capture_readiness(&self) -> CaptureReadiness {
        CaptureReadiness::NotReady
    }

    /// The slot in which the image bound to this delegate is kept.
    fn thumbnail_slot(&self) -> &DelegateSlot;
}

type UncompressedImageCallback = Rc<dyn Fn(ImageSkia)>;
type CompressedImageCallback = Rc<dyn Fn(CompressedThumbnailData)>;

/// The state of one subscription that the image reads. The subscription owns
/// it, and the image keeps only a `Weak` to it.
#[derive(Default)]
struct SubscriberState {
    size_hint: Option<Size>,
    uncompressed_image_callback: Option<UncompressedImageCallback>,
    compressed_image_callback: Option<CompressedImageCallback>,
}

/// A subscription to thumbnail updates. Destroying it ends the subscription.
pub struct Subscription {
    thumbnail: Rc<ThumbnailImage>,
    state: Rc<RefCell<SubscriberState>>,
}

impl Subscription {
    /// Sets the callback that receives the uncompressed image. Subscribers
    /// must not destroy the subscription from the callback.
    pub fn set_uncompressed_image_callback(&self, callback: impl Fn(ImageSkia) + 'static) {
        self.state.borrow_mut().uncompressed_image_callback = Some(Rc::new(callback));
    }

    /// Sets the callback that receives the compressed data. The data may be
    /// `None` after a clear.
    pub fn set_compressed_image_callback(
        &self,
        callback: impl Fn(CompressedThumbnailData) + 'static,
    ) {
        self.state.borrow_mut().compressed_image_callback = Some(Rc::new(callback));
    }

    /// Provides a desired aspect ratio and minimum size. If the available image
    /// is larger in both dimensions, the image passed to the uncompressed
    /// callback is cropped to the same aspect ratio. Otherwise, or if no hint
    /// is set, the image is not cropped. The compressed data is not affected.
    pub fn set_size_hint(&self, size_hint: Option<Size>) {
        self.state.borrow_mut().size_hint = size_hint;
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.thumbnail.handle_subscription_destroyed(&self.state);
    }
}

/// The result of a background task, which is sent to the queue thread.
enum Reply {
    Jpeg(Vec<u8>),
    Bitmap(Bitmap),
}

type PendingReply = Box<dyn FnOnce(Reply)>;

thread_local! {
    /// The replies that wait for a background task, by number.
    static PENDING_REPLIES: RefCell<HashMap<u64, PendingReply>> =
        RefCell::new(HashMap::new());
    /// The number of the next reply on this thread.
    static NEXT_REPLY: Cell<u64> = const { Cell::new(0) };
}

/// Stores compressed thumbnail data for a tab and can vend that data as an
/// uncompressed image to observers. Share it with `Rc`.
pub struct ThumbnailImage {
    delegate: Weak<dyn Delegate>,
    codec: Arc<dyn ThumbnailCodec>,
    poster: RemotePoster,
    state: RefCell<State>,
}

#[derive(Default)]
struct State {
    /// The compressed data. Once set, it is never changed.
    data: CompressedThumbnailData,
    /// A random number for each image that `AssignSkBitmap` sets.
    thumbnail_id: Token,
    /// The subscriptions. Each is removed when it is destroyed.
    subscribers: Vec<Weak<RefCell<SubscriberState>>>,
    /// Called when an asynchronous operation finishes or fails. For tests.
    async_operation_finished_callback: Option<Rc<dyn Fn()>>,
}

impl ThumbnailImage {
    /// `ThumbnailImage(delegate, data)`. `queue` is the queue of the calling
    /// thread, where the replies run.
    ///
    /// # Panics
    ///
    /// Panics if `delegate` is already bound to another image that is alive.
    pub fn new(
        delegate: &Rc<dyn Delegate>,
        data: CompressedThumbnailData,
        queue: &TaskQueue,
        codec: Arc<dyn ThumbnailCodec>,
    ) -> Rc<Self> {
        assert!(
            delegate
                .thumbnail_slot()
                .thumbnail
                .borrow()
                .upgrade()
                .is_none(),
            "the delegate already has a thumbnail image"
        );
        let image = Rc::new(Self {
            delegate: Rc::downgrade(delegate),
            codec,
            poster: queue.remote_poster(),
            state: RefCell::new(State {
                data,
                ..State::default()
            }),
        });
        *delegate.thumbnail_slot().thumbnail.borrow_mut() = Rc::downgrade(&image);
        image
    }

    pub fn has_data(&self) -> bool {
        self.state.borrow().data.is_some()
    }

    /// Gets the capture readiness of the backing tab.
    pub fn get_capture_readiness(&self) -> CaptureReadiness {
        match self.delegate.upgrade() {
            Some(delegate) => delegate.get_capture_readiness(),
            None => CaptureReadiness::NotReady,
        }
    }

    /// Subscribes to thumbnail updates. The subscription influences capture,
    /// even without a callback. It should be destroyed when updates are not
    /// needed.
    pub fn subscribe(self: &Rc<Self>) -> Subscription {
        let state = Rc::new(RefCell::new(SubscriberState::default()));
        let is_first = {
            let mut inner = self.state.borrow_mut();
            inner.subscribers.push(Rc::downgrade(&state));
            live_subscriber_count(&inner.subscribers) == 1
        };
        // Notify the delegate if this is the first subscriber. No borrow is
        // held here.
        if is_first {
            self.notify_delegate(true);
        }
        Subscription {
            thumbnail: Rc::clone(self),
            state,
        }
    }

    /// Sets the bitmap and notifies observers with the resulting image. The
    /// bitmap is compressed on a background thread.
    pub fn assign_sk_bitmap(self: &Rc<Self>, bitmap: Bitmap, frame_id: Option<u64>) {
        let thumbnail_id = UnguessableToken::create(&SystemRandom).token();
        self.state.borrow_mut().thumbnail_id = thumbnail_id;
        let codec = Arc::clone(&self.codec);
        let image = Rc::downgrade(self);
        self.post_to_background(
            move || Reply::Jpeg(compress_bitmap(codec.as_ref(), &bitmap, frame_id)),
            move |reply| {
                if let (Some(this), Reply::Jpeg(data)) = (image.upgrade(), reply) {
                    this.assign_jpeg_data(thumbnail_id, data);
                }
            },
        );
    }

    /// Clears the current data, for when the thumbnail is no longer valid.
    pub fn clear_data(self: &Rc<Self>) {
        let should_notify = {
            let mut state = self.state.borrow_mut();
            if state.data.is_none() && state.thumbnail_id.is_zero() {
                return;
            }
            // If there was stored data, observers are told it was cleared.
            // Otherwise a bitmap was assigned but never compressed, so they
            // still think the thumbnail is blank.
            let should_notify = state.data.is_some();
            state.data = None;
            state.thumbnail_id = Token::default();
            should_notify
        };
        if should_notify {
            // Observers get the new, blank thumbnail.
            self.notify_compressed_data_observers(None);
            self.notify_uncompressed_data_observers(Token::default(), ImageSkia::default());
        }
    }

    /// Requests that a thumbnail image be made available to observers. The
    /// image is decoded on a background thread.
    pub fn request_thumbnail_image(self: &Rc<Self>) {
        self.convert_jpeg_data_to_image_skia_and_notify_observers();
    }

    /// Requests only the compressed data.
    pub fn request_compressed_thumbnail_data(&self) {
        let data = self.state.borrow().data.clone();
        if data.is_some() {
            self.notify_compressed_data_observers(data);
        }
    }

    /// The size of the compressed data. It is 0 without data.
    pub fn get_compressed_data_size_in_bytes(&self) -> usize {
        self.state
            .borrow()
            .data
            .as_ref()
            .map_or(0, |data| data.len())
    }

    /// Sets the callback that runs after each asynchronous operation. For tests.
    pub fn set_async_operation_finished_callback_for_testing(&self, callback: impl Fn() + 'static) {
        self.state.borrow_mut().async_operation_finished_callback = Some(Rc::new(callback));
    }

    /// The compressed data.
    pub fn data(&self) -> CompressedThumbnailData {
        self.state.borrow().data.clone()
    }

    /// `AssignJPEGData`: stores the data, unless a newer image has been set.
    fn assign_jpeg_data(self: &Rc<Self>, thumbnail_id: Token, data: Vec<u8>) {
        let is_stale = self.state.borrow().thumbnail_id != thumbnail_id;
        // A stale image (a new thumbnail was assigned, or the thumbnail was
        // cleared) is ignored.
        if is_stale {
            self.run_async_operation_finished_callback();
            return;
        }
        self.state.borrow_mut().data = Some(Arc::new(data));
        let data = self.state.borrow().data.clone();
        self.notify_compressed_data_observers(data);
        self.convert_jpeg_data_to_image_skia_and_notify_observers();
    }

    /// `ConvertJPEGDataToImageSkiaAndNotifyObservers`. Returns false if there
    /// is no data, or if the background task could not start.
    fn convert_jpeg_data_to_image_skia_and_notify_observers(self: &Rc<Self>) -> bool {
        let (data, thumbnail_id) = {
            let state = self.state.borrow();
            (state.data.clone(), state.thumbnail_id)
        };
        let Some(data) = data else {
            self.run_async_operation_finished_callback();
            return false;
        };
        let codec = Arc::clone(&self.codec);
        let image = Rc::downgrade(self);
        self.post_to_background(
            move || Reply::Bitmap(codec.decode(data.as_slice())),
            move |reply| {
                if let (Some(this), Reply::Bitmap(bitmap)) = (image.upgrade(), reply) {
                    this.notify_uncompressed_data_observers(
                        thumbnail_id,
                        image_skia_from_bitmap(bitmap),
                    );
                }
            },
        )
    }

    /// `NotifyUncompressedDataObservers`: calls each subscriber, cropping the
    /// image where the subscriber gave a size hint.
    fn notify_uncompressed_data_observers(&self, thumbnail_id: Token, image: ImageSkia) {
        self.run_async_operation_finished_callback();

        // A stale image is ignored.
        if thumbnail_id != self.state.borrow().thumbnail_id {
            return;
        }

        // The callbacks are copied out, so that no borrow is held while they run.
        let calls: Vec<(UncompressedImageCallback, Option<Size>)> = self
            .live_subscribers()
            .into_iter()
            .filter_map(|subscriber| {
                let subscriber = subscriber.borrow();
                subscriber
                    .uncompressed_image_callback
                    .clone()
                    .map(|callback| (callback, subscriber.size_hint))
            })
            .collect();
        for (callback, size_hint) in calls {
            let cropped_image = match size_hint {
                Some(size_hint) if !image.is_null() => crop_preview_image(&image, size_hint),
                _ => image.clone(),
            };
            callback(cropped_image);
        }
    }

    /// `NotifyCompressedDataObservers`.
    fn notify_compressed_data_observers(&self, data: CompressedThumbnailData) {
        let calls: Vec<CompressedImageCallback> = self
            .live_subscribers()
            .into_iter()
            .filter_map(|subscriber| subscriber.borrow().compressed_image_callback.clone())
            .collect();
        for callback in calls {
            callback(data.clone());
        }
    }

    /// `HandleSubscriptionDestroyed`: removes the subscription, and tells the
    /// delegate if it was the last.
    fn handle_subscription_destroyed(&self, subscription: &Rc<RefCell<SubscriberState>>) {
        let is_last = {
            let mut state = self.state.borrow_mut();
            let position = state
                .subscribers
                .iter()
                .position(|weak| std::ptr::eq(weak.as_ptr(), Rc::as_ptr(subscription)));
            let Some(position) = position else {
                panic!("the subscription is not in the list of the thumbnail");
            };
            // The order does not matter, so swap it with the last and pop it.
            state.subscribers.swap_remove(position);
            live_subscriber_count(&state.subscribers) == 0
        };
        if is_last {
            self.notify_delegate(false);
        }
    }

    /// Tells the delegate, if it still exists. No borrow is held here.
    fn notify_delegate(&self, is_being_observed: bool) {
        if let Some(delegate) = self.delegate.upgrade() {
            delegate.thumbnail_image_being_observed_changed(is_being_observed);
        }
    }

    /// The subscribers that still exist, without the ones that are gone.
    fn live_subscribers(&self) -> Vec<Rc<RefCell<SubscriberState>>> {
        self.state
            .borrow()
            .subscribers
            .iter()
            .filter_map(Weak::upgrade)
            .collect()
    }

    fn run_async_operation_finished_callback(&self) {
        let callback = self
            .state
            .borrow()
            .async_operation_finished_callback
            .clone();
        if let Some(callback) = callback {
            callback();
        }
    }

    /// Runs `work` on a background thread, and then `on_reply` on the queue
    /// thread. Returns false if the thread could not start, in which case
    /// `on_reply` never runs.
    fn post_to_background(
        &self,
        work: impl FnOnce() -> Reply + Send + 'static,
        on_reply: impl FnOnce(Reply) + 'static,
    ) -> bool {
        let id = NEXT_REPLY.with(|next| {
            let id = next.get();
            next.set(id.wrapping_add(1));
            id
        });
        PENDING_REPLIES.with(|pending| pending.borrow_mut().insert(id, Box::new(on_reply)));
        let poster = self.poster.clone();
        let spawned = std::thread::Builder::new().spawn(move || {
            let reply = work();
            poster.post(move || {
                let on_reply = PENDING_REPLIES.with(|pending| pending.borrow_mut().remove(&id));
                if let Some(on_reply) = on_reply {
                    on_reply(reply);
                }
            });
        });
        if spawned.is_err() {
            PENDING_REPLIES.with(|pending| pending.borrow_mut().remove(&id));
            return false;
        }
        true
    }
}

/// The number of subscribers that still exist.
fn live_subscriber_count(subscribers: &[Weak<RefCell<SubscriberState>>]) -> usize {
    subscribers
        .iter()
        .filter(|weak| weak.strong_count() > 0)
        .count()
}

/// `CompressBitmap`: the JPEG data of `bitmap`, or no data if encoding fails.
/// The frame id only names the trace event, which is not ported.
pub fn compress_bitmap(
    codec: &dyn ThumbnailCodec,
    bitmap: &Bitmap,
    frame_id: Option<u64>,
) -> Vec<u8> {
    let _ = frame_id;
    codec
        .encode(bitmap, COMPRESSION_QUALITY)
        .unwrap_or_default()
}

/// `UncompressImage`: the decoded image, with no representation if decoding
/// fails.
pub fn uncompress_image(codec: &dyn ThumbnailCodec, compressed: &[u8]) -> ImageSkia {
    image_skia_from_bitmap(codec.decode(compressed))
}

/// Makes an image from a decoded bitmap, and makes it safe to share between
/// threads. A null bitmap gives the null image.
fn image_skia_from_bitmap(bitmap: Bitmap) -> ImageSkia {
    if bitmap.is_null() {
        return ImageSkia::default();
    }
    let mut result = ImageSkia::create_from_1x_bitmap(bitmap).unwrap_or_default();
    result.make_thread_safe();
    result
}

/// `CropPreviewImage`: crops `source_image` to the aspect ratio of
/// `minimum_size`, keeping its scale. It crops only if the source is at least
/// as large as `minimum_size` in both dimensions, and not already that ratio.
///
/// # Panics
///
/// Panics if `source_image` is null or empty, or if `minimum_size` is empty.
pub fn crop_preview_image(source_image: &ImageSkia, minimum_size: Size) -> ImageSkia {
    assert!(!source_image.is_null(), "the source image is null");
    assert!(!source_image.size().is_empty(), "the source image is empty");
    assert!(!minimum_size.is_empty(), "the minimum size is empty");
    let desired_aspect = minimum_size.width() as f32 / minimum_size.height() as f32;
    let (source_width, source_height) = (source_image.width(), source_image.height());
    let source_aspect = source_width as f32 / source_height as f32;

    if source_aspect == desired_aspect
        || source_width < minimum_size.width()
        || source_height < minimum_size.height()
    {
        return source_image.clone();
    }

    // The clip rectangle: x, y, width and height.
    let (x, y, width, height) = if source_aspect > desired_aspect {
        // Wider than tall, clip horizontally: the smaller thumbnail is centred
        // in the wider one.
        let new_width = (source_height as f32 * desired_aspect) as i32;
        let x_offset = (source_width - new_width) / 2;
        (x_offset, 0, new_width, source_height)
    } else {
        // Taller than wide, clip vertically.
        let new_height = (source_width as f32 / desired_aspect) as i32;
        (0, 0, source_width, new_height)
    };

    // A rectangle that is not inside gives the null bitmap, which gives the
    // null image, as in C++.
    let cropped = extract_subset(&source_image.bitmap(), x, y, width, height).unwrap_or_default();
    ImageSkia::create_from_1x_bitmap(cropped).unwrap_or_default()
}

/// `SkBitmap::extractSubset`: copies the pixels of the rectangle `x`, `y`,
/// `width`, `height`. Returns `None` if the rectangle is not inside the bitmap,
/// or is empty. The copy has no padding between rows.
fn extract_subset(bitmap: &Bitmap, x: i32, y: i32, width: i32, height: i32) -> Option<Bitmap> {
    let info = *bitmap.info();
    let inside = x >= 0
        && y >= 0
        && width > 0
        && height > 0
        && x.checked_add(width)? <= info.width
        && y.checked_add(height)? <= info.height;
    if !inside {
        return None;
    }
    let bytes_per_pixel = info.color_type.bytes_per_pixel();
    let row_len = usize::try_from(width).ok()?.checked_mul(bytes_per_pixel)?;
    let left = usize::try_from(x).ok()?.checked_mul(bytes_per_pixel)?;
    let mut pixels = Vec::new();
    for row in 0..usize::try_from(height).ok()? {
        let start = row.checked_mul(bitmap.row_bytes())?.checked_add(left)?;
        let end = start.checked_add(row_len)?;
        pixels.extend_from_slice(bitmap.pixels().get(start..end)?);
    }
    let sub_info = ImageInfo {
        width,
        height,
        ..info
    };
    Bitmap::from_pixels(sub_info, row_len, pixels)
}
