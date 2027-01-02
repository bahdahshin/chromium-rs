// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/profiles/keep_alive/profile_keep_alive_types.{h,cc}`.
//!
//! The values of the deprecated entries are not used and are left out, so the
//! discriminants have gaps, as in C++.

use std::fmt;

/// `ProfileKeepAliveOrigin`: why a profile is kept alive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ProfileKeepAliveOrigin {
    WaitingForFirstBrowserWindow = 0,
    BrowserWindow = 1,
    BackgroundMode = 2,
    OffTheRecordProfile = 3,
    DownloadInProgress = 4,
    ClearingBrowsingData = 6,
    AppWindow = 7,
    BackgroundSync = 8,
    Notification = 9,
    PendingNotificationClickEvent = 10,
    InFlightPushMessage = 11,
    SessionRestore = 12,
    ChromeViewsDelegate = 13,
    DevToolsWindow = 14,
    WebAppPermissionDialogWindow = 15,
    SessionDataDeleter = 16,
    ExtensionUpdater = 18,
    ProfileCreationFlow = 19,
    PendingNotificationCloseEvent = 20,
    FeedbackDialog = 21,
    WebAppUpdate = 22,
    GettingWebAppInfo = 23,
    CrxInstaller = 24,
    ProfilePickerView = 25,
    DiceWebSigninInterceptionBubble = 27,
    HistoryMenuBridge = 28,
    ProfileCreationSamlFlow = 30,
    ProfileDeletionProcess = 32,
    ProfileStatistics = 33,
    IsolatedWebAppInstall = 34,
    IsolatedWebAppUpdate = 35,
    WebAppUninstall = 36,
    OsIntegrationForceUnregistration = 37,
    RemoteDebugging = 38,
    HeadlessCommand = 39,
    GlicView = 40,
    WaitingForGlicView = 41,
    WaitingForBookmarksImportOnFirstRun = 42,
    SkillsDialog = 43,
    WebAppDatabaseCorruptionRecovery = 44,
    FetchKeepAlive = 45,
    OmniboxEverywhere = 46,
}

impl ProfileKeepAliveOrigin {
    /// `kMaxValue`.
    pub const MAX_VALUE: ProfileKeepAliveOrigin = ProfileKeepAliveOrigin::OmniboxEverywhere;
}

impl fmt::Display for ProfileKeepAliveOrigin {
    /// `operator<<`: the C++ name of the origin, such as "kBrowserWindow".
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            ProfileKeepAliveOrigin::WaitingForFirstBrowserWindow => "kWaitingForFirstBrowserWindow",
            ProfileKeepAliveOrigin::BrowserWindow => "kBrowserWindow",
            ProfileKeepAliveOrigin::BackgroundMode => "kBackgroundMode",
            ProfileKeepAliveOrigin::OffTheRecordProfile => "kOffTheRecordProfile",
            ProfileKeepAliveOrigin::DownloadInProgress => "kDownloadInProgress",
            ProfileKeepAliveOrigin::ClearingBrowsingData => "kClearingBrowsingData",
            ProfileKeepAliveOrigin::AppWindow => "kAppWindow",
            ProfileKeepAliveOrigin::BackgroundSync => "kBackgroundSync",
            ProfileKeepAliveOrigin::Notification => "kNotification",
            ProfileKeepAliveOrigin::PendingNotificationClickEvent => {
                "kPendingNotificationClickEvent"
            }
            ProfileKeepAliveOrigin::InFlightPushMessage => "kInFlightPushMessage",
            ProfileKeepAliveOrigin::SessionRestore => "kSessionRestore",
            ProfileKeepAliveOrigin::ChromeViewsDelegate => "kChromeViewsDelegate",
            ProfileKeepAliveOrigin::DevToolsWindow => "kDevToolsWindow",
            ProfileKeepAliveOrigin::WebAppPermissionDialogWindow => "kWebAppPermissionDialogWindow",
            ProfileKeepAliveOrigin::SessionDataDeleter => "kSessionDataDeleter",
            ProfileKeepAliveOrigin::ExtensionUpdater => "kExtensionUpdater",
            ProfileKeepAliveOrigin::ProfileCreationFlow => "kProfileCreationFlow",
            ProfileKeepAliveOrigin::PendingNotificationCloseEvent => {
                "kPendingNotificationCloseEvent"
            }
            ProfileKeepAliveOrigin::FeedbackDialog => "kFeedbackDialog",
            ProfileKeepAliveOrigin::WebAppUpdate => "kWebAppUpdate",
            ProfileKeepAliveOrigin::GettingWebAppInfo => "kGettingWebAppInfo",
            ProfileKeepAliveOrigin::CrxInstaller => "kCrxInstaller",
            ProfileKeepAliveOrigin::ProfilePickerView => "kProfilePickerView",
            ProfileKeepAliveOrigin::DiceWebSigninInterceptionBubble => {
                "kDiceWebSigninInterceptionBubble"
            }
            ProfileKeepAliveOrigin::HistoryMenuBridge => "kHistoryMenuBridge",
            ProfileKeepAliveOrigin::ProfileCreationSamlFlow => "kProfileCreationSamlFlow",
            ProfileKeepAliveOrigin::ProfileDeletionProcess => "kProfileDeletionProcess",
            ProfileKeepAliveOrigin::ProfileStatistics => "kProfileStatistics",
            ProfileKeepAliveOrigin::IsolatedWebAppInstall => "kIsolatedWebAppInstall",
            ProfileKeepAliveOrigin::IsolatedWebAppUpdate => "kIsolatedWebAppUpdate",
            ProfileKeepAliveOrigin::WebAppUninstall => "kWebAppUninstall",
            ProfileKeepAliveOrigin::OsIntegrationForceUnregistration => {
                "kOsIntegrationForceUnregistration"
            }
            ProfileKeepAliveOrigin::RemoteDebugging => "kRemoteDebugging",
            ProfileKeepAliveOrigin::HeadlessCommand => "kHeadlessCommand",
            ProfileKeepAliveOrigin::GlicView => "kGlicView",
            ProfileKeepAliveOrigin::WaitingForGlicView => "kWaitingForGlicView",
            ProfileKeepAliveOrigin::WaitingForBookmarksImportOnFirstRun => {
                "kWaitingForBookmarksImportOnFirstRun"
            }
            ProfileKeepAliveOrigin::SkillsDialog => "kSkillsDialog",
            ProfileKeepAliveOrigin::WebAppDatabaseCorruptionRecovery => {
                "kWebAppDatabaseCorruptionRecovery"
            }
            ProfileKeepAliveOrigin::FetchKeepAlive => "kFetchKeepAlive",
            ProfileKeepAliveOrigin::OmniboxEverywhere => "kOmniboxEverywhere",
        };
        f.write_str(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_values() {
        assert_eq!(
            ProfileKeepAliveOrigin::WaitingForFirstBrowserWindow.to_string(),
            "kWaitingForFirstBrowserWindow"
        );
        assert_eq!(ProfileKeepAliveOrigin::BrowserWindow as i32, 1);
        assert_eq!(ProfileKeepAliveOrigin::ClearingBrowsingData as i32, 6);
        assert_eq!(ProfileKeepAliveOrigin::OmniboxEverywhere as i32, 46);
        assert_eq!(
            ProfileKeepAliveOrigin::MAX_VALUE,
            ProfileKeepAliveOrigin::OmniboxEverywhere
        );
    }
}
