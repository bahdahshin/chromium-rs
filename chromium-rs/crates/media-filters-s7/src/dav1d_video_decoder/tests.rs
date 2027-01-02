// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`Dav1dVideoDecoder`] with a fake dav1d library, for the tests of
//! `dav1d_video_decoder_unittest.cc`.
//!
//! The fake reads the fake stream format of `dav_test_support`. Its I-frame
//! is a 320 by 240 keyframe, and stands in for the file `av1-I-frame-320x240`
//! that the C++ fixture reads. No test here checks the pixels of a frame, so
//! the fake frames have none.
//!
//! The hash checks of the pixels, and `DecodeFrame_AgtmMetadata`, are not here.
//! See the list at the end of this module.

use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::command_line::CommandLine;
use chromium_base::task::TaskQueue;
use chromium_mojom::skia::public::mojom::hdr_metadata::SkHdrMasteringDisplayColorVolume;
use chromium_mojom::skia::public::mojom::skcolorspace_primaries::SkColorSpacePrimaries;
use media_base_s10::frame_buffer_pool::FrameBufferPool;
use media_base_s3::video_codecs::{VideoCodec, VideoCodecProfile};
use media_base_s4::video_types::VideoPixelFormat;
use media_base_s5::decoder::VideoDecoderType;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s7::video_frame::{Plane, VideoFrame};

use super::*;
use crate::dav_test_support::{
    iframe, media_log, parse_obus, test_config, FakePicture, Harness, NoAgtmParser, Sequence,
    EINVAL, LARGE_SIZE, NORMAL_SIZE,
};

/// A picture that the fake library has decoded and not returned yet.
struct PendingPicture {
    timestamp_micros: i64,
    sequence: Sequence,
}

/// The context of the fake dav1d library.
pub struct FakeDav1dContext {
    /// The sequence of the stream so far, from its sequence headers.
    sequence: Option<Sequence>,
    pending: VecDeque<PendingPicture>,
    pool: Option<Arc<FrameBufferPool>>,
}

/// A fake of the dav1d library. Each keyframe gives one picture, with the
/// timestamp of the input that it came from. Data that is not a fake stream is
/// an error.
#[derive(Default)]
pub struct FakeDav1dLibrary {
    /// The number of contexts that `dav1d_close` has closed.
    closed: Rc<Cell<usize>>,
}

impl Dav1dLibrary for FakeDav1dLibrary {
    type Context = FakeDav1dContext;
    type Picture = FakePicture;

    /// The alignment that the fake asks for. The C++ `DAV1D_PICTURE_ALIGNMENT`
    /// is in a header that is not in the source tree, and no test here depends
    /// on its value.
    const PICTURE_ALIGNMENT: usize = 64;

    fn open(&mut self, settings: &Dav1dSettings) -> Result<FakeDav1dContext, i32> {
        Ok(FakeDav1dContext {
            sequence: None,
            pending: VecDeque::new(),
            pool: settings.frame_pool.clone(),
        })
    }

    fn flush(&mut self, context: &mut FakeDav1dContext) {
        context.pending.clear();
    }

    fn send_data(&mut self, context: &mut FakeDav1dContext, data: &mut CodecInput) -> SendResult {
        let timestamp_micros = data.timestamp_micros;
        let parsed = parse_obus(&mut context.sequence, data.remaining_bytes());
        // The library takes all of the packet.
        let taken = data.remaining();
        data.offset += taken;
        match parsed {
            Ok(Some(sequence)) => {
                context.pending.push_back(PendingPicture {
                    timestamp_micros,
                    sequence,
                });
                SendResult::Ok
            }
            Ok(None) => SendResult::Ok,
            Err(()) => SendResult::Error(-EINVAL),
        }
    }

    fn close(&mut self, context: FakeDav1dContext) {
        self.closed.set(self.closed.get() + 1);
        drop(context);
    }

    fn get_picture(&mut self, context: &mut FakeDav1dContext) -> GetPictureResult<FakePicture> {
        let Some(pending) = context.pending.pop_front() else {
            return GetPictureResult::Again;
        };
        let mut picture = FakePicture::from_sequence(pending.timestamp_micros, pending.sequence);
        let res = alloc_picture(&mut picture, context.pool.as_ref(), Self::PICTURE_ALIGNMENT);
        if res < 0 {
            return GetPictureResult::Error(res);
        }
        GetPictureResult::Picture(picture)
    }
}

/// Wraps a buffer in the `Arc` that the decoder takes.
#[allow(clippy::arc_with_non_send_sync)]
fn shared(buffer: DecoderBuffer) -> Arc<DecoderBuffer> {
    Arc::new(buffer)
}

/// The end-of-stream buffer, `CreateEOSBuffer()`.
fn eos() -> Arc<DecoderBuffer> {
    shared(DecoderBuffer::create_eos_buffer(None))
}

/// The I-frame of the C++ fixture, as a buffer of the fake stream.
fn i_frame() -> Arc<DecoderBuffer> {
    shared(i_frame_buffer(320, 240, 8, false))
}

/// A sequence header and a keyframe of the fake stream, as a buffer. The
/// monochrome frames of the C++ tests are the same with `monochrome` set.
fn i_frame_buffer(width: u16, height: u16, bit_depth: u8, monochrome: bool) -> DecoderBuffer {
    DecoderBuffer::copy_from(&iframe(Sequence {
        width,
        height,
        bit_depth,
        monochrome,
    }))
}

/// Checks the visible size of a frame.
fn assert_size(frame: &VideoFrame, width: i32, height: i32) {
    assert_eq!(frame.visible_rect().width(), width);
    assert_eq!(frame.visible_rect().height(), height);
}

/// `TestVideoConfig::Normal(kAV1)`.
fn normal_config() -> VideoDecoderConfig {
    test_config(
        VideoCodec::AV1,
        VideoCodecProfile::Av1ProfileMain,
        NORMAL_SIZE,
        false,
        &[],
    )
}

/// `TestVideoConfig::Large(kAV1)`.
fn large_config() -> VideoDecoderConfig {
    test_config(
        VideoCodec::AV1,
        VideoCodecProfile::Av1ProfileMain,
        LARGE_SIZE,
        false,
        &[],
    )
}

fn fixture() -> Harness<Dav1dVideoDecoder<FakeDav1dLibrary>> {
    fixture_with(FakeDav1dLibrary::default())
}

fn fixture_with(library: FakeDav1dLibrary) -> Harness<Dav1dVideoDecoder<FakeDav1dLibrary>> {
    let queue = TaskQueue::default();
    let decoder = Dav1dVideoDecoder::new(
        media_log(),
        OffloadState::Normal,
        queue.clone(),
        Box::new(NoAgtmParser),
        false,
        CommandLine::from_argv(["chrome"]),
        library,
    );
    Harness::new(queue, decoder)
}

/// `InitializeWithConfig`: the initialization must succeed.
fn initialize_with(
    h: &mut Harness<Dav1dVideoDecoder<FakeDav1dLibrary>>,
    config: &VideoDecoderConfig,
) {
    assert!(h.initialize(config).is_ok());
}

/// `Initialize()`.
fn initialize(h: &mut Harness<Dav1dVideoDecoder<FakeDav1dLibrary>>) {
    initialize_with(h, &normal_config());
}

/// `Reinitialize()`.
fn reinitialize(h: &mut Harness<Dav1dVideoDecoder<FakeDav1dLibrary>>) {
    initialize_with(h, &large_config());
}

/// `ExpectDecodingState()`: decodes the I-frame and expects one frame.
fn expect_decoding_state(h: &mut Harness<Dav1dVideoDecoder<FakeDav1dLibrary>>) {
    assert!(h.decode_multiple(vec![i_frame()]).is_ok());
    assert_eq!(h.frames().len(), 1);
}

/// `ExpectEndOfStreamState()`: decodes the end of stream and expects the
/// frames that the decoder has so far to remain.
fn expect_end_of_stream_state(h: &mut Harness<Dav1dVideoDecoder<FakeDav1dLibrary>>) {
    assert!(h.decode_multiple(vec![eos()]).is_ok());
    assert!(!h.frames().is_empty());
}

/// `Initialize_Normal`.
#[test]
fn initialize_normal() {
    let mut h = fixture();
    initialize(&mut h);
}

/// `Reinitialize_Normal`.
#[test]
fn reinitialize_normal() {
    let mut h = fixture();
    initialize(&mut h);
    reinitialize(&mut h);
}

/// `Reinitialize_AfterDecodeFrame`.
#[test]
fn reinitialize_after_decode_frame() {
    let mut h = fixture();
    initialize(&mut h);
    expect_decoding_state(&mut h);
    reinitialize(&mut h);
}

/// `Reinitialize_AfterReset`.
#[test]
fn reinitialize_after_reset() {
    let mut h = fixture();
    initialize(&mut h);
    expect_decoding_state(&mut h);
    h.reset();
    reinitialize(&mut h);
}

/// `DecodeFrame_SideDataHdrMetadata`.
#[test]
fn decode_frame_side_data_hdr_metadata() {
    let mut h = fixture();
    initialize(&mut h);

    let mut buffer = DecoderBuffer::copy_from(&iframe(Sequence::color(320, 240, 8)));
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

/// `Reset_Initialized`.
#[test]
fn reset_initialized() {
    let mut h = fixture();
    initialize(&mut h);
    h.reset();
}

/// `Reset_Decoding`.
#[test]
fn reset_decoding() {
    let mut h = fixture();
    initialize(&mut h);
    expect_decoding_state(&mut h);
    h.reset();
}

/// `Reset_EndOfStream`.
#[test]
fn reset_end_of_stream() {
    let mut h = fixture();
    initialize(&mut h);
    expect_decoding_state(&mut h);
    expect_end_of_stream_state(&mut h);
    h.reset();
}

/// `Destroy_Initialized`.
#[test]
fn destroy_initialized() {
    let mut h = fixture();
    initialize(&mut h);
    h.destroy();
}

/// `Destroy_Decoding`.
#[test]
fn destroy_decoding() {
    let mut h = fixture();
    initialize(&mut h);
    expect_decoding_state(&mut h);
    h.destroy();
}

/// `Destroy_EndOfStream`.
#[test]
fn destroy_end_of_stream() {
    let mut h = fixture();
    initialize(&mut h);
    expect_decoding_state(&mut h);
    expect_end_of_stream_state(&mut h);
    h.destroy();
}

/// `FrameValidAfterPoolDestruction`: a frame stays valid after the decoder and
/// its pool are destroyed, and its memory can be written.
#[test]
fn frame_valid_after_pool_destruction() {
    let mut h = fixture();
    initialize(&mut h);
    let _ = h.decode(i_frame());
    h.destroy();

    let mut frames = h.take_frames();
    assert!(!frames.is_empty());
    let Some(frame) = Rc::get_mut(&mut frames[0]) else {
        panic!("the frame is shared");
    };
    frame.writable_span(Plane::Y).fill(0xff);
}

/// `OffloadingDav1dVideoDecoder`: the helper wraps an offloaded decoder for AV1
/// content from width 0, and it has the decoder type of dav1d.
#[test]
fn offloading_helper_wraps_an_av1_dav1d_decoder() {
    let queue = TaskQueue::default();
    let offloading = OffloadingDav1dVideoDecoder::new(
        media_log(),
        queue,
        Box::new(NoAgtmParser),
        false,
        CommandLine::from_argv(["chrome"]),
        FakeDav1dLibrary::default(),
    );
    assert_eq!(offloading.min_offloading_width(), 0);
    assert_eq!(offloading.supported_codecs(), [VideoCodec::AV1]);
    assert_eq!(offloading.get_decoder_type(), VideoDecoderType::Dav1d);
}

/// `DecodeFrame_Normal`, without the hash of the pixels (see the list below).
#[test]
fn decode_frame_normal() {
    let mut h = fixture();
    initialize(&mut h);

    // Simulate decoding a single frame.
    assert!(h.decode_multiple(vec![i_frame()]).is_ok());
    let frames = h.frames();
    assert_eq!(frames.len(), 1);

    let frame = &frames[0];
    assert_eq!(frame.format(), VideoPixelFormat::I420);
    assert_size(frame, NORMAL_SIZE.0, NORMAL_SIZE.1);
}

/// Decodes a monochrome I-frame of `bit_depth`, and checks the format of the
/// frame and that its U and V planes are the same. The hash is not checked.
fn decode_monochrome(bit_depth: u8, format: VideoPixelFormat) {
    let mut h = fixture();
    initialize(&mut h);
    let buffer = shared(i_frame_buffer(320, 240, bit_depth, true));
    assert!(h.decode_multiple(vec![buffer]).is_ok());
    let frames = h.frames();
    assert_eq!(frames.len(), 1);

    let frame = &frames[0];
    assert_eq!(frame.format(), format);
    assert_eq!(frame.data(Plane::U), frame.data(Plane::V));
}

/// `DecodeFrame_8bitMono`, without the hash of the pixels.
#[test]
fn decode_frame_8bit_mono() {
    decode_monochrome(8, VideoPixelFormat::I420);
}

/// `DecodeFrame_10bitMono`, without the hash of the pixels.
#[test]
fn decode_frame_10bit_mono() {
    decode_monochrome(10, VideoPixelFormat::Yuv420P10);
}

/// `DecodeFrame_12bitMono`, without the hash of the pixels.
#[test]
fn decode_frame_12bit_mono() {
    decode_monochrome(12, VideoPixelFormat::Yuv420P12);
}

/// `DecodeFrame_LargerWidth`: decodes the I-frame and then a frame of 1280 by
/// 720, and checks that the output size follows the stream.
#[test]
fn decode_frame_larger_width() {
    let mut h = fixture();
    initialize(&mut h);

    let second = shared(i_frame_buffer(1280, 720, 8, false));
    assert!(h.decode_multiple(vec![i_frame(), second, eos()]).is_ok());
    let frames = h.frames();
    assert_eq!(frames.len(), 2);
    assert_size(&frames[0], NORMAL_SIZE.0, NORMAL_SIZE.1);
    assert_size(&frames[1], 1280, 720);
}

/// `DecodeFrame_Error`: data that is not an AV1 stream is a decoder error. The
/// bytes are the start of a VP9 frame, which the fake library rejects.
#[test]
fn decode_frame_error() {
    let mut h = fixture();
    initialize(&mut h);
    let not_av1 = shared(DecoderBuffer::copy_from(&[0x82, 0x49, 0x83, 0x42, 0x00]));
    assert!(!h.decode_multiple(vec![not_av1]).is_ok());
}

/// Dropping the decoder closes its context, as the C++ destructor does.
#[test]
fn drop_closes_the_context() {
    let library = FakeDav1dLibrary::default();
    let closed = Rc::clone(&library.closed);
    let mut h = fixture_with(library);
    initialize(&mut h);
    assert_eq!(closed.get(), 0);
    h.destroy();
    assert_eq!(closed.get(), 1);
}

// The tests of `dav1d_video_decoder_unittest.cc` that are not here:
// - `DecodeFrame_AgtmMetadata` reads `av1-I-frame-320x240-agtm`, and checks the
//   AGTM metadata that Skia's parser gives the frame of that bitstream. The fake
//   stream carries no AGTM data.
// The hash checks of `DecodeFrame_Normal`, `DecodeFrame_8bitMono`,
// `DecodeFrame_10bitMono` and `DecodeFrame_12bitMono` are not here. They compare
// the pixels of the frames that the real library decodes from
// `av1-I-frame-320x240` and `av1-monochrome-I-frame-320x240-{8,10,12}bpp`, which
// are not in the source tree. The format and size checks of those tests are here.
// The fixtures decode a synthetic I-frame of the fake stream format, not
// `av1-I-frame-320x240`, which the C++ fixture reads for every test.
