// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's `media/parsers` and `media/formats/webm` files:
//!
//! - `media/parsers/bit_reader_macros.h`: [`bit_reader_macros`].
//! - `media/parsers/h265_nalu_parser.{h,cc}`: [`h265_nalu_parser`].
//! - `media/parsers/av1_svc_utils.{h,cc}`: [`av1_svc_utils`].
//! - `media/parsers/h26x_parser.{h,cc}`: [`h26x_parser`].
//! - `media/parsers/temporal_scalability_id_extractor.{h,cc}`:
//!   [`temporal_scalability_id_extractor`].
//! - `media/formats/webm/tracks_builder.{h,cc}`: [`tracks_builder`].
//! - `media/formats/webm/webm_content_encodings.{h,cc}`:
//!   [`webm_content_encodings`].
//! - `media/formats/webm/webm_crypto_helpers.{h,cc}`:
//!   [`webm_crypto_helpers`].
//! - `media/formats/webm/webm_info_parser.{h,cc}`: [`webm_info_parser`]. The
//!   parser is in the `webm-parser` crate, and this module forwards to it.
//!
//! ## Not ported
//!

//! - The VP9 path of `TemporalScalabilityIdExtractor`: `ParseVP9`, and the
//!   `vp9_ref_buffer_` state. `vp9_parser::Vp9Parser` borrows its stream for
//!   its whole lifetime and has no way to set the state that persists between
//!   chunks, so the extractor cannot keep one. VP9 chunks are rejected.
//! - The libgav1 side of AV1. `ParseAV1` is ported, and it calls the trait
//!   [`temporal_scalability_id_extractor::Av1ChunkDecoder`], which a caller
//!   implements over libgav1. `av1_svc_utils` uses the trait
//!   [`av1_svc_utils::Av1ObuParser`] in the same way. No libgav1 binding exists
//!   in this repository.
//! - `H265NaluParser` is ported for NAL units only. Its C++ `SetEncryptedStream`
//!   and `GetCurrentSubsamples` are ported. The `br_` member is kept as
//!   [`h265_nalu_parser::H265NaluParser::bit_reader`] for the H.265 parser,
//!   which is not in this crate.
//! - The logging (`DVLOG`, `NOTIMPLEMENTED`, `DCHECK` messages) is not ported.
//!   `DCHECK`s are `debug_assert!`s, and `CHECK`s are `assert!`s with a
//!   `# Panics` note.
//!
//! ## Tests not ported
//!
//! - `h265_nalu_parser_unittest.cc`, `RawHevcStreamFileParsing`: it reads the
//!   test streams `bear.hevc` (35 NAL units) and `bbb.hevc` (64 NAL units). Those
//!   files are not in this repository.
//! - `temporal_scalability_id_extractor_unittest.cc`, `AV1_TwoTemporalLayers`:
//!   it reads the IVF stream `av1-svc-L1T2.ivf` and needs the libgav1 decoder
//!   behind [`temporal_scalability_id_extractor::Av1ChunkDecoder`]. Neither the
//!   stream nor a libgav1 binding is in this repository.
//! - No C++ unit test exists for `tracks_builder`, `webm_content_encodings`,
//!   `h26x_parser` or the parsing functions of `webm_crypto_helpers` beyond
//!   `webm_crypto_helpers_unittest.cc`. The tests of those files are written
//!   from the C++ code.
//!
//! The other C++ unit tests are ported in the modules' `tests`:
//! `webm_crypto_helpers_unittest.cc`, `av1_svc_utils_unittest.cc`,
//! `h265_nalu_parser_unittest.cc` (except `RawHevcStreamFileParsing`) and
//! `temporal_scalability_id_extractor_unittest.cc` (except
//! `AV1_TwoTemporalLayers`).
//!
//! ## Differences from the C++
//!
//! - Out parameters become return values. The WebM crypto helper returns
//!   `Option<(Option<DecryptConfig>, usize)>`. The H.265 `AdvanceToNextNALU`
//!   fills its `&mut H265Nalu`, as in C++, because it can fail after a
//!   partial fill.
//! - `H265NaluParser` and `TemporalScalabilityIdExtractor` take a
//!   `FeatureList` where C++ reads the global feature list. The H.265 parser
//!   reads `ExtendedVideoBitstreamValidation` from it.
//! - `H265NaluParser::Result` is `H265NaluResult`. The NAL unit types are
//!   constants of `H265Nalu`, with the C++ names.
//! - Positions in the H.265 parser are offsets in the stream, not pointers.
//!   `Ranges<const uint8_t*>` becomes `Ranges<usize>`.
//! - `FindStartCodeInClearRanges` is in the H.265 module, because the H.264
//!   parser crate does not port the encrypted stream functions.
//! - The macros in `bit_reader_macros` take the bit reader as an argument, and
//!   return `H265NaluResult::InvalidStream`.
//! - `TracksBuilder` keeps the C++ `int` values as `i32`. A track UID above
//!   `i32::MAX` is stored truncated, and it is written sign-extended, as the C++
//!   code does. Sizes are `i64`.
//! - `ContentEncoding` stores the key ID as bytes (`Vec<u8>`), and the enums
//!   hold only their own values.
//! - `webm_create_decrypt_config`: a `uint32_t` partition offset is stored as
//!   `u32`, so a frame size above 4 GiB is cut to 32 bits, as in C++.
//! - `TemporalScalabilityIdExtractor::parse_chunk` creates the H.264 and H.265
//!   parsers for each chunk. The C++ code keeps them. Their state is not read
//!   across chunks here.
//! - AV1: `reference_idx_flags |= 1 << index` is written as a wrapping shift,
//!   so an out-of-range index does not panic. The C++ code has undefined
//!   behaviour there.
//! - `H26xSEIMasteringDisplayInfo::to_sk_hdr` reorders the primaries from
//!   G/B/R to R/G/B, as the C++ does. The Skia types are the `chromium-mojom`
//!   types, and the conversion of `MakeUint16` is assumed, see
//!   [`h26x_parser`].

#[macro_use]
pub mod bit_reader_macros;
pub mod av1_svc_utils;
pub mod h265_nalu_parser;
pub mod h26x_parser;
pub mod temporal_scalability_id_extractor;
pub mod tracks_builder;
pub mod webm_content_encodings;
pub mod webm_crypto_helpers;
pub mod webm_info_parser;
