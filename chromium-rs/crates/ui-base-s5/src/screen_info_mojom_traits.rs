// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `display::mojom::ScreenInfo` traits: reads a `ScreenInfo` from its mojom
//! form.
//!
//! The getters of the C++ `StructTraits` are ported as the functions
//! `device_scale_factor`, `rect`, and so on, which read the field of a
//! `ScreenInfo`. `read_screen_info` is the `Read` of the C++ traits.
//!
//! The display color spaces are read by the mojom traits of
//! `ui/gfx/mojom/display_color_spaces_mojom_traits`, which no crate has. The
//! caller passes that read as `read_display_color_spaces`.

use chromium_mojom::ui::display::mojom::screen_info::ScreenInfo as MojomScreenInfo;
use chromium_mojom::ui::display::mojom::screen_orientation::ScreenOrientation;
use chromium_mojom::ui::gfx::geometry::mojom::geometry::Rect as MojomRect;
use chromium_mojom::ui::gfx::mojom::display_color_spaces::DisplayColorSpaces as MojomDisplayColorSpaces;
use ui_base_s1::screen_info::ScreenInfo;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s3::display_color_spaces::DisplayColorSpaces;

/// `StructTraits::device_scale_factor`.
pub fn device_scale_factor(r: &ScreenInfo) -> f32 {
    r.device_scale_factor
}

/// `StructTraits::text_scale_multiplier`.
pub fn text_scale_multiplier(r: &ScreenInfo) -> f32 {
    r.text_scale_multiplier
}

/// `StructTraits::display_color_spaces`.
pub fn display_color_spaces(r: &ScreenInfo) -> &DisplayColorSpaces {
    &r.display_color_spaces
}

/// `StructTraits::depth`.
pub fn depth(r: &ScreenInfo) -> i32 {
    r.depth
}

/// `StructTraits::handwriting_radius`.
pub fn handwriting_radius(r: &ScreenInfo) -> i32 {
    r.handwriting_radius
}

/// `StructTraits::depth_per_component`.
pub fn depth_per_component(r: &ScreenInfo) -> i32 {
    r.depth_per_component
}

/// `StructTraits::is_monochrome`.
pub fn is_monochrome(r: &ScreenInfo) -> bool {
    r.is_monochrome
}

/// `StructTraits::rect`.
pub fn rect(r: &ScreenInfo) -> &Rect {
    &r.rect
}

/// `StructTraits::available_rect`.
pub fn available_rect(r: &ScreenInfo) -> &Rect {
    &r.available_rect
}

/// `StructTraits::orientation_type`.
pub fn orientation_type(r: &ScreenInfo) -> ScreenOrientation {
    r.orientation_type
}

/// `StructTraits::orientation_angle`.
pub fn orientation_angle(r: &ScreenInfo) -> u16 {
    r.orientation_angle
}

/// `StructTraits::is_extended`.
pub fn is_extended(r: &ScreenInfo) -> bool {
    r.is_extended
}

/// `StructTraits::is_primary`.
pub fn is_primary(r: &ScreenInfo) -> bool {
    r.is_primary
}

/// `StructTraits::is_internal`.
pub fn is_internal(r: &ScreenInfo) -> bool {
    r.is_internal
}

/// `StructTraits::label`.
pub fn label(r: &ScreenInfo) -> &str {
    &r.label
}

/// `StructTraits::display_frequency`.
pub fn display_frequency(r: &ScreenInfo) -> f32 {
    r.display_frequency
}

/// `StructTraits::display_id`.
pub fn display_id(r: &ScreenInfo) -> i64 {
    r.display_id
}

/// `RectTraits::Read` of `ui/gfx/geometry/mojom/geometry_mojom_traits.h`: a
/// negative width or height is rejected.
fn read_rect(data: &MojomRect) -> Option<Rect> {
    if data.width < 0 || data.height < 0 {
        return None;
    }
    Some(Rect::from_xywh(data.x, data.y, data.width, data.height))
}

/// `StructTraits<ScreenInfoDataView, ScreenInfo>::Read`.
///
/// A scale factor that is not valid is rejected, and so is any part that is
/// rejected. The unsigned mojom fields are stored as `i32` with the same bits,
/// as the C++ assignment does.
///
/// `read_display_color_spaces` is the read of the display color spaces. It
/// returns `None` if the data is rejected.
pub fn read_screen_info(
    data: &MojomScreenInfo,
    read_display_color_spaces: impl FnOnce(&MojomDisplayColorSpaces) -> Option<DisplayColorSpaces>,
) -> Option<ScreenInfo> {
    let device_scale_factor = data.device_scale_factor;
    // Reject non-finite and extreme scale factors, so that conversions between
    // DIPs and pixels cannot overflow.
    if !ScreenInfo::is_valid_device_scale_factor(device_scale_factor) {
        return None;
    }
    // The reads happen in the order of the C++: color spaces, rect, available
    // rect, then label.
    Some(ScreenInfo {
        device_scale_factor: data.device_scale_factor,
        text_scale_multiplier: data.text_scale_multiplier,
        display_color_spaces: read_display_color_spaces(&data.display_color_spaces)?,
        depth: data.depth as i32,
        handwriting_radius: data.handwriting_radius,
        depth_per_component: data.depth_per_component as i32,
        is_monochrome: data.is_monochrome,
        rect: read_rect(&data.rect)?,
        available_rect: read_rect(&data.available_rect)?,
        orientation_type: data.orientation_type,
        orientation_angle: data.orientation_angle,
        is_extended: data.is_extended,
        is_primary: data.is_primary,
        is_internal: data.is_internal,
        label: data.label.clone(),
        display_frequency: data.display_frequency,
        display_id: data.display_id,
    })
}
