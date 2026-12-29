// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the `ui/gfx/geometry` files of slice `ui-gfx-s4`: `Point3F`,
//! `Transform`, `BoxF`, `QuadF`, `RRectF` and `RRectFBuilder`, the transform
//! helpers of `transform_util.cc`, `PointIsInTriangle`, the `SkRRect`
//! conversions, the overlay enums and `OverlayPlaneData`.
//!
//! C++ files covered: `ui/gfx/geometry/box_f.h` and `box_f.cc`,
//! `insets_outsets_f_base.cc`, `point3_f.h` and `point3_f.cc`, `quad_f.h` and
//! `quad_f.cc`, `rrect_f.h` and `rrect_f.cc`, `rrect_f_builder.h` and
//! `rrect_f_builder.cc`, `skia_conversions.h` and `skia_conversions.cc`,
//! `transform.h` and `transform.cc`, `transform_util.h` and
//! `transform_util.cc`, `triangle_f.h` and `triangle_f.cc`,
//! `ui/gfx/overlay_plane_data.h` and `overlay_plane_data.cc`,
//! `ui/gfx/overlay_priority_hint.h`, `ui/gfx/overlay_transform.h` and
//! `ui/gfx/overlay_type.h`. The `PORTED.tsv` file next to this crate names the
//! Rust item for each C++ function.
//!
//! ## Not ported
//!
//! Nothing in the covered files is left out. No function is marked as
//! Windows, Apple, Android or Fuchsia only, and no Linux or ChromeOS function
//! is missing.
//!
//! ## Tests not ported
//!
//! - `point3_f_unittest.cc` (6 tests) and `rrect_f_unittest.cc` (24 tests),
//!   `skia_conversions_unittest.cc` (8 tests), `transform_unittest.cc` (120
//!   tests), `quad_f_unittest.cc` (17 tests), `box_unittest.cc` (8 tests) and
//!   `transform_util_unittest.cc` (8 tests) are ported. The first two are unit
//!   tests in their modules, and the others are in `tests/`.
//! - `vector3d_f_unittest.cc` is not ported here. It tests `Vector3dF`, which is
//!   in `ui-gfx-s3`.
//! - Ten cases of `transform_unittest.rs` fail. The matrix decomposition in
//!   `ui-gfx-s3` (`Matrix44::Decompose2d`, in `matrix44_ext.rs`) reads the
//!   elements at (row 0, column 1) and (row 1, column 0) the wrong way round.
//!   Swapping them makes all 120 cases pass. The failing cases are
//!   `x_form_test_decompose2d`, `x_form_test_decompose_and_compose`,
//!   `x_form_test_blend_skew`, `x_form_test_blend_for_rotation_about_z`,
//!   `x_form_test_blend_rotate`, `x_form_test_decompose_translate_rotate_scale`,
//!   `x_form_test_extrapolate_skew`, `x_form_test_quaternion_from_rotation_matrix`,
//!   `x_form_test_quaternion_interpolation` and `x_form_test_verify_blend_for_skew`.
//!   The test code follows the C++ and is not changed to hide the failures.
//!
//! ## Differences from the C++
//!
//! - Floats are `f32` and doubles are `f64`, as in C++. Where C++ used
//!   `std::round`, `std::floor`, `std::isnormal` and `std::copysign`, the Rust
//!   standard library functions are used.
//! - `Transform` keeps the C++ layout: a `full_matrix` flag, an
//!   `AxisTransform2d`, and a `Matrix44`. Accessors that return a reference in C++
//!   return a value or reference in Rust with the same meaning.
//! - Functions that could fail in C++ with a `bool` and an out parameter return
//!   `Option`, or a `bool` with the result in a `&mut`, as the C++ signature
//!   says. Nothing panics on caller data.
//! - `Matrix44` member functions defined in `matrix44.cc` (which is not in any
//!   slice) are provided as the `Matrix44Ext` trait in `geometry/matrix44_ext.rs`.
//! - `Quaternion`, `DecomposedTransform` and `AxisTransform2d` are in
//!   `ui-gfx-s3`. `AxisTransform2d::Decompose()` is provided as the free
//!   function `axis_transform2d_decompose` in `geometry/transform.rs`.
//! - The Skia types come from the `third_party_api` crate (`skia::RRect` and
//!   `skia::Rect`). The point, rect, size and matrix conversions in
//!   `geometry/skia_conversions.rs` use local types with the same fields:
//!   `SkPoint`, `SkIPoint`, `SkSize`, `SkISize`, `SkRect`, `SkIRect`,
//!   `SkMatrix` (row-major 3x3) and `SkM44` (row-major 4x4).
//! - `Point3F` `ToString` uses `%g` for each coordinate, through its own
//!   `to_string_cc` method.

pub mod geometry;
pub mod overlay_plane_data;
pub mod overlay_priority_hint;
pub mod overlay_transform;
pub mod overlay_type;
