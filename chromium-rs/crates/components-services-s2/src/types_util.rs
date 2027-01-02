// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/types_util.{h,cc}`.
//! The C++ functions are in the namespace `apps_util`.

use crate::app_launch_util::LaunchSource;
use crate::app_types::{AppType, Readiness};

/// `apps_util::IsInstalled`.
pub fn is_installed(readiness: Readiness) -> bool {
    match readiness {
        Readiness::Ready
        | Readiness::DisabledByBlocklist
        | Readiness::DisabledByPolicy
        | Readiness::DisabledByUser
        | Readiness::Terminated
        | Readiness::DisabledByLocalSettings => true,
        Readiness::UninstalledByUser
        | Readiness::UninstalledByNonUser
        | Readiness::Removed
        | Readiness::Unknown => false,
    }
}

/// `apps_util::IsDisabled`.
pub fn is_disabled(readiness: Readiness) -> bool {
    match readiness {
        Readiness::DisabledByPolicy | Readiness::DisabledByLocalSettings => true,
        Readiness::Ready
        | Readiness::DisabledByBlocklist
        | Readiness::DisabledByUser
        | Readiness::Terminated
        | Readiness::UninstalledByUser
        | Readiness::UninstalledByNonUser
        | Readiness::Removed
        | Readiness::Unknown => false,
    }
}

/// `apps_util::IsHumanLaunch`.
pub fn is_human_launch(launch_source: LaunchSource) -> bool {
    match launch_source {
        LaunchSource::FromAppListGrid
        | LaunchSource::FromAppListGridContextMenu
        | LaunchSource::FromAppListQuery
        | LaunchSource::FromAppListQueryContextMenu
        | LaunchSource::FromAppListRecommendation
        | LaunchSource::FromParentalControls
        | LaunchSource::FromShelf
        | LaunchSource::FromFileManager
        | LaunchSource::FromLink
        | LaunchSource::FromOmnibox
        | LaunchSource::FromKeyboard
        | LaunchSource::FromOtherApp
        | LaunchSource::FromMenu
        | LaunchSource::FromInstalledNotification
        | LaunchSource::FromSharesheet
        | LaunchSource::FromReleaseNotesNotification
        | LaunchSource::FromFullRestore
        | LaunchSource::FromSmartTextContextMenu
        | LaunchSource::FromDiscoverTabNotification
        | LaunchSource::FromCommandLine
        | LaunchSource::FromLockScreen
        | LaunchSource::FromAppHomePage
        | LaunchSource::FromReparenting
        | LaunchSource::FromProfileMenu
        | LaunchSource::FromSysTrayCalendar
        | LaunchSource::FromInstaller
        | LaunchSource::FromWelcomeTour
        | LaunchSource::FromFocusMode
        | LaunchSource::FromNavigationCapturing
        | LaunchSource::FromWebInstallApi
        | LaunchSource::FromMigration => true,
        LaunchSource::Unknown
        | LaunchSource::FromChromeInternal
        | LaunchSource::FromTest
        | LaunchSource::FromArc
        | LaunchSource::FromManagementApi
        | LaunchSource::FromKiosk
        | LaunchSource::FromBackgroundMode
        | LaunchSource::FromNewTabPage
        | LaunchSource::FromIntentUrl
        | LaunchSource::FromOsLogin
        | LaunchSource::FromProtocolHandler
        | LaunchSource::FromUrlHandler
        | LaunchSource::FromFirstRun
        | LaunchSource::FromSparky => false,
    }
}

/// `apps_util::AppTypeUsesWebContents`: web apps, hosted apps and packaged v1
/// apps run in a browser or WebContents.
pub fn app_type_uses_web_contents(app_type: AppType) -> bool {
    match app_type {
        AppType::Web | AppType::SystemWeb | AppType::ChromeApp | AppType::Extension => true,
        AppType::Unknown
        | AppType::Arc
        | AppType::Crostini
        | AppType::Remote
        | AppType::Borealis
        | AppType::PluginVm
        | AppType::Bruschetta => false,
    }
}
