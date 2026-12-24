// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the MP4 and WebM muxer helpers in `media/muxers/`.
//!
//! C++ files covered (all in `media/muxers/`):
//! - `box_byte_stream.cc` / `.h`: `box_byte_stream` module.
//! - `mp4_box_writer.cc` / `.h`: `mp4_box_writer` module.
//! - `mp4_muxer_context.cc` / `.h`: `mp4_muxer_context` module.
//! - `mp4_muxer.cc` / `.h`: `mp4_muxer` module.
//! - `mp4_fragment_box_writer.cc` / `.h`: `mp4_fragment_box_writer` module,
//!   with the fragment part of the box model in `writable_boxes`.
//! - `file_webm_muxer_delegate.cc` / `.h`, `live_webm_muxer_delegate.cc` /
//!   `.h`, `memory_webm_muxer_delegate.cc` / `.h`: `webm_muxer_delegate`
//!   module, as traits and state types.
//! - `fourccs` constants used by these files: `fourcc` module.
//!
//! ## Not ported
//! - `mp4_movie_box_writer.cc` / `.h` (the whole `moov` tree). Each writer
//!   serializes a type of `media::mp4::writable_boxes` from
//!   `media/formats/mp4/writable_box_definitions.h`. That model needs the AVC
//!   and HEVC decoder configuration records, the elementary stream descriptor,
//!   colour information and the sample entry types from `media/formats/mp4`,
//!   which are not in this slice. The movie boxes are not in `writable_boxes`.
//! - The libwebm `mkvmuxer::Segment` setup in `InitSegment` of the three WebM
//!   delegates. Their mode and cue settings are returned as `SegmentConfig`.
//! - The `mkvmuxer::IMkvWriter` interface itself, which is a third party API.
//!   Its methods are the `WebmMuxerDelegate` trait.
//! - Logging (`DVLOG`, `LOG_IF`), `SEQUENCE_CHECKER` and
//!   `DETACH_FROM_SEQUENCE`. The crate is not thread checked.
//! - `BoxByteStream::parent_box_size_offsets_`, `Mp4Muxer::seen_audio_` and
//!   `Mp4Muxer::audio_codec_`. The C++ code writes or stores them, but never
//!   reads them. `Mp4Muxer::Reset` is declared but has no definition.
//! - `ConvertIso639LanguageCodeToU16` in `mp4_type_conversion.cc`. It is not
//!   used by these files. `ConvertToTimescale` is copied into the fragment
//!   module, because it is only needed there.
//!
//! ## Tests not ported
//! None of the tests of the three test files in this slice are left out.
//! The movie box writer tests (`mp4_muxer_box_writer_unittest.cc`) are not in
//! this slice.
//!
//! ## Differences from the C++
//! - A `CHECK` or `NOTREACHED` that fails in C++ crashes. Here it is returned
//!   as an error: `BoxError`, `ContextError` or `Mp4MuxerError`. The writers
//!   return `Result`, and the error stops the write.
//! - `DCHECK` is debug only in Chromium, so it is not ported. That covers the
//!   check that a writer has no open boxes, and the check that a live stream
//!   does not go back.
//! - `BoxByteStream::flush` leaves an empty stream that can be written to
//!   again. The C++ stream is unusable after `Flush`.
//! - `BoxByteStream::write_string` takes bytes, because C++ `string_view` is
//!   not always valid UTF-8.
//! - `ConvertToTimescale` uses Rust's saturating `as` cast.
//! - A track index outside the movie track list is an error.
//! - The WebM memory delegate returns -1 from `DoWrite` for a write that would
//!   go past the buffer end. The C++ `subspan` crashes there. A position that
//!   overflowed is `None`, not a crash.
//! - `Mp4Muxer` is generic over its delegate, and the audio and video parameter
//!   types are the delegate's associated types. The C++ code uses
//!   `Muxer::AudioParameters` and `Muxer::VideoParameters`, which are not in
//!   this slice. `DecoderBuffer` is `EncodedData`.
//! - `Muxer::WriteDataCB` is `WriteDataCallback`, a boxed `Fn(&[u8])`.

pub mod box_byte_stream;
pub mod fourcc;
pub mod mp4_box_writer;
pub mod mp4_fragment_box_writer;
pub mod mp4_muxer;
pub mod mp4_muxer_context;
pub mod webm_muxer_delegate;
pub mod writable_boxes;
