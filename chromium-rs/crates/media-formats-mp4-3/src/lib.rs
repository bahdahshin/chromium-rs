// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the MP4 format helpers in `media/formats/mp4/`.
//!
//! Covers these C++ files:
//! `box_reader.{h,cc}`, `dolby_vision.{h,cc}`, `dts.{h,cc}`, `dtsx.{h,cc}`,
//! `eac3.{h,cc}`, `es_descriptor.{h,cc}`, `fourccs.{h,cc}`,
//! `h264_annex_b_to_avc_bitstream_converter.{h,cc}` and
//! `h265_annex_b_to_hevc_bitstream_converter.{h,cc}`.
//!
//! ## Not ported
//!
//! - The box definitions in `box_definitions.{h,cc}`, such as the track
//!   fragment run, edit list, sample group and movie fragment types. Only the
//!   types that the ported code needs are here.
//! - The H.265 parser (`H265Parser`). The H.265 converter takes a parser
//!   through the `HevcParser` trait instead.
//! - The `MediaLog` class and `DVLOG`, `DCHECK` and `CHECK` macros. Logging
//!   goes through the `MediaLog` trait. The debug and error logs both go to
//!   its `debug` and `error` methods. Checks that failed in C++ return an
//!   error or `false` here.
//! - `RCHECK_OK_PARSE_RESULT`. Callers use `?` or a `match` instead.
//! - Build flags such as `ENABLE_PLATFORM_*`. Every FourCC is always present.
//! - The H.264 and H.265 fuzz targets and the code under `USE_PROPRIETARY_CODECS`.
//!
//! ## Tests not ported
//!
//! - The box reader tests for 32-bit overflow in the track fragment run,
//!   sample auxiliary information offset, edit list, sample to group and
//!   sample group description boxes. They need box types that are not ported.
//! - The box reader test for an invalid child in an edit list, and the test
//!   for a movie fragment with zero tracks.
//! - The AVC tests under `USE_PROPRIETARY_CODECS`.
//! - The H.264 converter test that calls `Serialize`. The C++ serializer is
//!   not ported, so the rest of that test is ported.
//! - The four H.265 converter tests that need the real H.265 parser:
//!   `Success`, `PPS_SwitchWithoutReconfig`, `Failure` and
//!   `HdrPrefixSeiInConfiguration`. Tests in this crate use a small fake
//!   parser instead.
//!
//! ## Differences from the C++
//!
//! - The H.264 converter keeps no parser between calls. Each call feeds the
//!   stored SPS, SPS extension and PPS NAL units back into a new parser in
//!   front of the input. This gives the same state, but input that does not
//!   start with a start code may be parsed differently.
//! - The H.265 converter gets its parser from the caller through the
//!   `HevcParser` trait. The caller must keep the parser's state between calls.
//! - The converters return `Result` values instead of `bool` and
//!   `size_out` pointers. The error carries the size the output needs.
//! - The `DCHECK` that checks an IDR slice changes the SPS is not enforced.
//! - The fields of the decoder configuration records are plain structs here.
//!   Serialization is not ported.
//! - All FourCC values are included, whatever the build flags.
//!
//! The code is safe Rust. It has no `unsafe` blocks.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod box_reader;
pub mod channel_layout;
pub mod dolby_vision;
pub mod dts;
pub mod dtsx;
pub mod eac3;
pub mod es_descriptor;
pub mod fourccs;
pub mod h264_annex_b_to_avc_bitstream_converter;
pub mod h265_annex_b_to_hevc_bitstream_converter;
pub mod media_log;
pub mod mp4_status;
pub mod parse_result;
