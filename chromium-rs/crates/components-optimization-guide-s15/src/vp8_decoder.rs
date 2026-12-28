// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/vp8_decoder.h` and `vp8_decoder.cc`.
//!
//! `VP8Decoder` parses VP8 frames and hands them to a hardware accelerator
//! through the `Vp8Accelerator` trait. Frame headers come from `vp8-parser`,
//! and reference frames from `media-filters-s4`.
//!
//! In C++ the accelerator's pictures are shared `scoped_refptr`s that the
//! decoder fills in before submitting them. Here the decoder fills a picture
//! through `Rc::get_mut`, so the accelerator must not keep a second reference to
//! a picture it returns from `create_vp8_picture`. If it does, the decoder
//! reports a decode error instead of writing into a shared picture.

use std::rc::Rc;

use media_base_s3::video_codecs::VideoCodecProfile;
use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s4::video_types::VideoChromaSampling;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_filters_s4::vp8_picture::VP8Picture;
use media_filters_s4::vp8_reference_frame_vector::{
    Vp8ReferenceFrameVector, NUM_VP8_REFERENCE_BUFFERS,
};
use media_gpu_s1::accelerated_video_decoder::{
    AcceleratedVideoDecoder, DecodeResult, K_VPX_MAX_NUM_OF_SIZE_CHANGE_FAILURES,
};
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;
use vp8_parser::{FrameHeader, Vp8Parser};

/// `kMaxVideoFrames` from `media/base/limits.h`.
const MAX_VIDEO_FRAMES: i32 = media_base_s1::limits::MAX_VIDEO_FRAMES;

/// `VP8Decoder::VP8Accelerator`. The accelerator creates pictures, submits
/// them for decoding and outputs them.
pub trait Vp8Accelerator {
    /// `CreateVP8Picture()`. Returns `None` when no picture is free, and the
    /// decoder then returns `RanOutOfSurfaces`.
    fn create_vp8_picture(&mut self) -> Option<Rc<VP8Picture>>;

    /// `SubmitDecode(pic, reference_frames)`. Returns true on success.
    fn submit_decode(
        &mut self,
        pic: Rc<VP8Picture>,
        reference_frames: &Vp8ReferenceFrameVector,
    ) -> bool;

    /// `OutputPicture(pic)`. Returns true on success.
    fn output_picture(&mut self, pic: Rc<VP8Picture>) -> bool;
}

/// `VP8Decoder::kInvalidId`.
const K_INVALID_ID: i32 = -1;

/// `VP8Decoder::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// After initialization, need a keyframe.
    NeedStreamMetadata,
    /// Ready to decode from any point.
    Decoding,
    /// After `reset()`, need a resume point.
    AfterReset,
    /// Error in decode, can't continue.
    Error,
}

/// `media::VP8Decoder`.
pub struct Vp8Decoder {
    state: State,
    /// Most recent call to `set_stream()`.
    decoder_buffer: Option<Rc<DecoderBuffer>>,
    parser: Vp8Parser,
    curr_frame_hdr: Option<Box<FrameHeader>>,
    ref_frames: Vp8ReferenceFrameVector,
    /// Current stream buffer id. It is given to the pictures decoded from it.
    stream_id: i32,
    last_decoded_stream_id: i32,
    size_change_failure_counter: usize,
    /// The part of the stream that is still to be decoded. `None` is empty.
    curr_frame: Option<Rc<DecoderBuffer>>,
    pic_size: Size,
    horizontal_scale: u8,
    vertical_scale: u8,
    accelerator: Box<dyn Vp8Accelerator>,
    /// Color space provided by the container.
    container_color_space: VideoColorSpace,
}

impl Vp8Decoder {
    /// `VP8Decoder(accelerator, container_color_space)`. The C++ default for
    /// the color space is `VideoColorSpace()`, which here is
    /// `VideoColorSpace::default()`.
    pub fn new(
        accelerator: Box<dyn Vp8Accelerator>,
        container_color_space: VideoColorSpace,
    ) -> Self {
        Vp8Decoder {
            state: State::NeedStreamMetadata,
            decoder_buffer: None,
            parser: Vp8Parser::new(),
            curr_frame_hdr: None,
            ref_frames: Vp8ReferenceFrameVector::new(),
            stream_id: K_INVALID_ID,
            last_decoded_stream_id: K_INVALID_ID,
            size_change_failure_counter: 0,
            curr_frame: None,
            pic_size: Size::default(),
            horizontal_scale: 0,
            vertical_scale: 0,
            accelerator,
            container_color_space,
        }
    }

    /// `DecodeAndOutputCurrentFrame(pic)`.
    fn decode_and_output_current_frame(&mut self, mut pic: Rc<VP8Picture>) -> bool {
        if self.pic_size.is_empty() {
            return false;
        }
        let Some(mut curr_frame_hdr) = self.curr_frame_hdr.take() else {
            return false;
        };
        let Some(pic_mut) = Rc::get_mut(&mut pic) else {
            return false;
        };

        pic_mut.set_visible_rect(Rect::from_size(self.pic_size));
        pic_mut.set_bitstream_id(self.stream_id);
        if self.container_color_space.is_specified() {
            pic_mut.set_colorspace(self.container_color_space);
        } else {
            pic_mut.set_colorspace(VideoColorSpace::rec601());
        }
        // VP8 doesn't support bitstream level HDR metadata.
        pic_mut.set_dynamic_hdr_metadata_from_buffer(self.decoder_buffer.as_deref());

        if curr_frame_hdr.is_keyframe() {
            self.horizontal_scale = curr_frame_hdr.horizontal_scale;
            self.vertical_scale = curr_frame_hdr.vertical_scale;
        } else {
            // Populate fields from decoder state instead.
            curr_frame_hdr.width = self.pic_size.width() as u16;
            curr_frame_hdr.height = self.pic_size.height() as u16;
            curr_frame_hdr.horizontal_scale = self.horizontal_scale;
            curr_frame_hdr.vertical_scale = self.vertical_scale;
        }

        let show_frame = curr_frame_hdr.show_frame;
        pic_mut.frame_hdr = curr_frame_hdr;

        if !self
            .accelerator
            .submit_decode(pic.clone(), &self.ref_frames)
        {
            return false;
        }
        if show_frame && !self.accelerator.output_picture(pic.clone()) {
            return false;
        }
        self.ref_frames.refresh(pic);
        self.curr_frame = None;
        true
    }
}

impl AcceleratedVideoDecoder for Vp8Decoder {
    fn set_stream(&mut self, id: i32, decoder_buffer: Rc<DecoderBuffer>) {
        self.curr_frame = None;
        if decoder_buffer.decrypt_config().is_some() {
            // Encrypted streams are not implemented, as in the C++ decoder.
            self.decoder_buffer = Some(decoder_buffer);
            self.state = State::Error;
            return;
        }
        self.stream_id = id;
        self.curr_frame = Some(decoder_buffer.clone());
        self.decoder_buffer = Some(decoder_buffer);
    }

    fn flush(&mut self) -> bool {
        self.reset();
        true
    }

    fn reset(&mut self) {
        self.curr_frame_hdr = None;
        self.curr_frame = None;
        self.ref_frames.clear();
        self.decoder_buffer = None;
        if self.state == State::Decoding {
            self.state = State::AfterReset;
        }
    }

    fn decode(&mut self) -> DecodeResult {
        let Some(buffer) = self.curr_frame.clone() else {
            return DecodeResult::RanOutOfStreamData;
        };
        if buffer.size() == 0 {
            return DecodeResult::RanOutOfStreamData;
        }

        if self.curr_frame_hdr.is_none() {
            let frame = buffer.subspan(0, buffer.size());
            match self.parser.parse_frame(frame) {
                Ok(header) => self.curr_frame_hdr = Some(Box::new(header)),
                Err(_) => {
                    self.state = State::Error;
                    return DecodeResult::DecodeError;
                }
            }
        }

        // The stream ids are expected to increase by one, and a gap means that
        // at least one frame was lost.
        let have_skipped_frame = self.last_decoded_stream_id.wrapping_add(1) != self.stream_id
            && self.last_decoded_stream_id != K_INVALID_ID;

        let Some(hdr) = self.curr_frame_hdr.as_deref() else {
            return DecodeResult::DecodeError;
        };
        if hdr.is_keyframe() {
            let new_picture_size = Size::new(i32::from(hdr.width), i32::from(hdr.height));
            if new_picture_size.is_empty() {
                return DecodeResult::DecodeError;
            }
            if new_picture_size != self.pic_size {
                self.pic_size = new_picture_size;
                self.ref_frames.clear();
                self.last_decoded_stream_id = self.stream_id;
                self.size_change_failure_counter = 0;
                return DecodeResult::ConfigChange;
            }
            self.state = State::Decoding;
        } else if self.state != State::Decoding || have_skipped_frame {
            // Only trust the next frame. Otherwise a new keyframe might be
            // missed, so `pic_size` might be stale. Need a resume point.
            if have_skipped_frame {
                self.size_change_failure_counter =
                    self.size_change_failure_counter.saturating_add(1);
                if self.size_change_failure_counter > K_VPX_MAX_NUM_OF_SIZE_CHANGE_FAILURES {
                    self.state = State::Error;
                    return DecodeResult::DecodeError;
                }
            }
            self.curr_frame_hdr = None;
            return DecodeResult::RanOutOfStreamData;
        }

        let Some(pic) = self.accelerator.create_vp8_picture() else {
            return DecodeResult::RanOutOfSurfaces;
        };
        if !self.decode_and_output_current_frame(pic) {
            self.state = State::Error;
            return DecodeResult::DecodeError;
        }

        self.last_decoded_stream_id = self.stream_id;
        self.size_change_failure_counter = 0;
        DecodeResult::RanOutOfStreamData
    }

    fn get_pic_size(&self) -> Size {
        self.pic_size
    }

    fn get_visible_rect(&self) -> Rect {
        Rect::from_size(self.pic_size)
    }

    fn get_profile(&self) -> VideoCodecProfile {
        VideoCodecProfile::Vp8Any
    }

    fn get_bit_depth(&self) -> u8 {
        8
    }

    fn get_chroma_sampling(&self) -> VideoChromaSampling {
        VideoChromaSampling::K420
    }

    fn get_video_color_space(&self) -> VideoColorSpace {
        // The VP8 decoder does not store color space information and does not
        // trigger changes for it.
        VideoColorSpace::default()
    }

    fn get_required_num_of_pictures(&self) -> usize {
        let pics_in_pipeline = (MAX_VIDEO_FRAMES + 1) as usize;
        NUM_VP8_REFERENCE_BUFFERS + pics_in_pipeline
    }

    fn get_num_reference_frames(&self) -> usize {
        // Maximum number of reference frames.
        NUM_VP8_REFERENCE_BUFFERS
    }
}
