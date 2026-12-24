// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the VP9 bitstream parser in Chromium's `media/parsers`.
//!
//! Files ported:
//!
//! - `media/parsers/vp9_raw_bits_reader.{h,cc}`: the raw bit reader, as
//!   [`RawBitsReader`] in the private `raw_bits_reader` module.
//! - `media/parsers/vp9_uncompressed_header_parser.{h,cc}`: the uncompressed
//!   header syntax, in the private `uncompressed_header` module.
//! - `media/parsers/vp9_parser.{h,cc}`: [`Vp9Parser`], the superframe index
//!   (Annex B), SVC layer splitting, and the segmentation, loop filter and
//!   reference slot state that persists across frames.
//! - The dequantizer, loop filter and default probability tables from the
//!   same C++ files, in the private `tables` module. They were extracted
//!   from the C++ sources by a script.
//!
//! Tests ported: `vp9_raw_bits_reader_unittest.cc`,
//! `vp9_uncompressed_header_parser_unittest.cc` (`SetupPastIndependence`),
//! and the first-frame checks of `vp9_parser_unittest.cc` (`VerifyFirstFrame`),
//! using a two-frame excerpt of the same test streams.
//!
//! ## Differences from the C++
//!
//! Left out:
//!
//! - Encrypted streams. `DecryptConfig`, subsample splitting, the IV
//!   increment, and `NextFrameDecryptContextForTesting` are not ported.
//!   Superframe and SVC parsing run on plain bytes only.
//! - `Vp9FrameHeader::data`, which holds a span of the frame. The parser does
//!   not fill it.
//! - `Vp9FrameHeader::GetColorSpace()`, which returns a `VideoColorSpace`
//!   from `media/base`.
//! - `IvfParser`, the fuzzers (`*_fuzzertest.cc`), and the logging macros
//!   (`DVLOG`, `LOG`, `DLOG`). The `DCHECK`s are not checked at run time.
//!   The `DCHECK` in `ReadFrameSizeFromRefs` on `ref.initialized` is covered
//!   by an explicit check in the inter-reference code.
//! - C++ tests not ported:
//!   - `vp9_parser_unittest.cc`: `AlignedFrameSubsampleParsing`,
//!     `UnalignedFrameSubsampleParsing`, `ClearSectionRollsOverSubsampleParsing`,
//!     `FirstFrame2xSubsampleParsing`, `UnalignedBigFrameSubsampleParsing`,
//!     `UnalignedInvalidSubsampleParsing`,
//!     `CipherBytesCoverSuperframeMarkerSubsampleParsing`,
//!     `ClearBytesCoverSuperframeMarkerSubsampleParsing`,
//!     `SecondClearSubsampleSuperframeMarkerSubsampleParsing` and
//!     `TestIncrementIV`, which all need encryption support.
//!   - `vp9_parser_unittest.cc`: `CheckColorSpace`, because
//!     `GetColorSpace()` is not ported.
//!
//! Changed:
//!
//! - Out-parameters become return values. `ParseNextFrame` returns
//!   `Result<Option<ParsedFrame>, ParseError>` instead of a `Result` enum
//!   with `kEOStream`. `ParseUncompressedHeader` is internal and returns
//!   `Option<Parsed>`. `ExtractFrames` returns `Result<Vec<&[u8]>, _>`,
//!   with an error where C++ returns an empty list.
//! - Spans and pointers become `&[u8]` with a lifetime, and
//!   `circular_deque`, `std::vector` and `gfx::Size` become `VecDeque`,
//!   `Vec` and [`FrameSize`].
//! - Names follow Rust conventions. `Vp9Parser::Context` is
//!   [`ParserContext`], `Vp9Parser::ReferenceSlot` is [`ReferenceSlot`],
//!   `Vp9FrameHeader::RefreshFlag` is `FrameHeader::refresh_flag`, and
//!   `Vp9UncompressedHeaderParser` is a set of private functions.
//! - Reads past the end of the data return 0 or `false`. The C++ leaves the
//!   value undefined. Both implementations set the sticky invalid flag,
//!   which is what callers check.
//! - A literal of more than 32 bits, or a signed literal whose value does
//!   not fit in `i32`, invalidates the reader. The C++ has a DCHECK for
//!   the first case and does not handle the second.
//! - `ReadFrameSizeFromRefs` and the other reference lookups return `None`
//!   for an index outside the reference slots. The C++ uses `DCHECK_LT`. The
//!   3-bit indices cannot be out of range, so this does not change results.
//! - `ParserContext::update_ref_slot` ignores an index outside the reference
//!   slots. The C++ `Context::UpdateRefSlot` uses `DCHECK_LT`.
//! - For a header-only frame (`show_existing_frame`), the C++ code does not
//!   write to the caller's `allocate_size`. `ParsedFrame::allocate_size` is
//!   empty for these frames.
//!
//! The parser does not allocate based on the input beyond the superframe
//! index, which holds at most 8 frames, and the SVC layer sizes the caller
//! provides. There is no `unsafe` code and no panicking operation on input
//! values.

mod frame_header;
mod parser;
mod raw_bits_reader;
mod tables;
mod uncompressed_header;

pub use frame_header::{
    ColorSpace, FrameContext, FrameHeader, FrameSize, FrameType, InterpolationFilter,
    LoopFilterParams, QuantizationParams, ReferenceSlot, SegmentationParams, MAX_PROB, MAX_PROFILE,
    NUM_FRAME_CONTEXTS, NUM_REFS_PER_FRAME, NUM_REF_FRAMES, NUM_SEGMENTS, REF_FRAME_ALTREF,
    REF_FRAME_GOLDEN, REF_FRAME_INTRA, REF_FRAME_LAST, REF_FRAME_MAX, SEG_LVL_ALT_LF,
    SEG_LVL_ALT_Q, SEG_LVL_MAX, SEG_LVL_REF_FRAME, SEG_LVL_SKIP,
};
pub use parser::{extract_frames, ParseError, ParsedFrame, ParserContext, Vp9Parser};
pub use raw_bits_reader::RawBitsReader;
