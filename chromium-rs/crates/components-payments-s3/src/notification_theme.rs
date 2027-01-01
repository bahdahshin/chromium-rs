// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/media_message_center/notification_theme.h` and
//! `notification_theme.cc`.

use ui_color_s1::color_id::ColorId;

/// `media_message_center::MediaColorTheme`: the color ids of the media
/// notification. A default theme has every id set to 0, as in C++.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MediaColorTheme {
    pub primary_foreground_color_id: ColorId,
    pub secondary_foreground_color_id: ColorId,
    pub play_button_foreground_color_id: ColorId,
    pub play_button_container_color_id: ColorId,
    pub pause_button_foreground_color_id: ColorId,
    pub pause_button_container_color_id: ColorId,
    pub playing_progress_foreground_color_id: ColorId,
    pub playing_progress_background_color_id: ColorId,
    pub paused_progress_foreground_color_id: ColorId,
    pub paused_progress_background_color_id: ColorId,
    pub background_color_id: ColorId,
    pub separator_color_id: ColorId,
    pub device_selector_border_color_id: ColorId,
    pub device_selector_foreground_color_id: ColorId,
    pub device_selector_background_color_id: ColorId,
    pub error_foreground_color_id: ColorId,
    pub error_container_color_id: ColorId,
    pub focus_ring_color_id: ColorId,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_theme_has_every_color_id_zero() {
        let theme = MediaColorTheme::default();
        assert_eq!(theme.primary_foreground_color_id, 0);
        assert_eq!(theme.focus_ring_color_id, 0);
        assert_eq!(theme, theme.clone());
    }
}
