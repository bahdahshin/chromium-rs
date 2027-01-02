// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/keep_alive_registry/keep_alive_types.{h,cc}`.
//!
//! The C++ `operator<<` functions are the [`std::fmt::Display`] impls.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeepAliveOrigin {
    AppController = 0,
    Browser = 1,
    BrowserProcessChromeos = 2,
    BrowserProcessFuchsia = 3,
    SessionRestore = 4,
    HeadlessCommand = 5,
    AppLaunch = 6,
    BackgroundModeManager = 7,
    BackgroundModeManagerStartup = 8,
    BackgroundModeManagerForceInstalledExtensions = 9,
    BackgroundSync = 10,
    BrowsingDataLifetimeManager = 11,
    LoginDisplayHostWebui = 12,
    PinMigration = 13,
    RemoteDebugging = 14,
    DevtoolsWindow = 15,
    NativeMessagingHostErrorReport = 16,
    GlicLauncher = 17,
    Notification = 18,
    PendingNotificationClickEvent = 19,
    PendingNotificationCloseEvent = 20,
    InFlightPushMessage = 21,
    AppListServiceViews = 22,
    AppListShower = 23,
    ChromeAppDelegate = 24,
    ChromeViewsDelegate = 25,
    Panel = 26,
    PanelView = 27,
    ProfileManager = 28,
    UserManagerView = 29,
    CredentialProviderSigninDialog = 30,
    WebAppIntentPicker = 31,
    WebAppUninstall = 32,
    AppManifestUpdate = 33,
    AppStartUrlMigration = 34,
    AppGetInfo = 35,
    WebAppLaunch = 36,
    WebAppInstall = 37,
    IsolatedWebAppInstall = 38,
    IsolatedWebAppUpdate = 39,
    SessionDataDeleter = 40,
    UmaLog = 41,
    OmniboxEverywhere = 42,
    OmniboxEverywhereUi = 43,
    OmniboxEverywhereStartup = 44,
    FetchKeepaliveRequest = 45,
    IsolationStateChange = 46,
    BrowserTest = 47,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeepAliveRestartOption {
    Disabled,
    Enabled,
}

impl KeepAliveOrigin {
    /// The name of the value, as `operator<<` writes it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::AppController => "APP_CONTROLLER",
            Self::Browser => "BROWSER",
            Self::BrowserProcessChromeos => "BROWSER_PROCESS_CHROMEOS",
            Self::BrowserProcessFuchsia => "BROWSER_PROCESS_FUCHSIA",
            Self::SessionRestore => "SESSION_RESTORE",
            Self::HeadlessCommand => "HEADLESS_COMMAND",
            Self::AppLaunch => "APP_LAUNCH",
            Self::BackgroundModeManager => "BACKGROUND_MODE_MANAGER",
            Self::BackgroundModeManagerStartup => "BACKGROUND_MODE_MANAGER_STARTUP",
            Self::BackgroundModeManagerForceInstalledExtensions => {
                "BACKGROUND_MODE_MANAGER_FORCE_INSTALLED_EXTENSIONS"
            }
            Self::BackgroundSync => "BACKGROUND_SYNC",
            Self::BrowsingDataLifetimeManager => "BROWSING_DATA_LIFETIME_MANAGER",
            Self::LoginDisplayHostWebui => "LOGIN_DISPLAY_HOST_WEBUI",
            Self::PinMigration => "PIN_MIGRATION",
            Self::RemoteDebugging => "REMOTE_DEBUGGING",
            Self::DevtoolsWindow => "DEVTOOLS_WINDOW",
            Self::NativeMessagingHostErrorReport => "NATIVE_MESSAGING_HOST_ERROR_REPORT",
            Self::GlicLauncher => "GLIC_LAUNCHER",
            Self::Notification => "NOTIFICATION",
            Self::PendingNotificationClickEvent => "PENDING_NOTIFICATION_CLICK_EVENT",
            Self::PendingNotificationCloseEvent => "PENDING_NOTIFICATION_CLOSE_EVENT",
            Self::InFlightPushMessage => "IN_FLIGHT_PUSH_MESSAGE",
            Self::AppListServiceViews => "APP_LIST_SERVICE_VIEWS",
            Self::AppListShower => "APP_LIST_SHOWER",
            Self::ChromeAppDelegate => "CHROME_APP_DELEGATE",
            Self::ChromeViewsDelegate => "CHROME_VIEWS_DELEGATE",
            Self::Panel => "PANEL",
            Self::PanelView => "PANEL_VIEW",
            Self::ProfileManager => "PROFILE_MANAGER",
            Self::UserManagerView => "USER_MANAGER_VIEW",
            Self::CredentialProviderSigninDialog => "CREDENTIAL_PROVIDER_SIGNIN_DIALOG",
            Self::WebAppIntentPicker => "WEB_APP_INTENT_PICKER",
            Self::WebAppUninstall => "WEB_APP_UNINSTALL",
            Self::AppManifestUpdate => "APP_MANIFEST_UPDATE",
            Self::AppStartUrlMigration => "APP_START_URL_MIGRATION",
            Self::AppGetInfo => "APP_GET_INFO",
            Self::WebAppInstall => "WEB_APP_INSTALL",
            Self::WebAppLaunch => "WEB_APP_LAUNCH",
            Self::IsolatedWebAppInstall => "ISOLATED_WEB_APP_INSTALL",
            Self::IsolatedWebAppUpdate => "ISOLATED_WEB_APP_UPDATE",
            Self::SessionDataDeleter => "SESSION_DATA_DELETER",
            Self::UmaLog => "UMA_LOG",
            Self::OmniboxEverywhere => "OMNIBOX_EVERYWHERE",
            Self::OmniboxEverywhereUi => "OMNIBOX_EVERYWHERE_UI",
            Self::OmniboxEverywhereStartup => "OMNIBOX_EVERYWHERE_STARTUP",
            Self::FetchKeepaliveRequest => "FETCH_KEEPALIVE_REQUEST",
            Self::IsolationStateChange => "ISOLATION_STATE_CHANGE",
            Self::BrowserTest => "BROWSER_TEST",
        }
    }
}

impl KeepAliveRestartOption {
    /// The name of the value, as `operator<<` writes it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Disabled => "DISABLED",
            Self::Enabled => "ENABLED",
        }
    }
}

/// `operator<<` for `KeepAliveOrigin`.
impl std::fmt::Display for KeepAliveOrigin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// `operator<<` for `KeepAliveRestartOption`.
impl std::fmt::Display for KeepAliveRestartOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins_print_their_names() {
        assert_eq!("APP_CONTROLLER", KeepAliveOrigin::AppController.to_string());
        assert_eq!("UMA_LOG", KeepAliveOrigin::UmaLog.to_string());
        assert_eq!(
            "BACKGROUND_MODE_MANAGER_FORCE_INSTALLED_EXTENSIONS",
            KeepAliveOrigin::BackgroundModeManagerForceInstalledExtensions.to_string()
        );
        assert_eq!("BROWSER_TEST", KeepAliveOrigin::BrowserTest.to_string());
    }

    #[test]
    fn restart_options_print_their_names() {
        assert_eq!("DISABLED", KeepAliveRestartOption::Disabled.to_string());
        assert_eq!("ENABLED", KeepAliveRestartOption::Enabled.to_string());
    }

    #[test]
    fn names_are_distinct() {
        let mut names = std::collections::BTreeSet::new();
        for origin in [
            KeepAliveOrigin::AppController,
            KeepAliveOrigin::Browser,
            KeepAliveOrigin::BrowserProcessChromeos,
            KeepAliveOrigin::BrowserProcessFuchsia,
            KeepAliveOrigin::SessionRestore,
            KeepAliveOrigin::HeadlessCommand,
            KeepAliveOrigin::AppLaunch,
            KeepAliveOrigin::BackgroundModeManager,
            KeepAliveOrigin::BackgroundModeManagerStartup,
            KeepAliveOrigin::BackgroundSync,
        ] {
            assert!(names.insert(origin.name()));
        }
        assert_eq!(10, names.len());
    }
}
