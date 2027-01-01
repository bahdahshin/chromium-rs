// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/webui/flags/flags_ui_constants.h` and `.cc`: the names that
//! the flags page uses in its messages and its data.

pub const ENABLE_EXPERIMENTAL_FEATURE: &str = "enableExperimentalFeature";
pub const REQUEST_EXPERIMENTAL_FEATURES: &str = "requestExperimentalFeatures";
pub const SET_ORIGIN_LIST_FLAG: &str = "setOriginListFlag";
pub const SET_STRING_FLAG: &str = "setStringFlag";
pub const RESET_ALL_FLAGS: &str = "resetAllFlags";
pub const RESTART_BROWSER: &str = "restartBrowser";
pub const FLAGS_RESTART_BUTTON: &str = "flagsRestartButton";
pub const FLAGS_RESTART_NOTICE: &str = "flagsRestartNotice";
pub const IMPORT_EXPORT_ENABLED: &str = "importExportEnabled";
pub const NEEDS_RESTART: &str = "needsRestart";
pub const SHOW_BETA_CHANNEL_PROMOTION: &str = "showBetaChannelPromotion";
pub const SHOW_DEV_CHANNEL_PROMOTION: &str = "showDevChannelPromotion";
pub const SHOW_OWNER_WARNING: &str = "showOwnerWarning";
pub const SUPPORTED_FEATURES: &str = "supportedFeatures";
pub const UNSUPPORTED_FEATURES: &str = "unsupportedFeatures";
pub const VERSION: &str = "version";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_the_cpp_strings() {
        assert_eq!(ENABLE_EXPERIMENTAL_FEATURE, "enableExperimentalFeature");
        assert_eq!(REQUEST_EXPERIMENTAL_FEATURES, "requestExperimentalFeatures");
        assert_eq!(SET_ORIGIN_LIST_FLAG, "setOriginListFlag");
        assert_eq!(SET_STRING_FLAG, "setStringFlag");
        assert_eq!(RESET_ALL_FLAGS, "resetAllFlags");
        assert_eq!(RESTART_BROWSER, "restartBrowser");
        assert_eq!(FLAGS_RESTART_BUTTON, "flagsRestartButton");
        assert_eq!(FLAGS_RESTART_NOTICE, "flagsRestartNotice");
        assert_eq!(IMPORT_EXPORT_ENABLED, "importExportEnabled");
        assert_eq!(NEEDS_RESTART, "needsRestart");
        assert_eq!(SHOW_BETA_CHANNEL_PROMOTION, "showBetaChannelPromotion");
        assert_eq!(SHOW_DEV_CHANNEL_PROMOTION, "showDevChannelPromotion");
        assert_eq!(SHOW_OWNER_WARNING, "showOwnerWarning");
        assert_eq!(SUPPORTED_FEATURES, "supportedFeatures");
        assert_eq!(UNSUPPORTED_FEATURES, "unsupportedFeatures");
        assert_eq!(VERSION, "version");
    }
}
