// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts that the dav1d and dav2d decoders share in C++: the picture
//! allocation callback, the color description of a picture, the input of the
//! codec library, and the calls that the decoders make on their base class.
//!
//! The base class (`DavXdVideoDecoderBase` of `davxd_video_decoder_base.h`) is
//! not in a crate that this crate can use. The calls that the decoders make on
//! it are the [`DavXdBase`] trait, and the picture memory that the base class
//! allocates is the [`CodecPicture`] trait. The codec libraries are third-party
//! C code, and their bindings are not in this crate.

use std::sync::Arc;

use media_base_s10::frame_buffer_pool::FrameBufferPool;
use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s4::video_color_space::{MatrixID, PrimaryID, TransferID};
use media_base_s4::video_types::VideoChromaSampling;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s6::decoder_status::DecoderStatusCodes;
use media_base_s6::media_log::MediaLog;
use media_filters_s3::davxd_video_decoder_base::{self, DavXdPicture, DavXdVideoDecoderBase};
use ui_gfx_s3::color_space::RangeID;

/// `ENOMEM` of Linux, which the codec libraries return as `-ENOMEM`.
pub const ENOMEM: i32 = 12;

/// `EAGAIN` of Linux, which the codec libraries return as `-EAGAIN`.
pub const EAGAIN: i32 = 11;

/// The pixel layouts that the codec libraries report. The C++ `switch` has no
/// default, so a layout outside these leaves the chroma sampling unknown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelLayout {
    /// Monochrome.
    I400,
    /// 4:2:0.
    I420,
    /// 4:2:2.
    I422,
    /// 4:4:4.
    I444,
}

impl PixelLayout {
    /// The chroma sampling of the layout.
    pub fn chroma_sampling(self) -> VideoChromaSampling {
        match self {
            PixelLayout::I400 => VideoChromaSampling::K400,
            PixelLayout::I420 => VideoChromaSampling::K420,
            PixelLayout::I422 => VideoChromaSampling::K422,
            PixelLayout::I444 => VideoChromaSampling::K444,
        }
    }
}

/// The color description that a picture carries: the sequence header of AV1,
/// or the color description of the bitstream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorDescription {
    pub primaries: PrimaryID,
    pub transfer: TransferID,
    pub matrix: MatrixID,
    /// `color_range`: true for full range.
    pub full_range: bool,
}

impl ColorDescription {
    /// The `VideoColorSpace` of the description, as the C++ decoders build it.
    pub fn to_video_color_space(self) -> VideoColorSpace {
        VideoColorSpace::new(
            self.primaries,
            self.transfer,
            self.matrix,
            if self.full_range {
                RangeID::Full
            } else {
                RangeID::Limited
            },
        )
    }
}

/// A picture of a codec library, with the fields and calls that the dav1d and
/// dav2d decoders use. Every picture is a [`DavXdPicture`] of the base class,
/// which reads its size, bit depth and timestamp.
pub trait CodecPicture: DavXdPicture {
    /// The layout of the picture, or `None` for a layout that the switch does
    /// not handle.
    fn layout(&self) -> Option<PixelLayout>;
    /// The color description, when the bitstream has one.
    fn color_description(&self) -> Option<ColorDescription>;
    /// Sets `m.timestamp`, in microseconds.
    fn set_timestamp_micros(&mut self, timestamp: i64);
    /// `AllocateCustomPicture`: allocates the memory of the picture from
    /// `frame_pool`, for the given chroma sampling and alignment. Returns true
    /// on success. The base class does the allocation.
    fn allocate_custom_picture(
        &mut self,
        alignment: usize,
        chroma_sampling: VideoChromaSampling,
        frame_pool: &Arc<FrameBufferPool>,
    ) -> bool
    where
        Self: Sized,
    {
        davxd_video_decoder_base::allocate_custom_picture(
            self,
            alignment,
            chroma_sampling,
            frame_pool,
        )
    }
    /// `ReleaseCustomPicture`: releases the memory that
    /// [`allocate_custom_picture`](Self::allocate_custom_picture) got. Does
    /// nothing when the picture has none. The base class does the release.
    fn release_custom_picture(&mut self)
    where
        Self: Sized,
    {
        davxd_video_decoder_base::release_custom_picture(self)
    }
}

/// The calls that the dav1d and dav2d decoders make on their base class,
/// `DavXdVideoDecoderBase`.
pub trait DavXdBase {
    /// `frame_pool()`: the pool that picture memory comes from, if set.
    fn frame_pool(&self) -> Option<&Arc<FrameBufferPool>>;
    /// `config().extra_data()`.
    fn extra_data(&self) -> &[u8];
    /// `media_log()`.
    fn media_log(&self) -> &MediaLog;
    /// `RecordBufferMetadata(buffer)`.
    fn record_buffer_metadata(&mut self, buffer: &DecoderBuffer);
    /// `SetErrorStatus(status)`.
    fn set_error_status(&mut self, status: DecoderStatusCodes);
    /// `OutputDecodedPicture(picture, color_space)`. Returns false when the
    /// picture cannot be output.
    fn output_decoded_picture<P: CodecPicture>(
        &mut self,
        picture: &P,
        color_space: &VideoColorSpace,
    ) -> bool;
}

/// `AllocPicture` of the dav1d and dav2d decoders, after the layout is read:
/// maps the layout to the chroma sampling, allocates the picture from the pool
/// with `alignment`, and returns 0 on success or `-ENOMEM` on failure, as the
/// codec libraries expect.
///
/// Without a pool the allocation fails with `-ENOMEM`. The decoder sets the
/// pool before the codec opens, so this does not happen in a decoder.
pub fn alloc_picture_for_layout<P: CodecPicture>(
    p: &mut P,
    alignment: usize,
    frame_pool: Option<&Arc<FrameBufferPool>>,
) -> i32 {
    let chroma_sampling = match p.layout() {
        Some(layout) => layout.chroma_sampling(),
        None => VideoChromaSampling::Unknown,
    };
    let Some(frame_pool) = frame_pool else {
        return -ENOMEM;
    };
    if p.allocate_custom_picture(alignment, chroma_sampling, frame_pool) {
        0
    } else {
        -ENOMEM
    }
}

/// The result of `send_data` of a codec library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendResult {
    /// The library took the data, or the call succeeded.
    Ok,
    /// The library cannot take the data now (`-EAGAIN`).
    Again,
    /// Another error, with the code of the library.
    Error(i32),
}

/// The result of `get_picture` of a codec library.
pub enum GetPictureResult<P> {
    /// A picture.
    Picture(P),
    /// No picture now (`-EAGAIN`).
    Again,
    /// The stream has ended and no picture remains (`DAV2D_EOF`). dav1d does
    /// not return this result.
    Eof,
    /// Another error, with the code of the library.
    Error(i32),
}

/// The input of the codec library: the bytes of a `DecoderBuffer` that are
/// not sent yet. The library advances `offset` as it takes bytes. The buffer
/// stays alive while this value does, as the C++ `dav_data_wrap` reference does.
pub struct CodecInput {
    buffer: Arc<DecoderBuffer>,
    /// The bytes that the library has taken.
    pub offset: usize,
    /// The presentation timestamp, in microseconds.
    pub timestamp_micros: i64,
}

impl CodecInput {
    /// Wraps `buffer`, with no bytes taken yet.
    pub fn new(buffer: Arc<DecoderBuffer>) -> Self {
        Self {
            buffer,
            offset: 0,
            timestamp_micros: 0,
        }
    }

    /// The bytes of the buffer that are not taken yet (`sz` in C++).
    pub fn remaining(&self) -> usize {
        self.buffer.size().saturating_sub(self.offset)
    }

    /// The bytes that are not taken yet.
    pub fn remaining_bytes(&self) -> &[u8] {
        self.buffer.subspan(self.offset, self.remaining())
    }
}

impl DavXdBase for DavXdVideoDecoderBase {
    fn frame_pool(&self) -> Option<&Arc<FrameBufferPool>> {
        DavXdVideoDecoderBase::frame_pool(self)
    }

    fn extra_data(&self) -> &[u8] {
        self.config().extra_data()
    }

    fn media_log(&self) -> &MediaLog {
        DavXdVideoDecoderBase::media_log(self)
    }

    fn record_buffer_metadata(&mut self, buffer: &DecoderBuffer) {
        DavXdVideoDecoderBase::record_buffer_metadata(self, buffer)
    }

    fn set_error_status(&mut self, status: DecoderStatusCodes) {
        DavXdVideoDecoderBase::set_error_status(self, status)
    }

    fn output_decoded_picture<P: CodecPicture>(
        &mut self,
        picture: &P,
        color_space: &VideoColorSpace,
    ) -> bool {
        DavXdVideoDecoderBase::output_decoded_picture(self, picture, color_space)
    }
}
