// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/display/screen_info.{h,cc}`: the information about one screen
//! that is sent to renderers.
//!
//! The C++ struct has a default constructor. The default of its
//! `display_color_spaces` member is in `display_color_spaces.cc` in `ui-gfx-s3`,
//! which has no constructor yet. [`ScreenInfo::new`] therefore takes that value.
//! The other members have the defaults of the C++ header.

use chromium_mojom::ui::display::mojom::screen_orientation::ScreenOrientation;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s2::printf::format_g;
use ui_gfx_s3::display_color_spaces::DisplayColorSpaces;

use crate::display_constants::{DEFAULT_DISPLAY_ID, INVALID_DISPLAY_ID};

/// `display::ScreenInfo`: one screen. It roughly parallels `display::Display`.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenInfo {
    /// The device scale factor: the ratio of physical to logical pixels. It must
    /// pass [`ScreenInfo::is_valid_device_scale_factor`].
    pub device_scale_factor: f32,
    /// The system text scale multiplier. It is already part of the device scale
    /// factor.
    pub text_scale_multiplier: f32,
    /// The colour spaces that the display uses for each kind of content.
    pub display_color_spaces: DisplayColorSpaces,
    /// The screen depth, in bits per pixel.
    pub depth: i32,
    /// The area around an editable region where handwriting should still be
    /// possible.
    pub handwriting_radius: i32,
    /// The bits per colour component.
    pub depth_per_component: i32,
    /// True for a black and white printer.
    pub is_monochrome: bool,
    /// The monitor rectangle, in virtual-screen coordinates.
    pub rect: Rect,
    /// The work area rectangle, in virtual-screen coordinates.
    pub available_rect: Rect,
    /// The orientation type, such as landscape-primary.
    pub orientation_type: ScreenOrientation,
    /// The orientation angle of the displayed content, in degrees. It is the
    /// opposite of the physical rotation.
    pub orientation_angle: u16,
    /// True if this screen is part of an extended visual workspace.
    pub is_extended: bool,
    /// True if the OS designates this screen as the primary one.
    pub is_primary: bool,
    /// True for a built-in panel, such as a laptop display.
    pub is_internal: bool,
    /// A user-friendly label for the screen.
    pub label: String,
    /// The refresh rate of the display.
    pub display_frequency: f32,
    /// The display ID, for internal tracking only.
    pub display_id: i64,
}

impl ScreenInfo {
    /// `display::ScreenInfo::kInvalidDisplayId`, which is exposed to Blink.
    pub const INVALID_DISPLAY_ID: i64 = INVALID_DISPLAY_ID;

    /// `ScreenInfo::ScreenInfo()` with the colour spaces given. The other
    /// members have the defaults of the C++ header.
    pub fn new(display_color_spaces: DisplayColorSpaces) -> Self {
        Self {
            device_scale_factor: 1.0,
            text_scale_multiplier: 1.0,
            display_color_spaces,
            depth: 0,
            handwriting_radius: 0,
            depth_per_component: 0,
            is_monochrome: false,
            rect: Rect::default(),
            available_rect: Rect::default(),
            orientation_type: ScreenOrientation::kUndefined,
            orientation_angle: 0,
            is_extended: false,
            is_primary: false,
            is_internal: false,
            label: String::new(),
            display_frequency: 0.0,
            display_id: DEFAULT_DISPLAY_ID,
        }
    }

    /// `ScreenInfo::IsValidDeviceScaleFactor`: true if the scale is in a sane
    /// range. It is far wider than any real display, and NaN is refused.
    pub const fn is_valid_device_scale_factor(device_scale_factor: f32) -> bool {
        device_scale_factor >= 0.01 && device_scale_factor <= 100.0
    }

    /// `ScreenInfo::ToString`: a debugging description of the screen.
    pub fn to_debug_string(&self) -> String {
        format!(
            "ScreenInfo[{}] \"{}\" bounds=[{}] avail=[{}] scale={} freq={} {} {} {}",
            self.display_id,
            self.label,
            self.rect,
            self.available_rect,
            format_g(f64::from(self.device_scale_factor)),
            format_g(f64::from(self.display_frequency)),
            to_orientation_string(self.orientation_type),
            if self.is_internal {
                "internal"
            } else {
                "external"
            },
            if self.is_primary {
                "primary"
            } else {
                "secondary"
            },
        )
    }
}

/// `ToOrientationString`: a debugging name for the orientation type.
fn to_orientation_string(orientation_type: ScreenOrientation) -> &'static str {
    match orientation_type {
        ScreenOrientation::kUndefined => "Undefined",
        ScreenOrientation::kPortraitPrimary => "PortraitPrimary",
        ScreenOrientation::kPortraitSecondary => "PortraitSecondary",
        ScreenOrientation::kLandscapePrimary => "LandscapePrimary",
        ScreenOrientation::kLandscapeSecondary => "LandscapeSecondary",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_device_scale_factor_range() {
        assert!(ScreenInfo::is_valid_device_scale_factor(1.0));
        assert!(ScreenInfo::is_valid_device_scale_factor(0.01));
        assert!(ScreenInfo::is_valid_device_scale_factor(100.0));
        assert!(!ScreenInfo::is_valid_device_scale_factor(0.009));
        assert!(!ScreenInfo::is_valid_device_scale_factor(100.5));
        assert!(!ScreenInfo::is_valid_device_scale_factor(f32::NAN));
    }

    #[test]
    fn orientation_names() {
        assert_eq!(
            to_orientation_string(ScreenOrientation::kUndefined),
            "Undefined"
        );
        assert_eq!(
            to_orientation_string(ScreenOrientation::kLandscapeSecondary),
            "LandscapeSecondary"
        );
    }
}
