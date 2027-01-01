// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/ambient/ambient_prefs.h`: the names of the ambient mode
//! preferences.

pub const AMBIENT_THEME: &str = "ash.ambient.animation_theme";
pub const AMBIENT_UI_SETTINGS: &str = "ash.ambient.ui_settings";
pub const AMBIENT_UI_SETTINGS_FIELD_THEME: &str = "theme";
pub const AMBIENT_UI_SETTINGS_FIELD_VIDEO: &str = "video";
pub const AMBIENT_BACKDROP_CLIENT_ID: &str = "ash.ambient.backdrop.client.id";
pub const AMBIENT_MODE_ENABLED: &str = "settings.ambient_mode.enabled";
pub const AMBIENT_MODE_PHOTO_SOURCE_PREF: &str = "settings.ambient_mode.photo_source_enum";
pub const AMBIENT_MODE_LOCK_SCREEN_INACTIVITY_TIMEOUT_SECONDS: &str =
    "ash.ambient.lock_screen_idle_timeout";
pub const AMBIENT_MODE_LOCK_SCREEN_BACKGROUND_TIMEOUT_SECONDS: &str =
    "ash.ambient.lock_screen_background_timeout";
pub const AMBIENT_MODE_ANIMATION_PLAYBACK_SPEED: &str = "ash.ambient.animation_playback_speed";
pub const AMBIENT_MODE_PHOTO_REFRESH_INTERVAL_SECONDS: &str = "ash.ambient.photo_refresh_interval";
pub const AMBIENT_MODE_MANAGED_SCREENSAVER_ENABLED: &str =
    "ash.ambient.managed_screensaver.enabled";
pub const AMBIENT_MODE_MANAGED_SCREENSAVER_IDLE_TIMEOUT_SECONDS: &str =
    "ash.ambient.managed_screensaver.idle_timeout_seconds";
pub const AMBIENT_MODE_MANAGED_SCREENSAVER_IMAGE_DISPLAY_INTERVAL_SECONDS: &str =
    "ash.ambient.managed_screensaver.image_display_interval_seconds";
pub const AMBIENT_MODE_MANAGED_SCREENSAVER_IMAGES: &str = "ash.ambient.managed_screensaver.images";
pub const AMBIENT_MODE_RUNNING_DURATION_MINUTES: &str = "ash.ambient.screensaver_duration_minutes";
