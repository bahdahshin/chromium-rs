// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `video_thumbnail_decoder.rs`, ported from
//! `media/base/video_thumbnail_decoder_unittest.cc`.
//!
//! The C++ mock calls its callbacks from inside `Initialize` and `Decode`. Here
//! the fake decoder keeps the callbacks, and each test runs them in the order
//! of the mock's actions, after the decoder call has returned.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use media_base_s2::encryption_scheme::EncryptionScheme;
use media_base_s2::video_transformation::NO_TRANSFORMATION;
use media_base_s3::video_codecs::{VideoCodec, VideoCodecProfile};
use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s4::video_types::VideoPixelFormat;
use media_base_s5::decoder::VideoDecoderType;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::video_decoder_config::{AlphaMode, VideoDecoderConfig};
use media_base_s6::decoder_status::{DecoderStatus, DecoderStatusCodes};
use media_base_s7::video_frame::VideoFrame;
use media_base_s8::video_decoder::{DecodeCb, InitCb, OutputCb, VideoDecoder};
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

use super::{VideoFrameCallback, VideoThumbnailDecoder};

/// What the fake decoder has been asked, and the callbacks it was given.
#[derive(Default)]
struct FakeState {
    init_count: usize,
    init_cb: Option<InitCb>,
    output_cb: Option<OutputCb>,
    decode_count: usize,
    decode_cbs: VecDeque<DecodeCb>,
}

/// A decoder that keeps its callbacks, and runs them when the test says so.
struct FakeDecoder {
    state: Rc<RefCell<FakeState>>,
}

impl media_base_s5::decoder::Decoder for FakeDecoder {}

impl VideoDecoder for FakeDecoder {
    fn initialize(
        &mut self,
        config: &VideoDecoderConfig,
        low_delay: bool,
        cdm_context: Option<&dyn media_base_s6::audio_decoder::CdmContext>,
        init_cb: InitCb,
        output_cb: OutputCb,
        _waiting_cb: media_base_s2::waiting::WaitingCb,
    ) {
        assert_eq!(config.codec(), VideoCodec::VP8);
        assert!(!low_delay);
        assert!(cdm_context.is_none());
        let mut state = self.state.borrow_mut();
        state.init_count += 1;
        state.init_cb = Some(init_cb);
        state.output_cb = Some(output_cb);
    }

    fn decode(&mut self, _buffer: Arc<DecoderBuffer>, decode_cb: DecodeCb) {
        let mut state = self.state.borrow_mut();
        state.decode_count += 1;
        state.decode_cbs.push_back(decode_cb);
    }

    fn reset(&mut self, _closure: Box<dyn FnOnce()>) {
        panic!("VideoThumbnailDecoder never resets its decoder");
    }

    fn get_decoder_type(&self) -> VideoDecoderType {
        VideoDecoderType::Unknown
    }
}

fn status(code: DecoderStatusCodes) -> DecoderStatus {
    DecoderStatus::from_code(code)
}

fn valid_config() -> VideoDecoderConfig {
    VideoDecoderConfig::new(
        VideoCodec::VP8,
        VideoCodecProfile::Vp8Any,
        AlphaMode::IsOpaque,
        VideoColorSpace::default(),
        NO_TRANSFORMATION,
        Size::new(1, 1),
        Rect::new(1, 1),
        Size::new(1, 1),
        &[],
        EncryptionScheme::Unencrypted,
    )
}

fn create_frame() -> Rc<VideoFrame> {
    VideoFrame::create_zero_initialized_frame(
        VideoPixelFormat::I420,
        &Size::new(1, 1),
        &Rect::new(1, 1),
        &Size::new(1, 1),
        TimeDelta::from_micros(0),
    )
    .expect("a 1x1 frame can be created")
}

/// The fixture of `VideoThumbnailDecoderTest`.
struct Fixture {
    queue: TaskQueue,
    state: Rc<RefCell<FakeState>>,
    thumbnail_decoder: VideoThumbnailDecoder,
    // The frame that the callback received.
    frame: Rc<RefCell<Option<Rc<VideoFrame>>>>,
    callback_ran: Rc<Cell<bool>>,
}

impl Fixture {
    fn new() -> Self {
        let state = Rc::new(RefCell::new(FakeState::default()));
        let decoder = FakeDecoder {
            state: Rc::clone(&state),
        };
        let thumbnail_decoder =
            VideoThumbnailDecoder::new(Box::new(decoder), valid_config(), vec![0u8]);
        Self {
            queue: TaskQueue::default(),
            state,
            thumbnail_decoder,
            frame: Rc::new(RefCell::new(None)),
            callback_ran: Rc::new(Cell::new(false)),
        }
    }

    /// `Start()`: starts the decoder, and runs the queue.
    fn start(&mut self) {
        let frame = Rc::clone(&self.frame);
        let ran = Rc::clone(&self.callback_ran);
        let callback: VideoFrameCallback = Box::new(move |received| {
            ran.set(true);
            *frame.borrow_mut() = received;
        });
        self.thumbnail_decoder.start(self.queue.clone(), callback);
        self.queue.run_until_idle();
    }

    /// Runs the `Initialize` callback with `status`.
    fn run_init(&self, status: DecoderStatus) {
        let init_cb = self.state.borrow_mut().init_cb.take();
        init_cb.expect("Initialize was called with an init callback")(status);
    }

    /// Runs the `Initialize` output callback with `frame`.
    fn run_output(&self, frame: Rc<VideoFrame>) {
        let output_cb = self.state.borrow_mut().output_cb.clone();
        output_cb.expect("Initialize was called with an output callback")(frame);
    }

    /// Runs the callback of the oldest pending `Decode` with `status`.
    fn run_decode(&self, status: DecoderStatus) {
        let decode_cb = self.state.borrow_mut().decode_cbs.pop_front();
        decode_cb.expect("Decode was called")(status);
    }

    fn init_count(&self) -> usize {
        self.state.borrow().init_count
    }

    fn decode_count(&self) -> usize {
        self.state.borrow().decode_count
    }

    fn frame_is_set(&self) -> bool {
        self.frame.borrow().is_some()
    }
}

/// Verifies a video frame can be delivered when decoder successfully created the
/// video frame.
#[test]
fn success() {
    let mut fixture = Fixture::new();
    let expected_frame = create_frame();

    fixture.start();
    assert_eq!(fixture.init_count(), 1);
    fixture.run_init(status(DecoderStatusCodes::Ok));
    fixture.run_decode(status(DecoderStatusCodes::Ok));
    fixture.run_decode(status(DecoderStatusCodes::Ok));
    fixture.run_output(expected_frame);
    fixture.queue.run_until_idle();

    assert_eq!(fixture.decode_count(), 2);
    assert!(fixture.frame_is_set());
    assert!(fixture.callback_ran.get());
}

#[test]
fn success_multiple_outputs() {
    let mut fixture = Fixture::new();
    let expected_frame = create_frame();

    fixture.start();
    assert_eq!(fixture.init_count(), 1);
    fixture.run_init(status(DecoderStatusCodes::Ok));
    // The first decode gives the two outputs after its callback; the second
    // one is ignored, since the frame was already delivered.
    fixture.run_decode(status(DecoderStatusCodes::Ok));
    fixture.run_output(Rc::clone(&expected_frame));
    fixture.run_output(expected_frame);
    fixture.queue.run_until_idle();

    assert_eq!(fixture.decode_count(), 2);
    assert!(fixture.frame_is_set());
    assert!(fixture.callback_ran.get());
}

#[test]
fn success_output_before_decode_cb_completes() {
    let mut fixture = Fixture::new();
    let expected_frame = create_frame();

    fixture.start();
    fixture.run_init(status(DecoderStatusCodes::Ok));
    fixture.run_output(expected_frame);
    fixture.run_decode(status(DecoderStatusCodes::Ok));
    fixture.queue.run_until_idle();

    assert_eq!(fixture.decode_count(), 1);
    assert!(fixture.frame_is_set());
}

/// No output video frame when decoder failed to initialize.
#[test]
fn initialization_failed() {
    let mut fixture = Fixture::new();

    fixture.start();
    fixture.run_init(status(DecoderStatusCodes::Failed));
    fixture.queue.run_until_idle();

    assert_eq!(fixture.decode_count(), 0);
    assert!(!fixture.frame_is_set());
    assert!(fixture.callback_ran.get());
}

/// No output video frame when decoder failed to decode.
#[test]
fn decoding_failed() {
    let mut fixture = Fixture::new();

    fixture.start();
    fixture.run_init(status(DecoderStatusCodes::Ok));
    fixture.run_decode(status(DecoderStatusCodes::Failed));
    fixture.queue.run_until_idle();

    assert_eq!(fixture.decode_count(), 1);
    assert!(!fixture.frame_is_set());
    assert!(fixture.callback_ran.get());
}
