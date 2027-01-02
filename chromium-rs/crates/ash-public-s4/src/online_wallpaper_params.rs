// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parameters for setting an online wallpaper, from
//! `ash/public/cpp/wallpaper/online_wallpaper_params.h` and `.cc`.

use std::fmt;

use components_user_manager_s1::account_id::AccountId;

use crate::online_wallpaper_variant::OnlineWallpaperVariant;
use crate::wallpaper_types::WallpaperLayout;

/// The parameters of `WallpaperController::SetOnlineWallpaper`.
#[derive(Clone, Debug, PartialEq)]
pub struct OnlineWallpaperParams {
    /// The user's account id.
    pub account_id: AccountId,
    /// The wallpaper collection id, for example `city_for_chromebook`.
    pub collection_id: String,
    /// The layout of the wallpaper, used for wallpaper resizing.
    pub layout: WallpaperLayout,
    /// If true, show the wallpaper immediately but doesn't change the user
    /// wallpaper info until `ConfirmPreviewWallpaper` is called.
    pub preview_mode: bool,
    /// Indicates the params is a result of a user's request, such as clicking
    /// on an image.
    pub from_user: bool,
    /// If the `WallpaperInfo` generated from these params should have type
    /// `WallpaperType::Daily`.
    pub daily_refresh_enabled: bool,
    /// The unique identifier for a unit of wallpapers, such as the light and
    /// dark mode wallpaper variants.
    pub unit_id: u64,
    /// The variants related to the wallpaper. This list also contains the
    /// wallpaper itself.
    pub variants: Vec<OnlineWallpaperVariant>,
}

impl OnlineWallpaperParams {
    /// The constructor that takes every field.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        account_id: AccountId,
        collection_id: String,
        layout: WallpaperLayout,
        preview_mode: bool,
        from_user: bool,
        daily_refresh_enabled: bool,
        unit_id: u64,
        variants: Vec<OnlineWallpaperVariant>,
    ) -> Self {
        OnlineWallpaperParams {
            account_id,
            collection_id,
            layout,
            preview_mode,
            from_user,
            daily_refresh_enabled,
            unit_id,
            variants,
        }
    }
}

/// For logging use only: the text representation of the params, as the C++
/// `operator<<` writes it.
impl fmt::Display for OnlineWallpaperParams {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "OnlineWallpaperParams:")?;
        writeln!(f, "  account_id: {}", self.account_id)?;
        writeln!(f, "  collection_id: {}", self.collection_id)?;
        writeln!(f, "  layout: {}", self.layout.as_i32())?;
        writeln!(f, "  preview_mode: {}", u8::from(self.preview_mode))?;
        writeln!(f, "  from_user: {}", u8::from(self.from_user))?;
        writeln!(
            f,
            "  daily_refresh_enabled: {}",
            u8::from(self.daily_refresh_enabled)
        )?;
        writeln!(f, "  unit_id: {}", self.unit_id)?;
        writeln!(f, "  variants_size: {}", self.variants.len())
    }
}
