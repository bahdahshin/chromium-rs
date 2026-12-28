// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files in `media/formats`:
//!
//! - `dts/dts_util.{h,cc}`: [`dts_util`].
//! - `ac3/ac3_util.{h,cc}`: [`ac3_util`].
//! - `mp2t/es_adapter_video.{h,cc}`: [`es_adapter_video`].
//! - `mp2t/es_parser_h264.{h,cc}`: not ported yet, see below.
//! - `webm/webm_cluster_parser.{h,cc}`: [`webm_cluster_parser`], the class.
//!   Its 26 unit tests are not ported yet.
//!
//! ## State
//!
//! This crate has not been accepted, because the H.264 stream parser is not
//! ported, with 29 C++ tests of it and of the WebM cluster parser.
//!
//! ## Not ported
//!
//! - `mp2t/es_parser_h264.{h,cc}` (`EsParserH264`, `FindEP3B`,
//!   `AdjustAUForSampleAES`). Not written yet. Its dependencies exist: the
//!   H.264 NALU API of `h264-parser`, the `EsParser` trait and its queue in
//!   `media-formats-s2`, the `DecryptConfig::create_cenc_config` and
//!   `create_cbcs_config` constructors of `media-base-s5`. The buffer
//!   mutation it needs, `set_decrypt_config`, goes through a trait as in
//!   [`webm_cluster_parser`]. `FindEP3B` and `AdjustAUForSampleAES` need no
//!   trait. The H.264 tests of `es_parser_h264_unittest.cc` read
//!   `bear.h264`, which is not in the source tree, so they need generated
//!   data.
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
//!   `EsParserH264`, which is not ported yet (see above).
//! - `media/formats/webm/webm_cluster_parser_unittest.cc` (26 tests): not
//!   ported yet. The class is ported in [`webm_cluster_parser`], and the
//!   tests need a fixture with the cluster and Opus packet builders of the
//!   C++ test directory and the media log expectations of the C++ mock. Those
//!   are the next step.
//!
//! ## Differences from the C++
//!
//! - `StreamParserBuffer` cannot implement [`es_adapter_video::StreamParserBufferLike`]
//!   in this crate, because `media-base-s6` has no public `set_duration`.
//!   The adapter takes buffers of that trait, and a caller that has the
//!   setter implements it. The tests use a fake buffer.
//! - [`webm_cluster_parser::WebMClusterParser`] takes buffers of the trait
//!   [`webm_cluster_parser::WebMStreamBuffer`], for the same reason. It owns
//!   no `WebMListParser`, because that would point back at the parser. Each
//!   `parse` runs a fresh list parser over the input and replays its events
//!   only when the cluster is complete. `parse` returns 0 for an incomplete
//!   cluster, and nothing is consumed: the caller passes the same bytes
//!   again with more data. The C++ returns the consumed part of an
//!   incomplete cluster. A parse error returns -1 and stops the parser until
//!   `reset`, as C++ does. Errors that the elements of an incomplete cluster
//!   cause, such as a block with a bad timecode, are reported when the
//!   cluster is complete, not when the element is read.
//! - The `SetAgtmFromT35` call of the C++ class uses the process-wide AGTM
//!   parser. The Rust trait method [`webm_cluster_parser::WebMStreamBuffer::set_agtm_from_t35`]
//!   gets the payload, and the implementation supplies the parser.
//! - `Ac3Util` has no instances. Its two static functions are associated
//!   functions of a unit struct.
//! - `WrapDTSWithIEC61937` writes the header, the swapped data and the zero
//!   padding as in C++. For `kDTSXP2` the C++ `NOTIMPLEMENTED()` only logs,
//!   so it returns 0 here as well.
//! - `Ac3Header` keeps `eac3_number_of_audio_block_code` at 0 when parsing
//!   fails. The C++ member is not set in that case.
//! - The C++ `CHECK`s of `Ac3Header` are `assert!`s with a `# Panics` note.
//!   The callers check the data first, so they cannot fail. The `CHECK` in
//!   `WebMClusterParser::Track::QueueBuffer` is an `assert!` too: `OnBlock`
//!   rejects decreasing timecodes first.
//!
//! ## Missing from dependencies
//!
//! - `media-base-s6::stream_parser_buffer::StreamParserBuffer` needs a public
//!   `set_duration(&mut self, TimeDelta)` and `set_decrypt_config`, or a
//!   `DerefMut` to `DecoderBuffer`. `DecoderBuffer` has both setters in
//!   `media-base-s5`, but `StreamParserBuffer` only has `Deref`, and its
//!   `buffer` field is private. [`es_adapter_video`] and
//!   [`webm_cluster_parser`] take the calls as traits instead.

pub mod ac3_util;
pub mod dts_util;
pub mod es_adapter_video;
pub mod webm_cluster_parser;
