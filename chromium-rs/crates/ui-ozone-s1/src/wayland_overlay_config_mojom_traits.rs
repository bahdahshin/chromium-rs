// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/ozone/platform/wayland/mojom/wayland_overlay_config_mojom_traits.h` and
//! `.cc`: how a `WaylandOverlayConfig` and its transform union are read from
//! and written to the Mojo message.
//!
//! The generated `wl::mojom` data views are not in `chromium-mojom`, so each
//! view is a trait with the reads that the C++ traits call. The write side of
//! `StructTraits` is the set of getter functions in this module. A read that
//! fails returns `false`, and the caller then rejects the whole message.

use chromium_base::feature::FeatureList;
use components_crash_s1::crash_key::CrashKeyString;
use ui_gfx_s1::gpu_fence_handle::GpuFenceHandle;
use ui_gfx_s2::geometry::{Rect, RectF};
use ui_gfx_s3::color_space::ColorSpace;
use ui_gfx_s4::geometry::transform::Transform;
use ui_gfx_s4::overlay_plane_data::PlaneTransform;
use ui_gfx_s4::overlay_priority_hint::OverlayPriorityHint;
use ui_gfx_s4::overlay_transform::OverlayTransform;
use ui_gfx_s5::hdr_metadata::HdrMetadata;

use crate::wayland_overlay_config::WaylandOverlayConfig;

/// The crash key that records why a config was rejected.
static DESERIALIZATION_CRASH_KEY: CrashKeyString<128> =
    CrashKeyString::new("wayland_deserialization");

fn set_deserialization_crash_key(text: &str) {
    DESERIALIZATION_CRASH_KEY.set(text.as_bytes());
}

/// The tags of `wl::mojom::TransformUnionDataView`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransformUnionTag {
    /// `kOverlayTransform`.
    OverlayTransform,
    /// `kMatrixTransform`.
    MatrixTransform,
}

/// `wl::mojom::TransformUnionDataView`: the reads of the union.
pub trait TransformUnionDataView {
    /// `tag()`.
    fn tag(&self) -> TransformUnionTag;

    /// `ReadOverlayTransform`.
    fn read_overlay_transform(&self, out: &mut OverlayTransform) -> bool;

    /// `ReadMatrixTransform`.
    fn read_matrix_transform(&self, out: &mut Transform) -> bool;
}

/// `wl::mojom::WaylandOverlayConfigDataView`: the reads of the struct.
pub trait WaylandOverlayConfigDataView {
    /// `z_order()`.
    fn z_order(&self) -> i32;
    /// `ReadColorSpace`.
    fn read_color_space(&self, out: &mut Option<ColorSpace>) -> bool;
    /// `ReadHdrMetadata`.
    fn read_hdr_metadata(&self, out: &mut HdrMetadata) -> bool;
    /// `ReadTransform`.
    fn read_transform(&self, out: &mut PlaneTransform) -> bool;
    /// `buffer_id()`.
    fn buffer_id(&self) -> u32;
    /// `surface_scale_factor()`.
    fn surface_scale_factor(&self) -> f32;
    /// `ReadBoundsRect`.
    fn read_bounds_rect(&self, out: &mut RectF) -> bool;
    /// `ReadCropRect`.
    fn read_crop_rect(&self, out: &mut RectF) -> bool;
    /// `ReadDamageRegion`.
    fn read_damage_region(&self, out: &mut Rect) -> bool;
    /// `enable_blend()`.
    fn enable_blend(&self) -> bool;
    /// `opacity()`.
    fn opacity(&self) -> f32;
    /// `ReadAccessFenceHandle`.
    fn read_access_fence_handle(&self, out: &mut GpuFenceHandle) -> bool;
    /// `ReadPriorityHint`.
    fn read_priority_hint(&self, out: &mut OverlayPriorityHint) -> bool;
}

/// `UnionTraits::GetTag`.
pub fn transform_union_get_tag(transform: &PlaneTransform) -> TransformUnionTag {
    match transform {
        PlaneTransform::Overlay(_) => TransformUnionTag::OverlayTransform,
        PlaneTransform::Transform(_) => TransformUnionTag::MatrixTransform,
    }
}

/// `UnionTraits::overlay_transform`.
///
/// # Panics
///
/// Panics if `transform` holds a matrix (the C++ `std::get` fails).
pub fn transform_union_overlay_transform(transform: &PlaneTransform) -> OverlayTransform {
    match transform {
        PlaneTransform::Overlay(overlay) => *overlay,
        PlaneTransform::Transform(_) => {
            panic!("transform holds a matrix, not an overlay transform")
        }
    }
}

/// `UnionTraits::matrix_transform`.
///
/// # Panics
///
/// Panics if `transform` holds an overlay transform (the C++ `std::get`
/// fails).
pub fn transform_union_matrix_transform(transform: &PlaneTransform) -> Transform {
    match transform {
        PlaneTransform::Transform(matrix) => *matrix,
        PlaneTransform::Overlay(_) => panic!("transform holds an overlay transform, not a matrix"),
    }
}

/// `UnionTraits::Read`: reads the union into `out`. Returns false if the
/// alternative that the tag names cannot be read.
pub fn transform_union_read(data: &impl TransformUnionDataView, out: &mut PlaneTransform) -> bool {
    match data.tag() {
        TransformUnionTag::OverlayTransform => {
            let mut overlay_transform = OverlayTransform::default();
            if !data.read_overlay_transform(&mut overlay_transform) {
                return false;
            }
            *out = PlaneTransform::Overlay(overlay_transform);
            true
        }
        TransformUnionTag::MatrixTransform => {
            let mut matrix_transform = Transform::default();
            if !data.read_matrix_transform(&mut matrix_transform) {
                return false;
            }
            *out = PlaneTransform::Transform(matrix_transform);
            true
        }
    }
}

/// `StructTraits::Read`: reads the config into `out`. On failure `out` may
/// hold the fields that were read before the failure, as in the C++.
pub fn wayland_overlay_config_read(
    data: &impl WaylandOverlayConfigDataView,
    out: &mut WaylandOverlayConfig,
) -> bool {
    out.z_order = data.z_order();
    if !data.read_color_space(&mut out.color_space) {
        return false;
    }
    if !data.read_hdr_metadata(&mut out.hdr_metadata) {
        return false;
    }
    if !data.read_transform(&mut out.transform) {
        return false;
    }
    out.buffer_id = data.buffer_id();
    if data.surface_scale_factor() <= 0.0 {
        set_deserialization_crash_key("Invalid surface scale factor.");
        return false;
    }
    out.surface_scale_factor = data.surface_scale_factor();
    if !data.read_bounds_rect(&mut out.bounds_rect) {
        return false;
    }
    if !data.read_crop_rect(&mut out.crop_rect) {
        return false;
    }
    if !data.read_damage_region(&mut out.damage_region) {
        return false;
    }
    out.enable_blend = data.enable_blend();
    if data.opacity() < 0.0 || data.opacity() > 1.0 {
        set_deserialization_crash_key("Invalid opacity value.");
        return false;
    }
    out.opacity = data.opacity();
    if !data.read_access_fence_handle(&mut out.access_fence_handle) {
        return false;
    }
    if !data.read_priority_hint(&mut out.priority_hint) {
        return false;
    }
    true
}

/// `StructTraits::z_order`.
pub fn z_order(input: &WaylandOverlayConfig) -> i32 {
    input.z_order
}

/// `StructTraits::color_space`.
pub fn color_space(input: &WaylandOverlayConfig) -> &Option<ColorSpace> {
    &input.color_space
}

/// `StructTraits::hdr_metadata`.
pub fn hdr_metadata(input: &WaylandOverlayConfig) -> &HdrMetadata {
    &input.hdr_metadata
}

/// `StructTraits::transform`.
pub fn transform(input: &WaylandOverlayConfig) -> &PlaneTransform {
    &input.transform
}

/// `StructTraits::buffer_id`.
pub fn buffer_id(input: &WaylandOverlayConfig) -> u32 {
    input.buffer_id
}

/// `StructTraits::surface_scale_factor`.
pub fn surface_scale_factor(input: &WaylandOverlayConfig) -> f32 {
    input.surface_scale_factor
}

/// `StructTraits::bounds_rect`.
pub fn bounds_rect(input: &WaylandOverlayConfig) -> &RectF {
    &input.bounds_rect
}

/// `StructTraits::crop_rect`.
pub fn crop_rect(input: &WaylandOverlayConfig) -> &RectF {
    &input.crop_rect
}

/// `StructTraits::damage_region`.
pub fn damage_region(input: &WaylandOverlayConfig) -> &Rect {
    &input.damage_region
}

/// `StructTraits::enable_blend`.
pub fn enable_blend(input: &WaylandOverlayConfig) -> bool {
    input.enable_blend
}

/// `StructTraits::opacity`.
pub fn opacity(input: &WaylandOverlayConfig) -> f32 {
    input.opacity
}

/// `StructTraits::access_fence_handle`: a clone of the handle, made with
/// `features`.
pub fn access_fence_handle(input: &WaylandOverlayConfig, features: &FeatureList) -> GpuFenceHandle {
    input.access_fence_handle.clone_handle(features)
}

/// `StructTraits::priority_hint`.
pub fn priority_hint(input: &WaylandOverlayConfig) -> &OverlayPriorityHint {
    &input.priority_hint
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A data view that serves the values of `config`, as the generated view
    /// does after the getters of `StructTraits` have written the message.
    struct FakeConfigView<'a> {
        config: &'a WaylandOverlayConfig,
        features: FeatureList,
    }

    impl WaylandOverlayConfigDataView for FakeConfigView<'_> {
        fn z_order(&self) -> i32 {
            z_order(self.config)
        }

        fn read_color_space(&self, out: &mut Option<ColorSpace>) -> bool {
            *out = *color_space(self.config);
            true
        }

        fn read_hdr_metadata(&self, out: &mut HdrMetadata) -> bool {
            *out = hdr_metadata(self.config).clone();
            true
        }

        fn read_transform(&self, out: &mut PlaneTransform) -> bool {
            *out = *transform(self.config);
            true
        }

        fn buffer_id(&self) -> u32 {
            buffer_id(self.config)
        }

        fn surface_scale_factor(&self) -> f32 {
            surface_scale_factor(self.config)
        }

        fn read_bounds_rect(&self, out: &mut RectF) -> bool {
            *out = *bounds_rect(self.config);
            true
        }

        fn read_crop_rect(&self, out: &mut RectF) -> bool {
            *out = *crop_rect(self.config);
            true
        }

        fn read_damage_region(&self, out: &mut Rect) -> bool {
            *out = *damage_region(self.config);
            true
        }

        fn enable_blend(&self) -> bool {
            enable_blend(self.config)
        }

        fn opacity(&self) -> f32 {
            opacity(self.config)
        }

        fn read_access_fence_handle(&self, out: &mut GpuFenceHandle) -> bool {
            *out = access_fence_handle(self.config, &self.features);
            true
        }

        fn read_priority_hint(&self, out: &mut OverlayPriorityHint) -> bool {
            *out = *priority_hint(self.config);
            true
        }
    }

    /// A union view over one `PlaneTransform`.
    struct FakeUnionView(PlaneTransform);

    impl TransformUnionDataView for FakeUnionView {
        fn tag(&self) -> TransformUnionTag {
            transform_union_get_tag(&self.0)
        }

        fn read_overlay_transform(&self, out: &mut OverlayTransform) -> bool {
            *out = transform_union_overlay_transform(&self.0);
            true
        }

        fn read_matrix_transform(&self, out: &mut Transform) -> bool {
            *out = transform_union_matrix_transform(&self.0);
            true
        }
    }

    fn round_trip_union(input: PlaneTransform) -> PlaneTransform {
        let mut output = PlaneTransform::Overlay(OverlayTransform::Invalid);
        assert!(transform_union_read(&FakeUnionView(input), &mut output));
        output
    }

    #[test]
    fn overlay_transform_round_trips() {
        let t = OverlayTransform::RotateClockwise90;
        let output = round_trip_union(PlaneTransform::Overlay(t));
        assert_eq!(output, PlaneTransform::Overlay(t));
    }

    #[test]
    fn matrix_transform_round_trips() {
        let t = Transform::make_scale(2.0, 3.0);
        let output = round_trip_union(PlaneTransform::Transform(t));
        assert_eq!(output, PlaneTransform::Transform(t));
    }

    #[test]
    fn config_round_trips_every_field() {
        let config = WaylandOverlayConfig {
            z_order: 3,
            transform: PlaneTransform::Overlay(OverlayTransform::FlipHorizontal),
            enable_blend: true,
            buffer_id: 42,
            surface_scale_factor: 2.0,
            bounds_rect: RectF::from_xywh(1.0, 2.0, 30.0, 40.0),
            crop_rect: RectF::from_xywh(0.0, 0.0, 0.5, 0.5),
            damage_region: Rect::new(5, 6),
            opacity: 0.5,
            ..WaylandOverlayConfig::default()
        };
        let view = FakeConfigView {
            config: &config,
            features: FeatureList::default(),
        };
        let mut output = WaylandOverlayConfig::default();
        assert!(wayland_overlay_config_read(&view, &mut output));
        assert_eq!(output.z_order, 3);
        assert_eq!(output.transform, config.transform);
        assert!(output.enable_blend);
        assert_eq!(output.buffer_id, 42);
        assert_eq!(output.surface_scale_factor, 2.0);
        assert_eq!(output.bounds_rect, config.bounds_rect);
        assert_eq!(output.crop_rect, config.crop_rect);
        assert_eq!(output.damage_region, config.damage_region);
        assert_eq!(output.opacity, 0.5);
    }

    #[test]
    fn zero_surface_scale_factor_is_rejected() {
        let config = WaylandOverlayConfig {
            surface_scale_factor: 0.0,
            ..WaylandOverlayConfig::default()
        };
        let view = FakeConfigView {
            config: &config,
            features: FeatureList::default(),
        };
        let mut output = WaylandOverlayConfig::default();
        assert!(!wayland_overlay_config_read(&view, &mut output));
    }

    #[test]
    fn opacity_above_one_is_rejected() {
        let config = WaylandOverlayConfig {
            opacity: 1.5,
            ..WaylandOverlayConfig::default()
        };
        let view = FakeConfigView {
            config: &config,
            features: FeatureList::default(),
        };
        let mut output = WaylandOverlayConfig::default();
        assert!(!wayland_overlay_config_read(&view, &mut output));
    }

    #[test]
    #[should_panic]
    fn overlay_getter_on_a_matrix_panics() {
        let _ = transform_union_overlay_transform(&PlaneTransform::Transform(Transform::default()));
    }
}
