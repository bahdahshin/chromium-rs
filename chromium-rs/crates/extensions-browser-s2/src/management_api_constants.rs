// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/api/management/management_api_constants.h`: the
//! keys and error messages of the chrome.management API. The `static_assert`
//! on `ENABLE_EXTENSIONS_CORE` is a build check and is not ported.
//!
//! The `*` in a message is replaced by the caller, as in the C++ code.

/// `kDisabledReasonKey`.
pub const DISABLED_REASON_KEY: &str = "disabledReason";
/// `kDisabledReasonPermissionsIncrease`.
pub const DISABLED_REASON_PERMISSIONS_INCREASE: &str = "permissions_increase";
/// `kExtensionCreateError`.
pub const EXTENSION_CREATE_ERROR: &str = "Failed to create extension from manifest.";
/// `kGestureNeededForEscalationError`.
pub const GESTURE_NEEDED_FOR_ESCALATION_ERROR: &str =
    "Re-enabling an extension disabled due to permissions increase requires a user gesture.";
/// `kGestureNeededForMV2DeprecationReEnableError`.
pub const GESTURE_NEEDED_FOR_MV2_DEPRECATION_RE_ENABLE_ERROR: &str =
    "Re-enabling an extension disabled due to MV2 deprecation requires a user gesture.";
/// `kGestureNeededForUninstallError`.
pub const GESTURE_NEEDED_FOR_UNINSTALL_ERROR: &str =
    "chrome.management.uninstall requires a user gesture.";
/// `kManifestParseError`.
pub const MANIFEST_PARSE_ERROR: &str = "Failed to parse manifest.";
/// `kNoExtensionError`.
pub const NO_EXTENSION_ERROR: &str = "Failed to find extension with id *.";
/// `kNotAnAppError`.
pub const NOT_AN_APP_ERROR: &str = "Extension * is not an App.";
/// `kUserCantModifyError`.
pub const USER_CANT_MODIFY_ERROR: &str = "Extension * cannot be modified by user.";
/// `kUninstallCanceledError`.
pub const UNINSTALL_CANCELED_ERROR: &str = "Extension * uninstall canceled by user.";
/// `kUserDidNotReEnableError`.
pub const USER_DID_NOT_RE_ENABLE_ERROR: &str = "The user did not accept the re-enable dialog.";
/// `kMissingRequirementsError`.
pub const MISSING_REQUIREMENTS_ERROR: &str = "There were missing requirements: *";
/// `kGestureNeededForCreateAppShortcutError`.
pub const GESTURE_NEEDED_FOR_CREATE_APP_SHORTCUT_ERROR: &str =
    "chrome.management.createAppShortcut requires a user gesture.";
/// `kNoBrowserToCreateShortcut`.
pub const NO_BROWSER_TO_CREATE_SHORTCUT: &str = "There is no browser window to create shortcut.";
/// `kCreateOnlyPackagedAppShortcutMac`.
pub const CREATE_ONLY_PACKAGED_APP_SHORTCUT_MAC: &str =
    "Shortcuts can only be created for new-style packaged apps on Mac.";
/// `kCreateShortcutCanceledError`.
pub const CREATE_SHORTCUT_CANCELED_ERROR: &str = "App shortcuts creation canceled by user.";
/// `kGestureNeededForSetLaunchTypeError`.
pub const GESTURE_NEEDED_FOR_SET_LAUNCH_TYPE_ERROR: &str =
    "chrome.management.setLaunchType requires a user gesture.";
/// `kLaunchTypeNotAvailableError`.
pub const LAUNCH_TYPE_NOT_AVAILABLE_ERROR: &str = "The launch type is not available for this app.";
/// `kGestureNeededForGenerateAppForLinkError`.
pub const GESTURE_NEEDED_FOR_GENERATE_APP_FOR_LINK_ERROR: &str =
    "chrome.management.generateAppForLink requires a user gesture.";
/// `kInvalidURLError`.
pub const INVALID_URL_ERROR: &str = "The URL \"*\" is invalid.";
/// `kEmptyTitleError`.
pub const EMPTY_TITLE_ERROR: &str = "The title can not be empty.";
/// `kGenerateAppForLinkInstallError`.
pub const GENERATE_APP_FOR_LINK_INSTALL_ERROR: &str = "Failed to install the generated app.";
/// `kNotAllowedInKioskError`.
pub const NOT_ALLOWED_IN_KIOSK_ERROR: &str = "Not allowed in kiosk.";
/// `kCannotChangePrimaryKioskAppError`.
pub const CANNOT_CHANGE_PRIMARY_KIOSK_APP_ERROR: &str =
    "Cannot change the primary kiosk app state.";
/// `kCannotReEnableEnhancedSafeBrowsingDisallowedError`.
pub const CANNOT_RE_ENABLE_ENHANCED_SAFE_BROWSING_DISALLOWED_ERROR: &str =
    "Cannot re-enable extension * because it was disabled by Enhanced Safe Browsing. The user must re-enable it manually from chrome://extensions.";
/// `kCannotReEnableGreylistedError`.
pub const CANNOT_RE_ENABLE_GREYLISTED_ERROR: &str =
    "Cannot re-enable extension * because it is greylisted. The user must re-enable it manually from chrome://extensions.";
/// `kInstallReplacementWebAppInvalidWebAppError`.
pub const INSTALL_REPLACEMENT_WEB_APP_INVALID_WEB_APP_ERROR: &str =
    "Web app is not a valid installable web app.";
/// `kInstallReplacementWebAppInvalidContextError`.
pub const INSTALL_REPLACEMENT_WEB_APP_INVALID_CONTEXT_ERROR: &str =
    "Web apps can't be installed in the current user profile.";
/// `kInstallReplacementWebAppNotFromWebstoreError`.
pub const INSTALL_REPLACEMENT_WEB_APP_NOT_FROM_WEBSTORE_ERROR: &str =
    "Only extensions from the web store can install replacement web apps.";
/// `kGestureNeededForInstallReplacementWebAppError`.
pub const GESTURE_NEEDED_FOR_INSTALL_REPLACEMENT_WEB_APP_ERROR: &str =
    "chrome.management.installReplacementWebApp requires a user gesture.";
/// `kParentPermissionFailedError`.
pub const PARENT_PERMISSION_FAILED_ERROR: &str = "Parent Permission Request Failed.";
/// `kChromeAppsDeprecated`.
pub const CHROME_APPS_DEPRECATED: &str = "Chrome app * is deprecated on Window, Mac, and Linux. See https://support.google.com/chrome/?p=chrome_app_deprecation for more info";
/// `kLaunchAppNotSupported`.
pub const LAUNCH_APP_NOT_SUPPORTED: &str =
    "chrome.management.launchApp is not supported on this platform.";
/// `kCreateAppShortcutNotSupported`.
pub const CREATE_APP_SHORTCUT_NOT_SUPPORTED: &str =
    "chrome.management.createAppShortcut is not supported on this platform.";
/// `kGenerateAppForLinkNotSupported`.
pub const GENERATE_APP_FOR_LINK_NOT_SUPPORTED: &str =
    "chrome.management.generateAppForLink is not supported on this platform.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_messages() {
        assert_eq!(DISABLED_REASON_KEY, "disabledReason");
        assert_eq!(DISABLED_REASON_PERMISSIONS_INCREASE, "permissions_increase");
        assert_eq!(MANIFEST_PARSE_ERROR, "Failed to parse manifest.");
        assert_eq!(
            CANNOT_RE_ENABLE_ENHANCED_SAFE_BROWSING_DISALLOWED_ERROR,
            "Cannot re-enable extension * because it was disabled by Enhanced Safe Browsing. The user must re-enable it manually from chrome://extensions."
        );
        assert_eq!(
            CHROME_APPS_DEPRECATED,
            "Chrome app * is deprecated on Window, Mac, and Linux. See https://support.google.com/chrome/?p=chrome_app_deprecation for more info"
        );
    }
}
