// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/wallpaper/wallpaper_controller_observer.h` and `.cc`: the
//! observer of the wallpaper. Every method does nothing by default.

use ash_public_s4::online_wallpaper_params::OnlineWallpaperParams;
use components_user_manager_s1::account_id::AccountId;

/// `ash::WallpaperControllerObserver`.
pub trait WallpaperControllerObserver {
    /// The online wallpaper changed.
    fn on_online_wallpaper_set(&self, _params: &OnlineWallpaperParams) {}
    /// The wallpaper is about to change.
    fn on_wallpaper_changing(&self) {}
    /// The wallpaper is changed.
    fn on_wallpaper_changed(&self) {}
    /// The wallpaper is resized.
    fn on_wallpaper_resized(&self) {}
    /// The colors extracted from the current wallpaper change.
    fn on_wallpaper_colors_changed(&self) {}
    /// The blur state of the wallpaper changes.
    fn on_wallpaper_blur_changed(&self) {}
    /// The wallpaper preview mode starts.
    fn on_wallpaper_preview_started(&self) {}
    /// The wallpaper preview mode ends.
    fn on_wallpaper_preview_ended(&self) {}
    /// The first wallpaper is set, after boot or a session restart.
    fn on_first_wallpaper_shown(&self) {}
    /// A user successfully sets a wallpaper.
    fn on_user_set_wallpaper(&self, _account_id: &AccountId) {}
    /// The WallpaperDailyRefreshScheduler triggers a checkpoint change.
    fn on_daily_refresh_checkpoint_changed(&self) {}
}
