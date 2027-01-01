// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/policy/web_app_policy_constants.{h,cc}`.
//!
//! The names of the policy keys and values. The `k` prefix of each C++ name is
//! dropped, and the name is in capitals.

/// The URL of a web app policy entry.
pub const URL_KEY: &str = "url";
pub const DEFAULT_LAUNCH_CONTAINER_KEY: &str = "default_launch_container";
pub const DEFAULT_LAUNCH_CONTAINER_WINDOW_VALUE: &str = "window";
pub const DEFAULT_LAUNCH_CONTAINER_TAB_VALUE: &str = "tab";
pub const CREATE_DESKTOP_SHORTCUT_KEY: &str = "create_desktop_shortcut";
pub const FALLBACK_APP_NAME_KEY: &str = "fallback_app_name";
pub const CUSTOM_NAME_KEY: &str = "custom_name";
pub const CUSTOM_ICON_KEY: &str = "custom_icon";
pub const CUSTOM_ICON_URL_KEY: &str = "url";
pub const CUSTOM_ICON_HASH_KEY: &str = "hash";
pub const INSTALL_AS_SHORTCUT: &str = "install_as_shortcut";
pub const UNINSTALL_AND_REPLACE_KEY: &str = "uninstall_and_replace";
pub const WILDCARD: &str = "*";
pub const MANIFEST_ID: &str = "manifest_id";
pub const RUN_ON_OS_LOGIN: &str = "run_on_os_login";
pub const ALLOWED: &str = "allowed";
pub const BLOCKED: &str = "blocked";
pub const RUN_WINDOWED: &str = "run_windowed";
pub const PREVENT_CLOSE: &str = "prevent_close_after_run_on_os_login";
pub const FORCE_UNREGISTER_OS_INTEGRATION: &str = "force_unregister_os_integration";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_values() {
        assert_eq!(URL_KEY, "url");
        assert_eq!(CUSTOM_ICON_URL_KEY, "url");
        assert_eq!(DEFAULT_LAUNCH_CONTAINER_TAB_VALUE, "tab");
        assert_eq!(WILDCARD, "*");
        assert_eq!(PREVENT_CLOSE, "prevent_close_after_run_on_os_login");
        assert_eq!(
            FORCE_UNREGISTER_OS_INTEGRATION,
            "force_unregister_os_integration"
        );
    }
}
