// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash::HoldingSpaceColors`: a colour pair for the dark and the light mode,
//! and the colour choice that uses either a colour id or that pair.

use third_party_api::skia::Color;
use ui_color_s1::color_id::ColorId;

/// `ash::HoldingSpaceColors`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HoldingSpaceColors {
    dark_mode: Color,
    light_mode: Color,
}

impl HoldingSpaceColors {
    /// `HoldingSpaceColors(dark_mode, light_mode)`.
    pub const fn new(dark_mode: Color, light_mode: Color) -> Self {
        Self {
            dark_mode,
            light_mode,
        }
    }

    /// `dark_mode()`: the colour in dark mode.
    pub const fn dark_mode(&self) -> Color {
        self.dark_mode
    }

    /// `light_mode()`: the colour in light mode.
    pub const fn light_mode(&self) -> Color {
        self.light_mode
    }
}

/// `ash::HoldingSpaceColorVariant`: either a colour id that the colour provider
/// resolves, or a fixed pair of colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HoldingSpaceColorVariant {
    /// `ui::ColorId`.
    ColorId(ColorId),
    /// `HoldingSpaceColors`.
    Colors(HoldingSpaceColors),
}

#[cfg(test)]
mod tests {
    use super::*;
    use third_party_api::skia::color_set_rgb;

    #[test]
    fn the_pair_keeps_both_modes() {
        let dark = color_set_rgb(0x10, 0x20, 0x30);
        let light = color_set_rgb(0xf0, 0xe0, 0xd0);
        let colors = HoldingSpaceColors::new(dark, light);
        assert_eq!(colors.dark_mode(), dark);
        assert_eq!(colors.light_mode(), light);
        assert_eq!(colors, HoldingSpaceColors::new(dark, light));
    }

    #[test]
    fn a_variant_holds_either_choice() {
        let colors = HoldingSpaceColors::new(0, 1);
        assert_ne!(
            HoldingSpaceColorVariant::ColorId(7),
            HoldingSpaceColorVariant::Colors(colors)
        );
    }
}
