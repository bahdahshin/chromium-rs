// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `media/gpu/accelerated_video_decoder.h`: the interface of the decoders that
//! use a hardware accelerator.

use std::rc::Rc;

use media_base_s3::video_codecs::VideoCodecProfile;
use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s4::video_types::VideoChromaSampling;
use media_base_s5::decoder_buffer::DecoderBuffer;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

/// `AcceleratedVideoDecoder::kVPxMaxNumOfSizeChangeFailures`. About 3 seconds of
/// 30 fps video. A decoder can drop this many frames while it waits for a new
/// key frame; more than that is a decode error.
pub const K_VPX_MAX_NUM_OF_SIZE_CHANGE_FAILURES: usize = 75;

/// `AcceleratedVideoDecoder::DecodeResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeResult {
    /// Error while decoding.
    DecodeError,
    /// The stream configuration changed (profile, coded size, bit depth or
    /// colour space). The client may need to reallocate its resources.
    ConfigChange,
    /// More stream data is needed to proceed.
    RanOutOfStreamData,
    /// Waiting for the client to free up output surfaces.
    RanOutOfSurfaces,
    /// The accelerator needs more data (a new key, or freed hardware
    /// resources) before decoding can resume.
    TryAgain,
}

/// `AcceleratedVideoDecoder`. The concrete decoders implement it.
pub trait AcceleratedVideoDecoder {
    /// Sets the buffer as the current source of encoded stream data. Pictures
    /// produced from this call get the stream `id`.
    fn set_stream(&mut self, id: i32, decoder_buffer: Rc<DecoderBuffer>);

    /// Flushes the decoder state and outputs all decoded surfaces. Returns
    /// false on failure.
    #[must_use]
    fn flush(&mut self) -> bool;

    /// Pauses decoding and discards the remaining input and output, without
    /// flushing the decoder state, so that playback can resume later.
    fn reset(&mut self);

    /// Decodes more of the stream, returning decoded frames asynchronously.
    /// Returns when more stream is needed, when surfaces run out, when a new
    /// set is needed, or on error.
    #[must_use]
    fn decode(&mut self) -> DecodeResult;

    /// The coded size, to be used after [`DecodeResult::ConfigChange`].
    fn get_pic_size(&self) -> Size;

    fn get_visible_rect(&self) -> Rect;

    fn get_profile(&self) -> VideoCodecProfile;

    fn get_bit_depth(&self) -> u8;

    fn get_chroma_sampling(&self) -> VideoChromaSampling;

    /// The colour space from the in-band metadata or the stream configuration.
    /// The two can differ, depending on the decoder's preference.
    fn get_video_color_space(&self) -> VideoColorSpace;

    /// The number of pictures the client should be ready to provide. Up to
    /// [`AcceleratedVideoDecoder::get_num_reference_frames`] of them may be
    /// needed for internal decoding.
    fn get_required_num_of_pictures(&self) -> usize;

    fn get_num_reference_frames(&self) -> usize;
}
