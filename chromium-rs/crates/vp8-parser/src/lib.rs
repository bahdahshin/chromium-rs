// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the VP8, IVF and WebP parsing code in Chromium's
//! `media/parsers` directory.
//!
//! Ported files:
//!
//! - `media/parsers/vp8_bool_decoder.{h,cc}`: [`BoolDecoder`].
//! - `media/parsers/vp8_parser.{h,cc}`: [`Vp8Parser`] and [`FrameHeader`].
//! - `media/parsers/ivf_parser.{h,cc}`: [`IvfParser`].
//! - `media/parsers/webp_parser.{h,cc}`: [`is_lossy_webp_image`] and
//!   [`parse_webp_image`].
//!
//! Differences from the C++:
//!
//! - Parsing returns `Result` or `Option` instead of a bool plus out
//!   parameters. A failed VP8 frame parse returns no header, not a partly
//!   filled one. Parser state that persists between frames is updated in the
//!   same order as in C++, including on failure.
//! - [`BoolDecoder`] read methods return [`Error::EndOfData`] when the input
//!   runs out, and no value. The C++ methods also write the value to the out
//!   parameter before returning false, so a caller that ignores the result
//!   would see it in C++ only.
//! - [`FrameHeader`] does not keep a pointer to the frame bytes (the C++ `data`
//!   member). `frame_size` and `first_part_offset` are kept as offsets. Sizes
//!   and offsets use `usize`; the C++ uses `size_t` and `off_t`.
//! - The persistent segmentation, loop filter and entropy state starts zeroed.
//!   The C++ parser leaves it uninitialized until the first key frame.
//! - Reference buffer refresh fields with the reserved value 3 are kept as
//!   [`GoldenRefreshMode::Reserved`] and [`AltRefreshMode::Reserved`]. The C++
//!   stores the same out-of-range enum value.
//! - The bool decoder uses a 64-bit value window. C++ uses `sizeof(size_t)`,
//!   which is 32 bits on 32-bit platforms. Decoded values are not expected to
//!   differ.
//! - [`BoolDecoder::read_literal`] accepts up to 32 bits and
//!   [`BoolDecoder::read_literal_with_sign`] up to 31 bits. Other counts return
//!   [`Error::InvalidBitCount`]. C++ leaves those cases undefined.
//! - CHECK and DCHECK calls and DVLOG/DLOG logging are not ported. Their
//!   failure conditions return an [`Error`] where they can occur on input.
//! - IVF: [`IvfParser::next_frame`] returns `Some` for a zero-length frame with
//!   empty data. The C++ `ParseNextFrame` returns an empty span in that case,
//!   which C++ callers treat as end of stream.
//! - IVF: the file header is read from little-endian fields rather than by
//!   copying a packed struct. The signature and header size are checked as in
//!   C++. The version field is not checked and nothing is logged for a
//!   non-zero value, where C++ logs a warning.
//! - IVF: [`IvfParser::new`] returns an error and no parser when the header is
//!   invalid. On a failed C++ `Initialize` the parser keeps partial state.
//! - WebP: [`parse_webp_image`] returns an owned [`FrameHeader`] instead of a
//!   `std::unique_ptr`. The C++ test that checks `result->data` is set is
//!   replaced by a check that `frame_size` is greater than zero, because the
//!   Rust header has no data pointer.
//! - `MEDIA_EXPORT`, `raw_ptr`, `raw_span` and `base::span` are not used.
//! - `WebPParserTest.ParseLosslessWebP` uses a synthetic header instead of the
//!   2.5 MB lossless file.

mod bool_decoder;
mod ivf_parser;
mod tables;
mod vp8_parser;
mod webp_parser;

pub use bool_decoder::BoolDecoder;
pub use ivf_parser::{IvfFileHeader, IvfFrame, IvfFrameHeader, IvfParser};
pub use vp8_parser::{
    AltRefreshMode, EntropyHeader, FrameHeader, FrameType, GoldenRefreshMode, LoopFilterHeader,
    LoopFilterType, QuantizationHeader, SegmentFeatureMode, SegmentationHeader, Vp8Parser,
};
pub use webp_parser::{is_lossy_webp_image, parse_webp_image};

/// Errors returned by the parsers in this crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The data ended before a field could be read.
    EndOfData,
    /// The VP8 key frame start code is not `0x9d 0x01 0x2a`.
    InvalidStartCode,
    /// The first partition size is smaller than the frame header it contains.
    InvalidFirstPartitionSize,
    /// The DCT partition sizes do not fit in the frame.
    InvalidPartitionSizes,
    /// A literal was requested with more bits than supported.
    InvalidBitCount,
    /// A decoded value does not fit in the destination type.
    ValueOutOfRange,
    /// The IVF file signature is not `DKIF`.
    InvalidIvfSignature,
    /// The IVF header size field is not the size of the file header.
    InvalidIvfHeaderSize,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = match self {
            Error::EndOfData => "data ended before a field could be read",
            Error::InvalidStartCode => "invalid VP8 key frame start code",
            Error::InvalidFirstPartitionSize => "first partition size is too small",
            Error::InvalidPartitionSizes => "DCT partition sizes do not fit in the frame",
            Error::InvalidBitCount => "unsupported literal bit count",
            Error::ValueOutOfRange => "decoded value is out of range",
            Error::InvalidIvfSignature => "invalid IVF signature",
            Error::InvalidIvfHeaderSize => "invalid IVF header size",
        };
        f.write_str(message)
    }
}

impl std::error::Error for Error {}

/// Reads fixed-size fields from the front of a byte slice without indexing.
pub(crate) struct Cursor<'a> {
    rest: &'a [u8],
}

impl<'a> Cursor<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self { rest: bytes }
    }

    /// Removes and returns the next `N` bytes, or `None` if there are fewer.
    pub(crate) fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.rest.split_first_chunk::<N>()?;
        self.rest = rest;
        Some(*head)
    }
}
