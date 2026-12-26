// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files:
//!
//! - `media/formats/hls/parse_status.h`: [`parse_status`].
//! - `media/formats/hls/source_string.{h,cc}`: [`source_string`].
//! - `media/formats/hls/types.{h,cc}`: [`types`].
//! - `media/formats/common/offset_byte_queue.{h,cc}`: [`offset_byte_queue`].
//! - `media/formats/mp2t/es_parser.{h,cc}`: [`es_parser`].
//! - `media/formats/webm/webm_tracks_parser.{h,cc}`: [`webm_tracks_parser`].
//!
//! `media/base/byte_queue.{h,cc}`, which no crate had, is ported in
//! [`byte_queue`] for the offset queue.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `media/formats/webm/webm_audio_client.{h,cc}`,
//!   `webm_video_client.{h,cc}` and `webm_content_encodings_client.{h,cc}`
//!   are outside this slice and in no crate. [`webm_tracks_parser`] takes
//!   them as the traits `WebMAudioClient`, `WebMVideoClient` and
//!   `WebMContentEncodingsClient`, which the caller implements.
//! - The type aliases `EmitBufferCB` and `GetDecryptConfigCB` of
//!   `es_parser.h` are not made here. They name the callback types that the
//!   derived parsers pass to `EsParser`, and those parsers are not in this
//!   slice.
//! - `base::Time::FromString` calls NSPR's `PR_ParseTimeString`, from
//!   `base/third_party/nspr/prtime.cc`. No crate has that file, so
//!   [`types::iso8601_date_parse`] takes the parser through the
//!   `TimeStringParser` trait.
//! - The status code table, `VariableName` and the variable dictionary are
//!   reused from `sql-s2` (`hls_parse_status`, `hls_types`,
//!   `hls_source_string`, `variable_dictionary`), not ported again.
//!   [`source_string`] adds the missing members of `SourceStringBase` as
//!   traits in this crate.
//!
//! ## Tests not ported
//!
//! The file `media/formats/webm/webm_tracks_parser_unittest.cc` has eight
//! tests. Five are ported in [`webm_tracks_parser_tests`]. These three are
//! not:
//!
//! - `AudioVideoDefaultDurationUnset` and `AudioVideoDefaultDurationSet`
//!   check the decoder configs that `WebMAudioClient` and `WebMVideoClient`
//!   build. Those clients are not in any crate, so their results cannot be
//!   checked here.
//! - `HighTrackUID` checks that `Parse` succeeds for an audio track whose UID
//!   has the top bit set. `Parse` runs the audio client's `InitializeConfig`,
//!   so this needs the `WebMAudioClient` implementation, which is not ported.
//!
//! The file `media/formats/common/offset_byte_queue_unittest.cc` and the file
//! `media/formats/hls/types_unittest.cc` are ported in full, in
//! `offset_byte_queue_tests` and `types_tests`.
//!
//! ## Differences from the C++
//!
//! - `HexRepr::Parse` returns a `Vec<u64>` with the most significant unit
//!   first, not a tuple of the typed units. The unit size is the const
//!   parameter `BITS`.
//! - `ISO8601Date::Parse` calls the caller's `TimeStringParser`, not
//!   `base::Time::FromString`.
//! - `ByteQueue` keeps its data in a `Vec<u8>` that grows with
//!   `try_reserve_exact`. A failed growth returns `false` from `push`, where
//!   the C++ code would abort on allocation failure.
//! - A `CHECK` of the C++ code is an `assert!` or a panic with a `# Panics`
//!   section, for example `WebMTracksParser::media_tracks`. Values from the
//!   caller are never used for indexing without a check.
//! - `StableId::CreateForTesting` is compiled for tests only. It panics on a
//!   string that is not a valid stable ID, and the crate does not panic on
//!   caller data outside tests.
//! - The tests `invalid_tracks_codec_id_format` and
//!   `invalid_tracks_name_format` put the non-ASCII characters U+00A1 and
//!   U+0080 into the track, where the C++ test puts the single bytes 0xA1 and
//!   0x80. The test builder takes text, not bytes. Both forms are non-ASCII
//!   and give the same error.

pub mod byte_queue;
pub mod es_parser;
pub mod offset_byte_queue;
pub mod parse_status;
pub mod source_string;
pub mod types;
pub mod webm_tracks_parser;

#[cfg(test)]
mod webm_tracks_parser_tests;

#[cfg(test)]
mod offset_byte_queue_tests;
#[cfg(test)]
mod types_tests;
