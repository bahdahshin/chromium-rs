// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome://` URLs and sub-page names of
//! `ash/constants/chrome_webui_url_constants.h`, in the C++ namespace
//! `ash::chrome_urls`.

pub const CHROME_UI_APP_NOTIFICATIONS_BROWSER_SETTINGS_URL: &str =
    "chrome://settings/content/notifications";
pub const CHROME_UI_CAMERA_PERMISSIONS_SETTINGS_URL: &str = "chrome://settings/content/camera";
pub const CHROME_UI_CERTIFICATE_MANAGER_DIALOG_URL: &str = "chrome://certificate-manager";
pub const CHROME_UI_CERTIFICATE_MANAGER_HOST: &str = "certificate-manager";
pub const CHROME_UI_FLAGS_URL: &str = "chrome://flags/";
pub const CHROME_UI_FEEDBACK_URL: &str = "chrome://feedback/";
pub const CHROME_UI_HISTOGRAMS_URL: &str = "chrome://histograms";
pub const CHROME_UI_LOCATION_PERMISSIONS_SETTINGS_URL: &str = "chrome://settings/content/location";
pub const CHROME_UI_MANAGEMENT_URL16: &[u16] = &[
    0x0063, 0x0068, 0x0072, 0x006f, 0x006d, 0x0065, 0x003a, 0x002f, 0x002f, 0x006d, 0x0061, 0x006e,
    0x0061, 0x0067, 0x0065, 0x006d, 0x0065, 0x006e, 0x0074,
];
pub const CHROME_UI_MICROPHONE_PERMISSIONS_SETTINGS_URL: &str =
    "chrome://settings/content/microphone";
pub const CHROME_UI_NEW_TAB_URL: &str = "chrome://newtab/";
pub const CHROME_UI_SETTINGS_HOST: &str = "settings";
pub const CHROME_UI_SETTINGS_URL: &str = "chrome://settings/";
pub const CHROME_UI_TERMS_HOST: &str = "terms";
pub const CHROME_UI_TERMS_URL: &str = "chrome://terms/";
pub const ACCOUNT_SUB_PAGE: &str = "account";
pub const APPEARANCE_SUB_PAGE: &str = "appearance";
pub const AUTOFILL_SUB_PAGE: &str = "autofill";
pub const CLEAR_BROWSER_DATA_SUB_PAGE: &str = "clearBrowserData";
pub const DOWNLOADS_SUB_PAGE: &str = "downloads";
pub const LANGUAGES_SUB_PAGE: &str = "languages/details";
pub const ON_STARTUP_SUB_PAGE: &str = "onStartup";
pub const PASSWORD_MANAGER_SUB_PAGE: &str = "passwords";
pub const PRIVACY_SUB_PAGE: &str = "privacy";
pub const RESET_SUB_PAGE: &str = "reset";
pub const SEARCH_SUB_PAGE: &str = "search";
pub const SYNC_SETUP_SUB_PAGE: &str = "syncSetup";
