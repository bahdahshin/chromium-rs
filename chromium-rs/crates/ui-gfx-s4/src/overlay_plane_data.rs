// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/overlay_plane_data.h` and `ui/gfx/overlay_plane_data.cc`.
//!
//! The Android-only fields (`desired_brightness_ratio` and
//! `protected_video_type`) are not here.

use third_party_api::skia::Color4f;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s2::geometry::rect_f::RectF;
use ui_gfx_s3::color_space::ColorSpace;
use ui_gfx_s5::hdr_metadata::HdrMetadata;

use crate::geometry::rrect_f::RRectF;
use crate::geometry::transform::Transform;
use crate::overlay_priority_hint::OverlayPriorityHint;
use crate::overlay_transform::OverlayTransform;
use crate::overlay_type::OverlayType;

/// `std::variant<gfx::OverlayTransform, gfx::Transform>`: how the buffer of a
/// plane is transformed during composition.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlaneTransform {
    /// An `OverlayTransform`, which transforms the buffer within its bounds.
    Overlay(OverlayTransform),
    /// A full `Transform`.
    Transform(Transform),
}

/// `gfx::OverlayPlaneData`: what a compositor needs to show one overlay plane.
#[derive(Clone, Debug)]
pub struct OverlayPlaneData {
    /// The stacking order of the plane relative to the main framebuffer at
    /// index 0.
    pub z_order: i32,
    /// How the buffer is transformed during composition.
    pub plane_transform: PlaneTransform,
    /// Bounds within the display, in floating point pixel coordinates.
    pub display_bounds: RectF,
    /// Normalized bounds of the image to display in `display_bounds`.
    pub crop_rect: RectF,
    /// Whether alpha blending should be enabled.
    pub enable_blend: bool,
    /// Damage in the display space, as `display_bounds`.
    pub damage_rect: Rect,
    /// Opacity of the plane.
    pub opacity: f32,
    /// Hints for overlay prioritization when delegated composition is used.
    pub priority_hint: OverlayPriorityHint,
    /// The rounded corners of the plane.
    pub rounded_corners: RRectF,
    /// The color space of the overlay.
    pub color_space: ColorSpace,
    /// The HDR metadata required to display this overlay.
    pub hdr_metadata: HdrMetadata,
    /// The background of the overlay, or the color of a solid color quad,
    /// which `is_solid_color` says.
    pub color: Option<Color4f>,
    /// Set if this is a solid color quad.
    pub is_solid_color: bool,
    pub is_root_overlay: bool,
    /// An optional clip rect for this overlay.
    pub clip_rect: Option<Rect>,
    /// The strategy that proposed this overlay.
    pub overlay_type: OverlayType,
}

impl Default for OverlayPlaneData {
    /// `OverlayPlaneData()`: the default member values.
    fn default() -> Self {
        Self {
            z_order: 0,
            plane_transform: PlaneTransform::Overlay(OverlayTransform::default()),
            display_bounds: RectF::default(),
            crop_rect: RectF::new(1.0, 1.0),
            enable_blend: false,
            damage_rect: Rect::default(),
            opacity: 1.0,
            priority_hint: OverlayPriorityHint::default(),
            rounded_corners: RRectF::default(),
            color_space: ColorSpace::default(),
            hdr_metadata: HdrMetadata::default(),
            color: None,
            is_solid_color: false,
            is_root_overlay: false,
            clip_rect: None,
            overlay_type: OverlayType::default(),
        }
    }
}

impl OverlayPlaneData {
    /// `OverlayPlaneData(...)`. A missing `hdr_metadata` is the default one.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        z_order: i32,
        plane_transform: PlaneTransform,
        display_bounds: RectF,
        crop_rect: RectF,
        enable_blend: bool,
        damage_rect: Rect,
        opacity: f32,
        priority_hint: OverlayPriorityHint,
        rounded_corners: RRectF,
        color_space: ColorSpace,
        hdr_metadata: Option<HdrMetadata>,
        color: Option<Color4f>,
        is_solid_color: bool,
        is_root_overlay: bool,
        clip_rect: Option<Rect>,
        overlay_type: OverlayType,
    ) -> Self {
        Self {
            z_order,
            plane_transform,
            display_bounds,
            crop_rect,
            enable_blend,
            damage_rect,
            opacity,
            priority_hint,
            rounded_corners,
            color_space,
            hdr_metadata: hdr_metadata.unwrap_or_default(),
            color,
            is_solid_color,
            is_root_overlay,
            clip_rect,
            overlay_type,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_values() {
        let data = OverlayPlaneData::default();
        assert_eq!(data.z_order, 0);
        assert_eq!(data.crop_rect, RectF::new(1.0, 1.0));
        assert_eq!(data.opacity, 1.0);
        assert_eq!(data.color, None);
        assert_eq!(data.clip_rect, None);
        assert_eq!(data.overlay_type, OverlayType::Simple);
        assert!(!data.is_solid_color && !data.is_root_overlay && !data.enable_blend);
    }

    #[test]
    fn missing_hdr_metadata_is_the_default() {
        let data = OverlayPlaneData::new(
            3,
            PlaneTransform::Overlay(OverlayTransform::default()),
            RectF::from_xywh(1.0, 2.0, 3.0, 4.0),
            RectF::new(1.0, 1.0),
            true,
            Rect::default(),
            0.5,
            OverlayPriorityHint::default(),
            RRectF::default(),
            ColorSpace::default(),
            None,
            Some(Color4f::default()),
            true,
            false,
            None,
            OverlayType::Underlay,
        );
        assert_eq!(data.z_order, 3);
        assert_eq!(data.display_bounds, RectF::from_xywh(1.0, 2.0, 3.0, 4.0));
        assert_eq!(data.opacity, 0.5);
        assert!(data.is_solid_color);
        assert_eq!(data.color, Some(Color4f::default()));
        assert_eq!(data.overlay_type, OverlayType::Underlay);
    }
}
