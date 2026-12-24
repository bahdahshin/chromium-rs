// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ported from Chromium's `media/formats/mp4` code, slice
//! `media-formats-mp4-1`. The C++ files covered are:
//!
//! - `aac.{h,cc}` in [`aac`].
//! - `ac3.{h,cc}` in [`ac3`].
//! - `ac3_constants.{h,cc}` in [`ac3_constants`].
//! - `ac4.{h,cc}` in [`ac4`].
//! - `avc.{h,cc}` in [`avc`].
//! - `bitstream_converter.{h,cc}` in [`bitstream_converter`].
//! - `box_constants.h` in [`box_constants`].
//!
//! Helpers that are outside the slice are written here in reduced form:
//! [`bit_reader`] (from `media/base/bit_reader`), [`channel_layout`] (from
//! `media/base/channel_layout`), [`media_log`] (from `media/base/media_log`),
//! [`subsample_entry`] (from `media/base/subsample_entry.h`) and
//! [`video_codec`]. The ADTS tables are copied from
//! `media/formats/mpeg/adts_constants.h`.
//!
//! The NAL unit parsing uses the `h264-parser` crate. The crate has no
//! `unsafe` code and no dependencies beyond `chromium-base` and
//! `h264-parser`.
//!
//! ## Not ported
//!
//! - Encrypted streams in [`avc::analyze_annexb`] and
//!   [`avc::insert_param_sets_annexb`]. Both return
//!   [`avc::AvcError::EncryptedStreamNotSupported`] when given subsamples.
//!   `h264-parser` has no `SetEncryptedStream`, so the C++ parse of clear
//!   headers inside encrypted samples cannot be done.
//! - Because of that, [`avc::AvcBitstreamConverter`] returns `false` from
//!   `convert_and_analyze_frame` for any encrypted frame. The C++ succeeds
//!   there. Clear frames work.
//! - Debug logging (`DVLOG`) in `aac.cc`, `ac4.cc` and `avc.cc`. The
//!   messages are not sent anywhere.
//! - The `DCHECK`s and `CHECK`s in the C++. Where a check guards input from
//!   the caller, the Rust returns an error or `false` instead.
//! - `RCHECK_MEDIA_LOGGED` and `DLOG` from `rcheck.h`. Only `RCHECK` is used
//!   in the slice, and it is written as a local macro in each module.
//! - `AVCBitstreamConverter` reference counting, and the protected
//!   `BitstreamConverter::Analyze()` virtual method. See
//!   [`bitstream_converter`].
//! - Feature-list reads from the global state. The features are passed in.
//!
//! ## Tests not ported
//!
//! - `avc_unittest.cc`: `ConvertAndAnalyzeFrameSkipsParamSetsForSEIRecoveryInEncryptedContent`
//!   needs encrypted analysis.
//! - `avc_unittest.cc`: `StringConversionFunctions` and `InsertParamSetsAnnexB`
//!   use subsample boundaries for the expected output strings. The clear-content
//!   part of each is ported, and the NAL unit order is compared with commas.
//! - `aac_unittest.cc`: `AACFuzzTest` runs as a fuzz test. Its seed inputs
//!   run here as one plain test, `seed_inputs_do_not_panic`.
//! - `aac_unittest.cc`: `CreateAdtsFromEsds` reads `ADTSStreamParser::ParseHeader`
//!   in the C++. That parser is outside this slice, so the test reads the header
//!   fields directly.
//!
//! ## Differences from the C++
//!
//! - `Aac::codec_specific_data()` returns a slice. The C++ returns a copy.
//! - `Ac4::stream_info()` returns `None` when no substream was parsed. The C++
//!   has a `DCHECK` there and returns the empty vector.
//! - `Ac3::parse()` and `Ac4::parse()` do not take a `MediaLog`, because the
//!   C++ never writes to it there. `Aac::parse()` does take one.
//! - `avc::find_subsample_index` returns `Option`. `None` is the C++
//!   `NOTREACHED()` case, when the byte offset is past the subsamples. Callers
//!   then return `false`.
//! - Null and empty subsample lists are the same. The C++ treats both as
//!   "not encrypted".
//! - `avc::insert_param_sets_into_buffer` returns `false`, and changes
//!   nothing, when the offset is past the end. The C++ has a `DCHECK`.
//! - `AvcBitstreamConverter` takes the features once, at construction. The
//!   C++ reads the global feature list at each call.
//! - The H.264 feature defaults are the non-Android ones.
//!   `H264SkipUnspecifiedNalus` is off here, as it is outside Android.
//! - `avc::VideoCodec` has only `H264` and `Hevc`. Other codecs hit a
//!   `NOTREACHED()` in the C++.
//! - `AnalysisResult::clone()` copies `is_conformant` and `is_keyframe` only,
//!   as the C++ copy constructor does.
//! - `ChannelLayout` has only the layouts that these parsers return. The
//!   discriminants and their order are the C++ values.
//! - `BitReader::read_bits` returns `None` for more than 64 bits. A failed
//!   read does not move the position. The C++ can move it on a failed skip,
//!   and no caller reads after such a failure.
//! - `Ac4` keeps the substream entries of earlier `parse()` calls, as the
//!   C++ does.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod aac;
pub mod ac3;
pub mod ac3_constants;
pub mod ac4;
pub mod avc;
pub mod bit_reader;
pub mod bitstream_converter;
pub mod box_constants;
pub mod channel_layout;
pub mod media_log;
pub mod subsample_entry;
pub mod video_codec;
