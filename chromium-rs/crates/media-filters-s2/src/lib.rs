// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these files of Chromium's media filters and WebM formats:
//!
//! - `media/filters/wsola_internals.{h,cc}` in [`wsola_internals`]
//! - `media/formats/webm/cluster_builder.{h,cc}` in [`cluster_builder`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `media/filters/decoder_stream.{h,cc}`: not yet ported in this crate.
//! - `wsola_internals.cc` selects a SIMD routine at run time. The Rust port
//!   picks the same lane layout and reduction order for AVX2 with FMA, SSE,
//!   and NEON, and the sequential C order elsewhere. It uses no intrinsics.
//!
//! ## Tests not ported
//!
//! - `media/filters/wsola_internals.cc` and `media/formats/webm/cluster_builder.cc`
//!   have no C++ unit test file in the source tree.
//!
//! ## Differences from the C++
//!
//! - `base::HeapArray` is a `Vec<u8>`. Its unused bytes are zero, not uninitialized.
//! - `ClusterBuilder::finish` returns `Box<Cluster>`, as the C++ returns a
//!   `std::unique_ptr<Cluster>`.
//! - `base::SpanWriter` is replaced by a write position into the builder's buffer.
//! - The WebM unknown-size marker comes from `webm_parser::constants::UNKNOWN_SIZE`.
pub mod cluster_builder;
pub mod wsola_internals;
