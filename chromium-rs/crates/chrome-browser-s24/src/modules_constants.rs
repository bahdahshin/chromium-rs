// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Identifiers of the modules of the New Tab Page.
//!
//! Port of `chrome/browser/new_tab_page/modules/modules_constants.h`.

/// `kAllModulesId`.
pub const ALL_MODULES_ID: &str = "all";
/// `kChromeShortcutsModuleId`.
pub const CHROME_SHORTCUTS_MODULE_ID: &str = "chrome_shortcuts";
/// `kDriveModuleId`.
pub const DRIVE_MODULE_ID: &str = "drive";
/// `kDummyModuleId`.
pub const DUMMY_MODULE_ID: &str = "dummy";
/// `kGoogleCalendarModuleId`.
pub const GOOGLE_CALENDAR_MODULE_ID: &str = "google_calendar";
/// `kLaunchpadModuleId`.
pub const LAUNCHPAD_MODULE_ID: &str = "launchpad";
/// `kMostRelevantTabResumptionModuleId`.
pub const MOST_RELEVANT_TAB_RESUMPTION_MODULE_ID: &str = "tab_resumption";
/// `kMicrosoftAuthenticationModuleId`.
pub const MICROSOFT_AUTHENTICATION_MODULE_ID: &str = "microsoft_authentication";
/// `kOutlookCalendarModuleId`.
pub const OUTLOOK_CALENDAR_MODULE_ID: &str = "outlook_calendar";
/// `kMicrosoftFilesModuleId`.
pub const MICROSOFT_FILES_MODULE_ID: &str = "microsoft_files";
/// `kOpenWindowsModuleId`.
pub const OPEN_WINDOWS_MODULE_ID: &str = "open_windows";
/// `kRecentlyClosedModuleId`.
pub const RECENTLY_CLOSED_MODULE_ID: &str = "recently_closed";
/// `kTabGroupsModuleId`.
pub const TAB_GROUPS_MODULE_ID: &str = "tab_groups";

/// `kMicrosoftAuthDependentModuleIds`.
pub const MICROSOFT_AUTH_DEPENDENT_MODULE_IDS: [&str; 2] =
    [MICROSOFT_FILES_MODULE_ID, OUTLOOK_CALENDAR_MODULE_ID];

/// `kOrderedModuleIds`.
pub const ORDERED_MODULE_IDS: [&str; 6] = [
    MICROSOFT_AUTHENTICATION_MODULE_ID,
    OUTLOOK_CALENDAR_MODULE_ID,
    MICROSOFT_FILES_MODULE_ID,
    GOOGLE_CALENDAR_MODULE_ID,
    DRIVE_MODULE_ID,
    MOST_RELEVANT_TAB_RESUMPTION_MODULE_ID,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordered_ids_are_the_microsoft_and_google_modules_first() {
        assert_eq!(ORDERED_MODULE_IDS.len(), 6);
        assert_eq!(ORDERED_MODULE_IDS[0], "microsoft_authentication");
        assert_eq!(ORDERED_MODULE_IDS[5], "tab_resumption");
        assert_eq!(
            MICROSOFT_AUTH_DEPENDENT_MODULE_IDS,
            ["microsoft_files", "outlook_calendar"]
        );
    }
}
