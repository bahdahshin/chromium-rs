// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/app_types.{h,cc}`.
//!
//! The `operator<<` of the C++ enums is the `Display` implementation. The
//! texts are the C++ ones, including `Readiness::KDisabledByBlocklist` and
//! `InstallReason::SubApp`, which do not follow the naming of the other
//! texts. A Rust enum has only its own values, so the C++ fallback
//! "(unknown: N)" for other values cannot happen here.

use std::fmt;

use chromium_proto::components::services::app_service::public::protos::app_types::{
    ApplicationInstallReason, ApplicationInstallSource, ApplicationType, ApplicationUninstallSource,
};

/// `apps::AppType`. The values are used for metrics: do not change or reuse
/// them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AppType {
    Unknown = 0,
    /// Android app.
    Arc = 1,
    // Built-in app (2) was deleted.
    /// Linux (via Crostini) app.
    Crostini = 3,
    /// Chrome app.
    ChromeApp = 4,
    /// Web app.
    Web = 5,
    /// Deprecated. Do not reuse this value.
    PluginVm = 6,
    /// Remote app.
    Remote = 8,
    /// Borealis app, see go/borealis-app.
    Borealis = 9,
    /// System web app.
    SystemWeb = 10,
    /// Browser extension.
    Extension = 12,
    /// Bruschetta app, see go/bruschetta.
    Bruschetta = 14,
}

impl AppType {
    /// `AppType::kMaxValue`.
    pub const MAX_VALUE: AppType = AppType::Bruschetta;
}

/// `apps::PackageType`. Maps to `AppType` and can hold other values such as
/// app shortcuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PackageType {
    Unknown,
    Arc,
    Borealis,
    ChromeApp,
    GeForceNow,
    System,
    Web,
    /// A shortcut to a website that opens in a browser, not an installed app.
    Website,
}

/// `apps::Readiness`. Whether an app is installed and launchable. The values
/// are used for metrics: do not change or reuse them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Readiness {
    Unknown = 0,
    /// Installed and launchable.
    Ready = 1,
    /// Disabled by SafeBrowsing.
    DisabledByBlocklist = 2,
    /// Disabled by admin policy.
    DisabledByPolicy = 3,
    /// Disabled by explicit user action.
    DisabledByUser = 4,
    /// Renderer process crashed.
    Terminated = 5,
    UninstalledByUser = 6,
    /// Removed apps are purged from the registry cache. Subscribers are not
    /// notified of removed apps, so publishers must set the app as
    /// uninstalled before removing it.
    Removed = 7,
    /// All non-user initiated uninstallation.
    UninstalledByNonUser = 8,
    /// Disabled by local settings.
    DisabledByLocalSettings = 9,
}

impl Readiness {
    /// `Readiness::kMaxValue`.
    pub const MAX_VALUE: Readiness = Readiness::DisabledByLocalSettings;
}

/// `apps::InstallReason`: how the app was installed. The values are used for
/// metrics: do not change or reuse them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InstallReason {
    Unknown = 0,
    /// Installed with the system and part of the OS.
    System = 1,
    /// Installed by policy.
    Policy = 2,
    /// Installed by an OEM.
    Oem = 3,
    /// Preinstalled by default, but not considered a system app.
    Default = 4,
    /// Installed by sync.
    Sync = 5,
    /// Installed by user action.
    User = 6,
    /// Installed by the SubApp API call.
    SubApp = 7,
    /// Installed by Kiosk on Chrome OS.
    Kiosk = 8,
    /// Deprecated, no longer used.
    CommandLine = 9,
}

impl InstallReason {
    /// `InstallReason::kMaxValue`.
    pub const MAX_VALUE: InstallReason = InstallReason::CommandLine;
}

/// `apps::InstallSource`: where the app was installed from. The values are
/// used for metrics: do not change or reuse them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InstallSource {
    Unknown = 0,
    /// Installed as part of Chrome OS.
    System = 1,
    /// Installed from sync.
    Sync = 2,
    /// Installed from Play store.
    PlayStore = 3,
    /// Installed from Chrome web store.
    ChromeWebStore = 4,
    /// Installed from browser.
    Browser = 5,
}

impl InstallSource {
    /// `InstallSource::kMaxValue`.
    pub const MAX_VALUE: InstallSource = InstallSource::Browser;
}

/// `apps::UninstallSource`: what caused the app to be uninstalled. The values
/// are used for metrics: do not change or reuse them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UninstallSource {
    Unknown = 0,
    /// Uninstall by the user from the App List (Launcher).
    AppList = 1,
    /// Uninstall by the user from the App Management page.
    AppManagement = 2,
    /// Uninstall by the user from the Shelf.
    Shelf = 3,
    /// Uninstall by app migration.
    Migration = 4,
}

impl UninstallSource {
    /// `UninstallSource::kMaxValue`.
    pub const MAX_VALUE: UninstallSource = UninstallSource::Migration;
}

/// `apps::WindowMode`: the window an app opens in. The values are used for
/// metrics: do not change or reuse them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WindowMode {
    Unknown,
    /// Opens in a standalone window.
    Window,
    /// Opens in the default web browser.
    Browser,
    /// Opens in a tabbed app window.
    TabbedWindow,
}

impl WindowMode {
    /// `WindowMode::kMaxValue`.
    pub const MAX_VALUE: WindowMode = WindowMode::TabbedWindow;
}

impl fmt::Display for AppType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            AppType::Unknown => "AppType::kUnknown",
            AppType::Arc => "AppType::kArc",
            AppType::Crostini => "AppType::kCrostini",
            AppType::ChromeApp => "AppType::kChromeApp",
            AppType::Web => "AppType::kWeb",
            AppType::PluginVm => "AppType::kPluginVm",
            AppType::Remote => "AppType::kRemote",
            AppType::Borealis => "AppType::kBorealis",
            AppType::SystemWeb => "AppType::kSystemWeb",
            AppType::Extension => "AppType::kExtension",
            AppType::Bruschetta => "AppType::kBruschetta",
        };
        f.write_str(name)
    }
}

impl fmt::Display for PackageType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            PackageType::Unknown => "PackageType::kUnknown",
            PackageType::Arc => "PackageType::kArc",
            PackageType::Borealis => "PackageType::kBorealis",
            PackageType::ChromeApp => "PackageType::kChromeApp",
            PackageType::GeForceNow => "PackageType::kGeForceNow",
            PackageType::System => "PackageType::kSystem",
            PackageType::Web => "PackageType::kWeb",
            PackageType::Website => "PackageType::kWebsite",
        };
        f.write_str(name)
    }
}

impl fmt::Display for Readiness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Readiness::Unknown => "Readiness::kUnknown",
            Readiness::Ready => "Readiness::kReady",
            Readiness::DisabledByBlocklist => "Readiness::KDisabledByBlocklist",
            Readiness::DisabledByPolicy => "Readiness::kDisabledByPolicy",
            Readiness::DisabledByUser => "Readiness::kDisabledByUser",
            Readiness::Terminated => "Readiness::kTerminated",
            Readiness::UninstalledByUser => "Readiness::kUninstalledByUser",
            Readiness::Removed => "Readiness::kRemoved",
            Readiness::UninstalledByNonUser => "Readiness::kUninstalledByNonUser",
            Readiness::DisabledByLocalSettings => "Readiness::kDisabledByLocalSettings",
        };
        f.write_str(name)
    }
}

impl fmt::Display for InstallReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            InstallReason::Unknown => "InstallReason::kUnknown",
            InstallReason::System => "InstallReason::kSystem",
            InstallReason::Policy => "InstallReason::kPolicy",
            InstallReason::Oem => "InstallReason::kOem",
            InstallReason::Default => "InstallReason::kDefault",
            InstallReason::Sync => "InstallReason::kSync",
            InstallReason::User => "InstallReason::kUser",
            InstallReason::SubApp => "InstallReason::SubApp",
            InstallReason::Kiosk => "InstallReason::kKiosk",
            InstallReason::CommandLine => "InstallReason::kCommandLine",
        };
        f.write_str(name)
    }
}

impl fmt::Display for InstallSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            InstallSource::Unknown => "InstallSource::kUnknown",
            InstallSource::System => "InstallSource::kSystem",
            InstallSource::Sync => "InstallSource::kSync",
            InstallSource::PlayStore => "InstallSource::kPlayStore",
            InstallSource::ChromeWebStore => "InstallSource::kChromeWebStore",
            InstallSource::Browser => "InstallSource::kBrowser",
        };
        f.write_str(name)
    }
}

impl fmt::Display for WindowMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            WindowMode::Unknown => "WindowMode::kUnknown",
            WindowMode::Window => "WindowMode::kWindow",
            WindowMode::Browser => "WindowMode::kBrowser",
            WindowMode::TabbedWindow => "WindowMode::kTabbedWindow",
        };
        f.write_str(name)
    }
}

/// `ConvertAppTypeToProtoApplicationType`.
pub fn convert_app_type_to_proto_application_type(app_type: AppType) -> ApplicationType {
    match app_type {
        AppType::Unknown => ApplicationType::APPLICATION_TYPE_UNKNOWN,
        AppType::Arc => ApplicationType::APPLICATION_TYPE_ARC,
        AppType::Crostini => ApplicationType::APPLICATION_TYPE_CROSTINI,
        AppType::ChromeApp => ApplicationType::APPLICATION_TYPE_CHROME_APP,
        AppType::Web => ApplicationType::APPLICATION_TYPE_WEB,
        AppType::PluginVm => ApplicationType::APPLICATION_TYPE_PLUGIN_VM,
        AppType::Remote => ApplicationType::APPLICATION_TYPE_REMOTE,
        AppType::Borealis => ApplicationType::APPLICATION_TYPE_BOREALIS,
        AppType::SystemWeb => ApplicationType::APPLICATION_TYPE_SYSTEM_WEB,
        AppType::Extension => ApplicationType::APPLICATION_TYPE_EXTENSION,
        AppType::Bruschetta => ApplicationType::APPLICATION_TYPE_BRUSCHETTA,
    }
}

/// `ConvertPackageTypeToAppType`. `None` for the package types without an
/// app type.
pub fn convert_package_type_to_app_type(package_type: PackageType) -> Option<AppType> {
    match package_type {
        PackageType::Unknown => Some(AppType::Unknown),
        PackageType::Arc => Some(AppType::Arc),
        PackageType::Borealis => Some(AppType::Borealis),
        PackageType::ChromeApp => Some(AppType::ChromeApp),
        PackageType::GeForceNow => None,
        PackageType::System => None,
        PackageType::Web => Some(AppType::Web),
        PackageType::Website => None,
    }
}

/// `ConvertAppTypeToPackageType`. `None` for the app types without a package
/// type.
pub fn convert_app_type_to_package_type(app_type: AppType) -> Option<PackageType> {
    match app_type {
        AppType::Unknown => Some(PackageType::Unknown),
        AppType::Arc => Some(PackageType::Arc),
        AppType::ChromeApp => Some(PackageType::ChromeApp),
        AppType::Web => Some(PackageType::Web),
        AppType::Borealis => Some(PackageType::Borealis),
        AppType::Bruschetta
        | AppType::Crostini
        | AppType::PluginVm
        | AppType::Remote
        | AppType::SystemWeb
        | AppType::Extension => None,
    }
}

/// `ConvertInstallReasonToProtoApplicationInstallReason`.
pub fn convert_install_reason_to_proto_application_install_reason(
    install_reason: InstallReason,
) -> ApplicationInstallReason {
    match install_reason {
        InstallReason::Unknown => ApplicationInstallReason::APPLICATION_INSTALL_REASON_UNKNOWN,
        InstallReason::System => ApplicationInstallReason::APPLICATION_INSTALL_REASON_SYSTEM,
        InstallReason::Policy => ApplicationInstallReason::APPLICATION_INSTALL_REASON_POLICY,
        InstallReason::Oem => ApplicationInstallReason::APPLICATION_INSTALL_REASON_OEM,
        InstallReason::Default => ApplicationInstallReason::APPLICATION_INSTALL_REASON_DEFAULT,
        InstallReason::Sync => ApplicationInstallReason::APPLICATION_INSTALL_REASON_SYNC,
        InstallReason::User => ApplicationInstallReason::APPLICATION_INSTALL_REASON_USER,
        InstallReason::SubApp => ApplicationInstallReason::APPLICATION_INSTALL_REASON_SUB_APP,
        InstallReason::Kiosk => ApplicationInstallReason::APPLICATION_INSTALL_REASON_KIOSK,
        InstallReason::CommandLine => {
            ApplicationInstallReason::APPLICATION_INSTALL_REASON_COMMAND_LINE
        }
    }
}

/// `ConvertInstallSourceToProtoApplicationInstallSource`.
pub fn convert_install_source_to_proto_application_install_source(
    install_source: InstallSource,
) -> ApplicationInstallSource {
    match install_source {
        InstallSource::Unknown => ApplicationInstallSource::APPLICATION_INSTALL_SOURCE_UNKNOWN,
        InstallSource::System => ApplicationInstallSource::APPLICATION_INSTALL_SOURCE_SYSTEM,
        InstallSource::Sync => ApplicationInstallSource::APPLICATION_INSTALL_SOURCE_SYNC,
        InstallSource::PlayStore => ApplicationInstallSource::APPLICATION_INSTALL_SOURCE_PLAY_STORE,
        InstallSource::ChromeWebStore => {
            ApplicationInstallSource::APPLICATION_INSTALL_SOURCE_CHROME_WEB_STORE
        }
        InstallSource::Browser => ApplicationInstallSource::APPLICATION_INSTALL_SOURCE_BROWSER,
    }
}

/// `ConvertUninstallSourceToProtoApplicationUninstallSource`.
pub fn convert_uninstall_source_to_proto_application_uninstall_source(
    uninstall_source: UninstallSource,
) -> ApplicationUninstallSource {
    match uninstall_source {
        UninstallSource::Unknown => {
            ApplicationUninstallSource::APPLICATION_UNINSTALL_SOURCE_UNKNOWN
        }
        UninstallSource::AppList => {
            ApplicationUninstallSource::APPLICATION_UNINSTALL_SOURCE_APP_LIST
        }
        UninstallSource::AppManagement => {
            ApplicationUninstallSource::APPLICATION_UNINSTALL_SOURCE_APP_MANAGEMENT
        }
        UninstallSource::Shelf => ApplicationUninstallSource::APPLICATION_UNINSTALL_SOURCE_SHELF,
        UninstallSource::Migration => {
            ApplicationUninstallSource::APPLICATION_UNINSTALL_SOURCE_MIGRATION
        }
    }
}
