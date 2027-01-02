// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`Dav2dVideoDecoder`] with a fake dav2d library, for the tests of
//! `dav2d_video_decoder_unittest.cc`.
//!
//! The C++ tests build their AV2 bitstreams by hand, and so do these tests,
//! with the fake stream format of `dav_test_support`. The fake library decodes
//! that format, so these tests need no file. They check the formats, sizes and
//! timestamps of the frames, and the metadata of the frames, but not their
//! pixels.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::command_line::CommandLine;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::skia::public::mojom::hdr_metadata::SkHdrMasteringDisplayColorVolume;
use chromium_mojom::skia::public::mojom::skcolorspace_primaries::SkColorSpacePrimaries;
use media_base_s1::timestamp_constants::NO_TIMESTAMP;
use media_base_s10::frame_buffer_pool::FrameBufferPool;
use media_base_s3::video_codecs::{VideoCodec, VideoCodecProfile};
use media_base_s4::video_types::VideoPixelFormat;
use media_base_s5::decoder::VideoDecoderType;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s7::video_frame::{Plane, VideoFrame};
use media_filters_s3::offloading_video_decoder::OffloadState;

use super::*;
use crate::dav_test_support::{
    iframe, keyframe, media_log, parse_obus, sequence_header, test_config, FakePicture, Harness,
    NoAgtmParser, Sequence, EINVAL, LARGE_SIZE, NORMAL_SIZE,
};

/// The context of the fake dav2d library.
pub struct FakeDav2dContext {
    /// The sequence of the stream so far, from its sequence headers.
    sequence: Option<Sequence>,
    /// The sequences of the keyframes that are decoded and not returned yet.
    pending: std::collections::VecDeque<Sequence>,
    pool: Option<Arc<FrameBufferPool>>,
}

/// A fake of the dav2d library. Each keyframe gives one picture. Like the real
/// library with `dav2d_get_picture`, it gives no timestamp, so that the decoder
/// takes the timestamps of its inputs in order. Data that is not a fake stream
/// is an error.
#[derive(Default)]
pub struct FakeDav2dLibrary {
    /// The number of contexts that `dav2d_close` has closed.
    closed: Rc<Cell<usize>>,
}

impl Dav2dLibrary for FakeDav2dLibrary {
    type Context = FakeDav2dContext;
    type Picture = FakePicture;

    /// The alignment that the fake asks for. The C++ `DAV2D_PICTURE_ALIGNMENT`
    /// is in a header that is not in the source tree, and no test here depends
    /// on its value.
    const PICTURE_ALIGNMENT: usize = 64;

    fn open(&mut self, settings: &Dav2dSettings) -> Result<FakeDav2dContext, i32> {
        Ok(FakeDav2dContext {
            sequence: None,
            pending: std::collections::VecDeque::new(),
            pool: settings.frame_pool.clone(),
        })
    }

    fn flush(&mut self, context: &mut FakeDav2dContext) {
        context.pending.clear();
    }

    fn send_data(
        &mut self,
        context: &mut FakeDav2dContext,
        data: Option<&mut CodecInput>,
    ) -> SendResult {
        let Some(data) = data else {
            // The end of stream: nothing is left to take.
            return SendResult::Ok;
        };
        let parsed = parse_obus(&mut context.sequence, data.remaining_bytes());
        // The library takes all of the packet.
        let taken = data.remaining();
        data.offset += taken;
        match parsed {
            Ok(Some(sequence)) => {
                context.pending.push_back(sequence);
                SendResult::Ok
            }
            Ok(None) => SendResult::Ok,
            Err(()) => SendResult::Error(-EINVAL),
        }
    }

    fn close(&mut self, context: FakeDav2dContext) {
        self.closed.set(self.closed.get() + 1);
        drop(context);
    }

    fn get_picture(&mut self, context: &mut FakeDav2dContext) -> GetPictureResult<FakePicture> {
        let Some(sequence) = context.pending.pop_front() else {
            return GetPictureResult::Again;
        };
        // `m.timestamp` is INT64_MIN: the decoder then uses its queue of input
        // timestamps.
        let mut picture = FakePicture::from_sequence(i64::MIN, sequence);
        let res = alloc_picture(&mut picture, context.pool.as_ref(), Self::PICTURE_ALIGNMENT);
        if res < 0 {
            return GetPictureResult::Error(res);
        }
        GetPictureResult::Picture(picture)
    }
}

type Fake = Dav2dVideoDecoder<FakeDav2dLibrary>;

/// Wraps a buffer in the `Arc` that the decoder takes.
#[allow(clippy::arc_with_non_send_sync)]
fn shared(buffer: DecoderBuffer) -> Arc<DecoderBuffer> {
    Arc::new(buffer)
}

/// The end-of-stream buffer, `CreateEOSBuffer()`.
fn eos() -> Arc<DecoderBuffer> {
    shared(DecoderBuffer::create_eos_buffer(None))
}

/// `BuildAv2IFrameBuffer(width, height, bit_depth, monochrome)`: a sequence
/// header and a keyframe.
fn i_frame_buffer(width: u16, height: u16, bit_depth: u8, monochrome: bool) -> DecoderBuffer {
    DecoderBuffer::copy_from(&iframe(Sequence {
        width,
        height,
        bit_depth,
        monochrome,
    }))
}

/// `BuildAv2IFrameBuffer(320, 240)`.
fn i_frame() -> Arc<DecoderBuffer> {
    shared(i_frame_buffer(320, 240, 8, false))
}

/// `TestVideoConfig::Normal(kAV2)`.
fn normal_config() -> VideoDecoderConfig {
    test_config(
        VideoCodec::AV2,
        VideoCodecProfile::Av2Main42010Ip0,
        NORMAL_SIZE,
        false,
        &[],
    )
}

/// `TestVideoConfig::Large(kAV2)`.
fn large_config() -> VideoDecoderConfig {
    test_config(
        VideoCodec::AV2,
        VideoCodecProfile::Av2Main42010Ip0,
        LARGE_SIZE,
        false,
        &[],
    )
}

fn fixture(offload: OffloadState) -> Harness<Fake> {
    fixture_with(offload, FakeDav2dLibrary::default())
}

fn fixture_with(offload: OffloadState, library: FakeDav2dLibrary) -> Harness<Fake> {
    let queue = TaskQueue::default();
    let decoder = Dav2dVideoDecoder::new(
        media_log(),
        offload,
        queue.clone(),
        Box::new(NoAgtmParser),
        false,
        CommandLine::from_argv(["chrome"]),
        library,
    );
    Harness::new(queue, decoder)
}

/// `InitializeWithConfig`: the initialization must succeed.
fn initialize_with(h: &mut Harness<Fake>, config: &VideoDecoderConfig) {
    assert!(h.initialize(config).is_ok());
}

/// `Initialize()`.
fn initialize(h: &mut Harness<Fake>) {
    initialize_with(h, &normal_config());
}

/// `Reinitialize()`.
fn reinitialize(h: &mut Harness<Fake>) {
    initialize_with(h, &large_config());
}

/// `ExpectDecodingState()`: decodes the I-frame and expects one frame.
fn expect_decoding_state(h: &mut Harness<Fake>) {
    assert!(h.decode_multiple(vec![i_frame()]).is_ok());
    assert_eq!(h.frames().len(), 1);
}

/// `ExpectEndOfStreamState()`: decodes the end of stream and expects the
/// frames that the decoder has so far to remain.
fn expect_end_of_stream_state(h: &mut Harness<Fake>) {
    assert!(h.decode_multiple(vec![eos()]).is_ok());
    assert!(!h.frames().is_empty());
}

/// Checks the visible size of a frame.
fn assert_size(frame: &VideoFrame, width: i32, height: i32) {
    assert_eq!(frame.visible_rect().width(), width);
    assert_eq!(frame.visible_rect().height(), height);
}

/// `Initialize_Normal`.
#[test]
fn initialize_normal() {
    let mut h = fixture(OffloadState::Normal);
    initialize(&mut h);
}

/// `Initialize_UnsupportedCodec`.
#[test]
fn initialize_unsupported_codec() {
    let mut h = fixture(OffloadState::Normal);
    let config = test_config(
        VideoCodec::VP9,
        VideoCodecProfile::Vp9Profile0,
        NORMAL_SIZE,
        false,
        &[],
    );
    assert!(!h.initialize(&config).is_ok());
}

/// `Initialize_EncryptedConfigFails`.
#[test]
fn initialize_encrypted_config_fails() {
    let mut h = fixture(OffloadState::Normal);
    let config = test_config(
        VideoCodec::AV2,
        VideoCodecProfile::Av2Main42010Ip0,
        NORMAL_SIZE,
        true,
        &[],
    );
    assert!(!h.initialize(&config).is_ok());
}

/// `Reinitialize_Normal`.
#[test]
fn reinitialize_normal() {
    let mut h = fixture(OffloadState::Normal);
    initialize(&mut h);
    reinitialize(&mut h);
}

/// `Reinitialize_AfterDecodeFrame`.
#[test]
fn reinitialize_after_decode_frame() {
    let mut h = fixture(OffloadState::Normal);
    initialize(&mut h);
    expect_decoding_state(&mut h);
    reinitialize(&mut h);
}

/// `Reinitialize_AfterReset`.
#[test]
fn reinitialize_after_reset() {
    let mut h = fixture(OffloadState::Normal);
    initialize(&mut h);
    expect_decoding_state(&mut h);
    h.reset();
    reinitialize(&mut h);
}

/// `DecodeFrame_Normal`.
#[test]
fn decode_frame_normal() {
    let mut h = fixture(OffloadState::Normal);
    initialize(&mut h);

    // Simulate decoding a single frame.
    assert!(h.decode_multiple(vec![i_frame()]).is_ok());
    let frames = h.frames();
    assert_eq!(frames.len(), 1);

    let frame = &frames[0];
    assert_eq!(frame.format(), VideoPixelFormat::I420);
    assert_size(frame, NORMAL_SIZE.0, NORMAL_SIZE.1);
}

/// `DecodeFrame_OutOfBandExtraData`: the sequence header comes from the extra
/// data of the configuration, and the buffer has only a keyframe.
#[test]
fn decode_frame_out_of_band_extra_data() {
    let mut h = fixture(OffloadState::Normal);
    let seq_hdr = sequence_header(Sequence::color(320, 240, 8));
    let config = test_config(
        VideoCodec::AV2,
        VideoCodecProfile::Av2Main42010Ip0,
        NORMAL_SIZE,
        false,
        &seq_hdr,
    );
    initialize_with(&mut h, &config);

    // Decode a frame buffer that contains only a keyframe OBU without an in-band
    // sequence header OBU.
    let frame_only_buffer = shared(DecoderBuffer::copy_from(&keyframe()));
    assert!(h.decode_multiple(vec![frame_only_buffer]).is_ok());
    let frames = h.frames();
    assert_eq!(frames.len(), 1);

    let frame = &frames[0];
    assert_eq!(frame.format(), VideoPixelFormat::I420);
    assert_size(frame, NORMAL_SIZE.0, NORMAL_SIZE.1);
}

/// Decodes a monochrome I-frame of `bit_depth` and checks the format of the
/// frame. The U and V planes of a monochrome frame are the same.
fn decode_monochrome(bit_depth: u8, format: VideoPixelFormat) {
    let mut h = fixture(OffloadState::Normal);
    initialize(&mut h);
    let buffer = shared(i_frame_buffer(320, 240, bit_depth, true));
    assert!(h.decode_multiple(vec![buffer]).is_ok());
    let frames = h.frames();
    assert_eq!(frames.len(), 1);

    let frame = &frames[0];
    assert_eq!(frame.format(), format);
    assert_eq!(frame.data(Plane::U), frame.data(Plane::V));
}

/// `DecodeFrame_8bitMono`.
#[test]
fn decode_frame_8bit_mono() {
    decode_monochrome(8, VideoPixelFormat::I420);
}

/// `DecodeFrame_10bitMono`.
#[test]
fn decode_frame_10bit_mono() {
    decode_monochrome(10, VideoPixelFormat::Yuv420P10);
}

/// `DecodeFrame_12bitMono`.
#[test]
fn decode_frame_12bit_mono() {
    decode_monochrome(12, VideoPixelFormat::Yuv420P12);
}

/// `DecodeFrame_SideDataHdrMetadata`.
#[test]
fn decode_frame_side_data_hdr_metadata() {
    let mut h = fixture(OffloadState::Normal);
    initialize(&mut h);

    let mut buffer = i_frame_buffer(320, 240, 8, false);
    let mdcv = SkHdrMasteringDisplayColorVolume {
        primaries: SkColorSpacePrimaries {
            rX: 0.1,
            ..Default::default()
        },
        max_luminance: 1000.0,
        ..Default::default()
    };
    buffer.writable_side_data().hdr_metadata.set_mdcv(mdcv);

    // Simulate decoding a single frame with side data.
    assert!(h.decode_multiple(vec![shared(buffer)]).is_ok());
    let frames = h.frames();
    assert_eq!(frames.len(), 1);
    let metadata = frames[0].hdr_metadata();
    assert!(metadata.has_mdcv());
    let Some(got) = metadata.get_mdcv() else {
        panic!("the frame has no MDCV metadata");
    };
    assert_eq!(got.primaries.rX, 0.1);
    assert_eq!(got.max_luminance, 1000.0);

    // Now decode an EOS buffer. This should not crash and should correctly drain
    // any remaining frames.
    h.clear_frames();
    assert!(h.decode_multiple(vec![eos()]).is_ok());
}

/// `DecodeFrame_LargerWidth`: decodes the I-frame and then a frame with a larger
/// size, and checks that the output size follows the stream.
#[test]
fn decode_frame_larger_width() {
    let mut h = fixture(OffloadState::Normal);
    initialize(&mut h);

    let second = shared(i_frame_buffer(1280, 720, 8, false));
    assert!(h.decode_multiple(vec![i_frame(), second, eos()]).is_ok());
    let frames = h.frames();
    assert_eq!(frames.len(), 2);
    assert_size(&frames[0], NORMAL_SIZE.0, NORMAL_SIZE.1);
    assert_size(&frames[1], 1280, 720);
}

/// `DecodeFrame_Error`: invalid OBU data is a decoder error.
#[test]
fn decode_frame_error() {
    let mut h = fixture(OffloadState::Normal);
    initialize(&mut h);
    let invalid = shared(DecoderBuffer::copy_from(&[0xff, 0xff, 0xff, 0xff]));
    assert!(!h.decode_multiple(vec![invalid]).is_ok());
}

/// `DecodeFrame_Timestamps`: each frame has the timestamp of its input.
#[test]
fn decode_frame_timestamps() {
    let mut h = fixture(OffloadState::Normal);
    initialize(&mut h);

    let mut first = i_frame_buffer(320, 240, 8, false);
    first.set_timestamp(TimeDelta::from_micros(10_000));
    let mut second = i_frame_buffer(320, 240, 8, false);
    second.set_timestamp(TimeDelta::from_micros(40_000));

    assert!(h
        .decode_multiple(vec![shared(first), shared(second), eos()])
        .is_ok());
    let frames = h.frames();
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0].timestamp(), TimeDelta::from_micros(10_000));
    assert_eq!(frames[1].timestamp(), TimeDelta::from_micros(40_000));
}

/// `DecodeFrame_MissingTimestampFails`: an input without a timestamp fails, and
/// gives no frame.
#[test]
fn decode_frame_missing_timestamp_fails() {
    let mut h = fixture(OffloadState::Normal);
    initialize(&mut h);

    let mut buffer = i_frame_buffer(320, 240, 8, false);
    buffer.set_timestamp(NO_TIMESTAMP);
    assert!(!h.decode_multiple(vec![shared(buffer)]).is_ok());
    assert!(h.frames().is_empty());
}

/// `Reset_Initialized`.
#[test]
fn reset_initialized() {
    let mut h = fixture(OffloadState::Normal);
    initialize(&mut h);
    h.reset();
}

/// `Reset_Decoding`.
#[test]
fn reset_decoding() {
    let mut h = fixture(OffloadState::Normal);
    initialize(&mut h);
    expect_decoding_state(&mut h);
    h.reset();
}

/// `Reset_EndOfStream`.
#[test]
fn reset_end_of_stream() {
    let mut h = fixture(OffloadState::Normal);
    initialize(&mut h);
    expect_decoding_state(&mut h);
    expect_end_of_stream_state(&mut h);
    h.reset();
}

/// `Destroy_Initialized`.
#[test]
fn destroy_initialized() {
    let mut h = fixture(OffloadState::Normal);
    initialize(&mut h);
    h.destroy();
}

/// `Destroy_Decoding`.
#[test]
fn destroy_decoding() {
    let mut h = fixture(OffloadState::Normal);
    initialize(&mut h);
    expect_decoding_state(&mut h);
    h.destroy();
}

/// `Destroy_EndOfStream`.
#[test]
fn destroy_end_of_stream() {
    let mut h = fixture(OffloadState::Normal);
    initialize(&mut h);
    expect_decoding_state(&mut h);
    expect_end_of_stream_state(&mut h);
    h.destroy();
}

/// `OffloadingDav2dVideoDecoder`: the helper wraps an offloaded decoder for AV2
/// content from width 0, and it has the decoder type of dav2d.
#[test]
fn offloading_helper_wraps_an_av2_dav2d_decoder() {
    let queue = TaskQueue::default();
    let offloading = OffloadingDav2dVideoDecoder::new(
        media_log(),
        queue,
        Box::new(NoAgtmParser),
        false,
        CommandLine::from_argv(["chrome"]),
        FakeDav2dLibrary::default(),
    );
    assert_eq!(offloading.min_offloading_width(), 0);
    assert_eq!(offloading.supported_codecs(), [VideoCodec::AV2]);
    assert_eq!(offloading.get_decoder_type(), VideoDecoderType::Dav2d);
}

/// Dropping the decoder closes its context, as the C++ destructor does.
#[test]
fn drop_closes_the_context() {
    let library = FakeDav2dLibrary::default();
    let closed = Rc::clone(&library.closed);
    let mut h = fixture_with(OffloadState::Normal, library);
    initialize(&mut h);
    assert_eq!(closed.get(), 0);
    h.destroy();
    assert_eq!(closed.get(), 1);
}
