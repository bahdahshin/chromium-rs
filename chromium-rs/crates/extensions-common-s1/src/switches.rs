// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/common/switches.{h,cc}`: the command line switch names
//! of the extensions system, and the two functions that read them.
//!
//! The C++ reads the global `base::CommandLine` and `base::FeatureList`. Here
//! both are passed in.

use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;

use crate::extension_features::DISABLE_EXTENSIONS_ON_CHROME_URLS_SWITCH;

pub const DISABLE_EXTENSIONS: &str = "disable-extensions";
pub const DISABLE_EXTENSIONS_EXCEPT: &str = "disable-extensions-except";
pub const ALLOW_HTTP_BACKGROUND_PAGE: &str = "allow-http-background-page";
pub const ALLOW_LEGACY_EXTENSION_MANIFESTS: &str = "allow-legacy-extension-manifests";
pub const ALLOWLISTED_EXTENSION_ID: &str = "allowlisted-extension-id";
pub const ALLOW_WEB_UI_TEST_IN_COMPONENT_EXTENSIONS: &str =
    "allow-webui-test-in-component-extensions";
pub const EMBEDDED_EXTENSION_OPTIONS: &str = "embedded-extension-options";
pub const ENABLE_BLE_ADVERTISING: &str = "enable-ble-advertising-in-apps";
pub const ENABLE_EXPERIMENTAL_EXTENSION_APIS: &str = "enable-experimental-extension-apis";
pub const DISABLE_CRASH_ON_COMPONENT_EXTENSION_JS_ERROR: &str =
    "disable-crash-on-component-extension-js-error";
pub const DISABLE_EXTENSIONS_FILE_ACCESS_CHECK: &str = "disable-extensions-file-access-check";
pub const DISABLE_EXTENSIONS_HTTP_THROTTLING: &str = "disable-extensions-http-throttling";
pub const EXTENSION_PROCESS: &str = "extension-process";
pub const EXTENSIONS_ON_CHROME_URLS: &str = "extensions-on-chrome-urls";
pub const EXTENSIONS_ON_EXTENSION_URLS: &str = "extensions-on-extension-urls";
pub const DISABLE_APP_CONTENT_VERIFICATION: &str = "disable-app-content-verification";
pub const LOAD_APPS: &str = "load-apps";
pub const LOAD_EXTENSION: &str = "load-extension";
pub const LOAD_SIGNIN_PROFILE_TEST_EXTENSION: &str = "load-signin-profile-test-extension";
pub const LOAD_GUEST_MODE_TEST_EXTENSION: &str = "load-guest-mode-test-extension";
pub const OFFSCREEN_DOCUMENT_TESTING: &str = "offscreen-document-testing";
pub const REFRESH_COMPONENT_EXTENSION_SERVICE_WORKERS: &str =
    "refresh-component-extension-service-workers";
pub const SET_EXTENSION_THROTTLE_TEST_PARAMS: &str = "set-extension-throttle-test-params";
pub const SHOW_COMPONENT_EXTENSION_OPTIONS: &str = "show-component-extension-options";
pub const TRACE_APP_SOURCE: &str = "enable-trace-app-source";
pub const ENABLE_CRX_HASH_CHECK: &str = "enable-crx-hash-check";
pub const ALLOW_FUTURE_MANIFEST_VERSION: &str = "allow-future-manifest-version";
pub const EXTENSION_TEST_API_ON_WEB_PAGES: &str = "extension-test-api-on-web-pages";
pub const EXTENSION_TEST_API_STANDARDIZED_BEHAVIOR: &str =
    "extension-test-api-standardized-behavior";
pub const ZERO_STATE_PROMO_IPH_VARIANT_PARAM_NAME: &str = "extension-zero-state-iph-variant";
pub const ZERO_STATE_PROMO_CUSTOM_ACTION_IPH: &str = "custom-action-iph";
pub const ZERO_STATE_PROMO_CUSTOM_UI_CHIP_IPH_V1: &str = "custom-ui-chip-iph";
pub const ZERO_STATE_PROMO_CUSTOM_UI_CHIP_IPH_V2: &str = "custom-ui-chip-iph-v2";
pub const ZERO_STATE_PROMO_CUSTOM_UI_CHIP_IPH_V3: &str = "custom-ui-chip-iph-v3";
pub const ZERO_STATE_PROMO_CUSTOM_UI_PLAIN_LINK_IPH: &str = "custom-ui-plain-link-iph";
pub const EXTENSIONS_INSTALL_VERIFICATION: &str = "extensions-install-verification";
pub const EXTENSIONS_NOT_WEBSTORE: &str = "extensions-not-webstore";
pub const APPS_GALLERY_URL: &str = "apps-gallery-url";
pub const APPS_GALLERY_DOWNLOAD_URL: &str = "apps-gallery-download-url";

/// `AreExtensionsOnChromeURLsAllowed()`.
pub fn are_extensions_on_chrome_urls_allowed(
    features: &FeatureList,
    command_line: &CommandLine,
) -> bool {
    if features.is_enabled(&DISABLE_EXTENSIONS_ON_CHROME_URLS_SWITCH) {
        // The switch is never allowed with the feature enabled.
        return false;
    }
    // Otherwise, all extensions on chrome:-scheme URLs if the relevant
    // command line switch is present.
    command_line.has_switch(EXTENSIONS_ON_CHROME_URLS)
}

/// `AreExtensionsOnExtensionURLsAllowed()`.
pub fn are_extensions_on_extension_urls_allowed(
    features: &FeatureList,
    command_line: &CommandLine,
) -> bool {
    if command_line.has_switch(EXTENSIONS_ON_EXTENSION_URLS) {
        // Extensions are allowed to run on other extensions with the
        // appropriate command line switch.
        return true;
    }
    // Otherwise, allow extensions on other extension URLs with the
    // --extensions-on-chrome-urls flag. This is for backwards compatibility
    // only.
    !features.is_enabled(&DISABLE_EXTENSIONS_ON_CHROME_URLS_SWITCH)
        && command_line.has_switch(EXTENSIONS_ON_CHROME_URLS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command_line(args: &[&str]) -> CommandLine {
        let mut argv = vec!["chrome"];
        argv.extend_from_slice(args);
        CommandLine::from_argv(argv)
    }

    #[test]
    fn switch_names() {
        assert_eq!(DISABLE_EXTENSIONS, "disable-extensions");
        assert_eq!(EXTENSIONS_ON_CHROME_URLS, "extensions-on-chrome-urls");
        assert_eq!(APPS_GALLERY_DOWNLOAD_URL, "apps-gallery-download-url");
        assert_eq!(
            ZERO_STATE_PROMO_CUSTOM_UI_CHIP_IPH_V3,
            "custom-ui-chip-iph-v3"
        );
    }

    #[test]
    fn chrome_urls_need_the_switch_and_the_feature_off() {
        let features = FeatureList::default();
        assert!(!are_extensions_on_chrome_urls_allowed(
            &features,
            &command_line(&[])
        ));
        assert!(are_extensions_on_chrome_urls_allowed(
            &features,
            &command_line(&["--extensions-on-chrome-urls"])
        ));
        let mut disabled = FeatureList::default();
        disabled.set_enabled(&DISABLE_EXTENSIONS_ON_CHROME_URLS_SWITCH, true);
        assert!(!are_extensions_on_chrome_urls_allowed(
            &disabled,
            &command_line(&["--extensions-on-chrome-urls"])
        ));
    }

    #[test]
    fn extension_urls_allowed_by_either_switch() {
        let features = FeatureList::default();
        assert!(are_extensions_on_extension_urls_allowed(
            &features,
            &command_line(&["--extensions-on-extension-urls"])
        ));
        assert!(are_extensions_on_extension_urls_allowed(
            &features,
            &command_line(&["--extensions-on-chrome-urls"])
        ));
        assert!(!are_extensions_on_extension_urls_allowed(
            &features,
            &command_line(&[])
        ));
        let mut disabled = FeatureList::default();
        disabled.set_enabled(&DISABLE_EXTENSIONS_ON_CHROME_URLS_SWITCH, true);
        // The switch that is for compatibility only is not allowed with the
        // feature enabled, but the extension URLs switch still is.
        assert!(!are_extensions_on_extension_urls_allowed(
            &disabled,
            &command_line(&["--extensions-on-chrome-urls"])
        ));
        assert!(are_extensions_on_extension_urls_allowed(
            &disabled,
            &command_line(&["--extensions-on-extension-urls"])
        ));
    }
}
