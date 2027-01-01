// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/widget/device_emulation_params.h`.
//!
//! The enums `mojom::EmulatedScreenType`, `mojom::ScrollbarTypeOverride` and
//! `mojom::DevicePostureType` are declared in `.mojom` files that have no
//! generated code in `chromium-mojom`. They are written here with the values of
//! those files, in the same order.

use chromium_mojom::ui::display::mojom::screen_orientation::ScreenOrientation;
use ui_gfx_s1::geometry::point::Point;
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

/// `blink::mojom::EmulatedScreenType` (`widget/device_emulation_params.mojom`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum EmulatedScreenType {
    #[default]
    Desktop = 0,
    Mobile = 1,
}

/// `blink::mojom::ScrollbarTypeOverride` (`widget/device_emulation_params.mojom`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ScrollbarTypeOverride {
    /// Platform scrollbars.
    #[default]
    Default = 0,
    /// Overlay scrollbars.
    Overlay = 1,
    /// Classic scrollbars.
    Classic = 2,
}

/// `blink::mojom::DevicePostureType` (`device_posture/device_posture_provider.mojom`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum DevicePostureType {
    #[default]
    Continuous = 0,
    Folded = 1,
}

/// `blink::DeviceEmulationParams`: the settings of device emulation in
/// DevTools.
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceEmulationParams {
    pub screen_type: EmulatedScreenType,
    pub screen_size: Size,
    pub view_position: Option<Point>,
    pub view_size: Size,
    pub device_scale_factor: f32,
    pub scale: f32,
    pub viewport_offset: PointF,
    pub viewport_scale: f32,
    pub screen_orientation_type: ScreenOrientation,
    pub screen_orientation_angle: u32,
    pub viewport_segments: Vec<Rect>,
    pub device_posture: DevicePostureType,
    pub scrollbar_type_override: ScrollbarTypeOverride,
    pub force_viewport_meta: bool,
    pub force_text_size_adjust: bool,
}

impl Default for DeviceEmulationParams {
    /// The C++ default member values.
    fn default() -> Self {
        Self {
            screen_type: EmulatedScreenType::Desktop,
            screen_size: Size::default(),
            view_position: None,
            view_size: Size::default(),
            device_scale_factor: 0.0,
            scale: 1.0,
            viewport_offset: PointF::new(-1.0, -1.0),
            viewport_scale: 0.0,
            screen_orientation_type: ScreenOrientation::kUndefined,
            screen_orientation_angle: 0,
            viewport_segments: Vec::new(),
            device_posture: DevicePostureType::Continuous,
            scrollbar_type_override: ScrollbarTypeOverride::Default,
            force_viewport_meta: false,
            force_text_size_adjust: false,
        }
    }
}

/// `blink::IsScrollbarTypeOverrideSupported(type)`.
///
/// `classic_scrollbars_supported` stands for the `#if` of the C++: it is true
/// where `BUILDFLAG(IS_WIN) || BUILDFLAG(IS_LINUX) || BUILDFLAG(IS_MAC)` holds.
/// The build flags of Linux and ChromeOS exclude each other, so the caller
/// gives `true` for Linux and `false` for ChromeOS.
pub const fn is_scrollbar_type_override_supported(
    type_: ScrollbarTypeOverride,
    classic_scrollbars_supported: bool,
) -> bool {
    match type_ {
        ScrollbarTypeOverride::Default | ScrollbarTypeOverride::Overlay => true,
        ScrollbarTypeOverride::Classic => classic_scrollbars_supported,
    }
}

// The getters of `StructTraits<blink::mojom::DeviceEmulationParamsDataView,
// blink::DeviceEmulationParams>`: each returns the field of the same name.
// The `Read` of the C++ traits is in the `.cc` file of another slice.
pub mod mojom_traits {
    use super::*;

    pub fn screen_type(r: &DeviceEmulationParams) -> EmulatedScreenType {
        r.screen_type
    }
    pub fn screen_size(r: &DeviceEmulationParams) -> &Size {
        &r.screen_size
    }
    pub fn view_position(r: &DeviceEmulationParams) -> &Option<Point> {
        &r.view_position
    }
    pub fn view_size(r: &DeviceEmulationParams) -> &Size {
        &r.view_size
    }
    pub fn device_scale_factor(r: &DeviceEmulationParams) -> f32 {
        r.device_scale_factor
    }
    pub fn scale(r: &DeviceEmulationParams) -> f32 {
        r.scale
    }
    pub fn viewport_offset(r: &DeviceEmulationParams) -> &PointF {
        &r.viewport_offset
    }
    pub fn viewport_scale(r: &DeviceEmulationParams) -> f32 {
        r.viewport_scale
    }
    pub fn screen_orientation_type(r: &DeviceEmulationParams) -> ScreenOrientation {
        r.screen_orientation_type
    }
    pub fn screen_orientation_angle(r: &DeviceEmulationParams) -> u32 {
        r.screen_orientation_angle
    }
    pub fn viewport_segments(r: &DeviceEmulationParams) -> &Vec<Rect> {
        &r.viewport_segments
    }
    pub fn device_posture(r: &DeviceEmulationParams) -> DevicePostureType {
        r.device_posture
    }
    pub fn scrollbar_type_override(r: &DeviceEmulationParams) -> ScrollbarTypeOverride {
        r.scrollbar_type_override
    }
    pub fn force_viewport_meta(r: &DeviceEmulationParams) -> bool {
        r.force_viewport_meta
    }
    pub fn force_text_size_adjust(r: &DeviceEmulationParams) -> bool {
        r.force_text_size_adjust
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_cpp_member_initializers() {
        let params = DeviceEmulationParams::default();
        assert_eq!(params.screen_type, EmulatedScreenType::Desktop);
        assert_eq!(params.scale, 1.0);
        assert_eq!(params.viewport_offset, PointF::new(-1.0, -1.0));
        assert_eq!(
            params.screen_orientation_type,
            ScreenOrientation::kUndefined
        );
        assert_eq!(params.device_posture, DevicePostureType::Continuous);
        assert_eq!(
            params.scrollbar_type_override,
            ScrollbarTypeOverride::Default
        );
        assert_eq!(params.view_position, None);
    }

    #[test]
    fn scrollbar_override_support_follows_the_platform() {
        assert!(is_scrollbar_type_override_supported(
            ScrollbarTypeOverride::Default,
            false
        ));
        assert!(is_scrollbar_type_override_supported(
            ScrollbarTypeOverride::Overlay,
            false
        ));
        assert!(is_scrollbar_type_override_supported(
            ScrollbarTypeOverride::Classic,
            true
        ));
        assert!(!is_scrollbar_type_override_supported(
            ScrollbarTypeOverride::Classic,
            false
        ));
    }

    #[test]
    fn getters_return_the_fields() {
        let params = DeviceEmulationParams {
            force_viewport_meta: true,
            viewport_segments: vec![Rect::default()],
            ..Default::default()
        };
        assert!(mojom_traits::force_viewport_meta(&params));
        assert_eq!(mojom_traits::viewport_segments(&params).len(), 1);
        assert_eq!(mojom_traits::scale(&params), 1.0);
    }
}
