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
//! - `ui/gfx/geometry/mask_filter_info.h` and `.cc`: [`mask_filter_info`].
//! - `ui/gfx/mojom/mask_filter_info_mojom_traits.h` and `.cc`:
//!   [`mask_filter_info_mojom_traits`].
//! - `ui/gfx/mojom/hdr_static_metadata_mojom_traits.h` and `.cc`:
//!   [`hdr_static_metadata_mojom_traits`].
//! - `ui/gfx/mojom/hdr_metadata_mojom_traits.h` and `.cc`:
//!   [`hdr_metadata_mojom_traits`].
//! - `ui/gfx/mojom/display_color_spaces_mojom_traits.h` and `.cc`:
//!   [`display_color_spaces_mojom_traits`].
//! - `ui/gfx/mojom/swap_result_mojom_traits.h`: [`swap_result_mojom_traits`].
//! - `ui/gfx/mojom/overlay_type_mojom_traits.h`: [`overlay_type_mojom_traits`].
//! - `ui/gfx/mojom/overlay_priority_hint_mojom_traits.h`:
//!   [`overlay_priority_hint_mojom_traits`].
//! - `ui/gfx/mojom/delegated_ink_point_mojom_traits.h` and `.cc`:
//!   [`delegated_ink_point_mojom_traits`].
//! - `ui/display/mojom/display_mode_mojom_traits.h` and `.cc`:
//!   [`display_mode_mojom_traits`].
//! - `services/viz/public/cpp/compositing/returned_resource_mojom_traits.h`:
//!   [`returned_resource_mojom_traits`].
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
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! No row of `PORTED.tsv` is `missing`. The one open point is in the
//! [`display_color_spaces_mojom_traits`] module: its getters and `Read` are
//! generic over [`display_color_spaces_mojom_traits::DisplayColorSpacesMembers`].
//! `ui-gfx-s3` does not implement that trait for `DisplayColorSpaces` yet,
//! because the color spaces and formats of that type are private and it has no
//! accessor for them.
//!
//! The generated mojom enums `SwapResult`, `OverlayType` and
//! `OverlayPriorityHint`, and the generated mojom struct `DelegatedInkPoint` and
//! `DisplayMode`, are not in `chromium-mojom`. Their traits are written against
//! associated types or data view traits of this crate, and the generated types
//! supply the values. `ReturnedResource` is in `chromium-mojom`, and its data
//! view is the trait [`returned_resource_mojom_traits::ReturnedResourceDataView`].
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
//! `ui/gfx/geometry/mask_filter_info_unittest.cc` is ported in
//! `mask_filter_info_tests`, with the two tests `ApplyTransform` and
//! `ApplyAxisTransform2d`. Their Skia calls are the fake `FakeSkia`, which is
//! written from what is known of Skia's rules, since Skia's source is not in
//! the tree. The expected values are the C++ ones.
//!
//! ## Differences from the C++
//!
//! - `gfx::HDRStaticMetadata` keeps its values as `f64`, so the `float` values
//!   of the mojom struct are widened when read, and narrowed again by the
//!   getters.
//! - `MaskFilterInfo::apply_axis_transform` takes the Skia validity check of
//!   `SkRRect::isValid` as a parameter. `MaskFilterInfo::apply_transform` takes
//!   the Skia calls as the trait [`mask_filter_info::SkRRectFunctions`], because
//!   Skia is not in the tree.
//! - `overlay_strategy_to_mojom` and `overlay_strategy_from_mojom` convert
//!   `UnderlayCast` only with this crate's `cast-overlay-strategy` feature,
//!   which turns on the feature of `components-viz-s4`. Without it they give
//!   `None` for `UnderlayCast`.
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
//! - `image_png_rep::size` panics for no data, as the C++ `CHECK` does.
//!   `ImagePngRep::size` of `ui-gfx-s1` gives `(0, 0)` for no data, and is not
//!   used for `Size()`.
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
pub mod delegated_ink_point_mojom_traits;
pub mod display_color_spaces_mojom_traits;
pub mod display_id;
pub mod display_mode_mojom_traits;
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
#[cfg(test)]
mod mask_filter_info_tests;
pub mod native_color_mixers;
pub mod overlay_priority_hint_mojom_traits;
pub mod overlay_strategy_mojom_traits;
pub mod overlay_type_mojom_traits;
pub mod palette;
pub mod rect_based_targeting_utils;
pub mod resource_id_mojom_traits;
pub mod returned_resource_mojom_traits;
pub mod skia_span_util;
pub mod swap_result_mojom_traits;
pub mod system_modal_extension;
pub mod window_shape;
pub mod wm_drag_handler;
