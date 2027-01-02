// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parameters for setting a Google Photos wallpaper, from
//! `ash/public/cpp/wallpaper/google_photos_wallpaper_params.h` and `.cc`.

use std::fmt;

use components_user_manager_s1::account_id::AccountId;

use crate::wallpaper_types::WallpaperLayout;

/// The parameters of `WallpaperController::SetGooglePhotosWallpaper`.
#[derive(Clone, Debug, PartialEq)]
pub struct GooglePhotosWallpaperParams {
    /// The user's account id.
    pub account_id: AccountId,
    /// The unique identifier for the photo or album.
    pub id: String,
    /// Whether to start daily refresh, and `id` is an album id.
    pub daily_refresh_enabled: bool,
    /// The layout of the wallpaper, used for wallpaper resizing.
    pub layout: WallpaperLayout,
    /// If true, show the wallpaper immediately, but don't change the user
    /// wallpaper info until `ConfirmPreviewWallpaper` is called.
    pub preview_mode: bool,
    /// A string which uniquely identifies a Google Photos photo across albums.
    /// The same photo appearing in several albums has a different `id` in each,
    /// but the same `dedup_key`.
    pub dedup_key: Option<String>,
}

impl GooglePhotosWallpaperParams {
    /// The constructor. The `dedup_key` is only used to tell photos apart, not
    /// albums, so it must be `None` when daily refresh is enabled (a `DCHECK`
    /// in C++).
    pub fn new(
        account_id: AccountId,
        id: String,
        daily_refresh_enabled: bool,
        layout: WallpaperLayout,
        preview_mode: bool,
        dedup_key: Option<String>,
    ) -> Self {
        if daily_refresh_enabled {
            debug_assert!(dedup_key.is_none());
        }
        GooglePhotosWallpaperParams {
            account_id,
            id,
            daily_refresh_enabled,
            layout,
            preview_mode,
            dedup_key,
        }
    }
}

/// For logging use only: the text representation of the params, as the C++
/// `operator<<` writes it.
impl fmt::Display for GooglePhotosWallpaperParams {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "GooglePhotosWallPaperParams:")?;
        writeln!(f, "  Account Id: {}", self.account_id)?;
        writeln!(f, "  Id: {}", self.id)?;
        writeln!(
            f,
            "  Daily Refresh: {}",
            u8::from(self.daily_refresh_enabled)
        )?;
        writeln!(f, "  Layout: {}", self.layout.as_i32())?;
        writeln!(f, "  Preview Mode: {}", u8::from(self.preview_mode))?;
        writeln!(
            f,
            "  Dedup Key: {}",
            self.dedup_key.as_deref().unwrap_or("")
        )
    }
}
