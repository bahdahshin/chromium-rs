// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files in `media/formats`:
//!
//! - `dts/dts_util.{h,cc}`: [`dts_util`].
//! - `ac3/ac3_util.{h,cc}`: [`ac3_util`].
//! - `mp2t/es_adapter_video.{h,cc}`: [`es_adapter_video`].
//! - `mp2t/es_parser_h264.{h,cc}`: [`es_parser_h264`], the class
//!   `EsParserH264`, with `FindEP3B` and `AdjustAUForSampleAES`.
//! - `webm/webm_cluster_parser.{h,cc}`: [`webm_cluster_parser`], the class.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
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
//!   `NonAlignedPesPacket`, `SeveralPesPerAccessUnit`): ported in
//!   `es_parser_h264_tests.rs`. The C++ tests read `bear.h264`, which is not in
//!   the source tree, so the test stream is generated with the same structure:
//!   an access unit delimiter, a slice of more than 487 bytes, and the
//!   parameter sets in the first access unit. The helpers of the C++ test base
//!   have the same logic.
//! - `media/formats/webm/webm_cluster_parser_unittest.cc`: all 26 tests are
//!   ported in `webm_cluster_parser_tests.rs`, in the order of the C++ file.
//!   They use [`media_filters_s2::cluster_builder`] for the clusters, a fake
//!   buffer for [`webm_cluster_parser::WebMStreamBuffer`], and a recording
//!   media log. The Opus packets come from `opus_packet_builder.rs` in this
//!   crate (see the missing dependencies below).
//!
//! ## Differences from the C++
//!
//! - [`es_parser_h264::EsParserH264`] keeps no `H264Parser` between calls,
//!   because the Rust parser borrows the stream. Each call makes a parser and
//!   feeds it the stored SPSs and PPSs with their NAL unit bytes, which gives
//!   the same tables. `GetDecryptConfigCB` returns the config by value.
//! - [`es_parser_h264::EsParserH264`] takes buffers of the trait
//!   [`es_parser_h264::EsParserH264Buffer`], which adds `set_decrypt_config` to
//!   [`es_adapter_video::StreamParserBufferLike`], for the same reason as
//!   [`webm_cluster_parser`].
//! - `StreamParserBuffer` cannot implement [`es_adapter_video::StreamParserBufferLike`]
//!   in this crate, because `media-base-s6` has no public `set_duration`.
//!   The adapter takes buffers of that trait, and a caller that has the
//!   setter implements it. The tests use a fake buffer.
//! - [`webm_cluster_parser::WebMClusterParser`] takes buffers of the trait
//!   [`webm_cluster_parser::WebMStreamBuffer`], for the same reason. The C++
//!   `WebMListParser` is owned by the class and points back at it, which Rust
//!   cannot store. So each `parse` call runs a fresh list parser over the
//!   cluster header and the complete children in its input, and the events go
//!   to the class as they are read. A list element (a BlockGroup, for
//!   example) is never cut between two calls, and a child that is not
//!   complete is left for the next call, as in C++. A cluster that is not
//!   complete is resumed behind a synthetic header of the bytes that are left.
//!   An unknown-size cluster ends at a sibling element. A `Cluster`, `Segment`
//!   or `EBML` header that ends it is given to the list parser as soon as its
//!   header is complete. Any other sibling is given once it is complete, so
//!   the end of the cluster can come later than in C++.
//! - The C++ class also keeps its list parser's state after an error. The
//!   Rust class returns -1 and stops until `reset`, the same way.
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
//! - `components-segmentation-platform-s9` has the Opus packet builder at
//!   `media::formats::webm::opus_packet_builder`, but its `lib.rs` does not
//!   declare the module `media`, so it cannot be imported. The tests use a
//!   copy in `opus_packet_builder.rs`, which is compiled for tests only. It
//!   returns the packets in a `Vec` instead of `unique_ptr`s.

pub mod ac3_util;
pub mod dts_util;
pub mod es_adapter_video;
pub mod es_parser_h264;
pub mod webm_cluster_parser;

#[cfg(test)]
mod opus_packet_builder;
