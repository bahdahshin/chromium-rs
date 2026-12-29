// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the media filters slice of Chromium's `media/filters`:
//!
//! - `media/filters/decrypting_demuxer_stream.{h,cc}` in [`decrypting_demuxer_stream`]
//! - `media/filters/decoder_selector.{h,cc}` in [`decoder_selector`]
//! - `media/filters/source_buffer_range.{h,cc}` in [`source_buffer_range`]
//!
//! The unit tests of the C++ files are ported as `#[cfg(test)]` modules next to
//! the code (`decrypting_demuxer_stream/tests.rs`, `decoder_selector/tests.rs`).
//! `source_buffer_range.cc` has no C++ unit test file.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - Tracing: `GetTracingTrack` and the `TRACE_EVENT` calls in `decoder_selector.cc`
//!   and `decrypting_demuxer_stream.cc` are left out.
//! - `DVLOG` debug logging is left out.
//! - `SourceBufferRange::AppendRangeToEnd`, `AppendBuffersToEnd` and
//!   `AdjustEstimatedDurationForNewAppend`: they change the duration of buffers that
//!   are already shared through `Arc`. `StreamParserBuffer` in `media-base-s6` has no
//!   duration setter for that case.
//! - `DecryptingDemuxerStream::LogMetadata` video branch: it needs
//!   `VideoDecoderConfig` media serialization and `VideoTracksProperty`, which
//!   `media-base-s6` does not have. The audio branch is ported.
//!
//! ## Tests not ported
//!
//! These typed tests in `decoder_selector_unittest.cc` run for video and audio. They
//! add a `DecryptingVideoDecoder` or `DecryptingAudioDecoder` through
//! `AddDecryptingDecoder`. Those classes live in `media/filters/decrypting_*_decoder.cc`,
//! which no crate in this workspace has, so the tests cannot be ported yet:
//!
//! - `ClearStream_NoClearDecoder`
//! - `EncryptedStream_DecryptAndDecode`
//! - `EncryptedStream_DecryptAndDecode_ExternalFallback`
//!
//! ## Differences from the C++
//!
//! - Buffers are `Arc<StreamParserBuffer>`, and stream objects are `Rc<RefCell<_>>`.
//!   Callbacks hold `Weak` references, and a generation counter discards callbacks
//!   that arrive after a reset or destruction.
//! - The decryptor is passed to `DecryptingDemuxerStream::initialize` as an explicit
//!   argument. The C++ takes it from the CDM context.
//! - Callbacks that C++ wraps with `BindPostTaskToCurrentDefault` are posted to a
//!   `TaskQueue`. A decoder's initialize callback is posted too, because the
//!   decoder's `initialize_decoder` takes `&mut self`, and a synchronous callback
//!   would re-enter the borrow.
//! - The input demuxer stream must answer reads later, through a posted callback. It
//!   must not answer inside `read()`, because the C++ tests rely on that ordering.
//! - In the mock decoders, argument matching checks the stream type and call counts,
//!   not the identity of each buffer. The gmock `StrictMock` checks of unexpected
//!   calls are not reproduced.
pub mod decoder_selector;
pub mod decrypting_demuxer_stream;
pub mod source_buffer_range;
