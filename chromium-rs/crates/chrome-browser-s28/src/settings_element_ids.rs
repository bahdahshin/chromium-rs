// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/settings/settings_element_ids.h` and `.cc`.
//!
//! The C++ declares custom element event types with
//! `DECLARE_CUSTOM_ELEMENT_EVENT_TYPE`. Each is a unique identifier value. Here
//! each is its name, as `&str`; the identifier type of `ui/base` is not ported.

/// `settings::kSettingsPageLoadedEventId`.
pub const SETTINGS_PAGE_LOADED_EVENT_ID: &str = "kSettingsPageLoadedEventId";
/// `settings::kSettingsNavCategoryClickedEventId`.
pub const SETTINGS_NAV_CATEGORY_CLICKED_EVENT_ID: &str = "kSettingsNavCategoryClickedEventId";
/// `settings::kSettingStateChangedEventId`.
pub const SETTING_STATE_CHANGED_EVENT_ID: &str = "kSettingStateChangedEventId";
/// `settings::kSettingsSearchBoxShownEventId`.
pub const SETTINGS_SEARCH_BOX_SHOWN_EVENT_ID: &str = "kSettingsSearchBoxShownEventId";
/// `settings::kSettingsSearchQueryEnteredEventId`.
pub const SETTINGS_SEARCH_QUERY_ENTERED_EVENT_ID: &str = "kSettingsSearchQueryEnteredEventId";
/// `settings::kSettingsSearchResultClickedEventId`.
pub const SETTINGS_SEARCH_RESULT_CLICKED_EVENT_ID: &str = "kSettingsSearchResultClickedEventId";
/// `settings::kSearchEngineNavClickedEventId`.
pub const SEARCH_ENGINE_NAV_CLICKED_EVENT_ID: &str = "kSearchEngineNavClickedEventId";
/// `settings::kDefaultSearchEngineChangedEventId`.
pub const DEFAULT_SEARCH_ENGINE_CHANGED_EVENT_ID: &str = "kDefaultSearchEngineChangedEventId";
/// `settings::kSearchShortcutsToggledEventId`.
pub const SEARCH_SHORTCUTS_TOGGLED_EVENT_ID: &str = "kSearchShortcutsToggledEventId";
/// `settings::kSitesNavClickedEventId`.
pub const SITES_NAV_CLICKED_EVENT_ID: &str = "kSitesNavClickedEventId";
/// `settings::kSitePermissionCategoryClickedEventId`.
pub const SITE_PERMISSION_CATEGORY_CLICKED_EVENT_ID: &str = "kSitePermissionCategoryClickedEventId";
/// `settings::kSitePermissionChangedEventId`.
pub const SITE_PERMISSION_CHANGED_EVENT_ID: &str = "kSitePermissionChangedEventId";
/// `settings::kClearBrowsingDataClickedEventId`.
pub const CLEAR_BROWSING_DATA_CLICKED_EVENT_ID: &str = "kClearBrowsingDataClickedEventId";
/// `settings::kClearBrowsingDataDialogOkClickedEventId`.
pub const CLEAR_BROWSING_DATA_DIALOG_OK_CLICKED_EVENT_ID: &str =
    "kClearBrowsingDataDialogOkClickedEventId";
/// `settings::kAppearanceNavClickedEventId`.
pub const APPEARANCE_NAV_CLICKED_EVENT_ID: &str = "kAppearanceNavClickedEventId";
/// `settings::kAppearanceColorTileSelectedEventId`.
pub const APPEARANCE_COLOR_TILE_SELECTED_EVENT_ID: &str = "kAppearanceColorTileSelectedEventId";
/// `settings::kAppearanceThemeChangedEventId`.
pub const APPEARANCE_THEME_CHANGED_EVENT_ID: &str = "kAppearanceThemeChangedEventId";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_distinct() {
        let ids = [
            SETTINGS_PAGE_LOADED_EVENT_ID,
            SETTINGS_NAV_CATEGORY_CLICKED_EVENT_ID,
            SETTING_STATE_CHANGED_EVENT_ID,
            APPEARANCE_THEME_CHANGED_EVENT_ID,
        ];
        for (i, a) in ids.iter().enumerate() {
            for b in ids.iter().skip(i + 1) {
                assert_ne!(a, b);
            }
        }
    }
}
