// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `media/base` that are listed in the
//! slice `media-base-s3`.
//!
//! ## State
//!
//! This crate has not been accepted, because the C++ tests of
//! `video_frame_layout_unittest.cc` are not ported.
//!
//! ## Files ported
//!
//! - `audio_buffer.h`, `audio_buffer.cc`: [`audio_buffer`]. The tests of
//!   `audio_buffer_unittest.cc` are in `audio_buffer_tests.rs`.
//! - `capture_version.h`, `capture_version.cc`: [`capture_version`].
//! - `color_plane_layout.h`, `color_plane_layout.cc`: [`color_plane_layout`].
//! - `demuxer_stream.h`, `demuxer_stream.cc`: [`demuxer_stream`].
//! - `eme_constants.h`, `eme_constants.cc`: [`eme_constants`].
//! - `encryption_pattern.h`, `encryption_pattern.cc`: [`encryption_pattern`].
//! - `subsample_entry.h`, `subsample_entry.cc`: [`subsample_entry`].
//! - `video_aspect_ratio.h`, `video_aspect_ratio.cc`: [`video_aspect_ratio`].
//! - `video_codecs.h`, `video_codecs.cc`: [`video_codecs`].
//! - `video_frame_layout.h`: [`video_frame_layout`]. Only the type and its
//!   accessors. The factories are in `video_frame_layout.cc`, which is not in
//!   this slice.
//! - `video_frame_metadata.h`, `video_frame_metadata.cc`:
//!   [`video_frame_metadata`].
//!
//! ## Not ported
//!
//! - `video_frame_layout.cc`: its factories (`Create`, `CreateWithStrides`,
//!   `NumPlanes`, `FitsInContiguousBufferOfSize`, `operator<<`) need
//!   `VideoFrame` from `media/base/video_frame.h`, which is in `media-base-s7`.
//! - The Android `ycbcr_info` field of `VideoFrameMetadata`. It is only
//!   compiled for Android.
//! - `AudioBuffer` objects are not reference-counted here. Pointer identity
//!   with a wrapped `AudioBus` is not modeled. See [`audio_buffer`].
//!
//! ## Tests not ported
//!
//! - `video_frame_layout_unittest.cc`: all of its tests use the factories of
//!   `video_frame_layout.cc` (`Create`, `CreateWithStrides`, `CreateWithPlanes`,
//!   `CreateMultiPlanar`). Those factories need `VideoFrame::PlaneSizeInSamples`
//!   and the other `VideoFrame` helpers of `media-base-s7`, which depends on this
//!   crate. Porting them here would make a dependency cycle.
//! - `audio_buffer_unittest.cc`: the parts of these tests that check that memory
//!   is shared, by comparing data pointers, are not ported, because the data
//!   pointers of a buffer or a bus are not modeled. The value checks of the same
//!   tests are ported:
//!   - `WrapExternalMemory`: the pointer checks of the two channels.
//!   - `CreateFromExternalMemoryPlanarF32OddFrames`: the pointer checks, and the
//!     pointer checks after `WrapOrCopyToAudioBus`.
//!   - `CreateFromExternalMemoryBitstream`: the pointer checks of the payload and
//!     of the bus.
//!   - `WrapOrCopyToAudioBus`: the bus shares the planes, and it keeps them after
//!     the buffer is reset.
//!   - `TrimStartWrapOrCopyToAudioBus`: the copy is not the buffer memory, and the
//!     aligned bus wraps it.
//!   - `TrimUpdatesDataSpans`: the span start pointers advance.
//!   - `TrimBitstreamBuffer`: the bitstream pointer does not change.
//!   - `PlanarAccessors`: the span pointers equal the buffer's pointers.
//! - The compile-time `static_assert`s of `audio_buffer_unittest.cc` that check
//!   whether `AudioBuffer::ExternalMemory` and `ExternalMemoryFromPool` can be
//!   copied or moved. The Rust types have their own ownership rules.
//! - The death tests check that a `CHECK` fails. The tests here check that a
//!   panic happens. They do not compare the message.
//!
//! ## Differences from the C++
//!
//! - Float comparisons in the tests use a relative tolerance of 1e-5, not
//!   `ASSERT_FLOAT_EQ` (4 ULP).
//! - Build flags. The C++ `BUILD_*` flags come from the build. This crate
//!   fixes them to the Linux desktop values in `eme_constants`:
//!   `BUILD_USE_PROPRIETARY_CODECS` is true, `BUILD_ENABLE_MSE_MPEG2TS_STREAM_PARSER`
//!   is true, and the platform AC3/EAC3/AC4/DTS/MPEG-H/HEVC/Dolby Vision
//!   flags are false. `media_switches` in `media-base-s2` provides the
//!   other flags.
//! - Feature flags are passed explicitly as `&FeatureList`, instead of read
//!   from a global. The `create` constructors use `FeatureList::default()`.
//! - `scoped_refptr<AudioBuffer>` is an owned `AudioBuffer`.
//! - Sample data in `AudioBuffer` is bytes. Typed access copies the samples.
//! - Pointers in `SubsampleEntry` ranges are `usize` positions.
//! - Failed `CHECK`s panic. `DCHECK`s are `debug_assert!`s.
//! - The C++ base class `ExternalMemory` is the trait
//!   [`audio_buffer::ExternalMemory`].

pub mod audio_buffer;
pub mod capture_version;
pub mod color_plane_layout;
pub mod demuxer_stream;
pub mod eme_constants;
pub mod encryption_pattern;
pub mod subsample_entry;
pub mod video_aspect_ratio;
pub mod video_codecs;
pub mod video_frame_layout;
pub mod video_frame_metadata;
