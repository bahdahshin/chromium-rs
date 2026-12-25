// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the `ui/gfx` slice `ui-gfx-s3`.
//!
//! Covers `ca_layer_params`, `color_space`, `display_color_spaces`,
//! `swap_result`, and the geometry files `axis_transform2d`,
//! `clamp_float_geometry`, `decomposed_transform`, `double4`, `matrix44`,
//! `matrix44_ext`, `point_conversions`, `quaternion`, `rounded_corners_f`,
//! `sin_cos_degrees` and `vector3d_f`. The out-of-line members of
//! `matrix44.cc` are the `Matrix44Ext` trait in `matrix44_ext`.
//!
//! ## Not ported
//!
//! - `ColorSpace(const SkColorSpace*, bool)`: the table-based HLG and PQ
//!   branches are not reachable from this port. See the next section.
//!   [`color_space::get_sdr_white_level_from_pq_sk_transfer_function`] is
//!   ported, but nothing in this crate calls it.
//! - `ColorSpace::ToString` and `operator<<` need the `ColorSpaceSkia`
//!   implementation. `to_string_with` takes it as a parameter.
//!
//! ## Tests not ported
//!
//! - `color_space_unittest.cc`: 8 of its 16 tests are ported. The other 8 are
//!   not ported. Each compares a result with Skia: `SkColorSpace::MakeRGB`,
//!   `Equals`, `transferFn`, `SkNamedPrimariesExt`, or `Contains` with a Skia
//!   color space. This crate has no `ColorSpaceSkia` implementation for tests,
//!   and the expected values need one. They are `ConversionToAndFromSkColorSpace`,
//!   `FromPrimariesAndTransferFn`, `PQAndHLGToSkColorSpace`,
//!   `ExpectationsMatchSRGB`, `AsHDR`, `GetWithCompatSRGB`,
//!   `ColorSpaceUtil::SkcmsMatrixConvert` and `DisplayColorSpacesTest`. Two
//!   of them, `SkcmsMatrixConvert` and `DisplayColorSpacesTest`, also use
//!   `SkNamedGamut::kSRGB`, which is in `third_party/skia` and not in the
//!   sources. The conversions that `SkcmsMatrixConvert` tests are ported as
//!   [`color_space::sk_m44_from_skcms_matrix3x3`] and
//!   [`color_space::skcms_matrix3x3_from_sk_m44`].
//! - `axis_transform2d_unittest.cc`: the `Decompose` test is ported, but its
//!   two `Transform` comparisons per case are not. `Transform` is in
//!   `ui-gfx-s4`, which depends on this crate.
//! - `matrix44_unittest.cc` is not in the source tree, so there is no test
//!   to port for `matrix44.cc`.
//! - `quaternion_unittest.cc`, `vector3d_f_unittest.cc` and
//!   `sin_cos_degrees_unittest.cc`: all tests are ported.
//! - `rounded_corners_f_unittest.cc`: all tests are ported.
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
//! - The members of `Matrix44` that are defined in `matrix44.cc` are the
//!   `Matrix44Ext` trait, not inherent methods, because `ui-gfx-s4` uses the
//!   trait.
//! - `Quaternion::length()` returns the squared length, as the C++ code does.
//! - `ClampFloatGeometry` is written for `f64` inputs, and returns the same
//!   values as the C++ `saturated_cast` with the float geometry handler.
//! - `DCHECK`s and `NOTREACHED`s are not reproduced.

pub mod ca_layer_params;
pub mod color_space;
pub mod display_color_spaces;
pub mod geometry;
pub mod swap_result;
