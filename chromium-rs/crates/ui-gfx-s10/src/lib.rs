// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the `ui/gfx` slice `ui-gfx-s10`: the files of the slice that
//! are listed in `PORTED.tsv`, one module for each C++ file pair.
//!
//! C++ files covered, with their modules:
//!
//! - `ui/gfx/geometry/mojom/geometry_mojom_traits.h`: [`geometry_mojom_traits`].
//! - `ui/gfx/geometry/insets_conversions.h` and `.cc`: [`insets_conversions`].
//! - `ui/gfx/geometry/mask_filter_info.h` and `.cc`: [`mask_filter_info`], except
//!   the `Transform` overload of `ApplyTransform`.
//! - `ui/gfx/mojom/mask_filter_info_mojom_traits.h` and `.cc`:
//!   [`mask_filter_info_mojom_traits`].
//! - `ui/gfx/mojom/hdr_static_metadata_mojom_traits.h` and `.cc`:
//!   [`hdr_static_metadata_mojom_traits`].
//! - `ui/gfx/mojom/hdr_metadata_mojom_traits.h` and `.cc`:
//!   [`hdr_metadata_mojom_traits`].
//! - `ui/gfx/mojom/display_color_spaces_mojom_traits.h` and `.cc`, in part:
//!   [`display_color_spaces_mojom_traits`].
//! - `ui/gfx/decorated_text.h` and `.cc`: [`decorated_text`].
//! - `ui/decoration/decoration_source.h` and `.cc`: [`decoration_source`].
//! - `ui/color/dynamic_color/palette.h` and `.cc`: [`palette`]. The functions
//!   of `material_color_utilities` are the [`palette::MaterialColorUtilities`]
//!   trait.
//! - `ui/views/window/window_shape.h` and `.cc`: [`window_shape`].
//! - `ui/gfx/skia_span_util.h` and `.cc`: [`skia_span_util`].
//! - `ui/gfx/image/image_png_rep.h` and `.cc`: [`image_png_rep`], a re-export
//!   of the class in `ui-gfx-s1`.
//! - `ui/native_theme/caption_style.h` and `.cc`: [`caption_style`].
//! - `ui/color/native_color_mixers.h` and `.cc`: [`native_color_mixers`], for
//!   Linux.
//! - `ui/accessibility/ax_tree_source.h`: [`ax_tree_source`].
//! - `ui/accessibility/mojom/ax_tree_id_mojom_traits.h` and `.cc`:
//!   [`ax_tree_id_mojom_traits`].
//! - `ui/display/manager/display_id.h` and `.cc`: [`display_id`].
//! - `ui/views/rect_based_targeting_utils.h` and `.cc`:
//!   [`rect_based_targeting_utils`].
//! - `ui/gl/gl_display_egl_util.h` and `.cc`: [`gl_display_egl_util`].
//! - `ui/gl/mojom/gpu_preference_mojom_traits.h`: [`gpu_preference_mojom_traits`].
//! - `ui/platform_window/extensions/system_modal_extension.h` and `.cc`:
//!   [`system_modal_extension`].
//! - `ui/platform_window/wm/wm_drag_handler.h` and `.cc`: [`wm_drag_handler`].
//! - `services/viz/privileged/cpp/overlay_strategy_mojom_traits.h`:
//!   [`overlay_strategy_mojom_traits`].
//! - `services/viz/public/cpp/compositing/resource_id_mojom_traits.h` and `.cc`:
//!   [`resource_id_mojom_traits`].
//!
//! ## State
//!
//! This crate has not been accepted, because two functions of the mask filter
//! and several message conversions are not ported.
//!
//! ## Not ported
//!
//! These C++ files have rows in `PORTED.tsv` marked `missing`, with the reason
//! in the row: `ui/gfx/mojom/display_color_spaces_mojom_traits.h` and `.cc`
//! (the `color_spaces` and `formats` getters and `Read`),
//! `ui/display/mojom/display_mode_mojom_traits.h` and `.cc`,
//! `ui/gfx/mojom/delegated_ink_point_mojom_traits.h` and `.cc`,
//! `ui/gfx/mojom/overlay_priority_hint_mojom_traits.h`,
//! `ui/gfx/mojom/overlay_type_mojom_traits.h`,
//! `ui/gfx/mojom/swap_result_mojom_traits.h`, and
//! `services/viz/public/cpp/compositing/returned_resource_mojom_traits.h`.
//!
//! The generated mojom enums and structs `OverlayPriorityHint`, `OverlayType`,
//! `SwapResult`, `DelegatedInkPoint` and `DisplayMode` are defined in the
//! `.mojom` files of the source tree, but `chromium-mojom` has no Rust type
//! for them, so their traits cannot be written against it. `chromium-mojom`
//! has `ContentColorUsage`, `HDRMetadata`, `AXTreeID` and `ReturnedResource`.
//!
//! `DisplayColorSpaces` in `ui-gfx-s3` keeps its color spaces and formats
//! private and has no constructor, so the `color_spaces`, `formats` and `Read`
//! traits wait for it. `ReturnedResource` needs the mojom read of
//! `GpuFenceHandle`, which no crate has, and the `SharedImageExportResult` of
//! `gpu-command-buffer-client-s1`, which has no public accessors or constructor.
//!
//! ## Tests not ported
//!
//! `ui/gfx/geometry/mojom/geometry_mojom_traits_unittest.cc` is ported in
//! `geometry_mojom_traits_tests`: each serialize-and-deserialize round trip is
//! the getter functions followed by the `read_*` function of the module. The
//! `ui/views/rect_based_targeting_utils_unittest.cc` tests are ported in the
//! `tests` module of [`rect_based_targeting_utils`].
//! `ui/accessibility/mojom/ax_tree_id_mojom_traits_unittest.cc` is ported in the
//! `tests` module of [`ax_tree_id_mojom_traits`].
//! `ui/gfx/geometry/mask_filter_info_unittest.cc` is not ported.
//! `TEST(MaskFilterInfoTest, ApplyTransform)` checks the `Transform` overload of
//! `ApplyTransform`, which is not ported, because the Skia functions it needs
//! are not in `third-party-api`. `TEST(MaskFilterInfoTest, ApplyAxisTransform2d)`
//! checks the `AxisTransform2d` overload, which is ported as
//! [`mask_filter_info::MaskFilterInfo::apply_axis_transform`]; that test is not
//! written yet, and it needs a fake of `SkRRect::isValid`.
//!
//! ## Differences from the C++
//!
//! - `gfx::HDRStaticMetadata` keeps its values as `f64`, so the `float` values
//!   of the mojom struct are widened when read, and narrowed again by the
//!   getters.
//! - `MaskFilterInfo::apply_axis_transform` takes the Skia validity check of
//!   `SkRRect::isValid` as a parameter, because Skia is not in the tree.
//! - `overlay_strategy_to_mojom` and `overlay_strategy_from_mojom` return
//!   `None` for `UnderlayCast`, which `components-viz-s4` has only behind the
//!   `cast-overlay-strategy` feature.
//! - The Linux versions of the three `native_color_mixers` functions do
//!   nothing, as in the C++.
//! - `read_hdr_metadata` starts from empty metadata and sets each item the
//!   message carries, as the C++ `Read` does.
//! - `read_ax_tree_id` gives `None` for a zero token, which the C++ read
//!   rejects.
//! - `gl_display_egl_util`: the process-wide instance is a `static` behind a
//!   `Mutex`, and the methods take `&self`, because the instance is shared
//!   through an `Arc`. The scoped environment override is a `Box<dyn Send>`
//!   that undoes the override when it is dropped.
//! - `skia_span_util`: `SkPixmap` is given as its image info, row bytes and
//!   pixel memory, since `third-party-api` has no pixmap type. `SkData` is a
//!   trait, and `make_sk_data_from_span_without_copy` takes a shared buffer.
//! - `image_png_rep::ImagePngRep::size` gives `(0, 0)` for no data.
//! - `wm_drag_handler`: the drag operation, drag event source, cursor and
//!   `OSExchangeData` types are associated types of [`wm_drag_handler::WmDragHandler`],
//!   since their mojom types are not in `chromium-mojom`.
//!   `get_wm_drag_handler` takes the handler type, and gives `None` for
//!   another type.
//! - `palette`: the hue and chroma conversions of `material_color_utilities`
//!   are not in the tree, so [`palette::MaterialColorUtilities`] takes them as
//!   a parameter of each call. `TonalPalette::get` panics when the tone is not
//!   between 0 and 100, as the C++ checks do.
//! - `window_shape`: `SkPath::Polygon` is the [`window_shape::SkPathFactory`]
//!   trait, and the mask is returned instead of written to an out parameter.
//! - `decoration_source::DecorationSource` is a trait, and its state is a
//!   [`decoration_source::DecorationSourceBase`] that an implementation holds.
//!   The C++ base class `ui::SafeCastable` is not part of the port.
//! - `system_modal_extension`, `wm_drag_handler`: the window keeps a non-owning
//!   `Weak` handle, as in `ui-gfx-s9`'s `platform_window_properties`.

pub mod ax_tree_id_mojom_traits;
pub mod ax_tree_source;
pub mod caption_style;
pub mod decorated_text;
pub mod decoration_source;
pub mod display_color_spaces_mojom_traits;
pub mod display_id;
pub mod geometry_mojom_traits;
#[cfg(test)]
mod geometry_mojom_traits_tests;
pub mod gl_display_egl_util;
pub mod gpu_preference_mojom_traits;
pub mod hdr_metadata_mojom_traits;
pub mod hdr_static_metadata_mojom_traits;
pub mod image_png_rep;
pub mod insets_conversions;
pub mod mask_filter_info;
pub mod mask_filter_info_mojom_traits;
pub mod native_color_mixers;
pub mod overlay_strategy_mojom_traits;
pub mod palette;
pub mod rect_based_targeting_utils;
pub mod resource_id_mojom_traits;
pub mod skia_span_util;
pub mod system_modal_extension;
pub mod window_shape;
pub mod wm_drag_handler;
