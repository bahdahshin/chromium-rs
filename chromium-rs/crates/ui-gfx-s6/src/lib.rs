// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the `ui/gfx` slice `ui-gfx-s6`.
//!
//! Covers `geometry/cubic_bezier.{h,cc}`, `animation/keyframe/timing_function.{h,cc}`,
//! `color_utils.{h,cc}`, `mojom/color_space_mojom_traits.{h,cc}`,
//! `overlay_layer_id.{h,cc}` and `text_constants.h`. Each file has a module of the
//! same name, without its folders.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `mojom/color_space_mojom_traits.h` and `.cc` are ported against the trait
//!   `color_space_mojom_traits::ColorSpaceFields`. `StructTraits::Read` and the
//!   getters `custom_primary_matrix` and `transfer_params` are generic over it.
//!   `ui-gfx-s3::color_space::ColorSpace` keeps its custom primary matrix and its
//!   transfer parameters private, and has no public accessor or setter for them.
//!   So this crate does not implement `ColorSpaceFields` for it yet. The impl
//!   needs read and write accessors for the two arrays and setters for the four
//!   IDs in `ui-gfx-s3`. The mojom round trip through the bindings is not
//!   exercised, only `read` on the mojom struct.
//! - `OverlayLayerId::RenderPassId` is `base::IdTypeU64<viz::AggregatedRenderPass>`.
//!   Its typed id is not in any crate, so the port takes the raw `u64` value.
//!
//! ## Tests not ported
//!
//! None for `ui/gfx/color_utils_unittest.cc` and
//! `ui/gfx/geometry/cubic_bezier_unittest.cc`: all their `TEST` cases are ported
//! under the same names in snake case. `ui/gfx/mojom/mojom_traits_unittest.cc`:
//! `ColorSpace_InvalidFloats` is ported as
//! `color_space_mojom_traits::tests::read_returns_false_for_invalid_floats`, on
//! the mojom struct and not through serialization. The other tests of that file
//! test other traits.
//!
//! ## Differences from the C++
//!
//! - `gfx::CubicBezier`, `gfx::TimingFunction` and its subclasses, and the
//!   `color_utils` functions keep the C++ arithmetic, in the same order, with
//!   `f32` and `f64` where the C++ uses `float` and `double`.
//! - The C++ `TimingFunction` hierarchy with `unique_ptr` becomes the
//!   `TimingFunction` trait. `Clone()` is `clone_box()`, which returns a
//!   `Box<dyn TimingFunction>`. The C++ default argument of `GetValue` is not
//!   needed, since the trait method takes the limit direction.
//! - `LinearTimingFunction::Point(i)` returns `Option`, because the C++ index is
//!   not checked.
//! - `color_utils::GetContrastRatio` has three overloads in C++, so the port names
//!   them `get_contrast_ratio` (SkColor), `get_contrast_ratio_4f` (SkColor4f) and
//!   `get_contrast_ratio_from_luminances` (float). `AlphaBlend` has two overloads,
//!   `alpha_blend` (SkAlpha) and `alpha_blend_float`. `PickGoogleColor` has the
//!   palette overload `pick_google_color_from_palette`, which is private.
//! - `SkColorToHSL` writes through a pointer in C++, and returns `Hsl` here.
//!   `MakeHSLShiftValid` keeps the `&mut` argument.
//! - The darkest colour and the luminance midpoint are global in C++. They are
//!   thread-local here, so each thread has its own values.
//! - `NOTREACHED()` is `unreachable!`, and `CHECK` is `assert!`, both with `# Panics`
//!   notes. `DCHECK` is `debug_assert!`.
//! - The Skia constants `SK_ColorWHITE`, `SK_ColorBLACK`, `SK_ColorTRANSPARENT`,
//!   `SK_AlphaOPAQUE` and `SK_AlphaTRANSPARENT` are the values of `SkColor.h`. That
//!   header is not in the source tree, so the values are not compared with it. The
//!   test colours `SK_ColorRED`, `SK_ColorYELLOW`, `SK_ColorMAGENTA` and
//!   `SK_ColorLTGRAY` are defined in the test module in the same way.
//! - `SkColor4f::FromColor` is a Skia inline function in `SkColor.h`, which is not in
//!   the source tree. The port scales each channel by `1/255`.
//! - `base::ClampRound` is `as` casts, which round half away from zero and saturate.
//!   NaN becomes 0.
//! - `std::lerp` is the reference form of the standard. `std::midpoint` of floats
//!   is `(a + b) / 2`.
//! - `CubicBezier::solve_curve_x` starts `t0` and `t1` at 0. They stay 0 if no
//!   spline sample is at or above `x`, and the bisection is then skipped.
//! - `StepsTimingFunction::GetValue` does not clamp the step index on the side
//!   that `t` is outside [0, 1], as in the C++.
//! - `OverlayLayerId` keeps the same ordering as the C++ defaulted `operator<=>`.
//!   `ToString` is `to_string_form`.

pub mod color_space_mojom_traits;
pub mod color_utils;
pub mod cubic_bezier;
pub mod overlay_layer_id;
pub mod text_constants;
pub mod timing_function;
