// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/video_decoder_stream_unittest.cc` and
//! `media/filters/audio_decoder_stream_unittest.cc`, with the fakes of
//! `media/base/fake_demuxer_stream.cc` and `media/filters/fake_video_decoder.cc`.
//!
//! The C++ fixture is parameterized. Each `TEST_P` runs once for each parameter
//! set, and the macros [`video_param_tests`] generate one `#[test]` per pair.
//!
//! The fake demuxer stream and the fake video decoder are ported here as test
//! support, since no crate has them. The C++ `EXPECT_MEDIA_LOG` expectations are
//! not checked, since the Rust `MediaLog` does not expose its messages here.
//! The `DecryptingVideoDecoder` that the C++ fixture adds first on non-Android
//! builds is left out, see the crate documentation.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use gpu_command_buffer_s8::decoder_stream_traits::VideoDecoderStreamTraits;
use media_base_s10::cdm_context::{CdmContext, EventCb};
use media_base_s10::decryptor::{
    AudioDecodeCb, DecoderInitCb, DecryptCb, Decryptor, StreamType, VideoDecodeCb,
};
use media_base_s2::encryption_scheme::EncryptionScheme;
use media_base_s2::video_transformation::VideoTransformation;
use media_base_s2::waiting::WaitingCb;
use media_base_s3::demuxer_stream::{
    DemuxerStream, DemuxerStreamStatus, DemuxerStreamType, ReadCb, StreamLiveness,
};
use media_base_s3::video_codecs::{VideoCodec, VideoCodecProfile};
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s5::decoder::{Decoder, VideoDecoderType};
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::decrypt_config::DecryptConfig;
use media_base_s5::pipeline_status::{PipelineStatistics, StatisticsCb};
use media_base_s5::video_decoder_config::{AlphaMode, VideoDecoderConfig};
use media_base_s6::audio_decoder::CdmContext as DecoderCdmContext;
use media_base_s6::decoder_status::{DecoderStatus, DecoderStatusCodes};
use media_base_s6::media_log::MediaLog;
use media_base_s7::video_frame::VideoFrame;
use media_base_s8::video_decoder::{self, VideoDecoder};
use media_filters_s1::decoder_selector::CdmHandle;
use media_filters_s1::decrypting_demuxer_stream::{
    SharedCdmContext, SharedDecryptor, SharedDemuxerStream,
};
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

use super::{InitCb, ReadResult, VideoDecoderStream};

/// `kNumConfigs`.
const NUM_CONFIGS: i32 = 4;
/// `kNumBuffersInOneConfig`.
const NUM_BUFFERS_IN_ONE_CONFIG: i32 = 5;
/// `kStartTimestampMs`, `kDurationMs` of the fake demuxer stream.
const START_TIMESTAMP_MS: i64 = 0;
const DURATION_MS: i64 = 30;
/// `kDefaultStartWidth`, `kDefaultStartHeight`, `kDefaultWidthDelta`,
/// `kDefaultHeightDelta`.
const DEFAULT_START_WIDTH: i32 = 320;
const DEFAULT_START_HEIGHT: i32 = 240;
const DEFAULT_WIDTH_DELTA: f32 = 4.0;
const DEFAULT_HEIGHT_DELTA: f32 = 3.0;

/// `kKeyId` and `kIv` of the fake demuxer stream.
const KEY_ID: [u8; 4] = [0x00, 0x01, 0x02, 0x03];
const IV: [u8; 16] = [
    0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// The header that `CreateFakeVideoBufferForTest` writes before the size and the
/// timestamp.
const FAKE_VIDEO_BUFFER_HEADER: &[u8] = b"FakeVideoBuffer";

/// `TestVideoConfig::NormalCodedSize()`.
fn normal_coded_size() -> Size {
    Size::new(DEFAULT_START_WIDTH, DEFAULT_START_HEIGHT)
}

/// `TestVideoConfig::LargeCodedSize()`.
fn large_coded_size() -> Size {
    Size::new(1920, 1080)
}

/// `GetDecoderId(i)`.
fn decoder_id(i: i32) -> i32 {
    i
}

/// `CreateFakeVideoBufferForTest(config, timestamp, duration)`. The bytes hold
/// the same fields as the C++ pickle: the header, the coded size and the
/// timestamp in milliseconds.
fn create_fake_video_buffer(
    config: &VideoDecoderConfig,
    timestamp: TimeDelta,
    duration: TimeDelta,
) -> Rc<DecoderBuffer> {
    let mut bytes = FAKE_VIDEO_BUFFER_HEADER.to_vec();
    bytes.extend_from_slice(&config.coded_size().width().to_le_bytes());
    bytes.extend_from_slice(&config.coded_size().height().to_le_bytes());
    bytes.extend_from_slice(&(timestamp.in_micros() / 1000).to_le_bytes());
    let mut buffer = DecoderBuffer::copy_from(&bytes);
    buffer.set_timestamp(timestamp);
    buffer.set_duration(duration);
    buffer.set_is_key_frame(true);
    Rc::new(buffer)
}

/// `post_read`: the read callback runs as a task of `queue`, as the C++
/// `BindPostTaskToCurrentDefault` does.
fn post_demuxer_read<B: 'static>(queue: &Rc<TaskQueue>, cb: ReadCb<B>) -> ReadCb<B> {
    let queue = queue.clone();
    Box::new(move |status, buffers| {
        queue.post(move || cb(status, buffers));
    })
}

/// `FakeDemuxerStream` of `media/base/fake_demuxer_stream.cc`. Video only.
pub struct FakeDemuxerStream {
    queue: Rc<TaskQueue>,
    num_configs: i32,
    num_buffers_in_one_config: i32,
    config_changes: bool,
    is_encrypted: bool,
    start_coded_size: Size,
    coded_size_delta: (f32, f32),
    num_configs_left: i32,
    num_buffers_left_in_current_config: i32,
    num_buffers_returned: i32,
    current_timestamp: TimeDelta,
    duration: TimeDelta,
    next_size: Size,
    video_decoder_config: VideoDecoderConfig,
    read_cb: Option<ReadCb<Rc<DecoderBuffer>>>,
    next_read_num: i32,
    read_to_hold: i32,
}

impl FakeDemuxerStream {
    /// `FakeDemuxerStream(num_configs, num_buffers, is_encrypted)`.
    pub fn new(
        queue: &Rc<TaskQueue>,
        num_configs: i32,
        num_buffers: i32,
        is_encrypted: bool,
    ) -> Self {
        Self::with_sizes(
            queue,
            num_configs,
            num_buffers,
            is_encrypted,
            Size::new(DEFAULT_START_WIDTH, DEFAULT_START_HEIGHT),
            (DEFAULT_WIDTH_DELTA, DEFAULT_HEIGHT_DELTA),
        )
    }

    /// `FakeDemuxerStream(num_configs, num_buffers, is_encrypted, start_size,
    /// size_delta)`.
    pub fn with_sizes(
        queue: &Rc<TaskQueue>,
        num_configs: i32,
        num_buffers: i32,
        is_encrypted: bool,
        start_coded_size: Size,
        coded_size_delta: (f32, f32),
    ) -> Self {
        assert!(num_configs > 0);
        assert!(num_buffers > 0);
        let mut stream = Self {
            queue: queue.clone(),
            num_configs,
            num_buffers_in_one_config: num_buffers,
            config_changes: num_configs > 1,
            is_encrypted,
            start_coded_size,
            coded_size_delta,
            num_configs_left: 0,
            num_buffers_left_in_current_config: 0,
            num_buffers_returned: 0,
            current_timestamp: TimeDelta::ZERO,
            duration: TimeDelta::ZERO,
            next_size: start_coded_size,
            video_decoder_config: VideoDecoderConfig::default(),
            read_cb: None,
            next_read_num: 0,
            read_to_hold: -1,
        };
        stream.initialize();
        stream.update_video_decoder_config();
        stream
    }

    fn initialize(&mut self) {
        assert_eq!(self.read_to_hold, -1);
        self.num_configs_left = self.num_configs;
        self.num_buffers_left_in_current_config = self.num_buffers_in_one_config;
        self.num_buffers_returned = 0;
        self.current_timestamp = TimeDelta::from_micros(1000 * START_TIMESTAMP_MS);
        self.duration = TimeDelta::from_micros(1000 * DURATION_MS);
        self.next_size = self.start_coded_size;
        self.next_read_num = 0;
    }

    pub fn num_buffers_returned(&self) -> i32 {
        self.num_buffers_returned
    }

    pub fn hold_next_read(&mut self) {
        self.read_to_hold = self.next_read_num;
    }

    pub fn hold_next_config_change_read(&mut self) {
        self.read_to_hold = self.next_read_num + self.num_buffers_in_one_config
            - self.next_read_num % (self.num_buffers_in_one_config + 1);
    }

    pub fn satisfy_read(&mut self) {
        assert_eq!(self.read_to_hold, self.next_read_num);
        assert!(self.read_cb.is_some());
        self.read_to_hold = -1;
        self.do_read(1);
    }

    pub fn satisfy_read_and_hold_next(&mut self) {
        assert_eq!(self.read_to_hold, self.next_read_num);
        assert!(self.read_cb.is_some());
        self.read_to_hold += 1;
        self.do_read(1);
    }

    pub fn reset(&mut self) {
        self.read_to_hold = -1;
        if let Some(cb) = self.read_cb.take() {
            cb(DemuxerStreamStatus::Aborted, Vec::new());
        }
    }

    pub fn error(&mut self) {
        self.read_to_hold = -1;
        if let Some(cb) = self.read_cb.take() {
            cb(DemuxerStreamStatus::Error, Vec::new());
        }
    }

    pub fn seek_to_start(&mut self) {
        self.reset();
        self.initialize();
    }

    pub fn seek_to_end_of_stream(&mut self) {
        self.num_configs_left = 0;
        self.num_buffers_left_in_current_config = 0;
    }

    fn update_video_decoder_config(&mut self) {
        let visible = Rect::new(self.next_size.width(), self.next_size.height());
        let encryption = if self.is_encrypted {
            EncryptionScheme::Cenc
        } else {
            EncryptionScheme::Unencrypted
        };
        self.video_decoder_config.initialize(
            VideoCodec::VP8,
            VideoCodecProfile::Unknown,
            AlphaMode::IsOpaque,
            VideoColorSpace::default(),
            VideoTransformation::default(),
            self.next_size,
            visible,
            self.next_size,
            &[],
            encryption,
        );
        let (dx, dy) = self.coded_size_delta;
        self.next_size = Size::new(
            (self.next_size.width() as f32 + dx) as i32,
            (self.next_size.height() as f32 + dy) as i32,
        );
    }

    fn do_read(&mut self, read_count: i32) {
        assert!(self.read_cb.is_some());
        assert!(read_count >= 1);
        self.next_read_num += 1;
        let Some(cb) = self.read_cb.take() else {
            return;
        };

        if self.num_buffers_left_in_current_config == 0 {
            if self.num_configs_left == 0 {
                let eos = Rc::new(DecoderBuffer::create_eos_buffer(None));
                cb(DemuxerStreamStatus::Ok, vec![eos]);
                return;
            }
            self.num_buffers_left_in_current_config = self.num_buffers_in_one_config;
            self.update_video_decoder_config();
            cb(DemuxerStreamStatus::ConfigChanged, Vec::new());
            return;
        }

        let mut output = Vec::new();
        for _ in 0..read_count {
            let mut buffer = create_fake_video_buffer(
                &self.video_decoder_config,
                self.current_timestamp,
                self.duration,
            );
            if self.is_encrypted {
                let config = DecryptConfig::create_cenc_config(&KEY_ID, &IV, &[]);
                if let Some(b) = Rc::get_mut(&mut buffer) {
                    b.set_decrypt_config(Some(Box::new(config)));
                }
            }
            if let Some(b) = Rc::get_mut(&mut buffer) {
                b.set_timestamp(self.current_timestamp);
                b.set_duration(self.duration);
            }
            self.current_timestamp += self.duration;
            self.num_buffers_left_in_current_config -= 1;
            if self.num_buffers_left_in_current_config == 0 {
                self.num_configs_left -= 1;
            }
            self.num_buffers_returned += 1;
            output.push(buffer);
        }
        cb(DemuxerStreamStatus::Ok, output);
    }
}

impl DemuxerStream for FakeDemuxerStream {
    type DecoderBuffer = Rc<DecoderBuffer>;
    type AudioDecoderConfig = AudioDecoderConfig;
    type VideoDecoderConfig = VideoDecoderConfig;

    fn read(&mut self, count: u32, read_cb: ReadCb<Rc<DecoderBuffer>>) {
        assert!(self.read_cb.is_none());
        self.read_cb = Some(post_demuxer_read(&self.queue, read_cb));
        if self.read_to_hold == self.next_read_num {
            return;
        }
        assert!(self.read_to_hold == -1 || self.read_to_hold > self.next_read_num);
        self.do_read(i32::try_from(count).unwrap_or(i32::MAX));
    }

    fn audio_decoder_config(&mut self) -> AudioDecoderConfig {
        unreachable!("the fake demuxer stream is video only")
    }

    fn video_decoder_config(&mut self) -> VideoDecoderConfig {
        self.video_decoder_config.clone()
    }

    fn stream_type(&self) -> DemuxerStreamType {
        DemuxerStreamType::Video
    }

    fn liveness(&self) -> StreamLiveness {
        StreamLiveness::Unknown
    }

    fn supports_config_changes(&mut self) -> bool {
        self.config_changes
    }
}

/// A callback that a test can hold, as `base::test::FakeCallback` does. It
/// holds the next result, and runs it when the test satisfies it.
struct HoldableInit {
    cb: Option<media_base_s8::video_decoder::InitCb>,
    hold_next: bool,
    held: Option<DecoderStatus>,
}

impl HoldableInit {
    /// `RunOrHold(status)`.
    fn run_or_hold(&mut self, status: DecoderStatus) {
        if self.hold_next {
            self.hold_next = false;
            self.held = Some(status);
            return;
        }
        if let Some(cb) = self.cb.take() {
            cb(status);
        }
    }

    /// `RunHeldCallback()`.
    fn run_held(&mut self) {
        if let Some(status) = self.held.take() {
            if let Some(cb) = self.cb.take() {
                cb(status);
            }
        }
    }
}

/// The reset callback of the fake decoder, with the same hold.
struct HoldableReset {
    cb: Option<Box<dyn FnOnce()>>,
    hold_next: bool,
    held: bool,
}

impl HoldableReset {
    /// `RunOrHold()`.
    fn run_or_hold(&mut self) {
        if self.hold_next {
            self.hold_next = false;
            self.held = true;
            return;
        }
        if let Some(cb) = self.cb.take() {
            cb();
        }
    }

    /// `RunHeldCallback()`.
    fn run_held(&mut self) {
        if self.held {
            self.held = false;
            if let Some(cb) = self.cb.take() {
                cb();
            }
        }
    }
}

/// A decode request that the fake decoder holds, with the buffer size of its
/// `OnFrameDecoded`.
struct PendingDecode {
    buffer_size: i32,
    cb: Box<dyn FnOnce(DecoderStatus)>,
}

/// The state of the fake decoder that the tests read: `FakeVideoDecoder` of
/// `media/filters/fake_video_decoder.cc`.
pub struct FakeVideoDecoder {
    queue: Rc<TaskQueue>,
    decoder_id: i32,
    decoding_delay: usize,
    max_parallel_decoding_requests: i32,
    bytes_decoded_cb: Rc<dyn Fn(i32)>,
    initialized: bool,
    error: bool,
    end_of_stream: bool,
    hold_decode: bool,
    held_decode_callbacks: VecDeque<PendingDecode>,
    current_config: VideoDecoderConfig,
    decoded_frames: VecDeque<Rc<VideoFrame>>,
    total_bytes_decoded: i64,
    total_decoded_frames: i64,
    fail_to_initialize: bool,
    eos_next_configs: Vec<VideoDecoderConfig>,
    enable_eliding_eos: bool,
    is_platform_decoder: bool,
    supports_encrypted_config: bool,
    output_cb: Option<video_decoder::OutputCb>,
    init: HoldableInit,
    reset: HoldableReset,
}

impl FakeVideoDecoder {
    /// Makes a fake decoder in a shared cell. The cell is what the tests hold.
    pub fn new(
        queue: &Rc<TaskQueue>,
        decoder_id: i32,
        decoding_delay: usize,
        max_parallel_decoding_requests: i32,
        bytes_decoded_cb: Rc<dyn Fn(i32)>,
    ) -> Rc<RefCell<FakeVideoDecoder>> {
        Rc::new_cyclic(|_| {
            RefCell::new(FakeVideoDecoder {
                queue: queue.clone(),
                decoder_id,
                decoding_delay,
                max_parallel_decoding_requests,
                bytes_decoded_cb,
                initialized: false,
                error: false,
                end_of_stream: false,
                hold_decode: false,
                held_decode_callbacks: VecDeque::new(),
                current_config: VideoDecoderConfig::default(),
                decoded_frames: VecDeque::new(),
                total_bytes_decoded: 0,
                total_decoded_frames: 0,
                fail_to_initialize: false,
                eos_next_configs: Vec::new(),
                enable_eliding_eos: false,
                is_platform_decoder: false,
                supports_encrypted_config: false,
                output_cb: None,
                init: HoldableInit {
                    cb: None,
                    hold_next: false,
                    held: None,
                },
                reset: HoldableReset {
                    cb: None,
                    hold_next: false,
                    held: false,
                },
            })
        })
    }

    pub fn get_decoder_id(&self) -> i32 {
        self.decoder_id
    }

    pub fn enable_encrypted_config_support(&mut self) {
        self.supports_encrypted_config = true;
    }

    pub fn enable_eliding_eos(&mut self) {
        self.enable_eliding_eos = true;
    }

    pub fn set_is_platform_decoder(&mut self, value: bool) {
        self.is_platform_decoder = value;
    }

    pub fn total_bytes_decoded(&self) -> i64 {
        self.total_bytes_decoded
    }

    pub fn total_decoded_frames(&self) -> i64 {
        self.total_decoded_frames
    }

    pub fn eos_next_configs(&self) -> Vec<VideoDecoderConfig> {
        self.eos_next_configs.clone()
    }

    pub fn hold_next_init(&mut self) {
        self.init.hold_next = true;
    }

    pub fn hold_decode(&mut self) {
        self.hold_decode = true;
    }

    pub fn hold_next_reset(&mut self) {
        self.reset.hold_next = true;
    }

    pub fn satisfy_init(&mut self) {
        self.init.run_held();
    }

    pub fn satisfy_decode(&mut self) {
        self.hold_decode = false;
        while !self.held_decode_callbacks.is_empty() {
            self.satisfy_single_decode();
        }
    }

    pub fn satisfy_single_decode(&mut self) {
        let Some(pending) = self.held_decode_callbacks.pop_front() else {
            return;
        };
        self.total_decoded_frames += 1;
        self.run_decode_callback(pending);
        if self.reset.cb.is_some() && self.held_decode_callbacks.is_empty() {
            self.do_reset();
        }
    }

    pub fn satisfy_reset(&mut self) {
        self.reset.run_held();
    }

    pub fn simulate_error(&mut self) {
        self.error = true;
        while let Some(pending) = self.held_decode_callbacks.pop_front() {
            (pending.cb)(DecoderStatus::from_code(DecoderStatusCodes::Failed));
        }
        self.decoded_frames.clear();
    }

    pub fn simulate_failure_to_init(&mut self) {
        self.fail_to_initialize = true;
    }

    /// `OnFrameDecoded`: counts the bytes, and runs the decode callback.
    fn on_frame_decoded(&mut self, pending: PendingDecode, status: DecoderStatus) {
        if status.is_ok() {
            self.total_bytes_decoded += i64::from(pending.buffer_size);
            (self.bytes_decoded_cb)(pending.buffer_size);
        }
        (pending.cb)(status);
    }

    /// `RunOrHoldDecode`.
    fn run_or_hold_decode(&mut self, pending: PendingDecode) {
        if self.hold_decode {
            self.held_decode_callbacks.push_back(pending);
        } else {
            self.run_decode_callback(pending);
        }
    }

    /// `RunDecodeCallback`.
    fn run_decode_callback(&mut self, pending: PendingDecode) {
        if self.reset.cb.is_some() {
            self.on_frame_decoded(
                pending,
                DecoderStatus::from_code(DecoderStatusCodes::Aborted),
            );
            return;
        }

        if self.decoded_frames.len() > self.decoding_delay + self.held_decode_callbacks.len() {
            if let (Some(frame), Some(output_cb)) =
                (self.decoded_frames.pop_front(), self.output_cb.clone())
            {
                output_cb(frame);
            }
        } else if self.end_of_stream {
            if self.held_decode_callbacks.is_empty() {
                while let Some(frame) = self.decoded_frames.pop_front() {
                    if let Some(output_cb) = self.output_cb.clone() {
                        output_cb(frame);
                    }
                }
                self.end_of_stream = false;
            } else if let Some(frame) = self.decoded_frames.pop_front() {
                if let Some(output_cb) = self.output_cb.clone() {
                    output_cb(frame);
                }
            }
        }
        self.on_frame_decoded(pending, DecoderStatus::from_code(DecoderStatusCodes::Ok));
    }

    fn do_reset(&mut self) {
        self.reset.run_or_hold();
    }
}

impl Decoder for FakeVideoDecoder {
    fn is_platform_decoder(&self) -> bool {
        self.is_platform_decoder
    }

    fn supports_decryption(&self) -> bool {
        self.supports_encrypted_config
    }
}

impl VideoDecoder for FakeVideoDecoder {
    fn initialize(
        &mut self,
        config: &VideoDecoderConfig,
        _low_delay: bool,
        cdm_context: Option<&dyn DecoderCdmContext>,
        init_cb: media_base_s8::video_decoder::InitCb,
        output_cb: video_decoder::OutputCb,
        _waiting_cb: WaitingCb,
    ) {
        self.current_config = config.clone();
        let queue = self.queue.clone();
        self.init.cb = Some(Box::new(move |status| {
            queue.post(move || init_cb(status));
        }));
        self.output_cb = Some(output_cb);
        self.decoded_frames.clear();

        if config.is_encrypted() && (!self.supports_encrypted_config || cdm_context.is_none()) {
            self.error = false;
            self.initialized = true;
            self.init.run_or_hold(DecoderStatus::from_code(
                DecoderStatusCodes::UnsupportedEncryptionMode,
            ));
            return;
        }

        if self.fail_to_initialize {
            self.error = true;
            self.init
                .run_or_hold(DecoderStatus::from_code(DecoderStatusCodes::Failed));
        } else {
            self.error = false;
            self.initialized = true;
            self.init
                .run_or_hold(DecoderStatus::from_code(DecoderStatusCodes::Ok));
        }
    }

    fn decode(
        &mut self,
        buffer: Arc<DecoderBuffer>,
        decode_cb: media_base_s8::video_decoder::DecodeCb,
    ) {
        let buffer_size = if buffer.end_of_stream() {
            0
        } else {
            i32::try_from(buffer.size()).unwrap_or(i32::MAX)
        };
        let queue = self.queue.clone();
        let pending = PendingDecode {
            buffer_size,
            cb: Box::new(move |status| {
                queue.post(move || decode_cb(status));
            }),
        };

        if self.error {
            self.on_frame_decoded(
                pending,
                DecoderStatus::from_code(DecoderStatusCodes::Failed),
            );
            return;
        }

        if buffer.end_of_stream() {
            if let Some(media_base_s5::decoder_buffer_side_data::ConfigVariant::Video(config)) =
                buffer.next_config()
            {
                self.eos_next_configs.push((*config).clone());
                if self.enable_eliding_eos {
                    self.current_config = (*config).clone();
                    self.on_frame_decoded(
                        pending,
                        DecoderStatus::from_code(
                            DecoderStatusCodes::ElidedEndOfStreamForConfigChange,
                        ),
                    );
                    return;
                }
            }
            self.end_of_stream = true;
        } else {
            let frame = VideoFrame::create_video_hole_frame(
                &chromium_base::token::UnguessableToken::deserialize(1, 1)
                    .expect("a non-zero token"),
                &self.current_config.coded_size(),
                buffer.timestamp(),
            );
            if let Some(frame) = frame {
                self.decoded_frames.push_back(frame);
            }
        }
        self.run_or_hold_decode(pending);
    }

    fn reset(&mut self, closure: Box<dyn FnOnce()>) {
        let queue = self.queue.clone();
        self.reset.cb = Some(Box::new(move || {
            queue.post(closure);
        }));
        self.decoded_frames.clear();
        if !self.held_decode_callbacks.is_empty() {
            return;
        }
        self.do_reset();
    }

    fn get_max_decode_requests(&self) -> i32 {
        self.max_parallel_decoding_requests
    }

    fn get_decoder_type(&self) -> VideoDecoderType {
        VideoDecoderType::Testing
    }
}

/// The state of a fixture that the callbacks write, shared with them.
pub struct Shared {
    /// The decoders of the latest creation, by index.
    decoders: Vec<Weak<RefCell<FakeVideoDecoder>>>,
    /// Every decoder ever created, to find the one the stream reports.
    all_decoders: Vec<Weak<RefCell<FakeVideoDecoder>>>,
    decoder_indices_to_fail_init: Vec<usize>,
    decoder_indices_to_hold_init: Vec<usize>,
    decoder_indices_to_hold_decode: Vec<usize>,
    platform_decoder_indices: Vec<usize>,
    /// `decoder_`: the decoder that the stream uses.
    decoder: Option<Weak<RefCell<FakeVideoDecoder>>>,
    has_no_key: bool,
    is_initialized: bool,
    num_decoded_frames: i32,
    pending_initialize: bool,
    pending_read: bool,
    pending_reset: bool,
    num_decoded_bytes_unreported: i64,
    frame_read: Option<Rc<VideoFrame>>,
    last_read_status_code: DecoderStatusCodes,
    waiting: Vec<media_base_s2::waiting::WaitingReason>,
}

impl Shared {
    fn decoder(&self) -> Option<Rc<RefCell<FakeVideoDecoder>>> {
        self.decoder.as_ref().and_then(Weak::upgrade)
    }
}

/// The parameters of one instantiation of `VideoDecoderStreamTest`.
#[derive(Clone, Copy, Debug)]
pub struct Params {
    pub is_encrypted: bool,
    pub has_decryptor: bool,
    pub has_prepare: bool,
    pub decoding_delay: usize,
    pub parallel_decoding: i32,
}

impl Params {
    const fn new(
        is_encrypted: bool,
        has_decryptor: bool,
        has_prepare: bool,
        decoding_delay: usize,
        parallel_decoding: i32,
    ) -> Self {
        Self {
            is_encrypted,
            has_decryptor,
            has_prepare,
            decoding_delay,
            parallel_decoding,
        }
    }
}

/// The parameter sets of the instantiations, with their names.
pub const CLEAR: [Params; 5] = [
    Params::new(false, false, false, 0, 1),
    Params::new(false, false, false, 3, 1),
    Params::new(false, false, false, 7, 1),
    Params::new(false, false, true, 0, 1),
    Params::new(false, false, true, 3, 1),
];
pub const ENCRYPTED_WITH_DECRYPTOR: [Params; 2] = [
    Params::new(true, true, false, 7, 1),
    Params::new(true, true, true, 7, 1),
];
pub const ENCRYPTED_WITHOUT_DECRYPTOR: [Params; 2] = [
    Params::new(true, false, false, 7, 1),
    Params::new(true, false, true, 7, 1),
];
pub const CLEAR_PARALLEL: [Params; 4] = [
    Params::new(false, false, false, 0, 3),
    Params::new(false, false, false, 2, 3),
    Params::new(false, false, true, 0, 3),
    Params::new(false, false, true, 2, 3),
];

/// The pending states of `VideoDecoderStreamTest::PendingState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PendingState {
    DemuxerReadNormal,
    DemuxerReadConfigChange,
    DecryptorNoKey,
    DecoderReinit,
    DecoderDecode,
    DecoderReset,
}

/// A decryptor that only decrypts, as the C++ fixture's `MockDecryptor` does with
/// `Decrypt` set to the fixture's `Decrypt()`.
struct FakeDecryptor {
    shared: Rc<RefCell<Shared>>,
}

impl Decryptor for FakeDecryptor {
    fn decrypt(
        &mut self,
        stream_type: StreamType,
        encrypted: Rc<DecoderBuffer>,
        decrypt_cb: DecryptCb,
    ) {
        assert_eq!(stream_type, StreamType::Video);
        if self.shared.borrow().has_no_key {
            decrypt_cb(media_base_s10::decryptor::DecryptorStatus::NoKey, None);
        } else {
            // The clear copy of the buffer is the buffer itself.
            decrypt_cb(
                media_base_s10::decryptor::DecryptorStatus::Success,
                Some(encrypted),
            );
        }
    }

    fn cancel_decrypt(&mut self, _stream_type: StreamType) {}

    fn initialize_audio_decoder(&mut self, _config: &AudioDecoderConfig, init_cb: DecoderInitCb) {
        init_cb(false);
    }

    fn initialize_video_decoder(&mut self, _config: &VideoDecoderConfig, init_cb: DecoderInitCb) {
        // The fake decryptor cannot decode, so the decoder falls back to the
        // decryptor-less path.
        init_cb(false);
    }

    fn decrypt_and_decode_audio(
        &mut self,
        _encrypted: Rc<DecoderBuffer>,
        _audio_decode_cb: AudioDecodeCb,
    ) {
        unreachable!("the fake decryptor does not decode");
    }

    fn decrypt_and_decode_video(
        &mut self,
        _encrypted: Rc<DecoderBuffer>,
        _video_decode_cb: VideoDecodeCb,
    ) {
        unreachable!("the fake decryptor does not decode");
    }

    fn reset_decoder(&mut self, _stream_type: StreamType) {}

    fn deinitialize_decoder(&mut self, _stream_type: StreamType) {}
}

/// The CDM of the fixture: it has a decryptor and no event callbacks.
struct FakeCdm;

impl CdmContext for FakeCdm {
    fn register_event_cb(
        &mut self,
        _event_cb: EventCb,
    ) -> Option<Box<dyn media_base_s10::callback_registry::CallbackRegistration>> {
        None
    }
}

/// The fixture of `VideoDecoderStreamTest`.
pub struct VideoFixture {
    pub params: Params,
    queue: Rc<TaskQueue>,
    media_log: MediaLog,
    shared: Rc<RefCell<Shared>>,
    stream: Option<VideoDecoderStream>,
    demuxer: Option<Rc<RefCell<FakeDemuxerStream>>>,
    cdm: Option<CdmHandle>,
    /// The feature list that the stream reads (`kVideoDecodeBatching`).
    features: FeatureList,
}

impl VideoFixture {
    /// The C++ constructor, with `kResolutionBasedDecoderPriority` enabled.
    pub fn new(params: Params) -> Self {
        Self::build(params, false)
    }

    /// As `new`, with `kVideoDecodeBatching` enabled as well.
    pub fn with_batching(params: Params) -> Self {
        Self::build(params, true)
    }

    fn build(params: Params, batching: bool) -> Self {
        let queue = Rc::new(TaskQueue::default());
        let media_log = MediaLog::new();
        let shared = Rc::new(RefCell::new(Shared {
            decoders: Vec::new(),
            all_decoders: Vec::new(),
            decoder_indices_to_fail_init: Vec::new(),
            decoder_indices_to_hold_init: Vec::new(),
            decoder_indices_to_hold_decode: Vec::new(),
            platform_decoder_indices: Vec::new(),
            decoder: None,
            has_no_key: false,
            is_initialized: false,
            num_decoded_frames: 0,
            pending_initialize: false,
            pending_read: false,
            pending_reset: false,
            num_decoded_bytes_unreported: 0,
            frame_read: None,
            last_read_status_code: DecoderStatusCodes::Ok,
            waiting: Vec::new(),
        }));
        let mut features = FeatureList::default();
        features.set_enabled(
            &media_base_s2::media_switches::RESOLUTION_BASED_DECODER_PRIORITY,
            true,
        );
        features.set_enabled(
            &media_base_s2::media_switches::VIDEO_DECODE_BATCHING,
            batching,
        );

        let cdm = if params.is_encrypted {
            let decryptor: Option<SharedDecryptor> = if params.has_decryptor {
                Some(Rc::new(RefCell::new(FakeDecryptor {
                    shared: shared.clone(),
                })))
            } else {
                None
            };
            let context: SharedCdmContext = Rc::new(RefCell::new(FakeCdm));
            Some(CdmHandle { context, decryptor })
        } else {
            None
        };

        let mut fixture = Self {
            params,
            queue,
            media_log,
            shared,
            stream: None,
            demuxer: None,
            cdm,
            features,
        };
        fixture.make_stream();
        fixture
    }

    fn make_stream(&mut self) {
        let shared = self.shared.clone();
        let queue = self.queue.clone();
        let params = self.params;
        let create_decoders: media_filters_s1::decoder_selector::CreateDecodersCb<
            dyn VideoDecoder,
        > = Rc::new(move || create_video_decoders(&shared, &queue, params));
        let stream = VideoDecoderStream::new(
            VideoDecoderStreamTraits::new(&self.media_log),
            self.queue.clone(),
            create_decoders,
            Some(&self.media_log),
            &self.features,
        );
        let shared = self.shared.clone();
        stream.set_decoder_change_observer(Rc::new(move |decoder| {
            on_decoder_changed(&shared, decoder);
        }));
        if self.params.has_prepare {
            let queue = self.queue.clone();
            stream.set_prepare_cb(Rc::new(move |frame, output_ready_cb| {
                // Simulates some delay in the return of the output.
                queue.post(move || output_ready_cb(frame));
            }));
        }
        self.stream = Some(stream);
    }

    pub fn stream(&self) -> &VideoDecoderStream {
        self.stream.as_ref().expect("the stream exists")
    }

    pub fn demuxer(&self) -> Rc<RefCell<FakeDemuxerStream>> {
        self.demuxer.clone().expect("the demuxer exists")
    }

    pub fn create_demuxer_stream(&mut self, start_size: Size, size_delta: (f32, f32)) {
        assert!(self.demuxer.is_none());
        self.demuxer = Some(Rc::new(RefCell::new(FakeDemuxerStream::with_sizes(
            &self.queue,
            NUM_CONFIGS,
            NUM_BUFFERS_IN_ONE_CONFIG,
            self.params.is_encrypted,
            start_size,
            size_delta,
        ))));
    }

    pub fn decoder(&self) -> Option<Rc<RefCell<FakeVideoDecoder>>> {
        self.shared.borrow().decoder()
    }

    pub fn num_decoded_frames(&self) -> i32 {
        self.shared.borrow().num_decoded_frames
    }

    pub fn is_initialized(&self) -> bool {
        self.shared.borrow().is_initialized
    }

    pub fn pending_read(&self) -> bool {
        self.shared.borrow().pending_read
    }

    pub fn last_read_status_code(&self) -> DecoderStatusCodes {
        self.shared.borrow().last_read_status_code
    }

    pub fn frame_read(&self) -> Option<Rc<VideoFrame>> {
        self.shared.borrow().frame_read.clone()
    }

    pub fn set_pending_reset(&self, value: bool) {
        self.shared.borrow_mut().pending_reset = value;
    }

    pub fn set_pending_read(&self, value: bool) {
        self.shared.borrow_mut().pending_read = value;
    }

    pub fn set_frame_read(&self, frame: Option<Rc<VideoFrame>>) {
        self.shared.borrow_mut().frame_read = frame;
    }

    pub fn decoder_by_index(&self, index: usize) -> Option<Rc<RefCell<FakeVideoDecoder>>> {
        self.shared
            .borrow()
            .decoders
            .get(index)
            .and_then(Weak::upgrade)
    }

    pub fn fail_decoder_init_on_selection(&self, indices: Vec<usize>) {
        self.shared.borrow_mut().decoder_indices_to_fail_init = indices.clone();
        for i in indices {
            let current = self.decoder();
            if let Some(d) = self.decoder_by_index(i) {
                if current.is_none_or(|c| !Rc::ptr_eq(&c, &d)) {
                    d.borrow_mut().simulate_failure_to_init();
                }
            }
        }
    }

    pub fn hold_decoder_init_on_selection(&self, indices: Vec<usize>) {
        self.shared.borrow_mut().decoder_indices_to_hold_init = indices.clone();
        for i in indices {
            let current = self.decoder();
            if let Some(d) = self.decoder_by_index(i) {
                if current.is_none_or(|c| !Rc::ptr_eq(&c, &d)) {
                    d.borrow_mut().hold_next_init();
                }
            }
        }
    }

    pub fn hold_decode_after_selection(&self, indices: Vec<usize>) {
        self.shared.borrow_mut().decoder_indices_to_hold_decode = indices.clone();
        for i in indices {
            let current = self.decoder();
            if let Some(d) = self.decoder_by_index(i) {
                if current.is_none_or(|c| !Rc::ptr_eq(&c, &d)) {
                    d.borrow_mut().hold_decode();
                }
            }
        }
    }

    pub fn enable_platform_decoders(&self, indices: Vec<usize>) {
        self.shared.borrow_mut().platform_decoder_indices = indices.clone();
        for i in indices {
            let current = self.decoder();
            if let Some(d) = self.decoder_by_index(i) {
                if current.is_none_or(|c| !Rc::ptr_eq(&c, &d)) {
                    d.borrow_mut().set_is_platform_decoder(true);
                }
            }
        }
    }

    pub fn clear_decoder_init_expectations(&self) {
        let mut s = self.shared.borrow_mut();
        s.decoder_indices_to_fail_init.clear();
        s.decoder_indices_to_hold_init.clear();
        s.decoder_indices_to_hold_decode.clear();
        s.platform_decoder_indices.clear();
    }

    /// `Initialize()`.
    pub fn initialize(&mut self) {
        if self.demuxer.is_none() {
            self.demuxer = Some(Rc::new(RefCell::new(FakeDemuxerStream::new(
                &self.queue,
                NUM_CONFIGS,
                NUM_BUFFERS_IN_ONE_CONFIG,
                self.params.is_encrypted,
            ))));
        }
        self.shared.borrow_mut().pending_initialize = true;

        let shared = self.shared.clone();
        let init_cb: InitCb = Box::new(move |success| on_initialized(&shared, success));
        let statistics_shared = self.shared.clone();
        let statistics_cb: StatisticsCb = Rc::new(move |_statistics: &PipelineStatistics| {
            let _ = &statistics_shared;
        });
        let waiting_shared = self.shared.clone();
        let waiting_cb: WaitingCb = Rc::new(move |reason| {
            waiting_shared.borrow_mut().waiting.push(reason);
        });
        let demuxer = self.demuxer();
        let shared_stream: SharedDemuxerStream = demuxer;
        let cdm = self.cdm.clone();
        self.stream()
            .initialize(shared_stream, init_cb, cdm, statistics_cb, waiting_cb);

        self.run_until_idle();
    }

    pub fn run_until_idle(&self) {
        self.queue.run_until_idle();
    }

    /// `FrameReady`: the callback of `Read()`.
    fn frame_ready_cb(&self) -> media_base_s3_read_cb::ReadCbFrame {
        let shared = self.shared.clone();
        Box::new(move |result: ReadResult<Rc<VideoFrame>>| {
            let mut s = shared.borrow_mut();
            assert!(s.pending_read);
            s.last_read_status_code = DecoderStatusCodes::Ok;
            let frame = match result {
                Ok(frame) => Some(frame),
                Err(status) => {
                    s.last_read_status_code = status.code().unwrap_or(DecoderStatusCodes::Failed);
                    None
                }
            };
            if let Some(frame) = &frame {
                if !frame.metadata().end_of_stream {
                    s.num_decoded_frames += 1;
                }
            }
            s.frame_read = frame;
            s.pending_read = false;
        })
    }

    /// `ReadOneFrame()`.
    pub fn read_one_frame(&self) {
        {
            let mut s = self.shared.borrow_mut();
            s.frame_read = None;
            s.pending_read = true;
        }
        self.stream().read(self.frame_ready_cb());
        self.run_until_idle();
    }

    /// `ReadUntilPending()`.
    pub fn read_until_pending(&self) {
        loop {
            self.read_one_frame();
            if self.pending_read() {
                break;
            }
        }
    }

    /// `ReadAllFrames(expected_decoded_frames)`.
    pub fn read_all_frames_expecting(&self, expected_decoded_frames: i32) {
        // Reading all frames reinitializes the demuxer.
        loop {
            self.read_one_frame();
            let more = match self.frame_read() {
                Some(frame) => !frame.metadata().end_of_stream,
                None => false,
            };
            if !more {
                break;
            }
        }
        assert_eq!(expected_decoded_frames, self.num_decoded_frames());
    }

    /// `ReadAllFrames()`: no frames should have been dropped.
    pub fn read_all_frames(&self) {
        self.read_all_frames_expecting(NUM_CONFIGS * NUM_BUFFERS_IN_ONE_CONFIG);
    }

    /// `EnterPendingState(state)`.
    pub fn enter_pending_state(&self, state: PendingState) {
        match state {
            PendingState::DemuxerReadNormal => {
                self.demuxer().borrow_mut().hold_next_read();
                self.read_until_pending();
            }
            PendingState::DemuxerReadConfigChange => {
                self.demuxer().borrow_mut().hold_next_config_change_read();
                self.read_until_pending();
            }
            PendingState::DecryptorNoKey => {
                if self.params.is_encrypted && self.params.has_decryptor {
                    self.shared.borrow_mut().has_no_key = true;
                }
                self.read_one_frame();
            }
            PendingState::DecoderReinit => {
                self.decoder()
                    .expect("a decoder")
                    .borrow_mut()
                    .hold_next_init();
                self.read_until_pending();
            }
            PendingState::DecoderDecode => {
                self.decoder()
                    .expect("a decoder")
                    .borrow_mut()
                    .hold_decode();
                self.read_until_pending();
            }
            PendingState::DecoderReset => {
                self.decoder()
                    .expect("a decoder")
                    .borrow_mut()
                    .hold_next_reset();
                self.set_pending_reset(true);
                let shared = self.shared.clone();
                self.stream().reset(Box::new(move || on_reset(&shared)));
                self.run_until_idle();
            }
        }
    }

    /// `SatisfyPendingCallback(state)`.
    pub fn satisfy_pending_callback(&self, state: PendingState) {
        match state {
            PendingState::DemuxerReadConfigChange | PendingState::DemuxerReadNormal => {
                self.demuxer().borrow_mut().satisfy_read();
            }
            // This is only interesting to test during destruction.
            PendingState::DecryptorNoKey => unreachable!("NOTREACHED"),
            PendingState::DecoderReinit => {
                self.decoder()
                    .expect("a decoder")
                    .borrow_mut()
                    .satisfy_init();
            }
            PendingState::DecoderDecode => {
                self.decoder()
                    .expect("a decoder")
                    .borrow_mut()
                    .satisfy_decode();
            }
            PendingState::DecoderReset => {
                self.decoder()
                    .expect("a decoder")
                    .borrow_mut()
                    .satisfy_reset();
            }
        }
        self.run_until_idle();
    }

    pub fn read(&self) {
        self.enter_pending_state(PendingState::DecoderDecode);
        self.satisfy_pending_callback(PendingState::DecoderDecode);
    }

    pub fn reset(&self) {
        self.enter_pending_state(PendingState::DecoderReset);
        self.satisfy_pending_callback(PendingState::DecoderReset);
    }

    pub fn read_until_decoder_reinitialized(&self) {
        self.enter_pending_state(PendingState::DecoderReinit);
        self.satisfy_pending_callback(PendingState::DecoderReinit);
    }

    /// `Destroy`: the stream and the demuxer are released, and the queue runs.
    pub fn destroy_stream(&mut self) {
        self.shared.borrow_mut().decoders.clear();
        self.stream = None;
        self.run_until_idle();
    }
}

/// `media_base_s3::demuxer_stream` callbacks, named here for the fixture.
mod media_base_s3_read_cb {
    use super::ReadResult;
    use media_base_s7::video_frame::VideoFrame;
    use std::rc::Rc;

    /// `VideoDecoderStream::ReadCB` of the fixture.
    pub type ReadCbFrame = Box<dyn FnOnce(ReadResult<Rc<VideoFrame>>)>;
}

fn on_reset(shared: &Rc<RefCell<Shared>>) {
    let mut s = shared.borrow_mut();
    assert!(!s.pending_read);
    assert!(s.pending_reset);
    s.pending_reset = false;
}

fn on_initialized(shared: &Rc<RefCell<Shared>>, success: bool) {
    let mut s = shared.borrow_mut();
    assert!(!s.pending_read);
    assert!(!s.pending_reset);
    assert!(s.pending_initialize);
    s.pending_initialize = false;
    s.is_initialized = success;
    if !success {
        s.decoders.clear();
    }
}

/// `OnDecoderChanged(decoder)`: the decoder that the stream now uses.
fn on_decoder_changed(
    shared: &Rc<RefCell<Shared>>,
    decoder: Option<Rc<RefCell<dyn VideoDecoder>>>,
) {
    let mut s = shared.borrow_mut();
    let Some(decoder) = decoder else {
        s.decoder = None;
        return;
    };
    let address = Rc::as_ptr(&decoder) as *const ();
    let found = s
        .all_decoders
        .iter()
        .filter_map(Weak::upgrade)
        .find(|d| Rc::as_ptr(d) as *const () == address);
    assert!(found.is_some(), "the decoder is one of the fakes");
    s.decoder = found.map(|d| Rc::downgrade(&d));
}

/// `CreateVideoDecodersForTest()`: three fake decoders, with the configured
/// behaviour. The C++ list is built without `DecryptingVideoDecoder`.
fn create_video_decoders(
    shared: &Rc<RefCell<Shared>>,
    queue: &Rc<TaskQueue>,
    params: Params,
) -> Vec<Rc<RefCell<dyn VideoDecoder>>> {
    let bytes = {
        let shared = shared.clone();
        Rc::new(move |count: i32| {
            shared.borrow_mut().num_decoded_bytes_unreported += i64::from(count);
        }) as Rc<dyn Fn(i32)>
    };

    shared.borrow_mut().decoders.clear();
    let mut out: Vec<Rc<RefCell<dyn VideoDecoder>>> = Vec::new();
    for i in 0..3 {
        let decoder = FakeVideoDecoder::new(
            queue,
            decoder_id(i),
            params.decoding_delay,
            params.parallel_decoding,
            bytes.clone(),
        );
        {
            let mut d = decoder.borrow_mut();
            if params.is_encrypted && !params.has_decryptor {
                d.enable_encrypted_config_support();
            }
        }
        shared.borrow_mut().decoders.push(Rc::downgrade(&decoder));
        shared
            .borrow_mut()
            .all_decoders
            .push(Rc::downgrade(&decoder));
        out.push(decoder);
    }
    let (fail, hold_init, hold_decode, platform) = {
        let s = shared.borrow();
        (
            s.decoder_indices_to_fail_init.clone(),
            s.decoder_indices_to_hold_init.clone(),
            s.decoder_indices_to_hold_decode.clone(),
            s.platform_decoder_indices.clone(),
        )
    };
    let decoders = shared.borrow().decoders.clone();
    for i in fail {
        if let Some(d) = decoders.get(i).and_then(Weak::upgrade) {
            d.borrow_mut().simulate_failure_to_init();
        }
    }
    for i in hold_init {
        if let Some(d) = decoders.get(i).and_then(Weak::upgrade) {
            d.borrow_mut().hold_next_init();
        }
    }
    for i in hold_decode {
        if let Some(d) = decoders.get(i).and_then(Weak::upgrade) {
            d.borrow_mut().hold_decode();
        }
    }
    for i in platform {
        if let Some(d) = decoders.get(i).and_then(Weak::upgrade) {
            d.borrow_mut().set_is_platform_decoder(true);
        }
    }
    out
}

/// Runs `body` for each parameter set. A failure names the parameter set, which
/// the C++ `TEST_P` reports through its test name.
fn for_each_params(sets: &[Params], body: impl Fn(Params)) {
    for &params in sets {
        body(params);
    }
}

/// Every parameter set of the C++ instantiations: Clear, EncryptedWithDecryptor,
/// EncryptedWithoutDecryptor and Clear_Parallel.
fn all_params() -> Vec<Params> {
    CLEAR
        .iter()
        .chain(ENCRYPTED_WITH_DECRYPTOR.iter())
        .chain(ENCRYPTED_WITHOUT_DECRYPTOR.iter())
        .chain(CLEAR_PARALLEL.iter())
        .copied()
        .collect()
}

/// `kNumBuffersInOneConfig` and `kNumConfigs` of the fake demuxer.
const NUM_BUFFERS: i32 = NUM_BUFFERS_IN_ONE_CONFIG;
const NUM_CONFIGS_I32: i32 = NUM_CONFIGS;

impl VideoFixture {
    fn current(&self) -> Rc<RefCell<FakeVideoDecoder>> {
        self.decoder().expect("a current decoder")
    }

    /// `decoder_->GetDecoderId()`, or `None` when the stream has no decoder.
    pub fn decoder_id(&self) -> Option<i32> {
        self.decoder().map(|d| d.borrow().get_decoder_id())
    }

    pub fn decoder_at(&self, index: usize) -> Rc<RefCell<FakeVideoDecoder>> {
        self.decoder_by_index(index).expect("a decoder of the list")
    }

    pub fn hold_decode(&self) {
        self.current().borrow_mut().hold_decode();
    }

    pub fn satisfy_decode(&self) {
        self.current().borrow_mut().satisfy_decode();
    }

    pub fn satisfy_single_decode(&self) {
        self.current().borrow_mut().satisfy_single_decode();
    }

    pub fn simulate_error(&self) {
        self.current().borrow_mut().simulate_error();
    }

    pub fn simulate_failure_to_init(&self) {
        self.current().borrow_mut().simulate_failure_to_init();
    }

    pub fn total_bytes_decoded(&self) -> i64 {
        self.current().borrow().total_bytes_decoded()
    }

    pub fn total_decoded_frames(&self) -> i64 {
        self.current().borrow().total_decoded_frames()
    }

    pub fn set_is_platform_decoder(&self, value: bool) {
        self.current().borrow_mut().set_is_platform_decoder(value);
    }

    pub fn hold_next_read(&self) {
        self.demuxer().borrow_mut().hold_next_read();
    }

    pub fn satisfy_read(&self) {
        self.demuxer().borrow_mut().satisfy_read();
    }

    pub fn satisfy_read_and_hold_next(&self) {
        self.demuxer().borrow_mut().satisfy_read_and_hold_next();
    }

    pub fn demuxer_error(&self) {
        self.demuxer().borrow_mut().error();
    }

    pub fn seek_to_start(&self) {
        self.demuxer().borrow_mut().seek_to_start();
    }

    pub fn seek_to_end_of_stream(&self) {
        self.demuxer().borrow_mut().seek_to_end_of_stream();
    }

    pub fn num_buffers_returned(&self) -> i32 {
        self.demuxer().borrow().num_buffers_returned()
    }

    pub fn pending_buffers(&self) -> i32 {
        self.stream().get_pending_buffers_size_for_testing()
    }

    pub fn fallback_buffers(&self) -> i32 {
        self.stream().get_fallback_buffers_size_for_testing()
    }

    pub fn reset_num_decoded_frames(&self) {
        self.shared.borrow_mut().num_decoded_frames = 0;
    }

    /// The `OnReset` callback of the test.
    pub fn reset_callback(&self) -> Box<dyn FnOnce()> {
        let shared = self.shared.clone();
        Box::new(move || on_reset(&shared))
    }

    /// `Read(FrameReady)` without running the queue.
    pub fn read_without_running(&self) {
        {
            let mut s = self.shared.borrow_mut();
            s.frame_read = None;
            s.pending_read = true;
        }
        self.stream().read(self.frame_ready_cb());
    }

    /// `ReadAllFrames(expected)` with the expected count of the C++ test.
    pub fn read_all_frames_for(&self, expected: i32) {
        self.read_all_frames_expecting(expected);
    }
}

#[test]
fn can_read_without_stalling_at_any_time() {
    for_each_params(&all_params(), |params| {
        let fixture = VideoFixture::new(params);
        assert!(!fixture.stream().can_read_without_stalling(), "{params:?}");
    });
}

#[test]
fn initialization() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        assert!(fixture.is_initialized(), "{params:?}");
    });
}

#[test]
fn all_decoder_initialization_fails() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.fail_decoder_init_on_selection(vec![0, 1, 2]);
        fixture.initialize();
        assert!(!fixture.is_initialized(), "{params:?}");
    });
}

#[test]
fn partial_decoder_initialization_fails() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.fail_decoder_init_on_selection(vec![0, 1]);
        fixture.initialize();
        assert!(fixture.is_initialized(), "{params:?}");
    });
}

#[test]
fn read_one_frame() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.read();
    });
}

#[test]
fn read_all_frames() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.read_all_frames();
    });
}

#[test]
fn read_after_reset() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.reset();
        fixture.read();
        fixture.reset();
        fixture.read();
    });
}

/// The shared part of the config change tests: the stream starts on a
/// platform decoder (decoder 1) and reads until the end of stream.
fn config_change_fixture(params: Params, start_size: Size, size_delta: (f32, f32)) -> VideoFixture {
    let mut fixture = VideoFixture::new(params);
    fixture.enable_platform_decoders(vec![1]);
    fixture.create_demuxer_stream(start_size, size_delta);
    fixture
}

#[test]
fn config_change_increasing_size() {
    for_each_params(&all_params(), |params| {
        // Batch decoding with more than one parallel request is not tested here.
        let size_delta = (
            (large_coded_size().width() - normal_coded_size().width()) / (NUM_CONFIGS_I32 - 1),
            (large_coded_size().height() - normal_coded_size().height()) / (NUM_CONFIGS_I32 - 1),
        );
        let mut fixture = config_change_fixture(
            params,
            normal_coded_size(),
            (size_delta.0 as f32, size_delta.1 as f32),
        );
        let base_config = fixture.demuxer().borrow_mut().video_decoder_config();
        fixture.initialize();
        assert!(fixture.decoder().is_some(), "{params:?}");

        fixture.read_all_frames();

        let mut expected = base_config.clone();
        let expected_size = Size::new(
            normal_coded_size().width() + size_delta.0 * (NUM_CONFIGS_I32 - 1),
            normal_coded_size().height() + size_delta.1 * (NUM_CONFIGS_I32 - 1),
        );
        expected.set_coded_size(expected_size);
        expected.set_visible_rect(Rect::from_size(expected_size));
        expected.set_natural_size(expected_size);
        let configs = fixture.current().borrow().eos_next_configs();
        let last = configs.last().expect("an end of stream config").clone();
        if !last.is_encrypted() && expected.is_encrypted() {
            expected.set_is_encrypted(false);
        }
        assert!(last.matches(&expected), "{params:?}");
    });
}

#[test]
fn config_change_decreasing_size() {
    for_each_params(&all_params(), |params| {
        let size_delta = (
            (large_coded_size().width() - normal_coded_size().width()) / (NUM_CONFIGS_I32 - 1),
            (large_coded_size().height() - normal_coded_size().height()) / (NUM_CONFIGS_I32 - 1),
        );
        let mut fixture = config_change_fixture(
            params,
            large_coded_size(),
            (-(size_delta.0 as f32), -(size_delta.1 as f32)),
        );
        fixture.initialize();
        assert!(fixture.decoder().is_some(), "{params:?}");
        fixture.read_all_frames();
    });
}

#[test]
fn config_change_elided_eos() {
    for_each_params(&all_params(), |params| {
        let size_delta = (
            (large_coded_size().width() - normal_coded_size().width()) / (NUM_CONFIGS_I32 - 1),
            (large_coded_size().height() - normal_coded_size().height()) / (NUM_CONFIGS_I32 - 1),
        );
        let mut fixture = config_change_fixture(
            params,
            normal_coded_size(),
            (size_delta.0 as f32, size_delta.1 as f32),
        );
        fixture.initialize();

        let initial_decoder = fixture.decoder_id();
        fixture.current().borrow_mut().enable_eliding_eos();
        assert!(fixture.decoder().is_some(), "{params:?}");

        fixture.read_all_frames();

        // Whatever the config changes, the stream stays on the same decoder.
        assert_eq!(initial_decoder, fixture.decoder_id(), "{params:?}");
        assert!(
            !fixture.current().borrow().eos_next_configs().is_empty(),
            "{params:?}"
        );
    });
}

#[test]
fn read_blocked_demuxer() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.hold_next_read();
        fixture.read_one_frame();
        assert!(fixture.pending_read(), "{params:?}");

        let mut demuxed_buffers = 0;
        // Pass frames from the demuxer until the first read request is satisfied.
        while fixture.pending_read() {
            demuxed_buffers += 1;
            fixture.satisfy_read_and_hold_next();
            fixture.run_until_idle();
        }

        assert_eq!(
            (params.decoding_delay as i32 + 1).min(NUM_BUFFERS + 1),
            demuxed_buffers,
            "{params:?}"
        );

        // The stream waits on the demuxer and has no pending read of its own.
        fixture.read_until_pending();

        fixture.satisfy_read();
        fixture.run_until_idle();
        assert!(!fixture.pending_read(), "{params:?}");
    });
}

#[test]
fn read_blocked_demuxer_and_decoder() {
    for_each_params(&all_params(), |params| {
        // Applies only when the decoder allows multiple parallel requests.
        if params.parallel_decoding == 1 {
            return;
        }

        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.hold_next_read();
        fixture.hold_decode();
        fixture.read_one_frame();
        assert!(fixture.pending_read(), "{params:?}");

        let mut demuxed_buffers = 0;
        // Keep one decode request pending while the demuxer delivers buffers.
        while fixture.pending_read() {
            demuxed_buffers += 1;
            fixture.satisfy_read_and_hold_next();
            fixture.run_until_idle();

            if demuxed_buffers > 1 {
                fixture.satisfy_single_decode();
                fixture.run_until_idle();
            }
        }

        fixture.read_until_pending();
        assert!(fixture.pending_read(), "{params:?}");

        // One decode request unblocks the read, even while the demuxer is blocked.
        fixture.satisfy_single_decode();
        fixture.run_until_idle();
        assert!(!fixture.pending_read(), "{params:?}");

        // The stream stays blocked on the demuxer after the decoder is unblocked.
        fixture.satisfy_decode();
        fixture.read_until_pending();
        assert!(fixture.pending_read(), "{params:?}");

        // Every demuxed frame is returned, minus the decoder delay.
        assert_eq!(
            demuxed_buffers - params.decoding_delay as i32,
            fixture.num_decoded_frames(),
            "{params:?}"
        );

        fixture.satisfy_read();
        fixture.run_until_idle();
        assert!(!fixture.pending_read(), "{params:?}");
    });
}

#[test]
fn batch_decoding_with_platform_decoder() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::with_batching(params);
        let parallel_decodings = params.parallel_decoding;

        fixture.initialize();
        fixture.set_is_platform_decoder(true);

        // Block the decoder to check the number of buffers from one Read().
        fixture.hold_decode();
        fixture.read_one_frame();
        fixture.run_until_idle();
        assert_eq!(
            parallel_decodings,
            fixture.num_buffers_returned(),
            "{params:?}"
        );

        fixture.hold_next_read();
        fixture.satisfy_decode();
        fixture.run_until_idle();
        assert_eq!(
            parallel_decodings as i64,
            fixture.total_decoded_frames(),
            "{params:?}"
        );
    });
}

#[test]
fn no_batch_decoding_with_non_platform_decoder() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::with_batching(params);
        fixture.initialize();
        // A non-platform decoder keeps a single demuxer read to one buffer.
        fixture.set_is_platform_decoder(false);

        fixture.hold_next_read();
        fixture.hold_decode();
        fixture.read_one_frame();
        fixture.satisfy_read_and_hold_next();
        fixture.run_until_idle();

        assert_eq!(1, fixture.num_buffers_returned(), "{params:?}");

        fixture.satisfy_decode();
        fixture.run_until_idle();

        assert_eq!(1, fixture.total_decoded_frames(), "{params:?}");
    });
}

#[test]
fn read_during_end_of_stream_decode() {
    for_each_params(&all_params(), |params| {
        // Applies only with parallel decoding that is not satisfied in one batch.
        if params.parallel_decoding == 1 || params.decoding_delay != 0 {
            return;
        }

        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.hold_decode();

        // Read every frame up to end of stream. The end of stream buffer goes to
        // the decoder at once, but its decode is not satisfied yet.
        for _configuration in 0..NUM_CONFIGS_I32 {
            for _frame in 0..NUM_BUFFERS {
                fixture.read_one_frame();
                while fixture.pending_read() {
                    fixture.satisfy_single_decode();
                    fixture.run_until_idle();
                }
            }
        }

        // The read after the end of stream waits for the decode of the end of stream.
        fixture.read_one_frame();
        assert!(fixture.pending_read(), "{params:?}");

        fixture.satisfy_single_decode();
        fixture.run_until_idle();
        assert!(!fixture.pending_read(), "{params:?}");
        assert_eq!(
            DecoderStatusCodes::Ok,
            fixture.last_read_status_code(),
            "{params:?}"
        );

        let frame = fixture.frame_read().expect("an end of stream frame");
        assert!(frame.metadata().end_of_stream, "{params:?}");
    });
}

#[test]
fn read_demuxer_stream_read_error() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.enter_pending_state(PendingState::DemuxerReadNormal);

        fixture.demuxer_error();
        fixture.run_until_idle();

        assert!(!fixture.pending_read(), "{params:?}");
        assert_ne!(
            DecoderStatusCodes::Ok,
            fixture.last_read_status_code(),
            "{params:?}"
        );
        assert_ne!(
            DecoderStatusCodes::Aborted,
            fixture.last_read_status_code(),
            "{params:?}"
        );
    });
}

// No Reset() before initialization is successfully completed.
#[test]
fn reset_after_initialization() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.reset();
        fixture.read();
    });
}

#[test]
fn reset_during_reinitialization() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();

        fixture.enter_pending_state(PendingState::DecoderReinit);
        // VideoDecoder::Reset() is not called when reset during reinitialization.
        fixture.set_pending_reset(true);
        fixture.stream().reset(fixture.reset_callback());
        fixture.satisfy_pending_callback(PendingState::DecoderReinit);
        fixture.read();
    });
}

#[test]
fn reset_after_reinitialization() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.enter_pending_state(PendingState::DecoderReinit);
        fixture.satisfy_pending_callback(PendingState::DecoderReinit);
        fixture.reset();
        fixture.read();
    });
}

#[test]
fn reset_during_demuxer_read_normal() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.enter_pending_state(PendingState::DemuxerReadNormal);
        fixture.enter_pending_state(PendingState::DecoderReset);
        fixture.satisfy_pending_callback(PendingState::DemuxerReadNormal);
        fixture.satisfy_pending_callback(PendingState::DecoderReset);
        fixture.read();
    });
}

#[test]
fn reset_during_demuxer_read_config_change() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.enter_pending_state(PendingState::DemuxerReadConfigChange);
        fixture.enter_pending_state(PendingState::DecoderReset);
        fixture.satisfy_pending_callback(PendingState::DemuxerReadConfigChange);
        fixture.satisfy_pending_callback(PendingState::DecoderReset);
        fixture.read();
    });
}

#[test]
fn reset_during_normal_decoder_decode() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.enter_pending_state(PendingState::DecoderDecode);
        fixture.enter_pending_state(PendingState::DecoderReset);
        fixture.satisfy_pending_callback(PendingState::DecoderDecode);
        fixture.satisfy_pending_callback(PendingState::DecoderReset);
        fixture.read();
    });
}

#[test]
fn reset_after_normal_read() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.read();
        fixture.reset();
        fixture.read();
    });
}

#[test]
fn reset_after_demuxer_read_config_change() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.enter_pending_state(PendingState::DemuxerReadConfigChange);
        fixture.satisfy_pending_callback(PendingState::DemuxerReadConfigChange);
        fixture.reset();
        fixture.read();
    });
}

#[test]
fn reset_after_end_of_stream() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.read_all_frames();
        fixture.reset();
        fixture.reset_num_decoded_frames();
        fixture.seek_to_start();
        fixture.read_all_frames();
    });
}

#[test]
fn reset_during_no_key_read() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.enter_pending_state(PendingState::DecryptorNoKey);
        fixture.reset();
    });
}

// In the Destroy_* tests the stream is destroyed at the end, with the state
// that the test leaves behind.

#[test]
fn destroy_before_initialization() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.destroy_stream();
    });
}

#[test]
fn destroy_during_initialization() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.hold_decoder_init_on_selection(vec![0]);
        fixture.initialize();
        fixture.destroy_stream();
    });
}

#[test]
fn destroy_after_initialization() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.destroy_stream();
    });
}

#[test]
fn destroy_during_reinitialization() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.enter_pending_state(PendingState::DecoderReinit);
        fixture.destroy_stream();
    });
}

#[test]
fn destroy_after_reinitialization() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.enter_pending_state(PendingState::DecoderReinit);
        fixture.satisfy_pending_callback(PendingState::DecoderReinit);
        fixture.destroy_stream();
    });
}

#[test]
fn destroy_during_demuxer_read_normal() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.enter_pending_state(PendingState::DemuxerReadNormal);
        fixture.destroy_stream();
    });
}

#[test]
fn destroy_during_demuxer_read_config_change() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.enter_pending_state(PendingState::DemuxerReadConfigChange);
        fixture.destroy_stream();
    });
}

#[test]
fn destroy_during_normal_decoder_decode() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.enter_pending_state(PendingState::DecoderDecode);
        fixture.destroy_stream();
    });
}

#[test]
fn destroy_after_normal_read() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.read();
        fixture.destroy_stream();
    });
}

#[test]
fn destroy_after_config_change_read() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.enter_pending_state(PendingState::DemuxerReadConfigChange);
        fixture.satisfy_pending_callback(PendingState::DemuxerReadConfigChange);
        fixture.destroy_stream();
    });
}

#[test]
fn destroy_during_decoder_reinitialization() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.enter_pending_state(PendingState::DecoderReinit);
        fixture.destroy_stream();
    });
}

#[test]
fn destroy_during_no_key_read() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.enter_pending_state(PendingState::DecryptorNoKey);
        fixture.destroy_stream();
    });
}

#[test]
fn destroy_during_reset() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.enter_pending_state(PendingState::DecoderReset);
        fixture.destroy_stream();
    });
}

#[test]
fn destroy_after_reset() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.reset();
        fixture.destroy_stream();
    });
}

#[test]
fn destroy_during_read_during_reset() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.enter_pending_state(PendingState::DecoderDecode);
        fixture.enter_pending_state(PendingState::DecoderReset);
        fixture.destroy_stream();
    });
}

#[test]
fn destroy_after_read_during_reset() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.enter_pending_state(PendingState::DecoderDecode);
        fixture.enter_pending_state(PendingState::DecoderReset);
        fixture.satisfy_pending_callback(PendingState::DecoderDecode);
        fixture.destroy_stream();
    });
}

#[test]
fn destroy_after_read_after_reset() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.read();
        fixture.reset();
        fixture.destroy_stream();
    });
}

// The following tests cover the fallback logic after a reinitialization error or
// a decode error of the first buffer after initialization.

#[test]
fn fallback_decoder_decode_error() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.simulate_error();
        fixture.read_one_frame();

        // The stream has fallen back to a new decoder.
        assert_eq!(Some(1), fixture.decoder_id(), "{params:?}");
        assert!(!fixture.pending_read(), "{params:?}");
        assert_eq!(
            DecoderStatusCodes::Ok,
            fixture.last_read_status_code(),
            "{params:?}"
        );
        assert!(fixture.total_bytes_decoded() > 0, "{params:?}");

        // No frame was dropped.
        fixture.read_all_frames();
    });
}

#[test]
fn fallback_decoder_decode_error_after_reset() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.reset();
        fixture.simulate_error();
        fixture.read_one_frame();

        assert_eq!(Some(1), fixture.decoder_id(), "{params:?}");
        assert!(!fixture.pending_read(), "{params:?}");
        assert_eq!(
            DecoderStatusCodes::Ok,
            fixture.last_read_status_code(),
            "{params:?}"
        );
        assert!(fixture.total_bytes_decoded() > 0, "{params:?}");

        fixture.read_all_frames();
    });
}

#[test]
fn fallback_decoder_end_of_stream_reached_before_fallback() {
    for_each_params(&all_params(), |params| {
        // Only the cases with a decoder delay. Parallel decoding is omitted.
        if params.decoding_delay == 0 || params.parallel_decoding > 1 {
            return;
        }

        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.hold_decode();
        fixture.read_one_frame();

        // One buffer has already been taken from the demuxer. The next one is EOS.
        fixture.seek_to_end_of_stream();

        fixture.satisfy_single_decode();
        fixture.run_until_idle();

        // No frame has been emitted yet: a regular buffer and an EOS are pending.
        assert!(fixture.pending_read(), "{params:?}");
        assert_eq!(2, fixture.pending_buffers(), "{params:?}");

        fixture.simulate_error();
        fixture.run_until_idle();

        assert_eq!(Some(1), fixture.decoder_id(), "{params:?}");

        // A frame has been emitted by the fallback decoder.
        assert!(!fixture.pending_read(), "{params:?}");
        assert_eq!(
            DecoderStatusCodes::Ok,
            fixture.last_read_status_code(),
            "{params:?}"
        );
        let frame = fixture.frame_read().expect("a frame");
        assert!(!frame.metadata().end_of_stream, "{params:?}");
        assert!(fixture.total_bytes_decoded() > 0, "{params:?}");

        fixture.read_one_frame();

        assert!(!fixture.pending_read(), "{params:?}");
        assert_eq!(0, fixture.fallback_buffers(), "{params:?}");
        let frame = fixture.frame_read().expect("an end of stream frame");
        assert!(frame.metadata().end_of_stream, "{params:?}");
    });
}

#[test]
fn fallback_decoder_does_reinitialize_stomp_pending_read() {
    for_each_params(&all_params(), |params| {
        // Only the case without decoding delay, with parallel decoding.
        if params.decoding_delay != 0 || params.parallel_decoding <= 1 {
            return;
        }

        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.hold_decode();

        // Queue one read, and defer the second.
        fixture.set_frame_read(None);
        fixture.set_pending_read(true);
        fixture.read_without_running();
        fixture.hold_next_read();

        // An error on the first decode surfaces only after the next read has started.
        fixture.simulate_error();
        fixture.hold_decode_after_selection(vec![1]);

        // Complete the fallback to the second decoder with the read still pending.
        fixture.run_until_idle();

        assert_eq!(Some(1), fixture.decoder_id(), "{params:?}");

        // Nothing is decoded until the decoder is kicked.
        assert_eq!(0, fixture.total_bytes_decoded(), "{params:?}");
        fixture.satisfy_decode();
        let first_decoded_bytes = fixture.total_bytes_decoded();
        assert!(first_decoded_bytes > 0, "{params:?}");

        // The previously pending read is satisfied and decoded.
        fixture.satisfy_read();
        fixture.run_until_idle();
        assert!(
            fixture.total_bytes_decoded() > first_decoded_bytes,
            "{params:?}"
        );
    });
}

#[test]
fn fallback_decoder_decode_error_repeated() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();

        // Hold the other decoders to simulate errors.
        fixture.hold_decode_after_selection(vec![1, 2]);

        fixture.simulate_error();
        fixture.read_one_frame();
        fixture.run_until_idle();

        // Decoder 1 is tried next.
        assert_eq!(Some(1), fixture.decoder_id(), "{params:?}");
        fixture.simulate_error();
        fixture.run_until_idle();

        // Then decoder 2.
        assert_eq!(Some(2), fixture.decoder_id(), "{params:?}");
        fixture.simulate_error();
        fixture.run_until_idle();

        // No decoders left: failure.
        assert_eq!(None, fixture.decoder_id(), "{params:?}");
        assert!(!fixture.pending_read(), "{params:?}");
        assert_ne!(
            DecoderStatusCodes::Ok,
            fixture.last_read_status_code(),
            "{params:?}"
        );
        assert_ne!(
            DecoderStatusCodes::Aborted,
            fixture.last_read_status_code(),
            "{params:?}"
        );
    });
}

// A decode error after a config change makes the stream fall back to a new decoder.
#[test]
fn fallback_decoder_selected_on_midstream_decode_error_after_reinitialization() {
    for_each_params(&all_params(), |params| {
        // Only the case without decoder delay, with parallel decoding disabled.
        if params.decoding_delay != 0 || params.parallel_decoding > 1 {
            return;
        }

        let mut fixture = VideoFixture::new(params);
        fixture.initialize();

        // Completes decoding one frame, and calls Decode() with a second frame.
        fixture.read_one_frame();

        assert!(!fixture.pending_read(), "{params:?}");
        assert!(fixture.total_bytes_decoded() > 0, "{params:?}");
        assert_eq!(
            DecoderStatusCodes::Ok,
            fixture.last_read_status_code(),
            "{params:?}"
        );

        // Continue up to the reinitialization.
        fixture.enter_pending_state(PendingState::DemuxerReadConfigChange);

        // Hold decodes so that no frame is output upon reinitialization.
        fixture.hold_decode();
        fixture.satisfy_pending_callback(PendingState::DemuxerReadConfigChange);

        // The stream sends an EOS to flush the decoder during a config change.
        fixture.satisfy_single_decode();
        fixture.run_until_idle();
        assert!(fixture.pending_read(), "{params:?}");

        // Fail the first decode before a frame can be output.
        fixture.simulate_error();
        fixture.run_until_idle();

        fixture.read_one_frame();

        assert_eq!(Some(0), fixture.decoder_id(), "{params:?}");
        assert!(!fixture.pending_read(), "{params:?}");
        assert_eq!(
            DecoderStatusCodes::Ok,
            fixture.last_read_status_code(),
            "{params:?}"
        );
        assert!(fixture.total_bytes_decoded() > 0, "{params:?}");
    });
}

#[test]
fn fallback_decoder_decode_error_repeated_after_reinitialization() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();

        // A decode error triggers the fallback.
        fixture.simulate_error();
        fixture.read_one_frame();
        fixture.run_until_idle();

        // Decoder 1 fails to reinitialize.
        assert_eq!(Some(1), fixture.decoder_id(), "{params:?}");
        fixture.simulate_failure_to_init();
        fixture.hold_decode_after_selection(vec![0, 1, 2]);
        fixture.read_until_decoder_reinitialized();

        // Decoder 0 is selected again.
        assert_eq!(Some(0), fixture.decoder_id(), "{params:?}");
        fixture.simulate_error();
        fixture.run_until_idle();

        assert_eq!(Some(1), fixture.decoder_id(), "{params:?}");
        fixture.simulate_error();
        fixture.run_until_idle();

        assert_eq!(Some(2), fixture.decoder_id(), "{params:?}");
        fixture.simulate_error();
        fixture.run_until_idle();

        // No decoders left.
        assert_eq!(None, fixture.decoder_id(), "{params:?}");
        assert!(!fixture.pending_read(), "{params:?}");
        assert_ne!(
            DecoderStatusCodes::Ok,
            fixture.last_read_status_code(),
            "{params:?}"
        );
        assert_ne!(
            DecoderStatusCodes::Aborted,
            fixture.last_read_status_code(),
            "{params:?}"
        );
    });
}

#[test]
fn fallback_decoder_config_change_clears_pending_buffers() {
    for_each_params(&all_params(), |params| {
        // Only interesting if the decoder can receive a config change before its
        // first frame.
        if (params.decoding_delay as i32) < NUM_BUFFERS {
            return;
        }

        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.enter_pending_state(PendingState::DemuxerReadConfigChange);
        assert!(fixture.pending_buffers() > 0, "{params:?}");

        fixture.satisfy_pending_callback(PendingState::DemuxerReadConfigChange);
        assert_eq!(0, fixture.pending_buffers(), "{params:?}");
        assert!(!fixture.pending_read(), "{params:?}");

        fixture.read_all_frames();
    });
}

#[test]
fn fallback_decoder_error_during_config_change_flushing() {
    for_each_params(&all_params(), |params| {
        // Only interesting if the decoder can receive a config change before its
        // first frame.
        if (params.decoding_delay as i32) < NUM_BUFFERS {
            return;
        }

        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.enter_pending_state(PendingState::DemuxerReadConfigChange);
        assert!(fixture.pending_buffers() > 0, "{params:?}");

        fixture.hold_decode();
        fixture.satisfy_pending_callback(PendingState::DemuxerReadConfigChange);

        // The flush request has been sent and is held.
        assert_eq!(0, fixture.pending_buffers(), "{params:?}");
        assert!(fixture.pending_read(), "{params:?}");

        // An error here loses the frames of the selected decoder. The fallback
        // decoder decodes the rest of the frames of the demuxer stream.
        fixture.simulate_error();
        fixture.run_until_idle();

        fixture.read_all_frames_for(NUM_BUFFERS * (NUM_CONFIGS_I32 - 1));
    });
}

#[test]
fn fallback_decoder_pending_buffers_is_filled_and_cleared() {
    for_each_params(&all_params(), |params| {
        // Applies only with a decoder delay that is not filled by one config, and
        // without parallel decoding.
        if params.decoding_delay == 0
            || params.decoding_delay as i32 > NUM_BUFFERS
            || params.parallel_decoding > 1
        {
            return;
        }

        let mut fixture = VideoFixture::new(params);
        fixture.initialize();

        // Block on the demuxer read and the decoder decode, to step through.
        fixture.hold_next_read();
        fixture.hold_decode();
        fixture.read_one_frame();

        let mut demuxer_reads_satisfied = 0;
        // Send back buffers until the next one would fill the decoder delay.
        while demuxer_reads_satisfied < params.decoding_delay as i32 - 1 {
            fixture.satisfy_read_and_hold_next();
            fixture.run_until_idle();
            demuxer_reads_satisfied += 1;

            // Decode one buffer.
            fixture.satisfy_single_decode();
            fixture.run_until_idle();
            assert!(fixture.pending_read(), "{params:?}");
            assert_eq!(
                demuxer_reads_satisfied,
                fixture.pending_buffers(),
                "{params:?}"
            );
            // No fallback buffers are queued yet.
            assert_eq!(0, fixture.fallback_buffers(), "{params:?}");
        }

        // Hold the init before the error, to check the internal state.
        fixture.satisfy_read_and_hold_next();
        demuxer_reads_satisfied += 1;

        fixture.simulate_error();

        fixture.hold_decoder_init_on_selection(vec![1]);
        fixture.hold_decode_after_selection(vec![1]);

        fixture.run_until_idle();

        assert!(fixture.pending_read(), "{params:?}");
        assert_eq!(
            demuxer_reads_satisfied,
            fixture.pending_buffers(),
            "{params:?}"
        );

        fixture.decoder_at(1).borrow_mut().satisfy_init();
        fixture.run_until_idle();

        assert_eq!(Some(1), fixture.decoder_id(), "{params:?}");

        // The pending buffers have moved to the fallback buffers. One Decode()
        // during the initialization consumed one of them.
        assert_eq!(
            demuxer_reads_satisfied - 1,
            fixture.fallback_buffers(),
            "{params:?}"
        );
        assert_eq!(
            demuxer_reads_satisfied,
            fixture.pending_buffers(),
            "{params:?}"
        );

        fixture.satisfy_decode();
        fixture.run_until_idle();

        // Every buffer the decoder consumed came from the fallback. The pending
        // buffers are not cleared yet.
        assert_eq!(0, fixture.fallback_buffers(), "{params:?}");
        assert_eq!(
            demuxer_reads_satisfied,
            fixture.pending_buffers(),
            "{params:?}"
        );
        assert!(fixture.pending_read(), "{params:?}");

        // One more buffer releases a frame.
        fixture.satisfy_read_and_hold_next();
        fixture.run_until_idle();

        // No buffers are added after the frame was released.
        assert_eq!(0, fixture.pending_buffers(), "{params:?}");
        assert!(!fixture.pending_read(), "{params:?}");

        fixture.satisfy_read();

        // No frames were dropped.
        fixture.read_all_frames();
    });
}

#[test]
fn fallback_decoder_selected_on_decode_then_init_errors() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.simulate_error();
        fixture.fail_decoder_init_on_selection(vec![1]);
        fixture.read_one_frame();

        // Decoder 0 is blocked and decoder 1 fails to initialize, so decoder 2 is used.
        assert_eq!(Some(2), fixture.decoder_id(), "{params:?}");
        assert!(!fixture.pending_read(), "{params:?}");
        assert_eq!(
            DecoderStatusCodes::Ok,
            fixture.last_read_status_code(),
            "{params:?}"
        );
        assert!(fixture.total_bytes_decoded() > 0, "{params:?}");

        fixture.read_all_frames();
    });
}

#[test]
fn fallback_decoder_selected_on_init_then_decode_errors() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.fail_decoder_init_on_selection(vec![0]);
        fixture.initialize();
        assert_eq!(Some(1), fixture.decoder_id(), "{params:?}");
        fixture.clear_decoder_init_expectations();

        fixture.hold_decode();
        fixture.read_one_frame();
        fixture.simulate_error();
        fixture.run_until_idle();

        // The stream has fallen back to decoder 2.
        assert_eq!(Some(2), fixture.decoder_id(), "{params:?}");
        assert!(!fixture.pending_read(), "{params:?}");
        assert_eq!(
            DecoderStatusCodes::Ok,
            fixture.last_read_status_code(),
            "{params:?}"
        );
        assert!(fixture.total_bytes_decoded() > 0, "{params:?}");

        fixture.read_all_frames();
    });
}

#[test]
fn fallback_decoder_not_selected_on_midstream_decode_error() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.read_one_frame();

        // A frame has been received.
        assert!(!fixture.pending_read(), "{params:?}");
        assert!(fixture.total_bytes_decoded() > 0, "{params:?}");

        fixture.simulate_error();

        // The error surfaces from Read() and no other decoder is selected.
        while fixture.last_read_status_code() == DecoderStatusCodes::Ok {
            fixture.read_one_frame();
            fixture.run_until_idle();
            assert!(!fixture.pending_read(), "{params:?}");
        }

        assert_eq!(Some(0), fixture.decoder_id(), "{params:?}");
        assert!(!fixture.pending_read(), "{params:?}");
        assert_ne!(
            DecoderStatusCodes::Ok,
            fixture.last_read_status_code(),
            "{params:?}"
        );
        assert_ne!(
            DecoderStatusCodes::Aborted,
            fixture.last_read_status_code(),
            "{params:?}"
        );
    });
}

#[test]
fn decoder_error_when_not_reading() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.hold_decode();
        fixture.read_one_frame();
        assert!(fixture.pending_read(), "{params:?}");

        // Satisfy decode requests until the first frame is out.
        while fixture.pending_read() {
            fixture.satisfy_single_decode();
            fixture.run_until_idle();
        }

        fixture.simulate_error();

        // The error surfaces from Read() as a decode error.
        while fixture.last_read_status_code() == DecoderStatusCodes::Ok {
            fixture.read_one_frame();
            fixture.run_until_idle();
            assert!(!fixture.pending_read(), "{params:?}");
        }
        assert_ne!(
            DecoderStatusCodes::Ok,
            fixture.last_read_status_code(),
            "{params:?}"
        );
        assert_ne!(
            DecoderStatusCodes::Aborted,
            fixture.last_read_status_code(),
            "{params:?}"
        );
    });
}

#[test]
fn reinitialize_failure_once() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.simulate_failure_to_init();
        fixture.read_until_decoder_reinitialized();

        // A new instance of decoder 0 is used.
        assert_eq!(Some(0), fixture.decoder_id(), "{params:?}");
        fixture.read_all_frames();
        assert!(fixture.total_bytes_decoded() > 0, "{params:?}");
    });
}

#[test]
fn reinitialize_failure_twice() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();

        // The reinitialization fails, and decoder 0 is created again.
        fixture.simulate_failure_to_init();
        fixture.read_until_decoder_reinitialized();
        assert_eq!(Some(0), fixture.decoder_id(), "{params:?}");

        fixture.read_one_frame();

        // A frame was output, so the second failure also gives a new decoder 0.
        fixture.simulate_failure_to_init();
        fixture.read_until_decoder_reinitialized();
        assert_eq!(Some(0), fixture.decoder_id(), "{params:?}");
        fixture.read_all_frames();
    });
}

#[test]
fn reinitialize_failure_one_unsupported_decoder() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();

        // The current decoder fails to reinitialize, and decoder 1 fails on selection.
        fixture.simulate_failure_to_init();
        fixture.fail_decoder_init_on_selection(vec![0, 1]);

        fixture.read_until_decoder_reinitialized();

        // Decoder 2 is selected.
        assert_eq!(Some(2), fixture.decoder_id(), "{params:?}");
        fixture.read_all_frames();
    });
}

#[test]
fn reinitialize_failure_no_supported_decoder() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();

        // The current decoder fails to reinitialize, and all decoders fail on selection.
        fixture.simulate_failure_to_init();
        fixture.fail_decoder_init_on_selection(vec![0, 1, 2]);

        fixture.read_until_decoder_reinitialized();

        // The error surfaces from Read() as a decode error.
        while fixture.last_read_status_code() == DecoderStatusCodes::Ok {
            fixture.read_one_frame();
            fixture.run_until_idle();
            assert!(!fixture.pending_read(), "{params:?}");
        }
        assert_ne!(
            DecoderStatusCodes::Ok,
            fixture.last_read_status_code(),
            "{params:?}"
        );
        assert_ne!(
            DecoderStatusCodes::Aborted,
            fixture.last_read_status_code(),
            "{params:?}"
        );
    });
}

#[test]
fn destroy_during_fallback_decoder_selection() {
    for_each_params(&all_params(), |params| {
        let mut fixture = VideoFixture::new(params);
        fixture.initialize();
        fixture.simulate_failure_to_init();
        fixture.enter_pending_state(PendingState::DecoderReinit);
        fixture.hold_decoder_init_on_selection(vec![1]);
        fixture.satisfy_pending_callback(PendingState::DecoderReinit);
        fixture.destroy_stream();
    });
}

/// `audio_decoder_stream_unittest.cc`: the audio fakes and the two tests.
mod audio_tests {
    use super::*;
    use crate::decoder_stream::AudioDecoderStream;
    use chromium_base::task::RunLoop;
    use gpu_command_buffer_s8::decoder_stream_traits::AudioDecoderStreamTraits;
    use media_base_s1::channel_layout::{ChannelLayout, ChannelLayoutConfig};
    use media_base_s1::sample_format::SampleFormat;
    use media_base_s1::timestamp_constants::NO_TIMESTAMP;
    use media_base_s2::audio_codecs::AudioCodec;
    use media_base_s3::audio_buffer::AudioBuffer;
    use media_base_s3::demuxer_stream::DemuxerStreamType;
    use media_base_s5::decoder::AudioDecoderType;
    use media_base_s6::audio_decoder::{
        AudioDecoder, DecodeCb as AudioDecodeCb, InitCb as AudioInitCb, OutputCb as AudioOutputCb,
    };
    use media_base_s6::decoder_status::DecoderStatus;

    /// The output of each decode, as in `ProduceDecoderOutput`: 1221 frames,
    /// 27 ms apart.
    const OUTPUT_FRAMES: i32 = 1221;
    const OUTPUT_STEP_MS: i64 = 27;

    /// `MockAudioDecoder`: each decode produces one output buffer and then
    /// completes. It records the end of stream flag of every decoded buffer.
    struct FakeAudioDecoder {
        queue: Rc<TaskQueue>,
        output_cb: Option<AudioOutputCb>,
        initialize_count: usize,
        decoded_end_of_stream: Vec<bool>,
        last_timestamp: TimeDelta,
    }

    impl Decoder for FakeAudioDecoder {
        fn is_platform_decoder(&self) -> bool {
            false
        }

        fn supports_decryption(&self) -> bool {
            false
        }
    }

    impl AudioDecoder for FakeAudioDecoder {
        fn initialize(
            &mut self,
            _config: &AudioDecoderConfig,
            _cdm_context: Option<&dyn media_base_s6::audio_decoder::CdmContext>,
            init_cb: AudioInitCb,
            output_cb: AudioOutputCb,
            _waiting_cb: WaitingCb,
        ) {
            self.initialize_count += 1;
            self.output_cb = Some(output_cb);
            self.queue
                .post(move || init_cb(DecoderStatus::from_code(DecoderStatusCodes::Ok)));
        }

        fn decode(&mut self, buffer: Arc<DecoderBuffer>, decode_cb: AudioDecodeCb) {
            self.decoded_end_of_stream.push(buffer.end_of_stream());
            // Make successive buffers have increasing timestamps.
            self.last_timestamp += TimeDelta::from_millis(OUTPUT_STEP_MS);
            let output = AudioBuffer::create_empty_buffer(
                ChannelLayout::Stereo,
                2,
                44100,
                OUTPUT_FRAMES,
                self.last_timestamp,
            );
            let output_cb = self.output_cb.clone().expect("an initialized decoder");
            self.queue.post(move || output_cb(Arc::new(output)));
            self.queue
                .post(move || decode_cb(DecoderStatus::from_code(DecoderStatusCodes::Ok)));
        }

        fn reset(&mut self, closure: Box<dyn FnOnce()>) {
            self.queue.post(closure);
        }

        fn get_decoder_type(&self) -> AudioDecoderType {
            AudioDecoderType::Unknown
        }
    }

    /// `MockDemuxerStream` for audio: each `read` returns the next scripted result.
    struct FakeAudioDemuxer {
        queue: Rc<TaskQueue>,
        config: AudioDecoderConfig,
        reads: VecDeque<(DemuxerStreamStatus, Vec<Rc<DecoderBuffer>>)>,
    }

    impl DemuxerStream for FakeAudioDemuxer {
        type DecoderBuffer = Rc<DecoderBuffer>;
        type AudioDecoderConfig = AudioDecoderConfig;
        type VideoDecoderConfig = VideoDecoderConfig;

        fn read(&mut self, _count: u32, read_cb: ReadCb<Rc<DecoderBuffer>>) {
            let (status, buffers) = self.reads.pop_front().expect("a scripted read");
            self.queue.post(move || read_cb(status, buffers));
        }

        fn audio_decoder_config(&mut self) -> AudioDecoderConfig {
            self.config.clone()
        }

        fn video_decoder_config(&mut self) -> VideoDecoderConfig {
            unreachable!("the fake demuxer stream is audio only")
        }

        fn stream_type(&self) -> DemuxerStreamType {
            DemuxerStreamType::Audio
        }

        fn supports_config_changes(&mut self) -> bool {
            true
        }
    }

    struct AudioFixture {
        queue: Rc<TaskQueue>,
        media_log: MediaLog,
        demuxer: Rc<RefCell<FakeAudioDemuxer>>,
        decoders: Rc<RefCell<Vec<Rc<RefCell<FakeAudioDecoder>>>>>,
        stream: AudioDecoderStream,
    }

    impl AudioFixture {
        /// The C++ constructor: the stream is initialized with an audio config
        /// that is valid for any test.
        fn new() -> Self {
            let queue = Rc::new(TaskQueue::default());
            let media_log = MediaLog::new();
            let decoders: Rc<RefCell<Vec<Rc<RefCell<FakeAudioDecoder>>>>> =
                Rc::new(RefCell::new(Vec::new()));
            let demuxer = Rc::new(RefCell::new(FakeAudioDemuxer {
                queue: queue.clone(),
                config: AudioDecoderConfig::new(
                    AudioCodec::Aac,
                    SampleFormat::S16,
                    ChannelLayoutConfig::stereo(),
                    44100,
                    &[],
                    EncryptionScheme::Unencrypted,
                ),
                reads: VecDeque::new(),
            }));

            let create_decoders_queue = queue.clone();
            let create_decoders_list = decoders.clone();
            let create_decoders: media_filters_s1::decoder_selector::CreateDecodersCb<
                dyn AudioDecoder,
            > = Rc::new(move || {
                let decoder = Rc::new(RefCell::new(FakeAudioDecoder {
                    queue: create_decoders_queue.clone(),
                    output_cb: None,
                    initialize_count: 0,
                    decoded_end_of_stream: Vec::new(),
                    last_timestamp: TimeDelta::ZERO,
                }));
                create_decoders_list.borrow_mut().push(decoder.clone());
                vec![decoder as Rc<RefCell<dyn AudioDecoder>>]
            });

            let features = FeatureList::default();
            let traits = AudioDecoderStreamTraits::new(
                Some(&media_log),
                ChannelLayoutConfig::stereo(),
                SampleFormat::PlanarF32,
            );
            let stream = AudioDecoderStream::new(
                traits,
                queue.clone(),
                create_decoders,
                Some(&media_log),
                &features,
            );

            let mut fixture = Self {
                queue,
                media_log,
                demuxer,
                decoders,
                stream,
            };
            fixture.initialize();
            fixture
        }

        fn initialize(&mut self) {
            let initialized = Rc::new(Cell::new(false));
            let flag = initialized.clone();
            let init_cb: InitCb = Box::new(move |success| {
                assert!(success);
                flag.set(true);
            });
            let statistics_cb: StatisticsCb = Rc::new(|_statistics: &PipelineStatistics| {});
            let waiting_cb: WaitingCb = Rc::new(|_reason| {});
            let shared_stream: SharedDemuxerStream = self.demuxer.clone();
            self.stream
                .initialize(shared_stream, init_cb, None, statistics_cb, waiting_cb);
            self.run_until_idle();
            assert!(initialized.get());
            let _ = &self.media_log;
        }

        /// `decoder()`: the decoder that the test has created first.
        fn decoder(&self) -> Rc<RefCell<FakeAudioDecoder>> {
            self.decoders.borrow().first().cloned().expect("a decoder")
        }

        fn run_until_idle(&self) {
            self.queue.run_until_idle();
        }

        /// `ReadAudioBuffer(run_loop.QuitClosure())` followed by `run_loop.Run()`:
        /// runs the queue only until this read completes, so that tasks that
        /// the read leaves behind run later, as in the C++ test.
        fn read_audio_buffer_and_run(&self) -> bool {
            let run_loop = RunLoop::default();
            let quit = run_loop.quit_closure();
            self.stream
                .read(Box::new(move |_result: ReadResult<Arc<AudioBuffer>>| {
                    quit();
                }));
            run_loop.run(&self.queue)
        }
    }

    fn regular_buffer(size: usize) -> Rc<DecoderBuffer> {
        Rc::new(DecoderBuffer::copy_from(&vec![0u8; size]))
    }

    #[test]
    fn flush_on_config_change() {
        let fixture = AudioFixture::new();
        let first_decoder = fixture.decoder();

        // A regular read: the decoder decodes one regular buffer.
        fixture
            .demuxer
            .borrow_mut()
            .reads
            .push_back((DemuxerStreamStatus::Ok, vec![regular_buffer(12)]));
        assert!(fixture.read_audio_buffer_and_run());
        assert_eq!(vec![false], first_decoder.borrow().decoded_end_of_stream);

        // A config change read: the decoder is flushed with an end of stream buffer,
        // and releases its buffered output.
        fixture
            .demuxer
            .borrow_mut()
            .reads
            .push_back((DemuxerStreamStatus::ConfigChanged, Vec::new()));
        assert!(fixture.read_audio_buffer_and_run());
        assert_eq!(
            vec![false, true],
            first_decoder.borrow().decoded_end_of_stream
        );

        // The decoder is initialized again after the last decode.
        let before = first_decoder.borrow().initialize_count;
        fixture.run_until_idle();
        assert_eq!(before + 1, first_decoder.borrow().initialize_count);
    }

    #[test]
    fn extreme_timestamp_deltas_do_not_crash() {
        let timestamps = [
            TimeDelta::from_micros((i64::MIN + 1) / 2),
            TimeDelta::from_micros((i64::MAX - 1) / 2),
            TimeDelta::from_micros((i64::MIN + 1) / 2),
            TimeDelta::from_millis(-50),
            TimeDelta::from_millis(-20),
            TimeDelta::from_millis(-40),
            TimeDelta::ZERO,
            TimeDelta::from_millis(30),
            TimeDelta::from_millis(60),
            TimeDelta::from_millis(90),
            TimeDelta::from_millis(120),
            TimeDelta::from_millis(150),
            TimeDelta::from_millis(180),
            TimeDelta::from_millis(210),
        ];

        let fixture = AudioFixture::new();
        for timestamp in timestamps {
            let mut buffer = DecoderBuffer::copy_from(&[0u8; 12]);
            buffer.set_timestamp(timestamp);
            buffer.set_duration(NO_TIMESTAMP);
            fixture
                .demuxer
                .borrow_mut()
                .reads
                .push_back((DemuxerStreamStatus::Ok, vec![Rc::new(buffer)]));

            assert!(fixture.read_audio_buffer_and_run(), "{timestamp:?}");
        }

        assert_eq!(
            TimeDelta::from_micros(31250),
            fixture.stream.average_duration()
        );
    }
}

/// The trace names, the status string and the tracing track (`GetTracingTrack`
/// and the `Get*TraceString` family of `decoder_stream.cc`). No C++ test checks
/// them: the expected strings are the ones in the C++ source.
mod tracing_names {
    use super::*;
    use crate::decoder_stream::{
        get_decode_trace_string, get_demuxer_read_trace_string, get_prepare_trace_string,
        get_read_trace_string, get_status_string, get_tracing_track, NamedTrack,
    };
    use gpu_command_buffer_s8::decoder_stream_traits::AudioDecoderStreamTraits;

    #[test]
    fn trace_strings_match_the_cpp_strings() {
        assert_eq!(
            "VideoDecoderStream::Decode",
            get_decode_trace_string::<VideoDecoderStreamTraits>()
        );
        assert_eq!(
            "AudioDecoderStream::Decode",
            get_decode_trace_string::<AudioDecoderStreamTraits>()
        );
        assert_eq!(
            "VideoDecoderStream::Read",
            get_read_trace_string::<VideoDecoderStreamTraits>()
        );
        assert_eq!(
            "AudioDecoderStream::Read",
            get_read_trace_string::<AudioDecoderStreamTraits>()
        );
        assert_eq!(
            "VideoDecoderStream::ReadFromDemuxerStream",
            get_demuxer_read_trace_string::<VideoDecoderStreamTraits>()
        );
        assert_eq!(
            "AudioDecoderStream::ReadFromDemuxerStream",
            get_demuxer_read_trace_string::<AudioDecoderStreamTraits>()
        );
        assert_eq!(
            "VideoDecoderStream::PrepareOutput",
            get_prepare_trace_string::<VideoDecoderStreamTraits>()
        );
        assert_eq!(
            "AudioDecoderStream::PrepareOutput",
            get_prepare_trace_string::<AudioDecoderStreamTraits>()
        );
    }

    #[test]
    fn status_string_matches_the_cpp_strings() {
        let ok: Result<Rc<VideoFrame>, DecoderStatus> =
            Err(DecoderStatus::from_code(DecoderStatusCodes::Failed));
        assert_eq!("decode_error", get_status_string(&ok));

        let aborted: ReadResult<Rc<VideoFrame>> =
            Err(DecoderStatus::from_code(DecoderStatusCodes::Aborted));
        assert_eq!("aborted", get_status_string(&aborted));

        let failed: ReadResult<Rc<VideoFrame>> =
            Err(DecoderStatus::from_code(DecoderStatusCodes::Failed));
        assert_eq!("decode_error", get_status_string(&failed));
    }

    #[test]
    fn tracing_track_is_named_by_type_and_identity() {
        let first = VideoFixture::new(CLEAR[0]);
        let second = VideoFixture::new(CLEAR[0]);

        let track = get_tracing_track(first.stream());
        assert_eq!(
            NamedTrack {
                name: "VideoDecoderStream",
                id: track.id,
            },
            track
        );
        assert_eq!(track, get_tracing_track(first.stream()));
        assert_ne!(track, get_tracing_track(second.stream()));
    }
}
