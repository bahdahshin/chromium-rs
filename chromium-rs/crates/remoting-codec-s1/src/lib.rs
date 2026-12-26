// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's `remoting/codec` (slice 1).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `remoting/codec/scoped_vpx_codec.{h,cc}`: `scoped_vpx_codec.rs`.
//! - `remoting/codec/utils.{h,cc}`: `utils.rs`.
//! - `remoting/codec/video_encoder_active_map.{h,cc}`: `video_encoder_active_map.rs`.
//! - `remoting/codec/webrtc_video_encoder.{h,cc}`: `webrtc_video_encoder.rs`.
//! - `remoting/codec/webrtc_video_encoder_av1.{h,cc}`: `webrtc_video_encoder_av1.rs`.
//! - `remoting/codec/webrtc_video_encoder_vpx.{h,cc}`: `webrtc_video_encoder_vpx.rs`.
//!
//! `desktop_frame.rs`, `desktop_region.rs`, `libyuv.rs`, `libvpx.rs` and
//! `libaom.rs` hold the local stand-ins for webrtc's desktop types and for the
//! libyuv, libvpx and libaom APIs. They are not C++ files of this slice.
//!
//! ## Not ported
//!
//! - libyuv, libvpx and libaom are not ported. They are traits (`Libyuv`,
//!   `Libvpx`, `Libaom`) that the caller implements, so the logic around the
//!   calls is ported and the calls themselves are not.
//! - webrtc's `DesktopFrame`, `DesktopRegion`, `DesktopSize` and `DesktopRect`
//!   are replaced by local types (see `desktop_frame.rs` and
//!   `desktop_region.rs`).
//! - `base::ThreadPool` and `base::CreateJob` are not ported. The strips that
//!   the C++ runs in parallel are run in order on the calling thread.
//! - Perfetto tracing (`TRACE_EVENT`, flows and the process-id prefix of trace
//!   ids) is not ported.
//! - `LOG`, `VLOG` and `DCHECK` statements are not ported. Checks that
//!   protect the code from a broken library result are `assert!`s.
//!
//! ## Tests not ported
//!
//! - `webrtc_video_encoder_unittest.cc`, `EncodeEmitsFeatureScopedPerfettoSlicesAndFlow`:
//!   it checks the Perfetto slices and flows of the encoder, and Perfetto
//!   tracing is not ported.
//! - `utils_unittest.cc`: the starved-pool and no-pool tests have the checks of
//!   `ScopedSaturateForegroundThreadPool` and of `ThreadPoolInstance`, which are
//!   not ported, because the crate has no thread pool. Their frames and output
//!   checks are ported (the starved ones run their strips in order).
//!
//! All other C++ tests are ported, under these Rust names:
//!
//! - `utils_unittest.cc` (module `utils::conversion_tests` and `utils::tests`):
//!   `GetBoundingRect_EmptyRegion` and `GetBoundingRect_MultipleRects` are
//!   `bounding_rect_of_two_rects`. `ConvertDesktopFrameRectToYuv_EmptyRectIsNoOp`,
//!   `ConvertDesktopFrameToNv12_EmptyFrameIsNoOp` and
//!   `ConvertYuvToDesktopFrame_EmptyFrameIsNoOp` are
//!   `convert_rect_of_an_empty_rect_is_a_no_op`,
//!   `convert_to_nv12_of_an_empty_frame_is_a_no_op` and
//!   `convert_yuv_to_desktop_frame_of_an_empty_frame_is_a_no_op`, with a counting
//!   double. `GetRowAlignedRegionTest` (six instances) is
//!   `get_row_aligned_region_coalesces_overlapping_widened_rects` and
//!   `get_row_aligned_region_coalesces_abutting_clipped_widened_rects`.
//!   `ConvertDesktopFrameRectToYuv_I420SubRectAndStrides` and
//!   `ConvertDesktopFrameRectToYuv_I444SubRectAndStrides` are
//!   `rect_to_yuv_i420_sub_rect_and_strides` and `rect_to_yuv_i444_sub_rect_and_strides`.
//!   `ConvertDesktopFrameRegionToYuvAlignmentTest.RowAlignmentAndClipping` (six
//!   instances) is `region_to_yuv_row_alignment_and_clipping`, and
//!   `.OverlappingAlignedRectsProduceCorrectOutput` (six) is
//!   `region_to_yuv_overlapping_aligned_rects_produce_correct_output`.
//!   `ConvertDesktopFrameRegionToYuvParallelTest` (four instances) is
//!   `region_to_yuv_parallel_job_matches_single_pass`.
//!   `ConvertDesktopFrameRegionToYuvStarvedPoolTest` (two instances) and
//!   `ConvertDesktopFrameRegionToYuv_NoThreadPoolRunsSinglePassAboveThreshold` are
//!   `region_to_yuv_completes_when_strips_are_run_in_order` and
//!   `region_to_yuv_above_threshold_matches_whole_frame`.
//!   `ConvertDesktopFrameToNv12BelowThresholdTest` (two sizes) is
//!   `nv12_below_threshold_matches_single_pass_with_padded_strides`.
//!   `ConvertDesktopFrameToNv12ParallelTest` (two sizes) is
//!   `nv12_parallel_job_matches_single_pass`.
//!   `ConvertDesktopFrameToNv12_CompletesInlineWhenThreadPoolStarved` and
//!   `ConvertDesktopFrameToNv12_NoThreadPoolRunsSinglePassAboveThreshold` (the
//!   same frame and checks) are `nv12_completes_when_strips_are_run_in_order`.
//!   `ConvertYuvToDesktopFrameBelowThresholdTest` (eight instances) is
//!   `yuv_to_desktop_frame_below_threshold_matches_single_pass`.
//!   `ConvertYuvToDesktopFrameParallelTest` (eight instances) is
//!   `yuv_to_desktop_frame_parallel_job_matches_single_pass`.
//!   `ConvertYuvToDesktopFrame_CompletesInlineWhenThreadPoolStarved` and
//!   `ConvertYuvToDesktopFrame_NoThreadPoolRunsSinglePassAboveThreshold` (the
//!   same planes and checks) are `yuv_to_desktop_frame_completes_when_strips_are_run_in_order`.
//! - `webrtc_video_encoder_unittest.cc`: `GetEncoderThreadCount_ResolutionTiers`,
//!   `GetEncoderThreadCount_ProcessorCountCap` and `FrameStats_AssignsUniqueTraceIdsAndRefreshes`
//!   are `get_encoder_thread_count_resolution_tiers`,
//!   `get_encoder_thread_count_processor_count_cap` and
//!   `frame_stats_assigns_unique_trace_ids_and_refreshes`.
//! - `webrtc_video_encoder_av1_unittest.cc`: all seven tests are ported in
//!   `webrtc_video_encoder_av1.rs`, with a fake `Libaom` and a no-op `Libyuv`.
//! - `video_encoder_active_map_unittest.cc`: all three tests are ported in
//!   `video_encoder_active_map.rs`.
//!
//! ## Differences from the C++
//!
//! - Strips run in order on one thread. Strips do not overlap, so the output
//!   is the same. The worker count is still computed as in the C++, and the
//!   thread-local CPU-cap override is kept.
//! - `ScopedParallelConversionCpuCapForTesting` and the SIMD alignment of the
//!   tests are per thread, not process-wide, so that tests do not change each
//!   other.
//! - The VP8 thread limit of `SetVp8CodecParameters()` has both branches. The
//!   branch is chosen by `cfg!(target_os = "linux")`. The C++ takes the branch
//!   for ChromeOS and other systems on ChromeOS, because it does not define
//!   `OS_LINUX` there; this crate takes the Linux branch in a ChromeOS build.
//! - `DesktopRegion` is a canonical set of rows of spans, with touching rows
//!   merged. Equality is structural, so two regions with the same pixels
//!   compare equal.
//! - `NextPerfettoFrameTraceId` returns a process-global counter starting at 1.
//!   The C++ prefixes the process id, which is not ported.
//! - Encoded frames own their bytes as `Vec<u8>`, not as a reference-counted
//!   `EncodedImageBuffer`. The encode callback is a `Box<dyn FnOnce>`.
//! - The libvpx and libaom constants (`VPX_*`, `AOM_*`) are typed from memory
//!   and were not compared with the headers, because the headers are not in
//!   the source tree given to this port. They must be checked against the
//!   headers before the traits are implemented against real libraries.
//! - `Libaom::control_active_map(None)` turns the map off. The C++ passes a
//!   null map with the map's rows and columns; `None` carries no size, so the
//!   implementation chooses the size it passes.
//! - `enc_init` in `Libaom` returns `Result<Context, i32>` instead of an
//!   out-parameter plus status code.
//! - Panics: where the C++ has a `CHECK`, the port uses `assert!`. Where it has
//!   a `DCHECK` that only logs in release builds, the port uses `debug_assert!`
//!   and goes on. Input from outside the crate is never unwrapped.

pub mod desktop_frame;
pub mod desktop_region;
pub mod libaom;
pub mod libvpx;
pub mod libyuv;
pub mod scoped_vpx_codec;
pub mod utils;
pub mod video_encoder_active_map;
pub mod webrtc_video_encoder;
pub mod webrtc_video_encoder_av1;
pub mod webrtc_video_encoder_vpx;
