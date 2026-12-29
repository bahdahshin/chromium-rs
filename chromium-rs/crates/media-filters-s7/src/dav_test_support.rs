// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test support for the dav1d and dav2d decoders: a decoder configuration like
//! `TestVideoConfig`, a fake stream format that the fake codec libraries
//! decode, a picture of a fake codec library, and a harness that drives a
//! decoder the way the C++ fixtures do.
//!
//! The fake stream format replaces the bitstreams of the C++ tests. A stream is
//! a list of OBUs, as in AV2: a sequence header (type 1) with the bit depth,
//! the monochrome flag and the size, and a keyframe (type 4) that decodes to a
//! picture of the current sequence. Any other byte is an error, as the real
//! library rejects data it does not know.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::task::TaskQueue;
use chromium_mojom::skia::public::mojom::hdr_metadata::SkHdrAdaptiveGlobalToneMap;
use media_base_s2::encryption_scheme::EncryptionScheme;
use media_base_s2::video_transformation::{VideoRotation, VideoTransformation};
use media_base_s3::video_codecs::{VideoCodec, VideoCodecProfile};
use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::video_decoder_config::{AlphaMode, VideoDecoderConfig};
use media_base_s6::decoder_status::{DecoderStatus, DecoderStatusCodes};
use media_base_s6::media_util::null_media_log;
use media_base_s7::video_frame::VideoFrame;
use media_base_s8::video_decoder::VideoDecoder;
use media_filters_s3::davxd_video_decoder_base::{
    DavXdPicture, FrameBufferData, ItuT35Payload, PictureLayout,
};
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s5::hdr_metadata::SkHdrAgtmParser;

use crate::dav_common::{CodecPicture, ColorDescription, PixelLayout};

/// `TestVideoConfig::kNormalSize`.
pub const NORMAL_SIZE: (i32, i32) = (320, 240);

/// `TestVideoConfig::kLargeSize`.
pub const LARGE_SIZE: (i32, i32) = (640, 480);

/// `EINVAL` of Linux, which the codec libraries return as `-EINVAL` for data
/// they reject.
pub const EINVAL: i32 = 22;

/// An unencrypted config with no rotation and the JPEG color space, as
/// `TestVideoConfig` builds it.
pub fn test_config(
    codec: VideoCodec,
    profile: VideoCodecProfile,
    size: (i32, i32),
    encrypted: bool,
    extra_data: &[u8],
) -> VideoDecoderConfig {
    let coded_size = Size::new(size.0, size.1);
    VideoDecoderConfig::new(
        codec,
        profile,
        AlphaMode::IsOpaque,
        VideoColorSpace::jpeg(),
        VideoTransformation {
            rotation: VideoRotation::Rotate0,
            ..Default::default()
        },
        coded_size,
        Rect::new(coded_size.width(), coded_size.height()),
        coded_size,
        extra_data,
        if encrypted {
            EncryptionScheme::Cenc
        } else {
            EncryptionScheme::Unencrypted
        },
    )
}

/// The SkHdrAgtmParser that parses nothing: the tests here have no AGTM data.
pub struct NoAgtmParser;

impl SkHdrAgtmParser for NoAgtmParser {
    fn parse(&self, _data: &[u8]) -> Option<SkHdrAdaptiveGlobalToneMap> {
        None
    }

    fn default_hdr_reference_white(&self) -> f32 {
        203.0
    }
}

/// The OBU type of a sequence header in the fake stream.
pub const SEQUENCE_HEADER_OBU: u8 = 1;

/// The OBU type of a keyframe in the fake stream.
pub const KEYFRAME_OBU: u8 = 4;

/// The sequence of a fake stream: what a keyframe decodes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sequence {
    pub width: u16,
    pub height: u16,
    pub bit_depth: u8,
    pub monochrome: bool,
}

impl Sequence {
    /// A sequence of `width` by `height` with the given bit depth, which is
    /// 8, 10 or 12, and in color.
    pub fn color(width: u16, height: u16, bit_depth: u8) -> Self {
        Self {
            width,
            height,
            bit_depth,
            monochrome: false,
        }
    }
}

/// The sequence header OBU of `sequence`: the type, the bit depth, the
/// monochrome flag, then the width and the height as big-endian values.
pub fn sequence_header(sequence: Sequence) -> Vec<u8> {
    let [width_hi, width_lo] = sequence.width.to_be_bytes();
    let [height_hi, height_lo] = sequence.height.to_be_bytes();
    vec![
        SEQUENCE_HEADER_OBU,
        sequence.bit_depth,
        u8::from(sequence.monochrome),
        width_hi,
        width_lo,
        height_hi,
        height_lo,
    ]
}

/// A keyframe OBU. It decodes to a picture of the current sequence.
pub fn keyframe() -> Vec<u8> {
    vec![KEYFRAME_OBU]
}

/// A keyframe with its sequence header in front, as an intra frame of the
/// fake stream.
pub fn iframe(sequence: Sequence) -> Vec<u8> {
    let mut bytes = sequence_header(sequence);
    bytes.extend(keyframe());
    bytes
}

/// Parses the OBUs of `data`. A sequence header sets `sequence`, which the
/// stream keeps for the next call. Returns the sequence of the keyframe in
/// `data`, if there is one, or an error for data that is not a fake stream.
pub fn parse_obus(sequence: &mut Option<Sequence>, data: &[u8]) -> Result<Option<Sequence>, ()> {
    let mut output = None;
    let mut pos = 0;
    while let Some(&obu) = data.get(pos) {
        match obu {
            SEQUENCE_HEADER_OBU => {
                let body = data.get(pos + 1..pos + 7).ok_or(())?;
                *sequence = Some(Sequence {
                    bit_depth: body[0],
                    monochrome: body[1] != 0,
                    width: u16::from_be_bytes([body[2], body[3]]),
                    height: u16::from_be_bytes([body[4], body[5]]),
                });
                pos += 7;
            }
            KEYFRAME_OBU => {
                output = Some(sequence.ok_or(())?);
                pos += 1;
            }
            _ => return Err(()),
        }
    }
    Ok(output)
}

/// A picture of a fake codec library. Its memory comes from the allocation
/// callback of the decoder, as it does from the real library.
pub struct FakePicture {
    timestamp_micros: i64,
    width: i32,
    height: i32,
    bit_depth: i32,
    layout: PixelLayout,
    picture_layout: Option<PictureLayout>,
    allocator_data: Option<Box<FrameBufferData>>,
}

impl FakePicture {
    /// The picture of a keyframe of `sequence`, with the timestamp that the
    /// library gives it.
    pub fn from_sequence(timestamp_micros: i64, sequence: Sequence) -> Self {
        Self {
            timestamp_micros,
            width: i32::from(sequence.width),
            height: i32::from(sequence.height),
            bit_depth: i32::from(sequence.bit_depth),
            layout: if sequence.monochrome {
                PixelLayout::I400
            } else {
                PixelLayout::I420
            },
            picture_layout: None,
            allocator_data: None,
        }
    }
}

impl DavXdPicture for FakePicture {
    fn width(&self) -> i32 {
        self.width
    }

    fn height(&self) -> i32 {
        self.height
    }

    fn bit_depth(&self) -> i32 {
        self.bit_depth
    }

    fn timestamp_micros(&self) -> i64 {
        self.timestamp_micros
    }

    fn itut_t35(&self) -> Vec<ItuT35Payload<'_>> {
        Vec::new()
    }

    fn allocator_data(&self) -> Option<&FrameBufferData> {
        self.allocator_data.as_deref()
    }

    fn set_layout(&mut self, layout: PictureLayout) {
        self.picture_layout = Some(layout);
    }

    fn set_allocator_data(&mut self, data: Option<Box<FrameBufferData>>) {
        self.allocator_data = data;
    }

    fn take_allocator_data(&mut self) -> Option<Box<FrameBufferData>> {
        self.allocator_data.take()
    }
}

impl CodecPicture for FakePicture {
    fn layout(&self) -> Option<PixelLayout> {
        Some(self.layout)
    }

    fn color_description(&self) -> Option<ColorDescription> {
        None
    }

    fn set_timestamp_micros(&mut self, timestamp: i64) {
        self.timestamp_micros = timestamp;
    }
}

/// The decoded frames that the output callback received.
pub type Frames = Rc<RefCell<Vec<Rc<VideoFrame>>>>;

/// Drives a decoder the way the C++ fixtures do: each call runs the task queue
/// until it is idle, and the decoder is dropped by [`Harness::destroy`].
pub struct Harness<D: VideoDecoder> {
    queue: TaskQueue,
    decoder: Option<D>,
    frames: Frames,
}

/// The status that a callback stored, or `None` if it did not run.
type StatusSlot = Rc<RefCell<Option<DecoderStatus>>>;

impl<D: VideoDecoder> Harness<D> {
    /// The fixture with `decoder` and its queue.
    pub fn new(queue: TaskQueue, decoder: D) -> Self {
        Self {
            queue,
            decoder: Some(decoder),
            frames: Rc::new(RefCell::new(Vec::new())),
        }
    }

    fn decoder(&mut self) -> &mut D {
        match self.decoder.as_mut() {
            Some(decoder) => decoder,
            None => panic!("the decoder was destroyed"),
        }
    }

    /// `InitializeWithConfigWithResult`: initializes with low delay and returns
    /// the status that `init_cb` received.
    pub fn initialize(&mut self, config: &VideoDecoderConfig) -> DecoderStatus {
        let slot: StatusSlot = Rc::new(RefCell::new(None));
        let init_slot = Rc::clone(&slot);
        let frames = Rc::clone(&self.frames);
        let output_cb = Rc::new(move |frame: Rc<VideoFrame>| {
            frames.borrow_mut().push(frame);
        });
        let waiting_cb = Rc::new(|_reason| {});
        self.decoder().initialize(
            config,
            true,
            None,
            Box::new(move |status| *init_slot.borrow_mut() = Some(status)),
            output_cb,
            waiting_cb,
        );
        self.queue.run_until_idle();
        take_status(&slot, "init_cb")
    }

    /// `Decode`: decodes one buffer and returns the status that `decode_cb`
    /// received.
    pub fn decode(&mut self, buffer: Arc<DecoderBuffer>) -> DecoderStatus {
        let slot: StatusSlot = Rc::new(RefCell::new(None));
        let decode_slot = Rc::clone(&slot);
        self.decoder().decode(
            buffer,
            Box::new(move |status| *decode_slot.borrow_mut() = Some(status)),
        );
        self.queue.run_until_idle();
        take_status(&slot, "decode_cb")
    }

    /// `DecodeMultipleFrames`: decodes the buffers in order. Stops at the
    /// first status that is not OK, and returns it. Otherwise returns OK.
    pub fn decode_multiple(&mut self, buffers: Vec<Arc<DecoderBuffer>>) -> DecoderStatus {
        let mut status = DecoderStatus::from_code(DecoderStatusCodes::Ok);
        for buffer in buffers {
            status = self.decode(buffer);
            if !status.is_ok() {
                return status;
            }
        }
        status
    }

    /// `Reset`: resets the decoder and checks that the closure ran.
    pub fn reset(&mut self) {
        let ran = Rc::new(Cell::new(false));
        let ran_cb = Rc::clone(&ran);
        self.decoder().reset(Box::new(move || ran_cb.set(true)));
        self.queue.run_until_idle();
        assert!(ran.get(), "the reset closure did not run");
    }

    /// `Destroy`: drops the decoder and runs the task queue until it is idle.
    pub fn destroy(&mut self) {
        self.decoder = None;
        self.queue.run_until_idle();
    }

    /// The frames that the output callback has received, in order.
    pub fn frames(&self) -> Vec<Rc<VideoFrame>> {
        self.frames.borrow().clone()
    }

    /// Takes the frames that the output callback has received, in order.
    pub fn take_frames(&self) -> Vec<Rc<VideoFrame>> {
        std::mem::take(&mut *self.frames.borrow_mut())
    }

    /// Forgets the frames that the output callback has received.
    pub fn clear_frames(&self) {
        self.frames.borrow_mut().clear();
    }
}

/// The status that a callback stored. The callback must have run.
fn take_status(slot: &StatusSlot, name: &str) -> DecoderStatus {
    match slot.borrow_mut().take() {
        Some(status) => status,
        None => panic!("{name} did not run"),
    }
}

/// The media log that the decoders take, as `NullMediaLog` in C++.
pub fn media_log() -> Box<media_base_s6::media_log::MediaLog> {
    Box::new(null_media_log())
}
