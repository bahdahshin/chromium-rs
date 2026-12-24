// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `media/muxers` slice, part 2: the muxer interface, the
//! MP4 type conversions and the muxer timestamp adapter.
//!
//! ## C++ files covered
//!
//! - `media/muxers/muxer.h`, `muxer.cc`: [`muxer`]. The interface and its frame
//!   and video parameter types. The C++ `VideoParameters` constructor that
//!   reads a `VideoFrame` is not ported, as noted there.
//! - `media/muxers/mp4_type_conversion.h`, `mp4_type_conversion.cc`:
//!   [`mp4_type_conversion`].
//! - `media/muxers/muxer_timestamp_adapter.h`, `muxer_timestamp_adapter.cc`:
//!   [`muxer_timestamp_adapter`].
//!
//! ## Not ported
//!
//! - `media/muxers/webm_muxer.h`, `webm_muxer.cc`: the muxer writes through
//!   libwebm (`mkvmuxer::Segment` and `mkvmuxer::IMkvWriter`). That is a
//!   third-party C++ library outside this slice, and there is no Rust
//!   replacement here. Porting the file would mean porting libwebm, or
//!   writing a trait over all of its calls and a fake for it. The unit tests
//!   check the bytes that libwebm writes, so they cannot be ported without it.
//! - `media/muxers/mp4_muxer_delegate.h`, `mp4_muxer_delegate.cc`: the file
//!   builds MP4 boxes with `Mp4MovieBoxWriter` and `Mp4FragmentBoxWriter`,
//!   which are in `media/muxers` but outside this slice. The file is mostly
//!   calls into those writers, and its tests check the box bytes. The porter
//!   brief says not to port a file that mostly forwards to unported code.
//! - `media/muxers/mp4_muxer_delegate_fragment.h`,
//!   `mp4_muxer_delegate_fragment.cc`: same reason as `mp4_muxer_delegate`.
//!   It writes fragments through `Mp4FragmentBoxWriter`.
//!
//! ## Tests not ported
//!
//! - `media/muxers/webm_muxer_unittest.cc`: needs libwebm, see above.
//! - `media/muxers/mp4_muxer_delegate_unittest.cc`: needs the MP4 box writers,
//!   see above.
//!
//! The tests of the three covered files are ported. They keep the inputs and
//! expected values of the C++ tests. `muxer_timestamp_adapter_unittest.cc`
//! uses `TaskEnvironment` mock time. The adapter takes `now` as an argument
//! and never reads the clock, so the Rust tests pass the times in directly.
//! Each test keeps the same expected values. The C++ `Frame` helper, the
//! `DecoderBuffer` and the `AudioParameters` and `VideoFrame` objects are
//! replaced by [`muxer::EncodedBuffer`] and by the test's own types.
//!
//! ## Differences from the C++
//!
//! - Outside types are type parameters. [`muxer::MediaTypes`] takes the audio
//!   parameters, video parameters, codec description and buffer types from
//!   the caller. [`muxer::EncodedBuffer`] is the part of `DecoderBuffer` that
//!   the adapter uses (size, key-frame flag). `std::variant` becomes
//!   [`muxer::FrameParams`]. The adapter takes the audio or video parameters
//!   from the caller, so the C++ implicit variant wrapping is explicit.
//! - `Muxer::VideoParameters` is generic over the codec, color space and
//!   transformation types. Its `VideoFrame` constructor is not ported.
//! - The C++ `Muxer::EncodedFrame` is move-only. The Rust type is moved by
//!   value and has no copy.
//! - `MuxerTimestampAdapter` drops the C++ field `max_data_output_interval_`.
//!   The C++ `.cc` file never reads it. The field `has_seen_video_` is not
//!   kept either, for the same reason.
//! - The `DCHECK` that the queues are not both empty in `FlushNextFrame` is
//!   not a panic. The Rust code returns true without a put. Both callers test
//!   this first, so the path is not reached.
//! - The `DCHECK` that the frame data is not empty in `FlushNextFrame` is not
//!   checked. The frame is passed to the muxer, as in a release build of C++.
//! - Logging (`DVLOG`, `DLOG`) and tracing (`TRACE_EVENT`) are not ported.
//! - `ConvertToTimescale` casts the result with a saturating cast. C++ is
//!   undefined for a negative or out-of-range result.
//! - `ConvertIso639LanguageCodeToU16` takes `&str`. C++ takes a byte view.
//!   The byte length check is the same.
//! - `MP4_EPOCH` is a constant of [`chromium_base::time::Time`]. The Rust
//!   `Time` counts from 1601, as C++ does, so the value is the same.

pub mod mp4_type_conversion;
pub mod muxer;
pub mod muxer_timestamp_adapter;
