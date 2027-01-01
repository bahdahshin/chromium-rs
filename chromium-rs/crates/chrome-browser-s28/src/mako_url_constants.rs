// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/ash/mako/url_constants.h` and `.cc`.

/// `ash::kChromeUIMakoHost`.
pub const CHROME_UI_MAKO_HOST: &str = "mako";
/// `ash::kChromeUIMakoURL`.
pub const CHROME_UI_MAKO_URL: &str = "chrome-untrusted://mako/";
/// `ash::kChromeUIMakoOrcaURL`.
pub const CHROME_UI_MAKO_ORCA_URL: &str = "chrome-untrusted://mako/orca.html";
/// `ash::kChromeUIMakoPrivacyURL`.
pub const CHROME_UI_MAKO_PRIVACY_URL: &str = "chrome-untrusted://mako/privacy.html";
/// `ash::kChromeUILobsterURL`.
pub const CHROME_UI_LOBSTER_URL: &str = "chrome-untrusted://mako/lobster.html";
/// `ash::kOrcaModeParamKey`.
pub const ORCA_MODE_PARAM_KEY: &str = "mode";
/// `ash::kOrcaWriteMode`.
pub const ORCA_WRITE_MODE: &str = "write";
/// `ash::kOrcaRewriteMode`.
pub const ORCA_REWRITE_MODE: &str = "rewrite";
/// `ash::kOrcaPresetParamKey`.
pub const ORCA_PRESET_PARAM_KEY: &str = "preset";
/// `ash::kOrcaFreeformParamKey`.
pub const ORCA_FREEFORM_PARAM_KEY: &str = "freeform";
/// `ash::kOrcaFeedbackEnabledParamKey`.
pub const ORCA_FEEDBACK_ENABLED_PARAM_KEY: &str = "feedback-enabled";
/// `ash::kOrcaResizingEnabledParamKey`.
pub const ORCA_RESIZING_ENABLED_PARAM_KEY: &str = "resizing-enabled";
/// `ash::kOrcaHostLanguageParamKey`.
pub const ORCA_HOST_LANGUAGE_PARAM_KEY: &str = "hl";
/// `ash::kOrcaMagicBoostParamKey`.
pub const ORCA_MAGIC_BOOST_PARAM_KEY: &str = "magic-boost";
/// `ash::kLobsterPromptParamKey`.
pub const LOBSTER_PROMPT_PARAM_KEY: &str = "prompt";
/// `ash::kLobsterModeParamKey`.
pub const LOBSTER_MODE_PARAM_KEY: &str = "mode";
/// `ash::kLobsterDownloadModeValue`.
pub const LOBSTER_DOWNLOAD_MODE_VALUE: &str = "download";
/// `ash::kLobsterInsertModeValue`.
pub const LOBSTER_INSERT_MODE_VALUE: &str = "insert";
/// `ash::kLobsterFeedbackEnabledParamKey`.
pub const LOBSTER_FEEDBACK_ENABLED_PARAM_KEY: &str = "feedback-enabled";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_are_under_the_mako_host() {
        assert_eq!(CHROME_UI_MAKO_URL, "chrome-untrusted://mako/");
        assert!(CHROME_UI_MAKO_ORCA_URL.starts_with(CHROME_UI_MAKO_URL));
        assert!(CHROME_UI_MAKO_PRIVACY_URL.starts_with(CHROME_UI_MAKO_URL));
        assert!(CHROME_UI_LOBSTER_URL.starts_with(CHROME_UI_MAKO_URL));
        assert_eq!(CHROME_UI_MAKO_HOST, "mako");
    }
}
