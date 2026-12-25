// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the `ui/gfx` slice `ui-gfx-s4`: the 3D geometry types
//! (`Vector3dF`, `Point3F`, `Transform`), the overlay enums, and the
//! `Insets`/`Outsets` string output.
//!
//! The C++ files covered are listed in `PORTED.tsv` next to this crate. Each
//! function there names the Rust item it became, or says why it is missing.
//!
//! ## Not ported
//!
//! - `ui/gfx/geometry/rrect_f.h` (and `rrect_f.cc`, which is not in the
//!   slice). `RRectF` wraps `SkRRect`, and the Skia rounded-rectangle logic
//!   (`setRectRadii`, `MakeRectXY`, `transform`, `inset`, `outset`, `contains`)
//!   is not available to this crate. The `SkRRect` type is not in the
//!   `third_party_api` crate either.
//! - `ui/gfx/geometry/skia_conversions.cc`: the `SkRRect` conversions
//!   (`RRectFToSkRRect`, `RoundedRectToSkRRect`, `RoundedRectFToSkRRect`,
//!   `SkRRectToRRectF`), because they need `RRectF`. The other conversions are
//!   ported, with the stand-in types described below.
//! - `ui/gfx/overlay_plane_data.h` and `overlay_plane_data.cc`. The struct holds
//!   an `RRectF`, an `SkColor4f` and an `HDRMetadata`, and the first two are
//!   not available.
//!
//! The C++ files outside this slice that `Transform` needs, and which are
//! ported in this crate, are listed under "Differences from the C++".
//!
//! ## Tests not ported
//!
//! - `transform_unittest.cc` (about 4400 lines). No test from this file is
//!   ported yet. The `Transform` functions are ported, but not checked against
//!   that file's cases.
//! - `rrect_f_unittest.cc` needs `RRectF`, so it is not ported.
//! - `skia_conversions_unittest.cc`: the five tests that need no `RRectF` are
//!   ported in `geometry/skia_conversions.rs`. The three `SkRRect` tests are
//!   not, as `RRectF` is not ported.
//! - `quad_f_unittest.cc` and `box_unittest.cc`. `geometry/quad_f.rs` and
//!   `geometry/box_f.rs` have one or two tests each of their own, which are not
//!   ports of those files.
//! - `point3_f_unittest.cc` and `vector3d_f_unittest.cc` are ported in full.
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
//! - `Quaternion`, `DecomposedTransform`, `SinCosDegrees`, `BoxF`, `QuadF`,
//!   `PointIsInTriangle` (`triangle_f.cc`) and the functions of
//!   `transform_util.cc` are not in this slice. They are ported in this crate
//!   because the slice's files need them.
//! - `AxisTransform2d::Decompose()` is not in `ui-gfx-s3`, so it is provided as
//!   the free function `axis_transform2d_decompose` in `geometry/transform.rs`.
//! - The Skia types are not a dependency of this crate. The conversions in
//!   `geometry/skia_conversions.rs` use local types with the same fields:
//!   `SkPoint`, `SkIPoint`, `SkSize`, `SkISize`, `SkRect`, `SkIRect`,
//!   `SkMatrix` (row-major 3x3) and `SkM44` (row-major 4x4).
//! - `Quaternion::length()` returns the squared length, as the C++ code does.
//! - `Point3F` and `Vector3dF` `ToString` use `%g` and `%f` through the
//!   `format_g` and `format_f` helpers.

pub mod geometry;
pub mod overlay_priority_hint;
pub mod overlay_transform;
pub mod overlay_type;
