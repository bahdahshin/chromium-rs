// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `media/gpu`, slice s2.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files
//!
//! - `media/gpu/hrd_buffer.h` and `.cc`: [`hrd_buffer`]
//! - `media/gpu/h264_rate_controller.h` and `.cc`: [`h264_rate_controller`]
//! - `media/gpu/windows/d3d12_software_rate_controller.h` and `.cc`:
//!   [`windows::d3d12_software_rate_controller`]
//! - `media/gpu/windows/d3d12_video_encode_av1_tile_layout.h` and `.cc`:
//!   [`windows::d3d12_video_encode_av1_tile_layout`]
//! - `media/gpu/windows/mf_video_encoder_switches.h` and `.cc`:
//!   [`windows::mf_video_encoder_switches`]
//! - `media/gpu/windows/scoped_d3d_buffers.h` and `.cc`:
//!   [`windows::scoped_d3d_buffers`]
//!
//! ## Not ported
//!
//! - `base::raw_span<..., DanglingUntriaged>`: the C++ stores the buffer span
//!   as a raw pointer with a lifetime annotation. The Rust port borrows the
//!   buffer, or the implementer of [`windows::scoped_d3d_buffers::ScopedD3DBuffer`]
//!   holds it.
//! - The `MEDIA_GPU_EXPORT` markers, include guards and the `BASE_DECLARE_FEATURE`
//!   extern declarations: Rust has no separate declaration, and visibility is
//!   `pub`.
//! - The D3D12 and Media Foundation API calls: the C++ files only use the D3D12
//!   subregion struct, which is taken as the trait
//!   [`windows::d3d12_video_encode_av1_tile_layout::FrameSubregionMetadata`].
//!   The rest of the D3D12 encoder is not in this slice.
//! - `std::optional`, `base::expected` and `base::StringPrintf`: they map to
//!   `Option`, `Result` and `format!`.
//!
//! ## Tests not ported
//!
//! None. Every `TEST` and `TEST_F` of the C++ unit tests of this slice is
//! ported, with the same inputs and expected values, in the `#[cfg(test)]`
//! modules. `media/gpu/windows/mf_video_encoder_switches` has no unit test.
//!
//! ## Differences from the C++
//!
//! - [`h264_rate_controller::H264RateController::new`] asserts that
//!   `num_temporal_layers` is between one and three, and that
//!   `layer_settings` has one entry per temporal layer. The C++ code CHECKs
//!   only the upper bound of the temporal layers; the other two are DCHECKs.
//!   The constructor panics on a violation of any of them.
//! - `Fps2MaxQP` and `MaxQP2Fps` have a `NOTREACHED` in C++ for frame rates
//!   outside the table. The port returns the QP or frame rate at the nearest
//!   end of the table.
//! - The long-term window divides by the average bitrate of the base layer,
//!   which may be zero. The port returns a zero window there, where the C++
//!   divides by zero.
//!   `get_hrd_buffer_fullness` panics on a zero buffer size, as the C++ does.
//! - The C++ two-layer aliasing (a `base_layer` and a `curr_layer` reference
//!   into the same layer vector) is restructured into sequential accesses that
//!   read the values into locals first. The results are the same.
//! - `base::MovingMinMax` is not in `chromium-base`, so
//!   [`h264_rate_controller`] has a private ring-buffer stand-in with the same
//!   `min` and `max` behaviour.
//! - C++ `std::clamp`, `std::min` and `std::max` are replaced by the `cpp`
//!   helpers, which keep the C++ result for inverted bounds without panicking.
//! - [`windows::scoped_d3d_buffers::D3DInputBuffer`] holds a boxed
//!   [`windows::scoped_d3d_buffers::ScopedD3DBuffer`] instead of a
//!   `std::unique_ptr`. C++ virtual calls are inherent methods here: the commit
//!   of [`windows::scoped_d3d_buffers::ScopedSequenceD3DInputBuffer`] is its own
//!   method, not an override of the base commit.
//! - `ScopedRandomAccessD3DInputBuffer::data()` is `&mut self`. The C++ method is
//!   `const` but returns a writable span.
//! - `windows::mf_video_encoder_switches`: the features under
//!   `#ifndef ARCH_CPU_X86` are compiled out on 32-bit x86 only, through
//!   `#[cfg(not(target_arch = "x86"))]`. The H.265 feature is declared always,
//!   since the C++ declares it under `BUILDFLAG(ENABLE_PLATFORM_HEVC)`, which is
//!   false in this port, and the feature is read nowhere in this slice.
//! - `base::TimeDelta` in the timestamp mapper uses saturating arithmetic. See
//!   the note on `RateControllerTimestampMapper::map` below.
//!
//! The timestamp mapper's bound `kMaxMappedTimestamp` is `base::Days(365 *
//! 100000)`, which is 3.1536e18 microseconds. That is below `TimeDelta::Max()`,
//! so the bound applies and the mapped timeline stops there.

mod cpp;
pub mod h264_rate_controller;
pub mod hrd_buffer;
pub mod windows;

#[cfg(test)]
mod h264_rate_controller_tests;
