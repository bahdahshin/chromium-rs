// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/vr/model/color_scheme.{h,cc}`.

use third_party_api::skia::Color;

/// The Skia colour constants of `SkColor.h`. That header is not in the source
/// tree, so these values were not compared with it.
const SK_COLOR_BLACK: Color = 0xFF00_0000;
const SK_COLOR_WHITE: Color = 0xFFFF_FFFF;

/// C++ `vr::ColorScheme`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ColorScheme {
    pub web_vr_background: Color,
    pub web_vr_floor_center: Color,
    pub web_vr_floor_edge: Color,
    pub web_vr_floor_grid: Color,
    pub modal_prompt_icon_foreground: Color,
    pub modal_prompt_background: Color,
    pub modal_prompt_foreground: Color,
    pub web_vr_timeout_spinner: Color,
    pub web_vr_timeout_message_background: Color,
    pub web_vr_timeout_message_foreground: Color,
    pub webvr_permission_background: Color,
    pub webvr_permission_foreground: Color,
}

static NORMAL_SCHEME: ColorScheme = ColorScheme {
    web_vr_background: SK_COLOR_BLACK,
    web_vr_floor_center: 0xD921_2121,
    web_vr_floor_edge: SK_COLOR_BLACK,
    web_vr_floor_grid: 0xD921_2121,
    modal_prompt_icon_foreground: 0xFF42_85F4,
    modal_prompt_background: 0xFFF5_F5F5,
    modal_prompt_foreground: 0xFF33_3333,
    web_vr_timeout_spinner: 0xFFF3_F3F3,
    web_vr_timeout_message_background: 0xFF44_4444,
    web_vr_timeout_message_foreground: 0xFFF3_F3F3,
    webvr_permission_background: 0xD921_2121,
    webvr_permission_foreground: SK_COLOR_WHITE,
};

impl ColorScheme {
    /// C++ `ColorScheme::GetColorScheme()`: the one shared normal scheme.
    pub fn get_color_scheme() -> &'static ColorScheme {
        &NORMAL_SCHEME
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_scheme_values() {
        let scheme = ColorScheme::get_color_scheme();
        assert_eq!(scheme.web_vr_background, 0xFF00_0000);
        assert_eq!(scheme.web_vr_floor_center, 0xD921_2121);
        assert_eq!(scheme.modal_prompt_icon_foreground, 0xFF42_85F4);
        assert_eq!(scheme.modal_prompt_foreground, 0xFF33_3333);
        assert_eq!(
            scheme.web_vr_timeout_message_foreground,
            scheme.web_vr_timeout_spinner
        );
        assert_eq!(scheme.webvr_permission_foreground, 0xFFFF_FFFF);
    }

    #[test]
    fn default_is_all_zero() {
        assert_eq!(ColorScheme::default().web_vr_background, 0);
        assert_ne!(ColorScheme::default(), *ColorScheme::get_color_scheme());
    }
}
