// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the C++ files of slice `media-audio-s2` from Chromium's
//! `media/audio` and `media/gpu/v4l2`:
//!
//! - `media/audio/audio_debug_file_writer`, `audio_debug_recording_helper`,
//!   `audio_debug_recording_manager`: debug recording of audio to WAV files.
//! - `media/audio/audio_device_name`: device names.
//! - `media/audio/audio_device_stats_reporter`: glitch and delay UMA reports.
//! - `media/audio/audio_input_ipc`, `audio_output_ipc`: the IPC interfaces.
//! - `media/gpu/v4l2/mt21/mt21_decompressor`: MT21C to NV12 decompression.
//! - `media/gpu/v4l2/v4l2_vp9_helpers`: VP9 superframe index helpers.
//!
//! The per-function mapping is in `PORTED.tsv`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - Logging (`LOG`, `PLOG`, `DLOG`) and `DCHECK`s are omitted.
//! - `SequenceChecker` and the other thread checks are omitted. The types are
//!   not `Send` where the C++ is bound to one sequence.
//! - The C++ `base::Histogram` UMA calls go to the histograms passed to
//!   `AudioDeviceStatsReporter::new`, not to a global registry.
//! - `sched_setaffinity` and `libyuv::DetilePlane` are not in `std` and are
//!   supplied by the caller through the `ThreadAffinity` and `PlaneDetiler`
//!   traits of `mt21_decompressor`.
//!
//! ## Tests not ported
//!
//! - `v4l2_vp9_helpers_unittest.cc` `ParseAppendedSuperFrameIndex` reads
//!   `test-25fps.vp9`, a test data file that is not in this source tree.
//! - `audio_debug_file_writer_unittest.cc`: the ThreadPool-mode variants of
//!   the `TaskEnvironment` tests check the ordering of posted tasks on the C++
//!   file thread. This port replaces that thread with a worker thread, joined
//!   when the writer is dropped, and it has one execution mode. Each test body
//!   is ported once, as `wave_recording_matches_format`,
//!   `should_reuse_audio_buses_with_pool`, `start_with_invalid_file`,
//!   `start_stop_start_stop`, `deleted_before_recording_finished` and
//!   `destroy_started`.
//!
//! ## Differences from the C++
//!
//! - `AudioDebugFileWriter` runs a worker thread that owns the file. The audio
//!   is converted to 16-bit on the caller's thread, because `AudioBus` is not
//!   `Send`, and the bus is returned to the pool on the caller's side.
//! - IPC delegates are held as `std::rc::Weak<dyn Trait>`, and the file
//!   handles of `SyncSocket` are `std::os::fd::OwnedFd`.
//! - `base::File` is `Option<std::fs::File>`, where `None` is an invalid file.
//! - `AudioDebugRecordingManager` keeps its helpers in a `BTreeMap`. It hands
//!   out ids from a global atomic counter.
//! - `std::list` is a `Vec`.
//! - The MT21 test (`mt21_decompressor_unittest.cc`) runs the decompression 3
//!   times, where the C++ performance test runs 1000 times, and checks the
//!   output once after them. The detiling in that test is a reference written
//!   in the test code, where the C++ uses `libyuv::DetilePlane`.
//! - `MT21Decompressor` keeps its threads alive between calls, as the C++ does.
//!   Each call copies the compressed planes to the threads, because safe Rust
//!   cannot lend the caller's memory to persistent threads. Each thread has its
//!   own pivot buffer. The pivot regions of the jobs do not overlap, so the
//!   output is the same.
//!
pub mod audio_debug_file_writer;
pub mod audio_debug_recording_helper;
pub mod audio_debug_recording_manager;
pub mod audio_device_name;
pub mod audio_device_stats_reporter;
pub mod audio_input_ipc;
pub mod audio_output_ipc;
pub mod mt21_decompressor;
#[cfg(test)]
mod mt21_decompressor_tests;
pub mod v4l2_vp9_helpers;
