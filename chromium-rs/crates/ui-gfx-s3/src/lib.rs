// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the `ui/gfx` slice `ui-gfx-s3`.
//!
//! Covers `ca_layer_params`, `color_space`, `display_color_spaces`, `swap_result`,
//! and the geometry files `axis_transform2d`, `clamp_float_geometry`,
//! `double4`, `matrix44`, `point_conversions` and `rounded_corners_f`. 12 of
//! the 15 files are fully ported (792 of 2046 lines). The other lines are
//! listed below.
//!
//! ## Not ported
//!
//! - `ColorSpace::GetSDRWhiteLevelFromPQSkTransferFunction`: it is only used
//!   by the PQ branch of `ColorSpace(const SkColorSpace*)`, which this port
//!   leaves out (see the next section). It needs the `kPQ` constant from
//!   `ColorSpaceSkia::named_transfer_fn`.
//! - `ColorSpace::GetPrimaryMatrix` returning `SkM44`: it needs
//!   `SkM44FromSkcmsMatrix3x3`, which is in `skia_color_space_util.cc`, not in
//!   any slice. `get_primary_matrix` returns the `Matrix3x3` instead.
//! - `ColorSpace::AsGLColorSpace`: the GL enum values come from the GL
//!   headers, which are not in this slice.
//! - `operator<<` for `ColorSpace`: `to_string_with` is the equivalent, and
//!   it needs the `ColorSpaceSkia` implementation.
//! - `CopyMatrixToArray` and `CopyArrayToMatrix`: Rust arrays are `Copy`, so
//!   the conversions are written inline.
//! - `AxisTransform2d::Decompose`: it returns `DecomposedTransform`, which is
//!   in `decomposed_transform.h`, not in any slice.
//! - `Matrix44::PreConcat`, `PostConcat` and `SetCol`: they call `SetConcat`
//!   and similar methods of `matrix44.cc`, which is not in any slice.
//!
//! ## Tests not ported
//!
//! - `color_space_unittest.cc`: 12 of its 16 tests are not ported yet. They
//!   are `ConversionToAndFromSkColorSpace`, `FromPrimariesAndTransferFn`,
//!   `PQAndHLGToSkColorSpace`, `MixedInvalid`, `MixedSRGBWithRec601`,
//!   `MixedHDR10WithRec709`, `GetsPrimariesTransferMatrixAndRange`,
//!   `ExpectationsMatchSRGB`, `ColorSpaceUtil::SkcmsMatrixConvert`, `AsHDR`,
//!   `DisplayColorSpacesTest` and `GetWithCompatSRGB`. This crate has no
//!   `ColorSpaceSkia` implementation for tests yet.
//! - `axis_transform2d_unittest.cc`, `rounded_corners_f_unittest.cc`: all
//!   tests are ported.
//!
//! ## Differences from the C++
//!
//! - `ColorSpace(const SkColorSpace*, bool)` (`from_sk_color_space`) takes the
//!   numerical transfer function path only. [`color_space::ColorSpace`] is
//!   built from `third_party_api::skia::ColorSpace`, which always has a
//!   transfer function and a matrix to XYZ D50, so the table and HLG/PQ
//!   branches and the invalid result of the C++ are not reachable.
//! - The Skia and skcms calls go through the [`color_space::ColorSpaceSkia`]
//!   trait, which the caller implements.
//! - `ClampFloatGeometry` is written for `f64` inputs, and returns the same
//!   values as the C++ `saturated_cast` with the float geometry handler.
//! - `DCHECK`s and `NOTREACHED`s are not reproduced.

pub mod ca_layer_params;
pub mod color_space;
pub mod display_color_spaces;
pub mod geometry;
pub mod swap_result;
