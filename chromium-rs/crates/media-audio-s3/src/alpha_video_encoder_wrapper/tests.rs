// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `alpha_video_encoder_wrapper`.
//!
//! The C++ tests `InitializeAndFlush`, `ForceAllKeyFrames` and
//! `OutputCountEqualsFrameCount` use the libvpx encoder. Here they run against
//! synchronous fake encoders that produce one output per encode, and keep the
//! inputs and expected values of the C++ tests. `EncodeAndDecode` needs the
//! VPX encoder and decoder to compare decoded pixels, and is not ported.

use super::*;

use std::cell::{Cell, RefCell};

use chromium_base::time::TimeDelta;
use media_base_s4::bitrate::Bitrate;
use media_base_s8::svc_scalability_mode::SVCScalabilityMode;
use media_base_s8::video_encoder::{Options, OutputCb};
use ui_gfx_s2::geometry::rect::Rect;

/// What a fake encoder does and records.
#[derive(Default)]
struct FakeState {
    /// The error that `initialize` returns, if any.
    init_error: Option<EncoderStatusCodes>,
    /// Whether `encode` produces an output.
    emit_output: bool,
    /// Replaces the key frame flag of the outputs, if set.
    key_frame_override: Option<bool>,
    /// Whether `encode` returns without calling its done callback.
    silent_encode: bool,
    output_cb: Option<OutputCb>,
    init_options: Vec<Options>,
    encode_key_frames: Vec<bool>,
    outputs_sent: usize,
}

/// A synchronous encoder that calls its callbacks before the call returns.
struct FakeEncoder {
    base: VideoEncoderBase,
    state: Rc<RefCell<FakeState>>,
}

impl FakeEncoder {
    fn new(emit_output: bool) -> (Self, Rc<RefCell<FakeState>>) {
        let state = Rc::new(RefCell::new(FakeState {
            emit_output,
            ..FakeState::default()
        }));
        (
            Self {
                base: VideoEncoderBase::new(),
                state: Rc::clone(&state),
            },
            state,
        )
    }
}

impl VideoEncoder for FakeEncoder {
    type EncoderInfo = ();

    fn base(&self) -> &VideoEncoderBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut VideoEncoderBase {
        &mut self.base
    }

    fn initialize(
        &mut self,
        _profile: VideoCodecProfile,
        options: &Options,
        _info_cb: EncoderInfoCb<()>,
        output_cb: OutputCb,
        done_cb: EncoderStatusCb,
    ) {
        let init_error = {
            let mut state = self.state.borrow_mut();
            state.init_options.push(options.clone());
            state.output_cb = Some(output_cb);
            state.init_error
        };
        done_cb(match init_error {
            Some(code) => EncoderStatus::from_code(code),
            None => EncoderStatus::from_code(EncoderStatusCodes::Ok),
        });
    }

    fn encode(
        &mut self,
        _frame: Rc<VideoFrame>,
        options: &EncodeOptions,
        done_cb: EncoderStatusCb,
    ) {
        let output = {
            let mut state = self.state.borrow_mut();
            state.encode_key_frames.push(options.key_frame);
            if !state.emit_output {
                None
            } else {
                state.outputs_sent += 1;
                Some((
                    state.key_frame_override.unwrap_or(options.key_frame),
                    state.output_cb.clone(),
                ))
            }
        };
        if let Some((key_frame, Some(output_cb))) = output {
            let output = VideoEncoderOutput {
                data: vec![1, 2, 3],
                key_frame,
                ..VideoEncoderOutput::default()
            };
            output_cb(output, None);
        }
        if !self.state.borrow().silent_encode {
            done_cb(EncoderStatus::from_code(EncoderStatusCodes::Ok));
        }
    }

    fn change_options(
        &mut self,
        _options: &Options,
        _output_cb: OutputCb,
        _done_cb: EncoderStatusCb,
    ) {
        panic!("not used by these tests");
    }

    fn flush(&mut self, done_cb: EncoderStatusCb) {
        done_cb(EncoderStatus::from_code(EncoderStatusCodes::Ok));
    }
}

struct Fixture {
    queue: TaskQueue,
    wrapper: AlphaVideoEncoderWrapper<()>,
    yuv: Rc<RefCell<FakeState>>,
    alpha: Rc<RefCell<FakeState>>,
}

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let (yuv_encoder, yuv) = FakeEncoder::new(true);
        let (alpha_encoder, alpha) = FakeEncoder::new(true);
        let wrapper = AlphaVideoEncoderWrapper::new(
            queue.clone(),
            Box::new(yuv_encoder),
            Box::new(alpha_encoder),
        );
        Self {
            queue,
            wrapper,
            yuv,
            alpha,
        }
    }

    fn run(&self) {
        self.queue.run_until_idle();
    }
}

/// A done callback that stores the status it gets.
fn status_sink() -> (EncoderStatusCb, Rc<RefCell<Option<EncoderStatus>>>) {
    let sink = Rc::new(RefCell::new(None));
    let sink_in = Rc::clone(&sink);
    (
        Box::new(move |status| *sink_in.borrow_mut() = Some(status)),
        sink,
    )
}

/// The output callback, its call count, and the key-frame flag of each output.
type OutputCounter = (OutputCb, Rc<Cell<usize>>, Rc<RefCell<Vec<bool>>>);

fn output_counter() -> OutputCounter {
    let count = Rc::new(Cell::new(0));
    let key_frames = Rc::new(RefCell::new(Vec::new()));
    let count_in = Rc::clone(&count);
    let key_frames_in = Rc::clone(&key_frames);
    let cb: OutputCb = Rc::new(move |output: VideoEncoderOutput, _desc| {
        count_in.set(count_in.get() + 1);
        key_frames_in.borrow_mut().push(output.key_frame);
    });
    (cb, count, key_frames)
}

fn options_640x480() -> Options {
    Options {
        frame_size: Size::new(640, 480),
        ..Options::default()
    }
}

fn i420a_frame(size: Size, timestamp_us: i64) -> Rc<VideoFrame> {
    let rect = Rect::from_size(size);
    VideoFrame::create_frame(
        VideoPixelFormat::I420A,
        &size,
        &rect,
        &size,
        TimeDelta::from_micros(timestamp_us),
    )
    .unwrap_or_else(|| panic!("frame of the test"))
}

fn init(fixture: &mut Fixture, options: &Options) -> Option<EncoderStatus> {
    let (done, status) = status_sink();
    let (output_cb, _, _) = output_counter();
    fixture.wrapper.initialize(
        VideoCodecProfile::Vp9Profile0,
        options,
        Rc::new(|_: &()| {}),
        output_cb,
        done,
    );
    fixture.run();
    let result = status.borrow().clone();
    result
}

#[test]
fn initialize_and_flush() {
    let mut fixture = Fixture::new();
    let (output_cb, count, _) = output_counter();
    let (done, status) = status_sink();
    fixture.wrapper.initialize(
        VideoCodecProfile::Vp9Profile0,
        &options_640x480(),
        Rc::new(|_: &()| {}),
        output_cb,
        done,
    );
    fixture.run();
    assert!(status.borrow().as_ref().is_some_and(EncoderStatus::is_ok));

    let (done, status) = status_sink();
    fixture.wrapper.flush(done);
    fixture.run();
    assert!(status.borrow().as_ref().is_some_and(EncoderStatus::is_ok));
    assert_eq!(0, count.get(), "Output callback shouldn't be called");
}

#[test]
fn force_all_key_frames() {
    let mut fixture = Fixture::new();
    let frames = 10;
    let (output_cb, count, key_frames) = output_counter();
    let (done, _) = status_sink();
    fixture.wrapper.initialize(
        VideoCodecProfile::Vp9Profile0,
        &options_640x480(),
        Rc::new(|_: &()| {}),
        output_cb,
        done,
    );
    fixture.run();

    let frame_duration_us = 1_000_000 / 60;
    for i in 0..frames {
        let frame = i420a_frame(Size::new(640, 480), (i as i64) * frame_duration_us);
        let (done, status) = status_sink();
        fixture
            .wrapper
            .encode(frame, &EncodeOptions::new(true), done);
        fixture.run();
        assert!(status.borrow().as_ref().is_some_and(EncoderStatus::is_ok));
    }
    assert_eq!(frames, count.get());
    assert!(key_frames.borrow().iter().all(|&key| key));
}

#[test]
fn output_count_equals_frame_count() {
    let mut fixture = Fixture::new();
    let frames = 10;
    let (output_cb, count, _) = output_counter();
    let (done, _) = status_sink();
    fixture.wrapper.initialize(
        VideoCodecProfile::Vp9Profile0,
        &options_640x480(),
        Rc::new(|_: &()| {}),
        output_cb,
        done,
    );
    fixture.run();

    for i in 0..frames {
        let frame = i420a_frame(Size::new(640, 480), (i as i64) * 16_666);
        let (done, _) = status_sink();
        fixture
            .wrapper
            .encode(frame, &EncodeOptions::new(i == 0), done);
        fixture.run();
    }
    assert_eq!(frames, count.get());
}

#[test]
fn encode_rejects_a_frame_that_is_not_i420a() {
    let mut fixture = Fixture::new();
    assert!(init(&mut fixture, &options_640x480()).is_some_and(|s| s.is_ok()));

    let size = Size::new(64, 48);
    let rect = Rect::from_size(Size::new(64, 48));
    let frame = VideoFrame::create_frame(
        VideoPixelFormat::I420,
        &size,
        &rect,
        &size,
        TimeDelta::default(),
    )
    .unwrap_or_else(|| panic!("frame of the test"));
    let (done, status) = status_sink();
    fixture
        .wrapper
        .encode(frame, &EncodeOptions::new(false), done);
    fixture.run();
    assert_eq!(
        Some(EncoderStatusCodes::UnsupportedFrameFormat),
        status.borrow().as_ref().and_then(|s| s.code())
    );
    assert!(fixture.yuv.borrow().encode_key_frames.is_empty());
}

#[test]
fn initialize_rejects_a_scalability_mode() {
    let mut fixture = Fixture::new();
    let options = Options {
        scalability_mode: Some(SVCScalabilityMode::L1T3),
        ..options_640x480()
    };
    let status = init(&mut fixture, &options);
    assert_eq!(
        Some(EncoderStatusCodes::EncoderUnsupportedConfig),
        status.and_then(|s| s.code())
    );
    assert!(fixture.yuv.borrow().init_options.is_empty());
}

#[test]
fn initialize_splits_a_constant_bitrate_between_the_planes() {
    let mut fixture = Fixture::new();
    let options = Options {
        bitrate: Some(Bitrate::constant_bitrate(1000)),
        ..options_640x480()
    };
    assert!(init(&mut fixture, &options).is_some_and(|s| s.is_ok()));
    assert_eq!(
        Some(Bitrate::constant_bitrate(750)),
        fixture.yuv.borrow().init_options[0].bitrate
    );
    assert_eq!(
        Some(Bitrate::constant_bitrate(250)),
        fixture.alpha.borrow().init_options[0].bitrate
    );
}

#[test]
fn initialize_splits_a_variable_bitrate_between_the_planes() {
    let mut fixture = Fixture::new();
    let options = Options {
        bitrate: Some(Bitrate::variable_bitrate(800, 1200)),
        ..options_640x480()
    };
    assert!(init(&mut fixture, &options).is_some_and(|s| s.is_ok()));
    assert_eq!(
        Some(Bitrate::variable_bitrate(600, 900)),
        fixture.yuv.borrow().init_options[0].bitrate
    );
    assert_eq!(
        Some(Bitrate::variable_bitrate(200, 300)),
        fixture.alpha.borrow().init_options[0].bitrate
    );
}

#[test]
fn initialize_reports_the_first_error_of_the_encoders() {
    let mut fixture = Fixture::new();
    fixture.yuv.borrow_mut().init_error = Some(EncoderStatusCodes::EncoderIllegalState);
    let status = init(&mut fixture, &options_640x480());
    assert_eq!(
        Some(EncoderStatusCodes::EncoderIllegalState),
        status.and_then(|s| s.code())
    );
}

#[test]
fn alpha_that_ignores_a_key_frame_request_is_an_error() {
    let mut fixture = Fixture::new();
    let (output_cb, count, _) = output_counter();
    let (done, _) = status_sink();
    fixture.wrapper.initialize(
        VideoCodecProfile::Vp9Profile0,
        &options_640x480(),
        Rc::new(|_: &()| {}),
        output_cb,
        done,
    );
    fixture.run();
    fixture.alpha.borrow_mut().key_frame_override = Some(false);

    let frame = i420a_frame(Size::new(640, 480), 0);
    let (done, status) = status_sink();
    fixture
        .wrapper
        .encode(frame, &EncodeOptions::new(true), done);
    fixture.run();
    assert_eq!(
        Some(EncoderStatusCodes::EncoderIllegalState),
        status.borrow().as_ref().and_then(|s| s.code())
    );
    assert_eq!(0, count.get(), "no output for a failed encode");
    // The alpha encoder was asked for a key frame, because the YUV output was one.
    assert_eq!(vec![true], fixture.alpha.borrow().encode_key_frames);
}

#[test]
fn encoder_without_output_or_status_fails_the_encode() {
    let mut fixture = Fixture::new();
    fixture.yuv.borrow_mut().emit_output = false;
    fixture.yuv.borrow_mut().silent_encode = true;
    assert!(init(&mut fixture, &options_640x480()).is_some_and(|s| s.is_ok()));

    let frame = i420a_frame(Size::new(64, 48), 0);
    let (done, status) = status_sink();
    fixture
        .wrapper
        .encode(frame, &EncodeOptions::new(false), done);
    fixture.run();
    assert_eq!(
        Some(EncoderStatusCodes::EncoderFailedEncode),
        status.borrow().as_ref().and_then(|s| s.code())
    );
    assert!(fixture.alpha.borrow().encode_key_frames.is_empty());
}
