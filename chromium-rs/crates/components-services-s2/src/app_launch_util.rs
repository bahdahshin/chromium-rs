// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/app_launch_util.{h,cc}`.

use chromium_proto::components::services::app_service::public::protos::app_types::ApplicationLaunchSource;
use ui_gfx_s2::geometry::rect::Rect;

/// `apps::LaunchSource`: where an app launch came from. The values are used in
/// histograms and logs: do not change or reuse them. When adding a value, also
/// update the proto, histograms and enums listed in the C++ header.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LaunchSource {
    Unknown = 0,
    /// Grid of apps, not the search box.
    FromAppListGrid = 1,
    /// Grid of apps; context menu.
    FromAppListGridContextMenu = 2,
    /// Query-dependent results (larger icons).
    FromAppListQuery = 3,
    /// Query-dependent results; context menu.
    FromAppListQueryContextMenu = 4,
    /// Query-less recommendations (smaller icons).
    FromAppListRecommendation = 5,
    /// Parental Controls Settings Section and Per App time notification.
    FromParentalControls = 6,
    /// Shelf.
    FromShelf = 7,
    /// FileManager.
    FromFileManager = 8,
    /// Left-clicking on links in the browser.
    FromLink = 9,
    /// Enter URL in the Omnibox in the browser.
    FromOmnibox = 10,
    /// Chrome internal call.
    FromChromeInternal = 11,
    /// Keyboard shortcut for opening app.
    FromKeyboard = 12,
    /// Clicking link in another app or webui.
    FromOtherApp = 13,
    /// Menu.
    FromMenu = 14,
    /// Installed notification.
    FromInstalledNotification = 15,
    /// Test.
    FromTest = 16,
    /// Arc.
    FromArc = 17,
    /// Sharesheet.
    FromSharesheet = 18,
    /// Release Notes Notification.
    FromReleaseNotesNotification = 19,
    /// Full restore.
    FromFullRestore = 20,
    /// Smart text selection context menu.
    FromSmartTextContextMenu = 21,
    /// Discover Tab Notification.
    FromDiscoverTabNotification = 22,
    /// Management API.
    FromManagementApi = 23,
    /// Kiosk.
    FromKiosk = 24,
    /// Command line.
    FromCommandLine = 25,
    /// Background mode.
    FromBackgroundMode = 26,
    /// New tab page.
    FromNewTabPage = 27,
    /// Intent URL.
    FromIntentUrl = 28,
    /// Run on OS login.
    FromOsLogin = 29,
    /// Protocol handler.
    FromProtocolHandler = 30,
    /// Url handler.
    FromUrlHandler = 31,
    /// Lock screen app launcher.
    FromLockScreen = 32,
    /// App Home (chrome://apps) page.
    FromAppHomePage = 33,
    /// Moving content into an app.
    FromReparenting = 34,
    /// Profile menu of installable chrome://password-manager WebUI.
    FromProfileMenu = 35,
    /// Launches from the system tray Calendar.
    FromSysTrayCalendar = 36,
    /// Installation UI.
    FromInstaller = 37,
    /// First Run.
    FromFirstRun = 38,
    /// Welcome Tour.
    FromWelcomeTour = 39,
    /// Focus Mode panel.
    FromFocusMode = 40,
    /// From Sparky feature.
    FromSparky = 41,
    /// Web App Navigation Capturing.
    FromNavigationCapturing = 42,
    /// Web Install API.
    FromWebInstallApi = 43,
    /// Web App Migration.
    FromMigration = 44,
}

impl LaunchSource {
    /// `LaunchSource::kMaxValue`.
    pub const MAX_VALUE: LaunchSource = LaunchSource::FromMigration;
}

/// `apps::LaunchContainer`. The values are used in histograms and preferences:
/// do not change or reuse them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LaunchContainer {
    Window = 0,
    /// Deprecated; no longer used.
    PanelDeprecated = 1,
    Tab = 2,
    /// For platform apps, which have no container (they get an "onLaunched"
    /// event only). This is `kLaunchContainerNone` in C++.
    NoContainer = 3,
}

impl LaunchContainer {
    /// `LaunchContainer::kMaxValue`.
    pub const MAX_VALUE: LaunchContainer = LaunchContainer::NoContainer;
}

/// `apps::WindowInfo`: the window information to launch an app.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowInfo {
    pub window_id: i32,
    pub state: i32,
    pub display_id: i64,
    pub bounds: Option<Rect>,
}

impl Default for WindowInfo {
    fn default() -> Self {
        WindowInfo {
            window_id: -1,
            state: 0,
            display_id: -1,
            bounds: None,
        }
    }
}

impl WindowInfo {
    /// `WindowInfo::WindowInfo(int64_t display_id)`: the other fields have
    /// their defaults.
    pub fn new(display_id: i64) -> Self {
        WindowInfo {
            display_id,
            ..WindowInfo::default()
        }
    }
}

/// `apps::WindowInfoPtr`.
pub type WindowInfoPtr = Box<WindowInfo>;

/// `ConvertLaunchSourceToProtoApplicationLaunchSource`.
pub fn convert_launch_source_to_proto_application_launch_source(
    launch_source: LaunchSource,
) -> ApplicationLaunchSource {
    match launch_source {
        LaunchSource::Unknown => ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_UNKNOWN,
        LaunchSource::FromAppListGrid => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_APP_LIST_GRID
        }
        LaunchSource::FromAppListGridContextMenu => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_APP_LIST_GRID_CONTEXT_MENU
        }
        LaunchSource::FromAppListQuery => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_APP_LIST_QUERY
        }
        LaunchSource::FromAppListQueryContextMenu => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_APP_LIST_QUERY_CONTEXT_MENU
        }
        LaunchSource::FromAppListRecommendation => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_APP_LIST_RECOMMENDATION
        }
        LaunchSource::FromParentalControls => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_PARENTAL_CONTROLS
        }
        LaunchSource::FromShelf => ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_SHELF,
        LaunchSource::FromFileManager => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_FILE_MANAGER
        }
        LaunchSource::FromLink => ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_LINK,
        LaunchSource::FromOmnibox => ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_OMNIBOX,
        LaunchSource::FromChromeInternal => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_CHROME_INTERNAL
        }
        LaunchSource::FromKeyboard => ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_KEYBOARD,
        LaunchSource::FromOtherApp => ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_OTHER_APP,
        LaunchSource::FromMenu => ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_MENU,
        LaunchSource::FromInstalledNotification => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_INSTALLED_NOTIFICATION
        }
        LaunchSource::FromTest => ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_TEST,
        LaunchSource::FromArc => ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_ARC,
        LaunchSource::FromSharesheet => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_SHARESHEET
        }
        LaunchSource::FromReleaseNotesNotification => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_RELEASE_NOTES_NOTIFICATION
        }
        LaunchSource::FromFullRestore => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_FULL_RESTORE
        }
        LaunchSource::FromSmartTextContextMenu => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_SMART_TEXT_CONTEXT_MENU
        }
        LaunchSource::FromDiscoverTabNotification => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_DISCOVER_TAB_NOTIFICATION
        }
        LaunchSource::FromManagementApi => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_MANAGEMENT_API
        }
        LaunchSource::FromKiosk => ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_KIOSK,
        LaunchSource::FromCommandLine => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_COMMAND_LINE
        }
        LaunchSource::FromBackgroundMode => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_BACKGROUND_MODE
        }
        LaunchSource::FromNewTabPage => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_NEW_TAB_PAGE
        }
        LaunchSource::FromIntentUrl => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_INTENT_URL
        }
        LaunchSource::FromOsLogin => ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_OS_LOGIN,
        LaunchSource::FromProtocolHandler => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_PROTOCOL_HANDLER
        }
        LaunchSource::FromUrlHandler => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_URL_HANDLER
        }
        LaunchSource::FromLockScreen => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_LOCK_SCREEN
        }
        LaunchSource::FromAppHomePage => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_APP_HOME_PAGE
        }
        LaunchSource::FromReparenting => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_REPARENTING
        }
        LaunchSource::FromProfileMenu => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_PROFILE_MENU
        }
        LaunchSource::FromSysTrayCalendar => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_SYSTEM_TRAY_CALENDAR
        }
        LaunchSource::FromInstaller => ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_INSTALLER,
        LaunchSource::FromFirstRun => ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_FIRST_RUN,
        LaunchSource::FromWelcomeTour => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_WELCOME_TOUR
        }
        LaunchSource::FromFocusMode => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_FOCUS_MODE
        }
        // The C++ maps Sparky to the chrome-internal source too.
        LaunchSource::FromSparky => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_CHROME_INTERNAL
        }
        LaunchSource::FromNavigationCapturing => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_NAVIGATION_CAPTURING
        }
        LaunchSource::FromWebInstallApi => {
            ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_WEB_INSTALL_API
        }
        LaunchSource::FromMigration => ApplicationLaunchSource::APPLICATION_LAUNCH_SOURCE_MIGRATION,
    }
}
