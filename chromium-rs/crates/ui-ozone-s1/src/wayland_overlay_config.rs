// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/ozone/platform/wayland/common/wayland_overlay_config.h` and `.cc`: the
//! configuration of one overlay plane, as the Wayland GPU side sends it to the
//! browser.

use ui_gfx_s1::gpu_fence_handle::GpuFenceHandle;
use ui_gfx_s2::geometry::{Rect, RectF};
use ui_gfx_s3::color_space::ColorSpace;
use ui_gfx_s4::overlay_plane_data::{OverlayPlaneData, PlaneTransform};
use ui_gfx_s4::overlay_priority_hint::OverlayPriorityHint;
use ui_gfx_s4::overlay_transform::OverlayTransform;
use ui_gfx_s5::hdr_metadata::HdrMetadata;

/// `wl::BufferId`.
pub type BufferId = u32;

/// `wl::WaylandOverlayConfig`.
#[derive(Debug)]
pub struct WaylandOverlayConfig {
    /// The stacking order of this overlay plane, relative to the primary plane.
    pub z_order: i32,
    /// How the buffer is transformed during composition. An `OverlayTransform`
    /// transforms the buffer within its bounds and does not change
    /// `bounds_rect`.
    pub transform: PlaneTransform,
    /// Whether alpha blending, with premultiplied alpha, is applied at scanout.
    pub enable_blend: bool,
    /// The priority of this overlay when delegated composition is enabled.
    pub priority_hint: OverlayPriorityHint,
    /// A unique id for the buffer, which identifies the imported wl_buffer in
    /// the browser process.
    pub buffer_id: BufferId,
    /// The scale factor of the GPU side surface with respect to the display.
    pub surface_scale_factor: f32,
    /// Where the overlay is on the display, in physical pixels. After scaling
    /// by the buffer scale, this is the destination rectangle of the Wayland
    /// viewport.
    pub bounds_rect: RectF,
    /// The region of the buffer that is placed inside `bounds_rect`. This is
    /// the source rectangle of the Wayland viewport.
    pub crop_rect: RectF,
    /// The damage, in the display space of `bounds_rect`. It is a hint for a
    /// partial swap.
    pub damage_region: Rect,
    /// The opacity of the overlay, independent of the buffer alpha. Valid
    /// values are [0.0, 1.0].
    pub opacity: f32,
    /// The fence that must be waited on before the buffer content is read by
    /// the display controller or by the GPU.
    pub access_fence_handle: GpuFenceHandle,
    /// The color space of the config. `None` means sRGB.
    pub color_space: Option<ColorSpace>,
    /// The HDR metadata of the config.
    pub hdr_metadata: HdrMetadata,
}

impl Default for WaylandOverlayConfig {
    /// `WaylandOverlayConfig()`: the member initializers of the C++ class.
    fn default() -> Self {
        WaylandOverlayConfig {
            z_order: 0,
            transform: PlaneTransform::Overlay(OverlayTransform::None),
            enable_blend: false,
            priority_hint: OverlayPriorityHint::None,
            buffer_id: 0,
            surface_scale_factor: 1.0,
            bounds_rect: RectF::default(),
            // `gfx::RectF crop_rect = {1.f, 1.f};` is a 1 by 1 rectangle at the
            // origin.
            crop_rect: RectF::new(1.0, 1.0),
            damage_region: Rect::default(),
            opacity: 1.0,
            access_fence_handle: GpuFenceHandle::default(),
            color_space: None,
            hdr_metadata: HdrMetadata::default(),
        }
    }
}

impl WaylandOverlayConfig {
    /// `WaylandOverlayConfig(const gfx::OverlayPlaneData& data,
    /// gfx::GpuFenceHandle fence, BufferId buffer_id, float scale_factor)`.
    /// The color space is `None` when it is sRGB.
    pub fn from_overlay_plane_data(
        data: &OverlayPlaneData,
        fence: GpuFenceHandle,
        buffer_id: BufferId,
        scale_factor: f32,
    ) -> Self {
        WaylandOverlayConfig {
            z_order: data.z_order,
            transform: data.plane_transform,
            enable_blend: data.enable_blend,
            priority_hint: data.priority_hint,
            buffer_id,
            surface_scale_factor: scale_factor,
            bounds_rect: data.display_bounds,
            crop_rect: data.crop_rect,
            damage_region: data.damage_rect,
            opacity: data.opacity,
            access_fence_handle: fence,
            color_space: if data.color_space == ColorSpace::create_srgb() {
                None
            } else {
                Some(data.color_space)
            },
            hdr_metadata: data.hdr_metadata.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_values_match_the_cxx_initializers() {
        let config = WaylandOverlayConfig::default();
        assert_eq!(config.z_order, 0);
        assert_eq!(
            config.transform,
            PlaneTransform::Overlay(OverlayTransform::None)
        );
        assert!(!config.enable_blend);
        assert_eq!(config.buffer_id, 0);
        assert_eq!(config.surface_scale_factor, 1.0);
        assert_eq!(config.crop_rect, RectF::new(1.0, 1.0));
        assert_eq!(config.opacity, 1.0);
        assert!(config.color_space.is_none());
        assert!(config.access_fence_handle.is_null());
    }
}
