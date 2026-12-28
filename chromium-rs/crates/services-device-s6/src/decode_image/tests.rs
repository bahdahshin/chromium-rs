// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `decode_image`. The C++ file has no unit test, so these check the
//! behaviour that the C++ code states: the request is sent as given, the reply
//! is passed on, and the callback runs with the null result when the decoder
//! goes away first.
//!
//! The service is a fake that binds the image decoders, and the image decoder
//! is a fake that answers, or holds its calls, as the test sets.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{PendingReceiver, Receiver};
use chromium_mojom::services::data_decoder::public::mojom::data_decoder_service::DataDecoderService;
use chromium_mojom::services::data_decoder::public::mojom::gzipper::Gzipper;
use chromium_mojom::services::data_decoder::public::mojom::image_decoder::{
    AnimationFrame, ImageCodec, ImageDecoder,
};
use chromium_mojom::services::data_decoder::public::mojom::xml_parser::XmlParser;
use chromium_mojom::skia::public::mojom::bitmap::{BitmapN32, InlineBitmap};
use chromium_mojom::skia::public::mojom::image_info::{AlphaType, BitmapN32ImageInfo};
use chromium_mojom::ui::gfx::geometry::mojom::geometry::Size as MojomSize;
use services_device_s3::data_decoder::{set_in_process_service, DataDecoder};

use super::{
    decode_animation, decode_animation_isolated, decode_image, decode_image_isolated,
    DecodeAnimationCallback, DecodeImageCallback, DecodeImageRequest, DEFAULT_MAX_SIZE_IN_BYTES,
};

/// What the fake image decoder received in one `DecodeImage` call.
#[derive(Debug, PartialEq)]
struct ImageCall {
    encoded_data: Vec<u8>,
    codec: ImageCodec,
    shrink_to_fit: bool,
    max_size_in_bytes: i64,
    desired_image_frame_size: MojomSize,
}

/// The callback of a held `DecodeImage` call.
type ImageReply = Box<dyn FnOnce(Option<BitmapN32>)>;

/// The callback of a held `DecodeAnimation` call.
type AnimationReply = Box<dyn FnOnce(Vec<AnimationFrame>)>;

/// The image decoder of the tests. It answers once with `image` and `frames`,
/// or, with `ignore`, it keeps its callbacks and answers nothing.
#[derive(Default)]
struct FakeImageDecoder {
    ignore: bool,
    image: RefCell<Option<BitmapN32>>,
    frames: RefCell<Vec<AnimationFrame>>,
    image_calls: RefCell<Vec<ImageCall>>,
    animation_max_sizes: RefCell<Vec<i64>>,
    held_images: RefCell<Vec<ImageReply>>,
    held_animations: RefCell<Vec<AnimationReply>>,
}

impl ImageDecoder for FakeImageDecoder {
    fn decode_image(
        &self,
        encoded_data: Vec<u8>,
        codec: ImageCodec,
        shrink_to_fit: bool,
        max_size_in_bytes: i64,
        desired_image_frame_size: MojomSize,
        callback: Box<dyn FnOnce(Option<BitmapN32>)>,
    ) {
        self.image_calls.borrow_mut().push(ImageCall {
            encoded_data,
            codec,
            shrink_to_fit,
            max_size_in_bytes,
            desired_image_frame_size,
        });
        if self.ignore {
            self.held_images.borrow_mut().push(callback);
            return;
        }
        let image = self.image.borrow_mut().take();
        callback(image);
    }

    fn decode_animation(
        &self,
        _encoded_data: Vec<u8>,
        _shrink_to_fit: bool,
        max_size_in_bytes: i64,
        callback: Box<dyn FnOnce(Vec<AnimationFrame>)>,
    ) {
        self.animation_max_sizes
            .borrow_mut()
            .push(max_size_in_bytes);
        if self.ignore {
            self.held_animations.borrow_mut().push(callback);
            return;
        }
        let frames = std::mem::take(&mut *self.frames.borrow_mut());
        callback(frames);
    }
}

/// The Data Decoder service of the tests. It binds each image decoder to the
/// fake, and keeps the receivers, so that the test can drop them.
struct FakeService {
    decoder: Rc<FakeImageDecoder>,
    receivers: Rc<RefCell<Vec<Receiver<dyn ImageDecoder>>>>,
}

impl DataDecoderService for FakeService {
    fn bind_image_decoder(&self, receiver: PendingReceiver<dyn ImageDecoder>) {
        let target: Rc<dyn ImageDecoder> = self.decoder.clone();
        self.receivers.borrow_mut().push(receiver.bind(target));
    }

    /// The tests do not use the XML parser.
    fn bind_xml_parser(&self, _receiver: PendingReceiver<dyn XmlParser>) {}

    /// The tests do not use the gzipper.
    fn bind_gzipper(&self, _receiver: PendingReceiver<dyn Gzipper>) {}
}

/// The state of one test: the queue, the fake decoder and its receivers.
struct Fixture {
    queue: TaskQueue,
    decoder: Rc<FakeImageDecoder>,
    receivers: Rc<RefCell<Vec<Receiver<dyn ImageDecoder>>>>,
}

impl Fixture {
    /// A fixture whose service is the in-process one.
    fn new(ignore: bool, image: Option<BitmapN32>, frames: Vec<AnimationFrame>) -> Self {
        let decoder = Rc::new(FakeImageDecoder {
            ignore,
            image: RefCell::new(image),
            frames: RefCell::new(frames),
            ..FakeImageDecoder::default()
        });
        let receivers = Rc::new(RefCell::new(Vec::new()));
        let service: Rc<dyn DataDecoderService> = Rc::new(FakeService {
            decoder: decoder.clone(),
            receivers: receivers.clone(),
        });
        set_in_process_service(Some(service));
        Self {
            queue: TaskQueue::default(),
            decoder,
            receivers,
        }
    }

    /// Runs the queue until it is idle.
    fn run(&self) {
        self.queue.run_until_idle();
    }

    /// The service goes away: its image decoders disconnect, with no reply.
    fn disconnect_decoders(&self) {
        self.run();
        let receivers = std::mem::take(&mut *self.receivers.borrow_mut());
        drop(receivers);
        self.run();
    }
}

/// A 2x1 opaque bitmap.
fn bitmap() -> BitmapN32 {
    BitmapN32 {
        image_info: BitmapN32ImageInfo {
            alpha_type: AlphaType::ALPHA_TYPE_OPAQUE,
            width: 2,
            height: 1,
            color_transfer_function: None,
            color_to_xyz_matrix: None,
        },
        pixel_data: vec![1, 2, 3, 4, 5, 6, 7, 8],
    }
}

/// The request of the tests.
fn request() -> DecodeImageRequest {
    DecodeImageRequest {
        encoded_bytes: vec![9, 8, 7],
        codec: ImageCodec::kPng,
        shrink_to_fit: true,
        max_size_in_bytes: DEFAULT_MAX_SIZE_IN_BYTES,
        desired_image_frame_size: MojomSize {
            width: 3,
            height: 4,
        },
    }
}

/// The callback of the tests. It stores each result it gets, and counts them.
fn image_callback(results: &Rc<RefCell<Vec<Option<BitmapN32>>>>) -> DecodeImageCallback {
    let results = results.clone();
    Box::new(move |bitmap| results.borrow_mut().push(bitmap))
}

/// The callback of the animation tests.
fn animation_callback(results: &Rc<RefCell<Vec<usize>>>) -> DecodeAnimationCallback {
    let results = results.clone();
    Box::new(move |frames| results.borrow_mut().push(frames.len()))
}

#[test]
fn default_max_size_is_128_mib() {
    assert_eq!(DEFAULT_MAX_SIZE_IN_BYTES, 128 * 1024 * 1024);
}

#[test]
fn decode_image_sends_the_request_and_passes_on_the_reply() {
    let fixture = Fixture::new(false, Some(bitmap()), Vec::new());
    let data_decoder = DataDecoder::new(fixture.queue.clone());
    let results = Rc::new(RefCell::new(Vec::new()));

    decode_image(
        &data_decoder,
        &fixture.queue,
        request(),
        image_callback(&results),
    );
    fixture.run();

    assert_eq!(
        *fixture.decoder.image_calls.borrow(),
        vec![ImageCall {
            encoded_data: vec![9, 8, 7],
            codec: ImageCodec::kPng,
            shrink_to_fit: true,
            max_size_in_bytes: 134_217_728,
            desired_image_frame_size: MojomSize {
                width: 3,
                height: 4,
            },
        }]
    );
    assert_eq!(*results.borrow(), vec![Some(bitmap())]);
}

#[test]
fn decode_image_gives_null_when_the_decoder_disconnects() {
    let fixture = Fixture::new(true, None, Vec::new());
    let data_decoder = DataDecoder::new(fixture.queue.clone());
    let results = Rc::new(RefCell::new(Vec::new()));

    decode_image(
        &data_decoder,
        &fixture.queue,
        request(),
        image_callback(&results),
    );
    fixture.run();
    assert!(results.borrow().is_empty(), "the decoder has not answered");

    fixture.disconnect_decoders();
    assert_eq!(*results.borrow(), vec![None]);
}

#[test]
fn decode_image_isolated_passes_on_the_reply() {
    let fixture = Fixture::new(false, Some(bitmap()), Vec::new());
    let results = Rc::new(RefCell::new(Vec::new()));

    decode_image_isolated(&fixture.queue, request(), image_callback(&results));
    fixture.run();

    assert_eq!(fixture.decoder.image_calls.borrow().len(), 1);
    assert_eq!(*results.borrow(), vec![Some(bitmap())]);
}

#[test]
fn decode_image_isolated_gives_null_when_the_decoder_disconnects() {
    let fixture = Fixture::new(true, None, Vec::new());
    let results = Rc::new(RefCell::new(Vec::new()));

    decode_image_isolated(&fixture.queue, request(), image_callback(&results));
    fixture.disconnect_decoders();

    assert_eq!(*results.borrow(), vec![None]);
}

#[test]
fn decode_animation_passes_on_the_frames() {
    let frame = AnimationFrame {
        bitmap: InlineBitmap {
            image_info: bitmap().image_info,
            pixel_data: vec![1, 2, 3, 4, 5, 6, 7, 8],
        },
        duration: TimeDelta::from_secs(1),
    };
    let fixture = Fixture::new(false, None, vec![frame.clone(), frame]);
    let data_decoder = DataDecoder::new(fixture.queue.clone());
    let results = Rc::new(RefCell::new(Vec::new()));

    decode_animation(
        &data_decoder,
        &fixture.queue,
        vec![9, 8, 7],
        false,
        DEFAULT_MAX_SIZE_IN_BYTES,
        animation_callback(&results),
    );
    fixture.run();

    assert_eq!(
        *fixture.decoder.animation_max_sizes.borrow(),
        vec![134_217_728]
    );
    assert_eq!(*results.borrow(), vec![2]);
}

#[test]
fn decode_animation_isolated_gives_no_frames_when_the_decoder_disconnects() {
    let fixture = Fixture::new(true, None, Vec::new());
    let results = Rc::new(RefCell::new(Vec::new()));

    decode_animation_isolated(
        &fixture.queue,
        vec![9, 8, 7],
        false,
        DEFAULT_MAX_SIZE_IN_BYTES,
        animation_callback(&results),
    );
    fixture.disconnect_decoders();

    assert_eq!(*results.borrow(), vec![0]);
}
