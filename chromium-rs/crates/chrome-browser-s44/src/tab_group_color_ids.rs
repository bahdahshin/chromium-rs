// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/color/tab_group_color_ids.h`.
//!
//! The header holds only the colours of the tab groups, as `gfx::kTabGroup...`
//! constants. Each constant is written here with the same value, in
//! SCREAMING_SNAKE_CASE. The `SkColorSetA` constants are computed with
//! `color_set_a`, as in the C++.

use third_party_api::skia::{color_set_a, color_set_rgb, Color};

/// `gfx::kTabGroupBlueDarkMode`.
pub const TAB_GROUP_BLUE_DARK_MODE: Color = color_set_rgb(0xA8, 0xBC, 0xFF);
/// `gfx::kTabGroupBlueLightMode`.
pub const TAB_GROUP_BLUE_LIGHT_MODE: Color = color_set_rgb(0x43, 0x6B, 0xD7);
/// `gfx::kTabGroupBlueChipLightMode`.
pub const TAB_GROUP_BLUE_CHIP_LIGHT_MODE: Color = color_set_a(TAB_GROUP_BLUE_DARK_MODE, 0x40);
/// `gfx::kTabGroupBlueChipDarkMode`.
pub const TAB_GROUP_BLUE_CHIP_DARK_MODE: Color = color_set_a(TAB_GROUP_BLUE_LIGHT_MODE, 0x40);
/// `gfx::kTabGroupBlueTextDarkMode`.
pub const TAB_GROUP_BLUE_TEXT_DARK_MODE: Color = color_set_rgb(0xD2, 0xE4, 0xFC);
/// `gfx::kTabGroupRedDarkMode`.
pub const TAB_GROUP_RED_DARK_MODE: Color = color_set_rgb(0xFF, 0x92, 0x8B);
/// `gfx::kTabGroupRedLightMode`.
pub const TAB_GROUP_RED_LIGHT_MODE: Color = color_set_rgb(0xDB, 0x1B, 0x2B);
/// `gfx::kTabGroupRedChipLightMode`.
pub const TAB_GROUP_RED_CHIP_LIGHT_MODE: Color = color_set_a(TAB_GROUP_RED_DARK_MODE, 0x40);
/// `gfx::kTabGroupRedChipDarkMode`.
pub const TAB_GROUP_RED_CHIP_DARK_MODE: Color = color_set_a(TAB_GROUP_RED_LIGHT_MODE, 0x40);
/// `gfx::kTabGroupRedTextDarkMode`.
pub const TAB_GROUP_RED_TEXT_DARK_MODE: Color = color_set_rgb(0xF5, 0xCE, 0xCB);
/// `gfx::kTabGroupGreenDarkMode`.
pub const TAB_GROUP_GREEN_DARK_MODE: Color = color_set_rgb(0x87, 0xEB, 0x84);
/// `gfx::kTabGroupGreenLightMode`.
pub const TAB_GROUP_GREEN_LIGHT_MODE: Color = color_set_rgb(0x18, 0x81, 0x29);
/// `gfx::kTabGroupGreenChipLightMode`.
pub const TAB_GROUP_GREEN_CHIP_LIGHT_MODE: Color = color_set_a(TAB_GROUP_GREEN_DARK_MODE, 0x40);
/// `gfx::kTabGroupGreenChipDarkMode`.
pub const TAB_GROUP_GREEN_CHIP_DARK_MODE: Color = color_set_a(TAB_GROUP_GREEN_LIGHT_MODE, 0x40);
/// `gfx::kTabGroupGreenTextDarkMode`.
pub const TAB_GROUP_GREEN_TEXT_DARK_MODE: Color = color_set_rgb(0xCF, 0xEA, 0xD7);
/// `gfx::kTabGroupGreyDarkMode`.
pub const TAB_GROUP_GREY_DARK_MODE: Color = color_set_rgb(0xDF, 0xE2, 0xE9);
/// `gfx::kTabGroupGreyLightMode`.
pub const TAB_GROUP_GREY_LIGHT_MODE: Color = color_set_rgb(0x5F, 0x63, 0x69);
/// `gfx::kTabGroupGreyChipLightMode`.
pub const TAB_GROUP_GREY_CHIP_LIGHT_MODE: Color = color_set_a(TAB_GROUP_GREY_DARK_MODE, 0x80);
/// `gfx::kTabGroupGreyChipDarkMode`.
pub const TAB_GROUP_GREY_CHIP_DARK_MODE: Color = color_set_a(TAB_GROUP_GREY_LIGHT_MODE, 0x80);
/// `gfx::kTabGroupGreyTextDarkMode`.
pub const TAB_GROUP_GREY_TEXT_DARK_MODE: Color = color_set_rgb(0xF2, 0xF3, 0xF4);
/// `gfx::kTabGroupOrangeDarkMode`.
pub const TAB_GROUP_ORANGE_DARK_MODE: Color = color_set_rgb(0xFF, 0xB3, 0x79);
/// `gfx::kTabGroupOrangeLightMode`.
pub const TAB_GROUP_ORANGE_LIGHT_MODE: Color = color_set_rgb(0xFF, 0x94, 0x36);
/// `gfx::kTabGroupOrangeChipLightMode`.
pub const TAB_GROUP_ORANGE_CHIP_LIGHT_MODE: Color = color_set_a(TAB_GROUP_ORANGE_DARK_MODE, 0x40);
/// `gfx::kTabGroupOrangeChipDarkMode`.
pub const TAB_GROUP_ORANGE_CHIP_DARK_MODE: Color = color_set_a(TAB_GROUP_ORANGE_LIGHT_MODE, 0x40);
/// `gfx::kTabGroupOrangeTextLightMode`.
pub const TAB_GROUP_ORANGE_TEXT_LIGHT_MODE: Color = color_set_rgb(0x81, 0x42, 0x00);
/// `gfx::kTabGroupOrangeTextDarkMode`.
pub const TAB_GROUP_ORANGE_TEXT_DARK_MODE: Color = color_set_rgb(0xFB, 0xDD, 0xC6);
/// `gfx::kTabGroupPurpleDarkMode`.
pub const TAB_GROUP_PURPLE_DARK_MODE: Color = color_set_rgb(0xCB, 0x93, 0xFF);
/// `gfx::kTabGroupPurpleLightMode`.
pub const TAB_GROUP_PURPLE_LIGHT_MODE: Color = color_set_rgb(0x9D, 0x39, 0xF3);
/// `gfx::kTabGroupPurpleChipLightMode`.
pub const TAB_GROUP_PURPLE_CHIP_LIGHT_MODE: Color = color_set_a(TAB_GROUP_PURPLE_DARK_MODE, 0x40);
/// `gfx::kTabGroupPurpleChipDarkMode`.
pub const TAB_GROUP_PURPLE_CHIP_DARK_MODE: Color = color_set_a(TAB_GROUP_PURPLE_LIGHT_MODE, 0x40);
/// `gfx::kTabGroupPurpleTextDarkMode`.
pub const TAB_GROUP_PURPLE_TEXT_DARK_MODE: Color = color_set_rgb(0xE9, 0xD2, 0xFD);
/// `gfx::kTabGroupCyanDarkMode`.
pub const TAB_GROUP_CYAN_DARK_MODE: Color = color_set_rgb(0x88, 0xE3, 0xEB);
/// `gfx::kTabGroupCyanLightMode`.
pub const TAB_GROUP_CYAN_LIGHT_MODE: Color = color_set_rgb(0x00, 0x7B, 0x83);
/// `gfx::kTabGroupCyanChipLightMode`.
pub const TAB_GROUP_CYAN_CHIP_LIGHT_MODE: Color = color_set_a(TAB_GROUP_CYAN_DARK_MODE, 0x40);
/// `gfx::kTabGroupCyanChipDarkMode`.
pub const TAB_GROUP_CYAN_CHIP_DARK_MODE: Color = color_set_a(TAB_GROUP_CYAN_LIGHT_MODE, 0x40);
/// `gfx::kTabGroupCyanTextDarkMode`.
pub const TAB_GROUP_CYAN_TEXT_DARK_MODE: Color = color_set_rgb(0xCB, 0xF0, 0xF8);
/// `gfx::kTabGroupPinkDarkMode`.
pub const TAB_GROUP_PINK_DARK_MODE: Color = color_set_rgb(0xFF, 0x96, 0xDE);
/// `gfx::kTabGroupPinkLightMode`.
pub const TAB_GROUP_PINK_LIGHT_MODE: Color = color_set_rgb(0xC8, 0x09, 0xA8);
/// `gfx::kTabGroupPinkChipLightMode`.
pub const TAB_GROUP_PINK_CHIP_LIGHT_MODE: Color = color_set_a(TAB_GROUP_PINK_DARK_MODE, 0x40);
/// `gfx::kTabGroupPinkChipDarkMode`.
pub const TAB_GROUP_PINK_CHIP_DARK_MODE: Color = color_set_a(TAB_GROUP_PINK_LIGHT_MODE, 0x40);
/// `gfx::kTabGroupPinkTextDarkMode`.
pub const TAB_GROUP_PINK_TEXT_DARK_MODE: Color = color_set_rgb(0xFD, 0xCF, 0xE8);
/// `gfx::kTabGroupYellowDarkMode`.
pub const TAB_GROUP_YELLOW_DARK_MODE: Color = color_set_rgb(0xFF, 0xDD, 0x7A);
/// `gfx::kTabGroupYellowLightMode`.
pub const TAB_GROUP_YELLOW_LIGHT_MODE: Color = color_set_rgb(0xFF, 0xD0, 0x36);
/// `gfx::kTabGroupYellowChipLightMode`.
pub const TAB_GROUP_YELLOW_CHIP_LIGHT_MODE: Color = color_set_a(TAB_GROUP_YELLOW_DARK_MODE, 0x66);
/// `gfx::kTabGroupYellowChipDarkMode`.
pub const TAB_GROUP_YELLOW_CHIP_DARK_MODE: Color = color_set_a(TAB_GROUP_YELLOW_LIGHT_MODE, 0x40);
/// `gfx::kTabGroupYellowTextLightMode`.
pub const TAB_GROUP_YELLOW_TEXT_LIGHT_MODE: Color = color_set_rgb(0x66, 0x50, 0x00);
/// `gfx::kTabGroupYellowTextDarkMode`.
pub const TAB_GROUP_YELLOW_TEXT_DARK_MODE: Color = color_set_rgb(0xFF, 0xEF, 0xC3);
/// `gfx::kTabGroupYellowOutlineLightMode`.
pub const TAB_GROUP_YELLOW_OUTLINE_LIGHT_MODE: Color = color_set_rgb(0xEA, 0xAB, 0x00);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_constants() {
        assert_eq!(TAB_GROUP_BLUE_DARK_MODE, 0xFFA8_BCFF);
        assert_eq!(TAB_GROUP_BLUE_LIGHT_MODE, 0xFF43_6BD7);
        assert_eq!(TAB_GROUP_YELLOW_OUTLINE_LIGHT_MODE, 0xFFEA_AB00);
        assert_eq!(TAB_GROUP_YELLOW_TEXT_LIGHT_MODE, 0xFF66_5000);
    }

    #[test]
    fn alpha_constants() {
        assert_eq!(TAB_GROUP_BLUE_CHIP_LIGHT_MODE, 0x40A8_BCFF);
        assert_eq!(TAB_GROUP_BLUE_CHIP_DARK_MODE, 0x4043_6BD7);
        assert_eq!(TAB_GROUP_YELLOW_CHIP_LIGHT_MODE, 0x66FF_DD7A);
        assert_eq!(TAB_GROUP_GREY_CHIP_DARK_MODE, 0x805F_6369);
    }
}
