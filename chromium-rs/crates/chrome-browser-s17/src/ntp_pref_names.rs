// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Names of the New Tab Page preferences (`ntp_prefs` in
//! `ntp_pref_names.h`). The names are persisted, so they must not change,
//! also where they look misspelled.
//!
//! The Android-only constants of the header (`kContentSuggestionsShown`,
//! `kNtpCustomizationThemeSnackbarShown`, `kNtpCustomizationThemeTipBottomSheetShownTimestamp`
//! and `kNtpMvtAiModeTileIndex`) are compiled only for Android and are not ported.

/// Tracks whether the user has chosen to hide the shortcuts tiles on the NTP.
pub const NTP_SHORTCUTS_VISIBLE: &str = "ntp.shortcust_visible";
/// Tracks whether the user has chosen to use custom links or most visited
/// sites for the shortcut tiles on the NTP. This pref is migrated to
/// `NTP_SHORTCUTS_TYPE`.
pub const NTP_USE_MOST_VISITED_TILES: &str = "ntp.use_most_visited_tiles";
/// Tracks what type of shortcuts tiles to show. Values must stay in sync with
/// the `TileType` enum (0 = TopSites, 1 = CustomLinks).
pub const NTP_SHORTCUTS_TYPE: &str = "ntp.shortcuts_type";
/// Tracks whether the user has chosen to show custom links on the NTP. When
/// false, the user has chosen to show top sites.
pub const NTP_CUSTOM_LINKS_VISIBLE: &str = "ntp.custom_links_visible";
/// Tracks whether the user has chosen to hide the enterprise shortcuts tiles
/// on the NTP.
pub const NTP_ENTERPRISE_SHORTCUTS_VISIBLE: &str = "ntp.enterprise_shortcuts_visible";
/// Tracks whether the user has chosen to hide the personal tiles on the NTP.
pub const NTP_PERSONAL_SHORTCUTS_VISIBLE: &str = "ntp.personal_shortcuts_visible";
/// Tracks whether the user has chosen to show all most visited tiles on the NTP.
pub const NTP_SHOW_ALL_MOST_VISITED_TILES: &str = "ntp.show_all_most_visited_tiles";
/// Tracks the last time the staleness counter was updated for shortcuts.
pub const NTP_LAST_SHORTCUTS_STALENESS_UPDATE: &str = "ntp.last_shortcuts_staleness_update";
/// Tracks the staleness counter for shortcuts.
pub const NTP_SHORTCUTS_STALENESS_COUNT: &str = "ntp.shortcuts_staleness_count";
/// Tracks whether shortcuts auto-removal for inactivity is disabled.
pub const NTP_SHORTCUTS_AUTO_REMOVAL_DISABLED: &str = "ntp.shortcuts_auto_removal_disabled";
/// Time of the previous New Tab Page navigation. The value predates the
/// `ntp.` naming convention and must not change, since it is persisted.
pub const NTP_PREV_NAVIGATION_TIME: &str = "NewTabPage.PrevNavigationTime";
/// Tracks the last time the staleness counter was updated for modules.
pub const NTP_LAST_MODULE_STALENESS_UPDATE: &str = "ntp.last_module_staleness_update";
/// Tracks the staleness counter for each module id.
pub const NTP_MODULE_STALENESS_COUNT_DICT: &str = "ntp.module_staleness_count_dict";
/// Tracks whether module auto-removal for inactivity is disabled for each
/// module. A special key of "all_modules" indicates that the auto-removal is
/// disabled for all modules.
pub const NTP_MODULES_AUTO_REMOVAL_DISABLED_DICT: &str = "ntp.modules_auto_removal_disabled";
/// Tracks whether the user has enabled animated doodles on the NTP.
pub const NTP_ANIMATED_DOODLES_ENABLED: &str = "ntp.animated_doodles_enabled";
/// Tracks whether the user has enabled doodle murals on the NTP.
pub const NTP_DOODLE_MURALS_ENABLED: &str = "ntp.doodle_murals_enabled";
/// Tracks how many times a user hovers on a NewTabPage tile link.
pub const NTP_MOST_VISITED_TILE_HOVER_COUNT: &str = "ntp.most_visited_tile_hover_count";
/// Tracks how many times a user navigates to a NewTabPage tile link.
pub const NTP_MOST_VISITED_TILE_NAVIGATION_COUNT: &str = "ntp.most_visited_tile_navigation_count";
/// Tracks the user's NTP widget platform presets and active preset selection
/// as a dictionary.
pub const NTP_WIDGET_PLATFORM_PRESETS: &str = "ntp.widget_platform_presets";
/// Tracks how many NTP widget onboarding impressions have been recorded. Kept
/// out of the observed presets dictionary so counting does not notify open NTPs.
pub const NTP_WIDGET_ONBOARDING_IMPRESSION_COUNT: &str = "ntp.widget_onboarding_impression_count";
/// Tracks whether the user has enabled Focus Mode on the NTP.
pub const NTP_FOCUS_MODE_ENABLED: &str = "ntp.focus_mode_enabled";
/// Tracks whether the user has dismissed the browse widgets card on the NTP.
pub const NTP_WIDGET_PLATFORM_BROWSE_WIDGETS_DISMISSED: &str =
    "ntp.widget_platform_browse_widgets_dismissed";
/// Ordered list of enabled shortcut keys displayed in the Chrome Shortcuts NTP
/// widget. Empty means default shortcuts.
pub const NTP_CHROME_SHORTCUTS_ENABLED_TYPES: &str = "ntp.chrome_shortcuts_enabled_types";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persisted_names_are_unchanged() {
        assert_eq!(NTP_SHORTCUTS_VISIBLE, "ntp.shortcust_visible");
        assert_eq!(NTP_PREV_NAVIGATION_TIME, "NewTabPage.PrevNavigationTime");
        assert_eq!(
            NTP_MODULES_AUTO_REMOVAL_DISABLED_DICT,
            "ntp.modules_auto_removal_disabled"
        );
        assert_eq!(
            NTP_CHROME_SHORTCUTS_ENABLED_TYPES,
            "ntp.chrome_shortcuts_enabled_types"
        );
    }

    #[test]
    fn all_names_are_distinct() {
        let names = [
            NTP_SHORTCUTS_VISIBLE,
            NTP_USE_MOST_VISITED_TILES,
            NTP_SHORTCUTS_TYPE,
            NTP_CUSTOM_LINKS_VISIBLE,
            NTP_ENTERPRISE_SHORTCUTS_VISIBLE,
            NTP_PERSONAL_SHORTCUTS_VISIBLE,
            NTP_SHOW_ALL_MOST_VISITED_TILES,
            NTP_LAST_SHORTCUTS_STALENESS_UPDATE,
            NTP_SHORTCUTS_STALENESS_COUNT,
            NTP_SHORTCUTS_AUTO_REMOVAL_DISABLED,
            NTP_PREV_NAVIGATION_TIME,
            NTP_LAST_MODULE_STALENESS_UPDATE,
            NTP_MODULE_STALENESS_COUNT_DICT,
            NTP_MODULES_AUTO_REMOVAL_DISABLED_DICT,
            NTP_ANIMATED_DOODLES_ENABLED,
            NTP_DOODLE_MURALS_ENABLED,
            NTP_MOST_VISITED_TILE_HOVER_COUNT,
            NTP_MOST_VISITED_TILE_NAVIGATION_COUNT,
            NTP_WIDGET_PLATFORM_PRESETS,
            NTP_WIDGET_ONBOARDING_IMPRESSION_COUNT,
            NTP_FOCUS_MODE_ENABLED,
            NTP_WIDGET_PLATFORM_BROWSE_WIDGETS_DISMISSED,
            NTP_CHROME_SHORTCUTS_ENABLED_TYPES,
        ];
        let mut sorted = names.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len());
    }
}
