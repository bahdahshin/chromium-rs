// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `media/cast`, `media/video`,
//! `media/capabilities` and `media/cdm`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `media/cast/constants.h`: [`constants`].
//! - `media/cast/encoding/frame_complexity_estimator.h` and `.cc`:
//!   [`frame_complexity_estimator`]. The C++ unit test
//!   `frame_complexity_estimator_unittest.cc` is ported in
//!   `frame_complexity_estimator_tests`.
//! - `media/cast/sender/performance_metrics_overlay.h` and `.cc`:
//!   [`performance_metrics_overlay`].
//! - `media/video/picture.h` and `.cc`: [`picture`].
//! - `media/video/video_decode_accelerator.h` and `.cc`:
//!   [`video_decode_accelerator`].
//! - `media/capabilities/video_decode_stats_db.h` and `.cc`:
//!   [`video_decode_stats_db`]. The C++ unit test
//!   `video_decode_stats_db_unittest.cc` is ported in
//!   `video_decode_stats_db_tests`.
//! - `media/capabilities/in_memory_video_decode_stats_db_impl.h` and `.cc`:
//!   [`in_memory_video_decode_stats_db_impl`].
//! - `media/capabilities/pending_operations.h` and `.cc`: [`pending_operations`].
//!   The C++ unit test `pending_operations_unittest.cc` is ported in
//!   `pending_operations_tests`.
//! - `media/cdm/cdm_context_ref_impl.h` and `.cc`: [`cdm_context_ref_impl`].
//! - `media/cdm/cdm_allocator.h` and `.cc`: [`cdm_allocator`].
//! - `media/cdm/json_web_key.h` and `.cc`: [`json_web_key`]. The C++ unit test
//!   `json_web_key_unittest.cc` is ported in `json_web_key_tests`.
//!
//! ## Not ported
//!
//! - `media/cdm/json_web_key_fuzzer.cc` is a fuzzer, not a unit test.
//! - `base::EscapeBytesAsInvalidJSONString` (from `base/json/string_escape.cc`)
//!   is a private function of [`json_web_key`], since only this file uses it.
//! - `CdmAllocator::CreationCB` is a type alias, without the code that creates
//!   an allocator. The CDM factory is in another slice.
//! - The `DVLOG` and `LOG` messages of all files are left out.
//! - `DCHECK_CALLED_ON_VALID_THREAD` and the sequence checks are left out. The
//!   types are `Rc`-based and not `Send`, so they are used on one thread.
//!
//! ## Tests not ported
//!
//! All the `TEST` and `TEST_F` functions of the four unit tests of this slice
//! are ported: `PendingOperationsTest` (3), `VideoDecodeStatsDBTest` (3),
//! `FrameComplexityEstimatorTest` (1) and `JSONWebKeyTest` (12).
//!
//! ## Differences from the C++
//!
//! - `VideoDecodeAccelerator` and `VideoDecodeAccelerator::Client` are traits.
//!   The methods whose C++ default is `NOTREACHED()` panic by default. The
//!   `default_delete` of the decoder is [`video_decode_accelerator::destroy`],
//!   which calls `Destroy()`; the decoder is dropped afterwards. `Initialize`
//!   and `TryToSetupDecodeOnSeparateSequence` take a `Weak` client instead of a
//!   raw pointer, and the decode task runner is a
//!   `chromium_base::task::RemotePoster`. The `Decode` overload with a
//!   `DecoderBuffer` is named `decode_with_decoder_buffer`.
//! - [`performance_metrics_overlay::render_performance_metrics_overlay`] takes
//!   the source as an `Rc<VideoFrame>`, and a callback that receives the
//!   metadata of the copy when the copy is destroyed. The C++ code sets the
//!   metadata on the source frame itself; a `Send` destruction observer cannot
//!   hold an `Rc`. The libyuv copies are plain row copies.
//! - [`cdm_context_ref_impl::CdmContextRefImpl`] returns
//!   `Rc<RefCell<dyn CdmContext>>` from `get_cdm_context`. It does not implement
//!   `CdmContextRef`, which returns `&mut dyn CdmContext`.
//! - [`cdm_allocator::CdmAllocator`] has associated types for `cdm::Buffer` and
//!   `VideoFrameImpl`, which are not in any crate.
//! - [`json_web_key`]: the functions with out parameters in C++ return `bool`
//!   and write the out parameters only on success, as C++ does. The functions
//!   that always return a value return it. Key ids and keys are `Vec<u8>`.
//! - [`pending_operations::PendingOperations`] takes the task queue and the
//!   histograms in its constructor. Its operations hold the `TaskId` of their
//!   timeout; destroying an operation before its timeout records the time, as
//!   in the C++ destructor.
//! - [`in_memory_video_decode_stats_db_impl::InMemoryVideoDecodeStatsDBImpl`]
//!   posts its callbacks to the task queue given to its constructor.
//! - The `VideoDescKey` DCHECKs are `debug_assert!`s.
//! - `frame_rate` of [`video_decode_stats_db::VideoDescKey`] is an `i32`, and
//!   the entries are `u64` with wrapping addition, as the C++ unsigned counts.

pub mod cdm_allocator;
pub mod cdm_context_ref_impl;
pub mod constants;
pub mod frame_complexity_estimator;
#[cfg(test)]
mod frame_complexity_estimator_tests;
pub mod in_memory_video_decode_stats_db_impl;
pub mod json_web_key;
#[cfg(test)]
mod json_web_key_tests;
pub mod pending_operations;
#[cfg(test)]
mod pending_operations_tests;
pub mod performance_metrics_overlay;
pub mod picture;
pub mod video_decode_accelerator;
pub mod video_decode_stats_db;
#[cfg(test)]
mod video_decode_stats_db_tests;
