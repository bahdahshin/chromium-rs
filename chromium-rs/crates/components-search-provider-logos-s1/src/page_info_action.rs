// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/page_info/core/page_info_action.h` and `.cc`: the UMA actions
//! of Page Info. The values are recorded in histograms, so they do not change.

/// `page_info::kWebsiteSettingsActionHistogram`: histogram name for when an
/// action happens in Page Info, used on all platforms.
pub const WEBSITE_SETTINGS_ACTION_HISTOGRAM: &str = "WebsiteSettings.Action";

/// `page_info::PageInfoAction`. Values 1, 2, 3, 7, 16, 30, 31, 35, 39, 40 and
/// 41 are no longer used and are not in the enum.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageInfoAction {
    PageInfoOpened = 0,
    PageInfoCookiesDialogOpened = 4,
    PageInfoChangedPermission = 5,
    PageInfoCertificateDialogOpened = 6,
    PageInfoConnectionHelpOpened = 8,
    PageInfoSiteSettingsOpened = 9,
    PageInfoSecurityDetailsOpened = 10,
    PageInfoCookiesAllowedForSite = 11,
    PageInfoCookiesBlockedForSite = 12,
    PageInfoCookiesCleared = 13,
    PageInfoPermissionDialogOpened = 14,
    PageInfoPermissionsCleared = 15,
    PageInfoForgetSiteOpened = 17,
    PageInfoForgetSiteCleared = 18,
    PageInfoHistoryOpened = 19,
    PageInfoHistoryEntryRemoved = 20,
    PageInfoHistoryEntryClicked = 21,
    PageInfoPasswordReuseAllowed = 22,
    PageInfoChangePasswordPressed = 23,
    PageInfoSafetyTipHelpOpened = 24,
    PageInfoChooserObjectDeleted = 25,
    PageInfoResetDecisionsClicked = 26,
    PageInfoStoreInfoClicked = 27,
    PageInfoAboutThisSitePageOpened = 28,
    PageInfoAboutThisSiteSourceLinkClicked = 29,
    PageInfoAboutThisSiteMoreAboutClicked = 32,
    PageInfoCookiesPageOpened = 33,
    PageInfoCookiesSettingsOpened = 34,
    PageInfoShowFullHistoryClicked = 36,
    PageInfoSafeBrowsingHelpOpened = 37,
    PageInfoSyncSettingsOpened = 38,
    PageInfoUnsafeSiteHelpOpened = 42,
    PageInfoExtensionsMenuOpened = 43,
}

impl PageInfoAction {
    /// `kMaxValue`: the largest value of the enum.
    pub const MAX_VALUE: PageInfoAction = PageInfoAction::PageInfoExtensionsMenuOpened;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_histogram() {
        assert_eq!(WEBSITE_SETTINGS_ACTION_HISTOGRAM, "WebsiteSettings.Action");
        assert_eq!(PageInfoAction::PageInfoOpened as i32, 0);
        assert_eq!(PageInfoAction::PageInfoCookiesDialogOpened as i32, 4);
        assert_eq!(PageInfoAction::PageInfoExtensionsMenuOpened as i32, 43);
        assert_eq!(
            PageInfoAction::MAX_VALUE,
            PageInfoAction::PageInfoExtensionsMenuOpened
        );
    }
}
