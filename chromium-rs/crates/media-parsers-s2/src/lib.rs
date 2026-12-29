// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `media/parsers/h265_parser.{h,cc}`: the H.265 (HEVC) parser for
//! VPS, SPS, PPS, slice header and SEI NAL units.
//!
//! The NAL unit splitting and bit reading live in `media-parsers-s1`
//! (`H265NaluParser`). [`H265Parser`] derefs to it, as the C++ class inherits
//! from `H265NaluParser`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The `ParseSliceHeaderForPictureParameterSets` pass is ported only for the
//!   fields it reads. Its C++ `Result` wrapper is kept.
//! - The HEVC 3D extension and the SCC extension of SPS and PPS are rejected
//!   with `InvalidStream`, as in C++. Their syntax is not parsed.
//!
//! ## Tests not ported
//!
//! The tests that read `bear.hevc` or `bear-1280x720-hevc-10bit-hdr10.hevc`
//! are not ported, because those files are not in the source tree:
//! RawHevcStreamFileParsing, VpsParsing, SpsParsing, PpsParsing,
//! SliceHeaderParsing, SliceHeaderParsingNoValidationOnFirstSliceInFrame and
//! HDRMetadataSEIParsing.
//!
//! ## Tests in another crate
//!
//! The nine tests that build their streams with the writers of
//! `media/gpu/h265_builder.h` are in `media-gpu-s4/tests/h265_parser_tests.rs`,
//! because that crate has the writers and depends on this one:
//! SpsOverwritesInvalidatesPps, AcceptsFrameDimensionsAboveLevel62Cap,
//! Level63AllowsLargerDpbFor8k and the six H265CrossSliceTest cases.
//!
//! The tests with inline byte streams are ported in `tests.rs`: VpsAlphaLayerId,
//! AlphaChannelInfoSEIParsing, T35SEIParsing, RecursiveSEIParsing,
//! ValidSubLayerCount and H265ProfileTierLevelTest.GetMaxLumaPsMatchesTableA8.
//! The eight VpsExtension* tests are ported in `vps_extension_tests.rs`. They
//! build their VPS with a helper of the C++ test file, not with the writers.
//!
//! ## Differences from the C++
//!
//! - C++ `CHECK` and `DCHECK` on stream-derived values become error returns or
//!   `debug_assert!`. Arithmetic on stream-derived values uses checked or
//!   wrapping operations, since debug builds of Rust panic on overflow.
//! - Out-parameters stay as `&mut` arguments, as the bit-reader macros in
//!   `media-parsers-s1` return `H265NaluResult` directly.
//! - `H265SliceHeader` borrows the NAL unit data as `&'a [u8]`.
//! - The SEI payload of user data is not preallocated from the payload size.
//!   The payload is grown byte by byte, so a damaged size field cannot trigger
//!   a huge allocation.
//! - Raw-order lookups into the scaling list and short-term reference picture
//!   set tables return 0 or a default for out-of-range indices.
//! - `used_by_curr_pic_s0` and `used_by_curr_pic_s1` of [`H265StRefPicSet`]
//!   are `bool` in Rust. The C++ fields are `int` that hold 0 or 1.
//! - In `ParseStRefPicSet`, a reference set index outside the SPS table, or a
//!   reference set with 64 or more delta POCs, returns `InvalidStream`. The C++
//!   reads the array without this check.

#[macro_use]
mod macros;
mod parser;
mod sei;
mod syntax;
mod types;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod vps_extension_tests;

pub use parser::H265Parser;
pub use types::{
    H265PredWeightTable, H265ProfileTierLevel, H265RefPicListsModifications,
    H265SEIAlphaChannelInfo, H265SEIMessage, H265ScalingListData, H265SliceHeader, H265StRefPicSet,
    H265StRefPicSets, H265VUIParameters, H265PPS, H265SEI, H265SPS, H265VPS,
};
