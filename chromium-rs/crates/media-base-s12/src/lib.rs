// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files in `media/base` and `dbus/dbus_statistics` (slice `media-base-s12`).
//!
//! The slice has 25 C++ files and 6 unit test files. Each function of the
//! files is listed in `PORTED.tsv`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Nothing in the 25 files is left out, except the entries of `MessageId` in
//! `localized_strings.h` that are compiled only for Windows
//! (`COMMUNICATIONS_AUDIO_DEVICE_NAME`) or only for Android
//! (`GENERIC_AUDIO_DEVICE_NAME` and the six names after it). They are not
//! compiled on Linux or ChromeOS, so `PORTED.tsv` does not list them.
//!
//! ## Tests not ported
//!
//! - `video_frame_pool_unittest.cc`: `FrameValidAfterPoolDestruction` is
//!   ported as a read, not a write. The C++ test writes to the Y plane of a
//!   wrapped frame after the pool is destroyed. The wrappers of `media-base-s7`
//!   panic in `writable_span`, so the Rust test reads the plane instead and
//!   checks that it is still there and zero.
//!
//! All other tests of the six test files are ported: `sequence_unittest.cc`,
//! `audio_sample_types_unittest.cc`, `data_buffer_unittest.cc`,
//! `format_utils_unittest.cc`, `video_frame_pool_unittest.cc` and
//! `dbus_statistics_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - `DataBuffer` is owned and not reference counted. Mutators take `&mut self`.
//! - `BitstreamBuffer` copies the bytes of its shared memory region when it is
//!   converted to a decoder buffer, because there is no safe way to map the
//!   region without `unsafe`.
//! - `VideoFramePool` runs its release bookkeeping when the next call is made,
//!   not from the frame's destruction observer. `VideoFrame` is not `Send`, so
//!   the observer cannot capture it.
//! - The dbus statistics and the localized string provider are per thread
//!   (`thread_local!`), as C++ global state is per process.
//! - `CdmCallbackPromise` passes resolved values by value to its callback.
//! - Iteration over a `std::list` in `sequence` is linear, as the list has no
//!   random access.
//! - Copy counts in `sequence` only track `Clone`. Moves are not counted.
//! - `Version` is a local stand-in for `base::Version`.
//! - `DataBuffer::from_array` and `copy_from` assert on empty input, as the C++
//!   `CHECK` does.
//! - `BitstreamBuffer::to_decoder_buffer_at` returns `None` for a range that
//!   is not valid.
//! - `OutputDeviceInfo::device_id` is a `String`.
//! - `AudioEncoder` callbacks are posted to a `TaskQueue` held by the base
//!   class, instead of the current task runner.

pub mod async_destroy_video_decoder;
pub mod audio_encoder;
pub mod audio_sample_types;
pub mod bitstream_buffer;
pub mod cdm_callback_promise;
pub mod cdm_capability;
pub mod cdm_factory;
pub mod data_buffer;
pub mod dbus_statistics;
pub mod format_utils;
pub mod localized_strings;
pub mod output_device_info;
pub mod sequence;
pub mod video_frame_pool;
