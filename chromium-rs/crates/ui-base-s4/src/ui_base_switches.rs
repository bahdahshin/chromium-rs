// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the Linux and ChromeOS switches of `ui/base/ui_base_switches.h`.
//!
//! The Android and macOS switches are left out.

/// `switches::kDRMVirtualConnectorIsExternal`.
pub const DRM_VIRTUAL_CONNECTOR_IS_EXTERNAL: &str = "drm-virtual-connector-is-external";
/// `switches::kForceCaptionStyle`.
pub const FORCE_CAPTION_STYLE: &str = "force-caption-style";
/// `switches::kForceDarkMode`.
pub const FORCE_DARK_MODE: &str = "force-dark-mode";
/// `switches::kForceHighContrast`.
pub const FORCE_HIGH_CONTRAST: &str = "force-high-contrast";
/// `switches::kLang`.
pub const LANG: &str = "lang";
/// `switches::kShowOverdrawFeedback`.
pub const SHOW_OVERDRAW_FEEDBACK: &str = "show-overdraw-feedback";
/// `switches::kSlowDownCompositingScaleFactor`.
pub const SLOW_DOWN_COMPOSITING_SCALE_FACTOR: &str = "slow-down-compositing-scale-factor";
/// `switches::kTintCompositedContent`.
pub const TINT_COMPOSITED_CONTENT: &str = "tint-composited-content";
/// `switches::kTopChromeTouchUi`.
pub const TOP_CHROME_TOUCH_UI: &str = "top-chrome-touch-ui";
/// `switches::kTopChromeTouchUiAuto`: the value of [`TOP_CHROME_TOUCH_UI`].
pub const TOP_CHROME_TOUCH_UI_AUTO: &str = "auto";
/// `switches::kTopChromeTouchUiDisabled`: the value of [`TOP_CHROME_TOUCH_UI`].
pub const TOP_CHROME_TOUCH_UI_DISABLED: &str = "disabled";
/// `switches::kTopChromeTouchUiEnabled`: the value of [`TOP_CHROME_TOUCH_UI`].
pub const TOP_CHROME_TOUCH_UI_ENABLED: &str = "enabled";
/// `switches::kUIDisablePartialSwap`.
pub const UI_DISABLE_PARTIAL_SWAP: &str = "ui-disable-partial-swap";
/// `switches::kUseSystemClipboard`.
pub const USE_SYSTEM_CLIPBOARD: &str = "use-system-clipboard";
/// `switches::kDisableBackgroundingOccludedWindowsForTesting`.
pub const DISABLE_BACKGROUNDING_OCCLUDED_WINDOWS_FOR_TESTING: &str =
    "disable-backgrounding-occluded-windows";
/// `switches::kDisallowNonExactResourceReuse`.
pub const DISALLOW_NON_EXACT_RESOURCE_REUSE: &str = "disallow-non-exact-resource-reuse";
/// `switches::kMangleLocalizedStrings`.
pub const MANGLE_LOCALIZED_STRINGS: &str = "mangle-localized-strings";
/// `switches::kSystemFontFamily` (Linux and ChromeOS).
pub const SYSTEM_FONT_FAMILY: &str = "system-font-family";
/// `switches::kUiToolkitFlag` (Linux).
pub const UI_TOOLKIT_FLAG: &str = "ui-toolkit";
/// `switches::kGtkVersionFlag` (Linux).
pub const GTK_VERSION_FLAG: &str = "gtk-version";
/// `switches::kQtVersionFlag` (Linux).
pub const QT_VERSION_FLAG: &str = "qt-version";
/// `switches::kDisableGtkIme` (Linux).
pub const DISABLE_GTK_IME: &str = "disable-gtk-ime";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_the_command_line_names() {
        assert_eq!(SYSTEM_FONT_FAMILY, "system-font-family");
        assert_eq!(UI_TOOLKIT_FLAG, "ui-toolkit");
        assert_eq!(GTK_VERSION_FLAG, "gtk-version");
        assert_eq!(QT_VERSION_FLAG, "qt-version");
        assert_eq!(DISABLE_GTK_IME, "disable-gtk-ime");
        assert_eq!(TOP_CHROME_TOUCH_UI, "top-chrome-touch-ui");
        assert_eq!(TOP_CHROME_TOUCH_UI_AUTO, "auto");
        assert_eq!(TOP_CHROME_TOUCH_UI_DISABLED, "disabled");
        assert_eq!(TOP_CHROME_TOUCH_UI_ENABLED, "enabled");
        assert_eq!(
            DISABLE_BACKGROUNDING_OCCLUDED_WINDOWS_FOR_TESTING,
            "disable-backgrounding-occluded-windows"
        );
    }
}
