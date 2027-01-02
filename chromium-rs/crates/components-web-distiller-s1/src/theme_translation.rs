// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/themes/cross_device/theme_translation.h` and `.cc`: the
//! translation of the theme of another platform into the theme of this one.
//!
//! The port is the non-Android side: `TranslateAndroid` and `TranslateIos`
//! return a `ThemeSpecifics`. The Android side (`TranslateDesktop` and the
//! Android `TranslateIos`) is selected by `BUILDFLAG(IS_ANDROID)` and is not
//! ported.
//!
//! `GetImageOptions()` is the desktop option of `components/themes/common`,
//! from `components_offline_pages_s2::image_url_options`.

use chromium_proto::components::sync::protocol::theme_android_specifics::ThemeAndroidSpecifics;
use chromium_proto::components::sync::protocol::theme_ios_specifics::ThemeIosSpecifics;
use chromium_proto::components::sync::protocol::theme_specifics::{
    ThemeSpecifics, ThemeSpecifics_ColorOneof,
};
use chromium_proto::components::sync::protocol::theme_types::NtpCustomBackground;
use components_offline_pages_s2::image_url_options::{
    add_options_to_image_url, get_image_options, remove_options_from_image_url,
};
use components_sync_base_2::data_type::DataType;
use url_s2::gurl::GURL;

use crate::cross_device_theme_tracker::DeviceThemeInfo;

/// `NormalizeNtpBackgroundUrl`: replaces the FIFE image options suffix of the
/// URL with the options of this platform. Leaves the background unchanged if
/// its collection ID is unset or empty, or if its URL is not a valid HTTP(S)
/// URL.
fn normalize_ntp_background_url(ntp_background: &mut NtpCustomBackground) {
    let Some(collection_id) = ntp_background.collection_id.as_deref() else {
        return;
    };
    if collection_id.is_empty() {
        return;
    }

    // Validate before taking the spec, as the C++ does.
    let source_url: GURL = url_parse_s1::gurl(ntp_background.url.as_deref().unwrap_or(""));
    if !source_url.is_valid() || !source_url.scheme_is_http_or_https() {
        return;
    }
    let Ok(source_spec) = std::str::from_utf8(source_url.spec()) else {
        return;
    };

    let url_without_options = remove_options_from_image_url(source_spec);
    if !url_without_options.is_valid() {
        return;
    }
    let Ok(stripped_spec) = std::str::from_utf8(url_without_options.spec()) else {
        return;
    };

    let normalized_url = add_options_to_image_url(stripped_spec, &get_image_options());
    if normalized_url.is_valid() {
        if let Ok(normalized_spec) = std::str::from_utf8(normalized_url.spec()) {
            ntp_background.url = Some(normalized_spec.to_string());
        }
    }
}

/// `TranslateAndroid`: the theme of an Android device, as a theme of this
/// platform.
pub fn translate_android(
    android_specifics: &ThemeAndroidSpecifics,
) -> DeviceThemeInfo<ThemeSpecifics> {
    let mut info = DeviceThemeInfo {
        data_type: DataType::ThemesAndroid,
        theme: ThemeSpecifics::default(),
    };

    if let Some(use_custom_theme) = android_specifics.use_custom_theme {
        info.theme.use_custom_theme = Some(use_custom_theme);
    }
    if let Some(ntp_background) = &android_specifics.ntp_background {
        let mut ntp_background = ntp_background.clone();
        normalize_ntp_background_url(&mut ntp_background);
        info.theme.ntp_background = Some(ntp_background);
    }
    if let Some(user_color_theme) = &android_specifics.user_color_theme {
        info.theme.color = Some(ThemeSpecifics_ColorOneof::UserColorTheme(
            user_color_theme.clone(),
        ));
    }
    info
}

/// `TranslateIos`: the theme of an iOS device, as a theme of this platform.
pub fn translate_ios(ios_specifics: &ThemeIosSpecifics) -> DeviceThemeInfo<ThemeSpecifics> {
    let mut info = DeviceThemeInfo {
        data_type: DataType::ThemesIos,
        theme: ThemeSpecifics::default(),
    };

    if let Some(user_color_theme) = &ios_specifics.user_color_theme {
        info.theme.color = Some(ThemeSpecifics_ColorOneof::UserColorTheme(
            user_color_theme.clone(),
        ));
    }
    if let Some(ntp_background) = &ios_specifics.ntp_background {
        let mut ntp_background = ntp_background.clone();
        normalize_ntp_background_url(&mut ntp_background);
        info.theme.ntp_background = Some(ntp_background);
    }
    info
}
