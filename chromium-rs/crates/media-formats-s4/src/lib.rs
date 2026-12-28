// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files in `media/formats`:
//!
//! - `dts/dts_util.{h,cc}`: [`dts_util`].
//! - `ac3/ac3_util.{h,cc}`: [`ac3_util`].
//! - `mp2t/es_adapter_video.{h,cc}`: [`es_adapter_video`].
//! - `mp2t/es_parser_h264.{h,cc}`: not ported yet, see below.
//! - `webm/webm_cluster_parser.{h,cc}`: not ported yet, see below.
//!
//! ## State
//!
//! This crate has not been accepted, because the WebM cluster parser and the
//! H.264 stream parser are not ported, with 29 of their C++ tests.
//!
//! ## Not ported
//!
//! - `mp2t/es_parser_h264.{h,cc}` (`EsParserH264`, `FindEP3B`,
//!   `AdjustAUForSampleAES`). Not written in this run. The parts it needs
//!   from other crates exist: the H.264 NALU API of `h264-parser`
//!   (`find_start_code`, `advance_to_next_nalu`, `parse_sps`, `parse_pps`,
//!   `parse_slice_header`, `sps`, `pps`, and the coded size and visible rect
//!   of `H264Sps`), the `EsParser` trait and its queue in `media-formats-s2`,
//!   the `DecryptConfig::create_cenc_config` and `create_cbcs_config`
//!   constructors of `media-base-s5`, and `VideoDecoderConfig::initialize`.
//!   What is missing is the buffer mutation the class does on the
//!   `StreamParserBuffer` it emits: `set_decrypt_config` for encrypted
//!   streams, see "Missing from dependencies". Without it the class cannot
//!   emit real buffers. `FindEP3B` and `AdjustAUForSampleAES` do not need
//!   that setter, but they are not written in this run either. The part of
//!   the file that the ES adapter needs is written: [`es_adapter_video`].
//! - `webm/webm_cluster_parser.{h,cc}` (`WebMClusterParser`). Not written in
//!   this run. The class sets the duration of the buffers it emits
//!   (`set_duration` in `OnBlock`, `Track::AddBuffer` and
//!   `ApplyDurationEstimateIfNeeded`). `StreamParserBuffer` in `media-base-s6`
//!   has no public setter for it, see "Missing from dependencies".
//! - The `DVLOG` and `VLOG` logging calls of all files.
//!
//! ## Tests not ported
//!
//! - `media/formats/dts/dts_util_unittest.cc`: the tests read `dts.bin` and
//!   `dtsx.bin`, which are not in the source tree. The tests in
//!   `dts_util_tests.rs` build the frames with the same header fields and
//!   check the same expected values. `NoInputTest`, the incomplete-input
//!   tests, `NormalInputTestDTS` (one and three frames, not the file),
//!   `GetDTSSamplesPerFrameTest` and the two `WrapDTSWithIEC61937` tests
//!   (`IncorrectInputTest` and `NormalInputTest`) are ported. The Rust file
//!   has two more, for an odd-sized input and for the unsupported DTS:X P2
//!   codec.
//! - `media/formats/ac3/ac3_util_unittest.cc`: the tests read `bear.ac3` and
//!   `bear.eac3`, which are not in the source tree. The tests in
//!   `ac3_util_tests.rs` use generated frames of the same sizes (834 bytes for
//!   AC-3 at 44.1 kHz, 870 bytes for E-AC-3) and check the same sample counts:
//!   `ParseTotalAc3SampleCount`, `ParseTotalEac3SampleCount`, both
//!   `_MissingData` tests and both `_NoData` tests.
//! - `media/formats/mp2t/es_adapter_video_unittest.cc`: all five tests are
//!   ported in `es_adapter_video_tests.rs`, with a fake buffer type (see the
//!   differences below).
//! - `media/formats/mp2t/es_parser_h264_unittest.cc` (`OneAccessUnitPerPes`,
//!   `NonAlignedPesPacket`, `SeveralPesPerAccessUnit`): not ported. They
//!   read `bear.h264`, which is not in the source tree, and they test
//!   `EsParserH264`, which is not ported (see above).
//! - `media/formats/webm/webm_cluster_parser_unittest.cc` (26 tests): not
//!   ported. They check the duration and the timestamps of the buffers that
//!   `WebMClusterParser` emits, and the class cannot set the duration on a
//!   real `StreamParserBuffer` (see "Missing from dependencies").
//!
//! ## Differences from the C++
//!
//! - `StreamParserBuffer` cannot implement [`es_adapter_video::StreamParserBufferLike`]
//!   in this crate, because `media-base-s6` has no public `set_duration`.
//!   The adapter takes buffers of that trait, and a caller that has the
//!   setter implements it. The tests use a fake buffer.
//! - `Ac3Util` has no instances. Its two static functions are associated
//!   functions of a unit struct.
//! - `WrapDTSWithIEC61937` writes the header, the swapped data and the zero
//!   padding as in C++. For `kDTSXP2` the C++ `NOTIMPLEMENTED()` only logs,
//!   so it returns 0 here as well.
//! - `Ac3Header` keeps `eac3_number_of_audio_block_code` at 0 when parsing
//!   fails. The C++ member is not set in that case.
//! - The C++ `CHECK`s of `Ac3Header` are `assert!`s with a `# Panics` note.
//!   The callers check the data first, so they cannot fail.
//!
//! ## Missing from dependencies
//!
//! - `media-base-s6::stream_parser_buffer::StreamParserBuffer` needs a public
//!   `set_duration(&mut self, TimeDelta)`, or a `DerefMut` to
//!   `DecoderBuffer`. `DecoderBuffer::set_duration` exists in `media-base-s5`,
//!   but `StreamParserBuffer` only has `Deref`, and its `buffer` field is
//!   private. The C++ `buffer->set_duration()` of `es_adapter_video`,
//!   `es_parser_h264` and `webm_cluster_parser` is reached through the base
//!   class. Without it, `StreamParserBuffer` cannot implement the trait of
//!   `es_adapter_video`, and `webm_cluster_parser` cannot set the duration of
//!   the buffers it emits.
//! - `StreamParserBuffer` also has no public `set_decrypt_config`, and no
//!   `DerefMut` gives access to the `DecoderBuffer` method of that name.
//!   `es_parser_h264` calls it for CENC and CBCS streams.

pub mod ac3_util;
pub mod dts_util;
pub mod es_adapter_video;
