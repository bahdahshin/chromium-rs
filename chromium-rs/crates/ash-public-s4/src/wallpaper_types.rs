// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Wallpaper constants and enums, from
//! `ash/public/cpp/wallpaper/wallpaper_types.h` and `wallpaper_types.cc`.

use third_party_api::skia::Color;

/// The value assigned to the wallpaper color calculation result if calculation
/// fails or is disabled (e.g. from command line, lock/login screens).
/// `SK_ColorTRANSPARENT`.
pub const INVALID_WALLPAPER_COLOR: Color = 0x0000_0000;

/// The width and height of small/large resolution wallpapers. When screen size
/// is smaller than `SMALL_WALLPAPER_MAX_WIDTH` and `SMALL_WALLPAPER_MAX_HEIGHT`,
/// the small wallpaper is used. Otherwise, use the large wallpaper.
pub const SMALL_WALLPAPER_MAX_WIDTH: i32 = 1366;
pub const SMALL_WALLPAPER_MAX_HEIGHT: i32 = 800;
pub const LARGE_WALLPAPER_MAX_WIDTH: i32 = 2560;
pub const LARGE_WALLPAPER_MAX_HEIGHT: i32 = 1700;

/// How a wallpaper is laid out on the desktop. The values are used in
/// preferences and in histograms: existing values must not change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WallpaperLayout {
    /// Center the wallpaper on the desktop without scaling it. The wallpaper
    /// may be cropped.
    #[default]
    Center = 0,
    /// Scale the wallpaper (while preserving its aspect ratio) to cover the
    /// desktop; the wallpaper may be cropped.
    CenterCropped = 1,
    /// Scale the wallpaper (without preserving its aspect ratio) to match the
    /// desktop's size.
    Stretch = 2,
    /// Tile the wallpaper over the background without scaling it.
    Tile = 3,
}

/// `NUM_WALLPAPER_LAYOUT`: the number of layouts.
pub const NUM_WALLPAPER_LAYOUT: i32 = 4;

impl WallpaperLayout {
    /// The integer value that the C++ enum has. This is what is saved in
    /// preferences.
    pub const fn as_i32(self) -> i32 {
        self as i32
    }

    /// Converts an integer read from preferences. Returns `None` for a value
    /// that is not a layout, as `WallpaperInfo::FromDict` refuses it.
    pub const fn from_i32(value: i32) -> Option<WallpaperLayout> {
        match value {
            0 => Some(WallpaperLayout::Center),
            1 => Some(WallpaperLayout::CenterCropped),
            2 => Some(WallpaperLayout::Stretch),
            3 => Some(WallpaperLayout::Tile),
            _ => None,
        }
    }
}

/// The type of a wallpaper. The values are used in histograms: existing
/// values must not change, and new ones are only added at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WallpaperType {
    /// Surprise wallpaper. Changes once a day if enabled.
    Daily = 0,
    /// Selected by user.
    Customized = 1,
    /// Default.
    Default = 2,
    // The value 3 was `kUnknown`, and it was removed.
    /// `WallpaperInfo.location` denotes an URL.
    Online = 4,
    /// Controlled by policy, can't be changed by the user.
    Policy = 5,
    /// Current wallpaper is set by a third party app.
    ThirdParty = 6,
    /// Current wallpaper is the device policy controlled wallpaper. It shows
    /// on the login screen if the device is an enterprise managed device.
    Device = 7,
    /// Current wallpaper is shown one-time only, which doesn't belong to a
    /// particular user and isn't saved to file. It goes away when another
    /// wallpaper is shown or the browser process exits. The image is never
    /// blurred or dimmed.
    OneShot = 8,
    // The value 9 was `kGooglePhotos`, and it was deprecated.
    /// `WallpaperInfo.location` contains the Google Photos photo id for the
    /// currently selected photo, and `WallpaperInfo.collection_id` contains the
    /// album id.
    DailyGooglePhotos = 10,
    /// `WallpaperInfo.location` contains the Google Photos photo id.
    OnceGooglePhotos = 11,
    /// Wallpaper shown during OOBE if not overridden.
    Oobe = 12,
    /// User selected wallpaper from the Manta API.
    SeaPen = 13,
    /// `kCount`: the number of types. Not a wallpaper type itself.
    Count = 14,
}

impl WallpaperType {
    /// The integer value that the C++ enum has. This is what is saved in
    /// preferences.
    pub const fn as_i32(self) -> i32 {
        self as i32
    }
}

/// The color profile type, ordered as the color profiles applied in
/// `WallpaperController`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColorProfileType {
    DarkVibrant = 0,
    NormalVibrant = 1,
    LightVibrant = 2,
    DarkMuted = 3,
    NormalMuted = 4,
    LightMuted = 5,
}

/// `NUM_OF_COLOR_PROFILES`: the number of color profiles.
pub const NUM_OF_COLOR_PROFILES: usize = 6;

/// `WallpaperTypeToString`: the name of a type, as used in logs.
///
/// # Panics
///
/// Panics for [`WallpaperType::Count`], which is not a wallpaper type (the
/// C++ `NOTREACHED`).
pub fn wallpaper_type_to_string(wallpaper_type: WallpaperType) -> &'static str {
    match wallpaper_type {
        WallpaperType::Daily => "Daily",
        WallpaperType::Customized => "Customized",
        WallpaperType::Default => "Default",
        WallpaperType::Online => "Online",
        WallpaperType::Policy => "Policy",
        WallpaperType::ThirdParty => "ThirdParty",
        WallpaperType::Device => "Device",
        WallpaperType::OneShot => "OneShot",
        WallpaperType::DailyGooglePhotos => "DailyGooglePhotos",
        WallpaperType::OnceGooglePhotos => "OnceGooglePhotos",
        WallpaperType::Oobe => "Oobe",
        WallpaperType::SeaPen => "SeaPen",
        WallpaperType::Count => panic!("Unhandled type={}", wallpaper_type.as_i32()),
    }
}

/// `IsAllowedInPrefs`: whether a wallpaper of this type may be saved in the
/// preferences.
pub fn is_allowed_in_prefs(wallpaper_type: WallpaperType) -> bool {
    match wallpaper_type {
        WallpaperType::Oobe
        | WallpaperType::OneShot
        | WallpaperType::Device
        // `ThirdParty` is actually saved to `WallpaperInfo` pref as `Customized`.
        | WallpaperType::ThirdParty
        | WallpaperType::Count => false,
        WallpaperType::Daily
        | WallpaperType::Customized
        | WallpaperType::Default
        | WallpaperType::Online
        | WallpaperType::Policy
        | WallpaperType::DailyGooglePhotos
        | WallpaperType::OnceGooglePhotos
        | WallpaperType::SeaPen => true,
    }
}

/// `IsWallpaperTypeSyncable`: whether a wallpaper of this type is synced
/// across devices.
pub fn is_wallpaper_type_syncable(wallpaper_type: WallpaperType) -> bool {
    match wallpaper_type {
        WallpaperType::Daily
        | WallpaperType::Customized
        | WallpaperType::Online
        | WallpaperType::OnceGooglePhotos
        | WallpaperType::DailyGooglePhotos => true,
        WallpaperType::Default
        | WallpaperType::Policy
        | WallpaperType::ThirdParty
        | WallpaperType::Device
        | WallpaperType::OneShot
        | WallpaperType::Oobe
        | WallpaperType::SeaPen
        | WallpaperType::Count => false,
    }
}

/// `IsOnlineWallpaper`: whether the wallpaper is downloaded from the network.
pub fn is_online_wallpaper(wallpaper_type: WallpaperType) -> bool {
    wallpaper_type == WallpaperType::Daily || wallpaper_type == WallpaperType::Online
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_names_are_the_cpp_names() {
        assert_eq!(wallpaper_type_to_string(WallpaperType::Daily), "Daily");
        assert_eq!(
            wallpaper_type_to_string(WallpaperType::Customized),
            "Customized"
        );
        assert_eq!(wallpaper_type_to_string(WallpaperType::Default), "Default");
        assert_eq!(wallpaper_type_to_string(WallpaperType::Online), "Online");
        assert_eq!(wallpaper_type_to_string(WallpaperType::Policy), "Policy");
        assert_eq!(
            wallpaper_type_to_string(WallpaperType::ThirdParty),
            "ThirdParty"
        );
        assert_eq!(wallpaper_type_to_string(WallpaperType::Device), "Device");
        assert_eq!(wallpaper_type_to_string(WallpaperType::OneShot), "OneShot");
        assert_eq!(
            wallpaper_type_to_string(WallpaperType::DailyGooglePhotos),
            "DailyGooglePhotos"
        );
        assert_eq!(
            wallpaper_type_to_string(WallpaperType::OnceGooglePhotos),
            "OnceGooglePhotos"
        );
        assert_eq!(wallpaper_type_to_string(WallpaperType::Oobe), "Oobe");
        assert_eq!(wallpaper_type_to_string(WallpaperType::SeaPen), "SeaPen");
    }

    #[test]
    #[should_panic]
    fn type_name_of_count_panics() {
        let _ = wallpaper_type_to_string(WallpaperType::Count);
    }

    #[test]
    fn allowed_in_prefs() {
        let allowed = [
            WallpaperType::Daily,
            WallpaperType::Customized,
            WallpaperType::Default,
            WallpaperType::Online,
            WallpaperType::Policy,
            WallpaperType::DailyGooglePhotos,
            WallpaperType::OnceGooglePhotos,
            WallpaperType::SeaPen,
        ];
        for wallpaper_type in allowed {
            assert!(is_allowed_in_prefs(wallpaper_type), "{wallpaper_type:?}");
        }
        for wallpaper_type in [
            WallpaperType::Oobe,
            WallpaperType::OneShot,
            WallpaperType::Device,
            WallpaperType::ThirdParty,
            WallpaperType::Count,
        ] {
            assert!(!is_allowed_in_prefs(wallpaper_type), "{wallpaper_type:?}");
        }
    }

    #[test]
    fn syncable_types() {
        assert!(is_wallpaper_type_syncable(WallpaperType::Daily));
        assert!(is_wallpaper_type_syncable(WallpaperType::Customized));
        assert!(is_wallpaper_type_syncable(WallpaperType::Online));
        assert!(is_wallpaper_type_syncable(WallpaperType::OnceGooglePhotos));
        assert!(is_wallpaper_type_syncable(WallpaperType::DailyGooglePhotos));
        assert!(!is_wallpaper_type_syncable(WallpaperType::Default));
        assert!(!is_wallpaper_type_syncable(WallpaperType::Policy));
        assert!(!is_wallpaper_type_syncable(WallpaperType::ThirdParty));
        assert!(!is_wallpaper_type_syncable(WallpaperType::Device));
        assert!(!is_wallpaper_type_syncable(WallpaperType::OneShot));
        assert!(!is_wallpaper_type_syncable(WallpaperType::Oobe));
        assert!(!is_wallpaper_type_syncable(WallpaperType::SeaPen));
        assert!(!is_wallpaper_type_syncable(WallpaperType::Count));
    }

    #[test]
    fn online_types() {
        assert!(is_online_wallpaper(WallpaperType::Daily));
        assert!(is_online_wallpaper(WallpaperType::Online));
        assert!(!is_online_wallpaper(WallpaperType::DailyGooglePhotos));
        assert!(!is_online_wallpaper(WallpaperType::Customized));
    }

    #[test]
    fn layout_values_round_trip() {
        for value in 0..NUM_WALLPAPER_LAYOUT {
            let layout = WallpaperLayout::from_i32(value);
            assert_eq!(layout.map(WallpaperLayout::as_i32), Some(value));
        }
        assert_eq!(WallpaperLayout::from_i32(NUM_WALLPAPER_LAYOUT), None);
        assert_eq!(WallpaperLayout::from_i32(-1), None);
    }
}
