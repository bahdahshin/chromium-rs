// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/image_decoder/image_decoder.{h,cc}`.
//!
//! `ImageDecoder` decodes images in a sandboxed data decoder. The decoder
//! service is a trait: [`DataDecoder`] for a decoder the caller owns, and
//! [`IsolatedDataDecoder`] for the isolated one. Results are posted back to the
//! task queue of the [`ImageRequest`].
//!
//! C++ keeps the singleton in `GetInstance()`. Here the caller creates the
//! `ImageDecoder` once and passes it to each request. The PNG codec exists only
//! on ChromeOS, so the decoder takes the platform as a flag.

use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::ipc::constants::kChannelMaximumMessageSize;
use chromium_mojom::services::data_decoder::public::mojom::image_decoder::ImageCodec as MojomImageCodec;
use third_party_api::skia::Bitmap;
use ui_gfx_s1::geometry::size::Size;

/// `kMaxImageSizeInBytes`: the largest message the IPC channel takes.
const MAX_IMAGE_SIZE_IN_BYTES: i64 = kChannelMaximumMessageSize as i64;

/// `ImageDecoder::ImageCodec`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageCodec {
    /// Uses WebKit image decoding (via WebImage).
    #[default]
    DefaultCodec,
    /// Restricts decoding to libpng. Only on ChromeOS.
    PngCodec,
}

/// One decode request, as the data decoder gets it.
#[derive(Clone, Debug, PartialEq)]
pub struct DecodeImageRequest {
    /// The encoded image. The decoder gets a copy.
    pub data: Vec<u8>,
    pub codec: MojomImageCodec,
    pub shrink_to_fit: bool,
    pub max_size_in_bytes: i64,
    pub desired_image_frame_size: Size,
}

/// `data_decoder::DataDecoder`: a decoder that the caller owns. Calls the
/// callback with the decoded image, or with a null bitmap if decoding failed.
pub trait DataDecoder {
    fn decode_image(&self, request: DecodeImageRequest, callback: Box<dyn FnOnce(Bitmap)>);
}

/// `data_decoder::DecodeImageIsolated`: a decoder in its own process.
pub trait IsolatedDataDecoder {
    fn decode_image_isolated(&self, request: DecodeImageRequest, callback: Box<dyn FnOnce(Bitmap)>);
}

/// The data of an image: `std::vector<uint8_t>` or `RefCountedMemory`. A
/// `std::string` holds bytes too, so it is a `Vec<u8>` here.
pub trait ImageData {
    fn as_bytes(&self) -> &[u8];
}

impl ImageData for Vec<u8> {
    fn as_bytes(&self) -> &[u8] {
        self
    }
}

/// `base::RefCountedMemory`, shared.
impl ImageData for Rc<[u8]> {
    fn as_bytes(&self) -> &[u8] {
        self
    }
}

/// `ImageDecoder::ImageRequest::OnImageDecoded` and `OnDecodeImageFailed`. The
/// subclass of the C++ `ImageRequest` is a handler. Its methods run on the task
/// queue of the request.
pub trait ImageRequestHandler {
    /// Called when the image is decoded.
    fn on_image_decoded(&self, decoded_image: &Bitmap);

    /// Called when decoding the image failed. The default does nothing.
    fn on_decode_image_failed(&self) {}
}

/// The state that the decoder and the request share.
struct RequestCore {
    task_runner: TaskQueue,
    data_decoder: Option<Rc<dyn DataDecoder>>,
    handler: Rc<dyn ImageRequestHandler>,
}

/// `ImageDecoder::ImageRequest`. Create one for each image. Dropping it cancels
/// its pending decodes, so no callback is made afterwards.
pub struct ImageRequest {
    decoder: Weak<DecoderShared>,
    core: Rc<RequestCore>,
}

impl ImageRequest {
    /// `ImageRequest(task_runner)`: posts the results to `task_runner`.
    pub fn new(
        decoder: &ImageDecoder,
        handler: Rc<dyn ImageRequestHandler>,
        task_runner: TaskQueue,
    ) -> Self {
        Self::make(decoder, handler, task_runner, None)
    }

    /// `ImageRequest()`: the results go to `current_task_runner`, the task queue
    /// of the thread that creates the request.
    pub fn on_current_task_runner(
        decoder: &ImageDecoder,
        handler: Rc<dyn ImageRequestHandler>,
        current_task_runner: TaskQueue,
    ) -> Self {
        Self::make(decoder, handler, current_task_runner, None)
    }

    /// `ImageRequest(data_decoder)`: uses `data_decoder` instead of an isolated
    /// one. The results go to `current_task_runner`.
    pub fn with_data_decoder(
        decoder: &ImageDecoder,
        handler: Rc<dyn ImageRequestHandler>,
        current_task_runner: TaskQueue,
        data_decoder: Rc<dyn DataDecoder>,
    ) -> Self {
        Self::make(decoder, handler, current_task_runner, Some(data_decoder))
    }

    fn make(
        decoder: &ImageDecoder,
        handler: Rc<dyn ImageRequestHandler>,
        task_runner: TaskQueue,
        data_decoder: Option<Rc<dyn DataDecoder>>,
    ) -> Self {
        Self {
            decoder: Rc::downgrade(&decoder.shared),
            core: Rc::new(RequestCore {
                task_runner,
                data_decoder,
                handler,
            }),
        }
    }

    /// `task_runner()`: the queue that the results are posted to.
    pub fn task_runner(&self) -> &TaskQueue {
        &self.core.task_runner
    }

    /// `data_decoder()`: the decoder that the request uses, if it has one.
    pub fn data_decoder(&self) -> Option<&Rc<dyn DataDecoder>> {
        self.core.data_decoder.as_ref()
    }
}

impl Drop for ImageRequest {
    /// `~ImageRequest()`: `ImageDecoder::Cancel(this)`.
    fn drop(&mut self) {
        if let Some(shared) = self.decoder.upgrade() {
            shared.cancel_impl(&self.core);
        }
    }
}

/// The state that `ImageDecoder` keeps, shared with the decode callbacks.
struct DecoderShared {
    isolated: Rc<dyn IsolatedDataDecoder>,
    is_chromeos: bool,
    /// `map_lock_` guards `image_request_id_counter_` and the map.
    state: RefCell<DecoderState>,
}

struct DecoderState {
    /// Id to use for the next Start() request that comes in.
    image_request_id_counter: i32,
    /// Map of request ids to requests. The requests are owned by the callers.
    image_request_id_map: BTreeMap<i32, Weak<RequestCore>>,
}

impl DecoderShared {
    /// `ImageDecoder::CancelImpl`: removes every entry of `request`, so that no
    /// callback reaches it.
    fn cancel_impl(&self, request: &Rc<RequestCore>) {
        self.state
            .borrow_mut()
            .image_request_id_map
            .retain(|_, entry| !std::ptr::eq(entry.as_ptr(), Rc::as_ptr(request)));
    }

    /// `ImageDecoder::OnDecodeImageSucceeded`.
    fn on_decode_image_succeeded(&self, decoded_image: &Bitmap, request_id: i32) {
        let Some(request) = self.take_request(request_id) else {
            return;
        };
        // The entry is gone and the borrow is released before the handler runs.
        request.handler.on_image_decoded(decoded_image);
    }

    /// `ImageDecoder::OnDecodeImageFailed`.
    fn on_decode_image_failed(&self, request_id: i32) {
        let Some(request) = self.take_request(request_id) else {
            return;
        };
        request.handler.on_decode_image_failed();
    }

    /// Removes the entry of `request_id` and returns its request, if it is still
    /// alive.
    fn take_request(&self, request_id: i32) -> Option<Rc<RequestCore>> {
        let entry = self
            .state
            .borrow_mut()
            .image_request_id_map
            .remove(&request_id)?;
        entry.upgrade()
    }
}

/// The decoder of images, shared by all requests.
pub struct ImageDecoder {
    shared: Rc<DecoderShared>,
}

thread_local! {
    /// The decoder of this thread, made by [`ImageDecoder::get_instance`].
    static INSTANCE: OnceCell<Rc<ImageDecoder>> = const { OnceCell::new() };
}

/// Returns the codec that the decoder uses. The PNG codec is only honoured on
/// ChromeOS, as in C++, where the enum value is only defined there.
fn mojom_codec(image_codec: ImageCodec, is_chromeos: bool) -> MojomImageCodec {
    if is_chromeos && image_codec == ImageCodec::PngCodec {
        MojomImageCodec::kPng
    } else {
        MojomImageCodec::kDefault
    }
}

/// `OnDecodeImageDone`: runs on the task queue of the request. A decode that
/// gives a null or empty image failed.
fn on_decode_image_done(shared: &DecoderShared, request_id: i32, image: Bitmap) {
    if !image.is_null() && !image.info().is_empty() {
        shared.on_decode_image_succeeded(&image, request_id);
    } else {
        shared.on_decode_image_failed(request_id);
    }
}

impl ImageDecoder {
    /// Creates the decoder. `isolated` decodes the requests that have no data
    /// decoder of their own. `is_chromeos` enables the PNG codec.
    pub fn new(isolated: Rc<dyn IsolatedDataDecoder>, is_chromeos: bool) -> Self {
        Self {
            shared: Rc::new(DecoderShared {
                isolated,
                is_chromeos,
                state: RefCell::new(DecoderState {
                    image_request_id_counter: 0,
                    image_request_id_map: BTreeMap::new(),
                }),
            }),
        }
    }

    /// `ImageDecoder::GetInstance()`: the decoder of the calling thread, made on
    /// the first call on that thread. `make_isolated` gives the isolated decoder
    /// for that first call, and `is_chromeos` enables the PNG codec, as the C++
    /// build flag does. Later calls on the thread return the same decoder and
    /// ignore both arguments.
    ///
    /// The C++ singleton is used from any thread. Here the requests and their
    /// task queues are single-threaded, so each thread has its own decoder, and
    /// a request is always used with the decoder of its thread.
    pub fn get_instance(
        make_isolated: impl FnOnce() -> Rc<dyn IsolatedDataDecoder>,
        is_chromeos: bool,
    ) -> Rc<Self> {
        INSTANCE.with(move |instance| {
            Rc::clone(instance.get_or_init(|| Rc::new(Self::new(make_isolated(), is_chromeos))))
        })
    }

    /// `ImageDecoder::Start()`: `StartWithOptions()` with the default options.
    pub fn start<T: ImageData>(&self, image_request: &ImageRequest, image_data: T) {
        self.start_with_options(
            image_request,
            image_data,
            ImageCodec::DefaultCodec,
            false,
            Size::default(),
        );
    }

    /// `ImageDecoder::StartWithOptions()`. Once finished, the result is posted to
    /// the task queue of `image_request`. For images with several frames, the
    /// frame closest to `desired_image_frame_size` is chosen. A size of zero
    /// picks the smallest frame.
    pub fn start_with_options<T: ImageData>(
        &self,
        image_request: &ImageRequest,
        image_data: T,
        image_codec: ImageCodec,
        shrink_to_fit: bool,
        desired_image_frame_size: Size,
    ) {
        let request_id = {
            let mut state = self.shared.state.borrow_mut();
            let request_id = state.image_request_id_counter;
            state.image_request_id_counter = state.image_request_id_counter.wrapping_add(1);
            state
                .image_request_id_map
                .insert(request_id, Rc::downgrade(&image_request.core));
            request_id
        };

        let codec = mojom_codec(image_codec, self.shared.is_chromeos);
        let request = DecodeImageRequest {
            data: image_data.as_bytes().to_vec(),
            codec,
            shrink_to_fit,
            max_size_in_bytes: MAX_IMAGE_SIZE_IN_BYTES,
            desired_image_frame_size,
        };

        // RunDecodeCallbackOnTaskRunner: the result is posted to the task queue
        // of the request, and OnDecodeImageDone runs there.
        let task_runner = image_request.core.task_runner.clone();
        let shared = Rc::clone(&self.shared);
        let callback: Box<dyn FnOnce(Bitmap)> = Box::new(move |image: Bitmap| {
            task_runner.post(move || on_decode_image_done(&shared, request_id, image));
        });

        match image_request.core.data_decoder.as_ref() {
            Some(data_decoder) => data_decoder.decode_image(request, callback),
            None => self
                .shared
                .isolated
                .decode_image_isolated(request, callback),
        }
    }

    /// `ImageDecoder::Cancel()`: removes all instances of `image_request` from
    /// the map, so that no callback reaches it after this.
    pub fn cancel(&self, image_request: &ImageRequest) {
        self.shared.cancel_impl(&image_request.core);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// The 1x1 PNG of the C++ tests.
    const VALID_PNG: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\
\x00\x00\x00\x01\x00\x00\x00\x01\x08\x02\x00\x00\x00\x90\x77\x53\
\xde\x00\x00\x00\x0c\x49\x44\x41\x54\x08\xd7\x63\xf8\xff\xff\x3f\
\x00\x05\xfe\x02\xfe\xdc\xcc\x59\xe7\x00\x00\x00\x00\x49\x45\x4e\
\x44\xae\x42\x60\x82";

    /// The 1x1 JPEG of the C++ tests.
    const VALID_JPG: &[u8] = b"\xFF\xD8\xFF\xE0\x00\x10\x4A\x46\x49\x46\x00\x01\x01\x01\x00\x48\
\x00\x48\x00\x00\xFF\xDB\x00\x43\x00\xFF\xFF\xFF\xFF\xFF\xFF\xFF\
\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\
\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\
\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\
\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xDB\x00\x43\x01\xFF\xFF\
\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\
\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\
\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\
\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xC0\
\x00\x11\x08\x00\x01\x00\x01\x03\x01\x22\x00\x02\x11\x01\x03\x11\
\x01\xFF\xC4\x00\x15\x00\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\
\x00\x00\x00\x00\x00\x00\x00\x03\xFF\xC4\x00\x14\x10\x01\x00\x00\
\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\xFF\xC4\
\x00\x14\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\
\x00\x00\x00\x00\xFF\xC4\x00\x14\x11\x01\x00\x00\x00\x00\x00\x00\
\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\xFF\xDA\x00\x0C\x03\x01\
\x00\x02\x11\x03\x11\x00\x3F\x00\xA0\x00\xFF\xD9";

    /// Decodes only the two fixture images. PNG data is decoded only with the
    /// default or PNG codec, and JPEG data only with the default codec. Each
    /// decodes to a 1x1 white image. Other data, or an empty one, fails.
    struct FixtureDecoder;

    impl FixtureDecoder {
        fn decode(request: &DecodeImageRequest) -> Bitmap {
            let data = request.data.as_slice();
            let accepted = if data == VALID_PNG {
                true
            } else if data == VALID_JPG {
                request.codec == MojomImageCodec::kDefault
            } else {
                false
            };
            if !accepted {
                return Bitmap::default();
            }
            let Some(mut bitmap) = Bitmap::new(third_party_api::skia::ImageInfo::n32_premul(1, 1))
            else {
                return Bitmap::default();
            };
            if let Some(pixel) = bitmap.pixel_mut(0, 0) {
                pixel.copy_from_slice(&[0xff; 4]);
            }
            bitmap
        }
    }

    impl DataDecoder for FixtureDecoder {
        fn decode_image(&self, request: DecodeImageRequest, callback: Box<dyn FnOnce(Bitmap)>) {
            callback(Self::decode(&request));
        }
    }

    impl IsolatedDataDecoder for FixtureDecoder {
        fn decode_image_isolated(
            &self,
            request: DecodeImageRequest,
            callback: Box<dyn FnOnce(Bitmap)>,
        ) {
            callback(Self::decode(&request));
        }
    }

    /// A request that records what happened.
    #[derive(Default)]
    struct TestHandler {
        decode_succeeded: Cell<bool>,
        failed: Cell<bool>,
        bitmap: RefCell<Bitmap>,
    }

    impl ImageRequestHandler for TestHandler {
        fn on_image_decoded(&self, decoded_image: &Bitmap) {
            self.decode_succeeded.set(true);
            *self.bitmap.borrow_mut() = decoded_image.clone();
        }
        fn on_decode_image_failed(&self) {
            self.failed.set(true);
        }
    }

    fn fixture() -> (TaskQueue, ImageDecoder) {
        let queue = TaskQueue::default();
        let decoder = ImageDecoder::new(Rc::new(FixtureDecoder), true);
        (queue, decoder)
    }

    /// Runs the queue, as the C++ run loop does until the handler quits it.
    fn run(queue: &TaskQueue) {
        queue.run_until_idle();
    }

    #[test]
    fn basic() {
        let (queue, decoder) = fixture();
        let handler = Rc::new(TestHandler::default());
        let request = ImageRequest::new(&decoder, handler.clone(), queue.clone());
        decoder.start(&request, Vec::<u8>::new());
        run(&queue);
        assert!(!handler.decode_succeeded.get());
        assert!(handler.failed.get());
    }

    #[test]
    fn shared_buffer() {
        let (queue, decoder) = fixture();
        let handler = Rc::new(TestHandler::default());
        let request = ImageRequest::new(&decoder, handler.clone(), queue.clone());
        let data: Rc<[u8]> = Rc::from(VALID_PNG);
        decoder.start_with_options(
            &request,
            Rc::clone(&data),
            ImageCodec::DefaultCodec,
            false,
            Size::default(),
        );
        // The caller can release its buffer after dispatch, before the result
        // arrives.
        drop(data);
        run(&queue);
        assert!(handler.decode_succeeded.get());
        assert_eq!(handler.bitmap.borrow().width(), 1);
        assert_eq!(handler.bitmap.borrow().height(), 1);
    }

    #[test]
    fn empty_shared_buffer() {
        let (queue, decoder) = fixture();
        let handler = Rc::new(TestHandler::default());
        let request = ImageRequest::new(&decoder, handler.clone(), queue.clone());
        let data: Rc<[u8]> = Rc::from(&[][..]);
        decoder.start(&request, data);
        run(&queue);
        assert!(!handler.decode_succeeded.get());
    }

    #[test]
    fn invalid_shared_buffer() {
        let (queue, decoder) = fixture();
        let handler = Rc::new(TestHandler::default());
        let request = ImageRequest::new(&decoder, handler.clone(), queue.clone());
        let data: Rc<[u8]> = Rc::from(&b"invalid image"[..]);
        decoder.start(&request, data);
        run(&queue);
        assert!(!handler.decode_succeeded.get());
    }

    #[test]
    fn basic_decode_with_options_string() {
        let (queue, decoder) = fixture();
        let handler = Rc::new(TestHandler::default());
        let request = ImageRequest::new(&decoder, handler.clone(), queue.clone());
        decoder.start_with_options(
            &request,
            VALID_PNG.to_vec(),
            ImageCodec::PngCodec,
            false,
            Size::default(),
        );
        run(&queue);
        assert!(handler.decode_succeeded.get());
    }

    #[test]
    fn robust_jpeg_codec_with_jpeg_data() {
        let (queue, decoder) = fixture();
        let handler = Rc::new(TestHandler::default());
        let request = ImageRequest::new(&decoder, handler.clone(), queue.clone());
        decoder.start_with_options(
            &request,
            VALID_JPG.to_vec(),
            ImageCodec::DefaultCodec,
            false,
            Size::default(),
        );
        run(&queue);
        assert!(handler.decode_succeeded.get());
    }

    #[test]
    fn robust_png_codec_with_png_data() {
        let (queue, decoder) = fixture();
        let handler = Rc::new(TestHandler::default());
        let request = ImageRequest::new(&decoder, handler.clone(), queue.clone());
        decoder.start_with_options(
            &request,
            VALID_PNG.to_vec(),
            ImageCodec::PngCodec,
            false,
            Size::default(),
        );
        run(&queue);
        assert!(handler.decode_succeeded.get());
    }

    #[test]
    fn robust_png_codec_with_jpeg_data() {
        let (queue, decoder) = fixture();
        let handler = Rc::new(TestHandler::default());
        let request = ImageRequest::new(&decoder, handler.clone(), queue.clone());
        decoder.start_with_options(
            &request,
            VALID_JPG.to_vec(),
            ImageCodec::PngCodec,
            false,
            Size::default(),
        );
        run(&queue);
        // Should fail with JPEG data because only PNG data is allowed.
        assert!(!handler.decode_succeeded.get());
    }

    #[test]
    fn png_codec_is_ignored_off_chromeos() {
        let queue = TaskQueue::default();
        let decoder = ImageDecoder::new(Rc::new(FixtureDecoder), false);
        let handler = Rc::new(TestHandler::default());
        let request = ImageRequest::new(&decoder, handler.clone(), queue.clone());
        decoder.start_with_options(
            &request,
            VALID_JPG.to_vec(),
            ImageCodec::PngCodec,
            false,
            Size::default(),
        );
        run(&queue);
        assert!(handler.decode_succeeded.get());
    }

    #[test]
    fn basic_decode() {
        let (queue, decoder) = fixture();
        let handler = Rc::new(TestHandler::default());
        let request = ImageRequest::new(&decoder, handler.clone(), queue.clone());
        decoder.start(&request, VALID_PNG.to_vec());
        run(&queue);
        assert!(handler.decode_succeeded.get());
    }

    #[test]
    fn basic_decode_string() {
        let (queue, decoder) = fixture();
        let handler = Rc::new(TestHandler::default());
        let request = ImageRequest::new(&decoder, handler.clone(), queue.clone());
        decoder.start(&request, VALID_PNG.to_vec());
        run(&queue);
        assert!(handler.decode_succeeded.get());
        assert_eq!(handler.bitmap.borrow().height(), 1);
        assert_eq!(handler.bitmap.borrow().width(), 1);
        assert_eq!(handler.bitmap.borrow().pixel(0, 0), Some(&[0xff; 4][..]));
    }

    #[test]
    fn basic_decode_string_jpeg() {
        let (queue, decoder) = fixture();
        let handler = Rc::new(TestHandler::default());
        let request = ImageRequest::new(&decoder, handler.clone(), queue.clone());
        decoder.start(&request, VALID_JPG.to_vec());
        run(&queue);
        assert!(handler.decode_succeeded.get());
        assert_eq!(handler.bitmap.borrow().height(), 1);
        assert_eq!(handler.bitmap.borrow().width(), 1);
        assert_eq!(handler.bitmap.borrow().pixel(0, 0), Some(&[0xff; 4][..]));
    }

    #[test]
    fn start_and_destroy() {
        let (queue, decoder) = fixture();
        let handler = Rc::new(TestHandler::default());
        let request = ImageRequest::new(&decoder, handler.clone(), queue.clone());
        decoder.start(&request, Vec::<u8>::new());
        drop(request);
        run(&queue);
        // The result arrives after the request is gone, so nothing is called.
        assert!(!handler.decode_succeeded.get());
        assert!(!handler.failed.get());
    }

    #[test]
    fn cancel_before_result_makes_no_callback() {
        let (queue, decoder) = fixture();
        let handler = Rc::new(TestHandler::default());
        let request = ImageRequest::new(&decoder, handler.clone(), queue.clone());
        decoder.start(&request, VALID_PNG.to_vec());
        decoder.cancel(&request);
        run(&queue);
        assert!(!handler.decode_succeeded.get());
        assert!(!handler.failed.get());
    }

    #[test]
    fn get_instance_is_made_once_on_a_thread_and_decodes() {
        let made = Cell::new(0);
        let make = || {
            made.set(made.get() + 1);
            Rc::new(FixtureDecoder) as Rc<dyn IsolatedDataDecoder>
        };
        let first = ImageDecoder::get_instance(make, true);
        let second = ImageDecoder::get_instance(|| Rc::new(FixtureDecoder), false);
        assert!(Rc::ptr_eq(&first, &second));
        assert_eq!(made.get(), 1);

        let queue = TaskQueue::default();
        let handler = Rc::new(TestHandler::default());
        let request = ImageRequest::on_current_task_runner(&first, handler.clone(), queue.clone());
        first.start(&request, VALID_PNG.to_vec());
        run(&queue);
        assert!(handler.decode_succeeded.get());
        assert!(!handler.failed.get());
    }

    #[test]
    fn get_instance_of_another_thread_is_made_by_that_thread() {
        let _here = ImageDecoder::get_instance(|| Rc::new(FixtureDecoder), true);
        let made_there = std::thread::spawn(|| {
            let made = Cell::new(false);
            let _decoder = ImageDecoder::get_instance(
                || {
                    made.set(true);
                    Rc::new(FixtureDecoder)
                },
                true,
            );
            made.get()
        })
        .join()
        .unwrap_or(false);
        assert!(made_there);
    }
}
