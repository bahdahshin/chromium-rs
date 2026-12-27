// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! H.264 bitstream parser, ported from Chromium's `media/parsers` code.
//!
//! Ported files:
//!
//! - `media/parsers/h264_bit_reader.{h,cc}`: [`H264BitReader`].
//! - `media/parsers/h264_parser.{h,cc}`: [`H264Parser`] and the NAL unit,
//!   SPS, PPS, slice header and SEI types in [`types`].
//! - `media/parsers/h264_poc.{h,cc}`: [`H264Poc`].
//! - `media/parsers/h264_level_limits.{h,cc}`: the functions in
//!   [`level_limits`].
//!
//! The crate has no `unsafe` code. Input from the stream
//! is never trusted: every value is range-checked, and arithmetic is checked
//! or wrapped where the C++ wraps.
//!
//! # Differences from the C++
//!
//! - `GetCurrentSubsamples` is `H264Parser::current_subsamples`. It returns
//!   an empty list when there is no current NAL unit. The encrypted ranges are
//!   positions in the stream instead of pointers.
//! - `GetColorSpace` and the mapping from SEI to video color space are not
//!   ported.
//! - The `nalu_data` pointer and the encryption fields of the slice header
//!   are not ported. A slice header holds the NAL unit size instead.
//! - VUI timing information, overscan, chroma location, the HRD parameter
//!   values and `pic_struct_present_flag` are read and discarded, as in the
//!   C++, so they are not stored.
//! - Only four SEI payload types are parsed: recovery point (6), registered
//!   user data T.35 (4), mastering display colour volume (137) and content
//!   light level (144). Other types are skipped and not returned.
//! - The C++ feature `kExtendedVideoBitstreamValidation` is enabled by
//!   default in Chromium, so its extended checks are always on here.
//! - `ToSkHdr()` on the SEI content light level and mastering display
//!   structs, which converts to `skhdr` types, is not ported.
//! - `H264Parser::SetStream(const uint8_t*, off_t)` is not ported. The slice
//!   form is the only one here.
//! - `H264Parser::ParseNALUs` returns `Err` when a NAL unit header is
//!   invalid, and the NAL units found before that point are dropped. The C++
//!   returns `false` but keeps those units in the output vector.
//! - The C++ `SetStream` (through `SetEncryptedStream`) has a `DCHECK` for a
//!   non-empty stream. Here an empty stream is accepted and reports end of
//!   stream.
//! - `H264SPS::GetLevelConfigFromProfileLevel` is
//!   `H264Sps::level_config_from_profile_level`. It returns
//!   `(level_idc, constraint_set3_flag)` and sets the flag to `false` when
//!   the level is not Level 1b. The C++ writes through two pointers and
//!   leaves the flag unchanged in that case.
//! - `ProfileIDCToVideoCodecProfile` is `H264Profile::from_profile_idc`,
//!   which returns `None` for unknown values instead of
//!   `VIDEO_CODEC_PROFILE_UNKNOWN`. `GetChromaSampling` returns
//!   `ChromaSampling::Unknown` in the same case.
//! - `H264ModificationOfPicNum` stores one value for the C++ union. The
//!   accessors return it only for the matching `modification_of_pic_nums_idc`.
//! - Where the C++ has undefined behaviour, such as signed overflow in the
//!   picture order count, the Rust returns `None` and leaves the state
//!   unchanged. The level limit frame-size times frame-rate product wraps
//!   as it does in the C++. The bitrate limit saturates instead of relying on
//!   the C++ `DCHECK`. No value in the level tables overflows.
//! - Negative frame crop offsets are rejected in `visible_rect`.
//! - Where the C++ relies on a `DCHECK` for an input condition, the Rust
//!   returns an error or a sentinel value. `H264BitReader::read_bits`
//!   returns `None` for more than 31 bits.
//! - Interlaced streams, slice groups, slice extensions and separate colour
//!   planes return `UnsupportedStream`, as in the C++.

mod bit_reader;
pub mod level_limits;
mod parser;
mod poc;
pub mod types;

pub use bit_reader::H264BitReader;
pub use parser::{find_start_code, parse_nalus, H264Parser};
pub use poc::H264Poc;
pub use types::{
    H264Error, H264Nalu, H264Pps, H264Profile, H264Result, H264SeiMessage, H264SliceHeader,
    H264Sps, Rect, Size,
};
