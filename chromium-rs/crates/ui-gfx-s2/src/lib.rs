// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the `ui/gfx` slice `ui-gfx-s2`.
//!
//! Covers `geometry/{insets, insets_f, insets_outsets_base, point_f, rect,
//! rect_conversions, rect_f, size_f, vector2d, vector2d_f}`, `color_palette`,
//! `extension_set`, `font`, `font_list`, `frame_data`, `gpu_fence`,
//! `native_pixmap`, `native_pixmap_handle`, `video_types` and `vsync_provider`.
//! Lines that only exist for Windows, Apple or Fuchsia are left out and
//! marked `other-system` in `PORTED.tsv`.
//!
//! ## Not ported
//!
//! - `GetFontRenderParams`, the query `FontRenderParamsQuery` and the global
//!   functions of `font_render_params.h`: they are in `font_render_params.cc`
//!   and the Linux code, which are not in this slice. The struct
//!   `FontRenderParams` is ported in `font_render_params.rs`, and its Skia gamma
//!   defaults are not checked against Skia's build configuration.
//! - Apple: `Font::Font(CTFontRef)`, `Font::GetCTFont`, the `CGPoint`,
//!   `CGSize` and `CGRect` conversions for `PointF`, `SizeF`, `Rect` and
//!   `RectF`.
//! - Windows: `Rect::Rect(RECT)` and `Rect::ToRECT`.
//! - Fuchsia fields of `NativePixmapHandle`.
//! - `NativePixmapHandle::CanFitImageForSizeAndFormat`: it is defined in
//!   `native_pixmap_handle.cc`, which is not in this slice. `CloneHandleForIPC`
//!   is ported as `native_pixmap_handle::clone_handle_for_ipc`.
//! - `PlatformFont` (`platform_font.h`) and `OverlayPlaneData` (`ui-gfx-s4`):
//!   the font and overlay types are caller-supplied traits or associated types.
//! - `FontList`: `font_list.h` is ported as an interface only, because
//!   `font_list.cc` is not in this slice.
//! - `InsetsF::ToString`: the declaration is in `insets_outsets_f_base.h`
//!   (`ui-gfx-s1`), and the definition is in `insets_outsets_f_base.cc`
//!   (`ui-gfx-s4`).
//!
//! ## Tests not ported
//!
//! - `font_unittest.cc`: all tests except `WeightConversion` need a real
//!   platform font backend. `WeightConversion` is ported in `font.rs`.
//! - `font_list_unittest.cc`: the tests call `FontList` and its
//!   `ParseDescription`, which are in `font_list.cc`. That file is not in this
//!   slice, so only the interface is here.
//! - `size_f_unittest.cc`: the `ToFlooredSize`, `ToCeiledSize` and
//!   `ToRoundedSize` tests. Those conversions are in `size_conversions.h`,
//!   which no slice ports yet.
//! - `rect_unittest.cc`: the `IS_WIN` `ConstructAndAssign` test, which is
//!   Windows only.
//! - `insets_f_unittest.cc`: the `ToString` test. `InsetsOutsetsFBase::ToString`
//!   is defined in `insets_outsets_f_base.cc`, which is in `ui-gfx-s4` and not
//!   yet ported.

//! ## Differences from the C++
//!
//! - Most arithmetic, `Insets`, `Outsets`, `Size`, `SizeF` and `Vector2d`
//!   types come from `ui-gfx-s1`. The C++ member names are kept through
//!   small traits such as `Vector2dCc`, `InsetsCc`, `PointFCc` and
//!   `SizeFCc`, which delegate to `ui-gfx-s1` rather than re-implementing it.
//! - C++ overloads become differently named functions:
//!   `ScaleRect` is `scale_rect`, `scale_rect_uniform`, `scale_rect_to_size`
//!   and `scale_rect_to_int_size`. `ScaleToEnclosingRect` and the other
//!   scale helpers are split the same way, with an `_uniform` suffix.
//! - `GpuFence` sync-file calls go through the `SyncFile` trait, so they can
//!   be supplied by the caller. `GpuFence::wait` returns `false` where the
//!   C++ `LOG(FATAL)`s.
//! - `DCHECK`s and `LOG(FATAL)`s are not reproduced. For example, `Rect::Contains`
//!   with a negative size returns `false`, which matches the NDEBUG behaviour
//!   the C++ test expects.
//! - `InsetsOutsetsBase::ToString` formats each integer field with `%g`. The
//!   C++ passes `int` to `%g`, which is undefined behaviour; the port formats
//!   the integer value as `%g` would.
//! - Float assertions in the tests use a 4-ULP tolerance, which models
//!   `EXPECT_FLOAT_EQ`. `EXPECT_RECTF_EQ` is modelled as a float check on
//!   x, y, width and height.

pub mod color_palette;
pub mod extension_set;
pub mod font;
pub mod font_list;
pub mod font_render_params;
pub mod frame_data;
pub mod geometry;
pub mod gpu_fence;
pub mod native_pixmap;
pub mod native_pixmap_handle;
pub mod numeric;
pub mod printf;
pub mod trace;
pub mod video_types;
pub mod vsync_provider;
