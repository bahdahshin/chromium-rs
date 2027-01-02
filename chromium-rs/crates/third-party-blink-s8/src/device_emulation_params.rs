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
// The `.cc` file of the traits is `device_emulation_params_mojom_traits.cc`.
pub mod mojom_traits {
    use super::*;

    /// `StructTraits<...DeviceEmulationParamsDataView, ...>::Read`. The C++
    /// nested read of `viewport_offset` (a `gfx::PointF`) fails when x or y is
    /// not finite, and the whole read fails then, so this returns `None`. The
    /// sizes and rectangles are not checked here: `gfx::Size` and `gfx::Rect`
    /// clamp a negative width or height to zero when they are made, in C++ and
    /// in this port, so a negative size can not be held. The device posture is
    /// an enum of this port and cannot hold another value. The other fields
    /// are copied as they are.
    pub fn read(data: &DeviceEmulationParams) -> Option<DeviceEmulationParams> {
        if !data.viewport_offset.x().is_finite() || !data.viewport_offset.y().is_finite() {
            return None;
        }
        Some(data.clone())
    }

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
    fn read_copies_every_field() {
        let params = DeviceEmulationParams {
            screen_type: EmulatedScreenType::Mobile,
            view_position: Some(Point::new(3, 4)),
            device_posture: DevicePostureType::Folded,
            scrollbar_type_override: ScrollbarTypeOverride::Classic,
            force_text_size_adjust: true,
            ..Default::default()
        };
        assert_eq!(mojom_traits::read(&params), Some(params.clone()));
    }

    #[test]
    fn read_rejects_a_viewport_offset_that_is_not_finite() {
        // The C++ gfx::PointF read fails when x or y is not finite.
        let params = DeviceEmulationParams {
            viewport_offset: PointF::new(f32::NAN, 0.0),
            ..Default::default()
        };
        assert_eq!(mojom_traits::read(&params), None);
        let params = DeviceEmulationParams {
            viewport_offset: PointF::new(0.0, f32::INFINITY),
            ..Default::default()
        };
        assert_eq!(mojom_traits::read(&params), None);
    }

    #[test]
    fn read_clamps_nothing_and_keeps_zero_sizes() {
        // gfx::Size and gfx::Rect clamp a negative size to zero when made.
        let params = DeviceEmulationParams {
            screen_size: Size::new(-3, 0),
            viewport_segments: vec![Rect::new(10, -1)],
            ..Default::default()
        };
        assert_eq!(params.screen_size, Size::new(0, 0));
        assert_eq!(params.viewport_segments[0].height(), 0);
        assert_eq!(mojom_traits::read(&params), Some(params.clone()));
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
