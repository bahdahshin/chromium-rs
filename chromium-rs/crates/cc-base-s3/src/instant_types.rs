// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/common/search/instant_types.h` and `instant_types.cc`.
//!
//! The `= default` special members become derives, except the default
//! constructor of `NtpTheme`, which sets the default values of its fields.

use third_party_api::skia::Color;
use ui_gfx_s2::color_palette::PLACEHOLDER_COLOR;
use url_s2::gurl::GURL;

/// `InstantRestrictedID`.
pub type InstantRestrictedID = i32;

/// `ThemeBackgroundImageAlignment`. The discriminants are those of the C++ enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum ThemeBackgroundImageAlignment {
    #[default]
    Center = 0,
    Left = 1,
    Top = 2,
    Right = 3,
    Bottom = 4,
}

impl ThemeBackgroundImageAlignment {
    /// `THEME_BKGRND_IMAGE_ALIGN_LAST`.
    pub const LAST: Self = Self::Bottom;
}

/// `ThemeBackgroundImageTiling`. The discriminants are those of the C++ enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum ThemeBackgroundImageTiling {
    #[default]
    NoRepeat = 0,
    RepeatX = 1,
    RepeatY = 2,
    Repeat = 3,
}

impl ThemeBackgroundImageTiling {
    /// `THEME_BKGRND_IMAGE_LAST`.
    pub const LAST: Self = Self::Repeat;
}

/// `NtpTheme`.
#[derive(Clone, Debug, PartialEq)]
pub struct NtpTheme {
    /// True if the default theme is selected.
    pub using_default_theme: bool,
    /// The theme background color. Always valid.
    pub background_color: Color,
    /// The theme text color.
    pub text_color: Color,
    /// The theme text color light.
    pub text_color_light: Color,
    /// The theme id for the theme background image. The value is only valid if
    /// there is a custom theme background image.
    pub theme_id: String,
    /// The horizontal alignment of the theme background image. It is only valid
    /// if `theme_id` is valid.
    pub image_horizontal_alignment: ThemeBackgroundImageAlignment,
    /// The vertical alignment of the theme background image. It is only valid if
    /// `theme_id` is valid.
    pub image_vertical_alignment: ThemeBackgroundImageAlignment,
    /// The tiling of the theme background image. It is only valid if `theme_id`
    /// is valid.
    pub image_tiling: ThemeBackgroundImageTiling,
    /// True if theme has attribution logo. The value is only valid if `theme_id`
    /// is valid.
    pub has_attribution: bool,
    /// True if theme has an alternate logo.
    pub logo_alternate: bool,
    /// True if theme has NTP image.
    pub has_theme_image: bool,
}

impl Default for NtpTheme {
    /// `NtpTheme::NtpTheme()`: the default member values.
    fn default() -> Self {
        NtpTheme {
            using_default_theme: true,
            background_color: PLACEHOLDER_COLOR,
            text_color: PLACEHOLDER_COLOR,
            text_color_light: PLACEHOLDER_COLOR,
            theme_id: String::new(),
            image_horizontal_alignment: ThemeBackgroundImageAlignment::Center,
            image_vertical_alignment: ThemeBackgroundImageAlignment::Center,
            image_tiling: ThemeBackgroundImageTiling::NoRepeat,
            has_attribution: false,
            logo_alternate: false,
            has_theme_image: false,
        }
    }
}

/// `InstantMostVisitedItem`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstantMostVisitedItem {
    /// The URL of the Most Visited item.
    pub url: GURL,
    /// The title of the Most Visited page. It may be empty, in which case the
    /// `url` is used as the title. A `std::u16string` may hold any code units,
    /// so the title is kept as UTF-16 code units.
    pub title: Vec<u16>,
    /// The external URL of the favicon associated with this page.
    pub favicon: GURL,
}

/// `InstantMostVisitedInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstantMostVisitedInfo {
    pub items: Vec<InstantMostVisitedItem>,
}

/// `InstantMostVisitedItemIDPair`.
pub type InstantMostVisitedItemIDPair = (InstantRestrictedID, InstantMostVisitedItem);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ntp_theme_default_values() {
        let theme = NtpTheme::default();
        assert!(theme.using_default_theme);
        assert_eq!(PLACEHOLDER_COLOR, theme.background_color);
        assert_eq!(PLACEHOLDER_COLOR, theme.text_color);
        assert_eq!(PLACEHOLDER_COLOR, theme.text_color_light);
        assert!(theme.theme_id.is_empty());
        assert_eq!(
            ThemeBackgroundImageAlignment::Center,
            theme.image_horizontal_alignment
        );
        assert_eq!(
            ThemeBackgroundImageAlignment::Center,
            theme.image_vertical_alignment
        );
        assert_eq!(ThemeBackgroundImageTiling::NoRepeat, theme.image_tiling);
        assert!(!theme.has_attribution);
        assert!(!theme.logo_alternate);
        assert!(!theme.has_theme_image);
        assert_eq!(theme, theme.clone());
    }

    #[test]
    fn enum_values_match_cpp() {
        assert_eq!(0, ThemeBackgroundImageAlignment::Center as i32);
        assert_eq!(4, ThemeBackgroundImageAlignment::Bottom as i32);
        assert_eq!(
            ThemeBackgroundImageAlignment::Bottom,
            ThemeBackgroundImageAlignment::LAST
        );
        assert_eq!(0, ThemeBackgroundImageTiling::NoRepeat as i32);
        assert_eq!(3, ThemeBackgroundImageTiling::Repeat as i32);
        assert_eq!(
            ThemeBackgroundImageTiling::Repeat,
            ThemeBackgroundImageTiling::LAST
        );
    }

    #[test]
    fn most_visited_defaults_are_empty() {
        let item = InstantMostVisitedItem::default();
        assert!(!item.url.is_valid());
        assert!(item.title.is_empty());
        assert!(!item.favicon.is_valid());
        assert!(InstantMostVisitedInfo::default().items.is_empty());
    }
}
