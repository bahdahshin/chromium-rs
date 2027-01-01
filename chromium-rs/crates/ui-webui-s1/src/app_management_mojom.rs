// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Wire types of `ui/webui/resources/cr_components/app_management/app_management.mojom`
//! that [`crate::app_management_mojom_traits`] reads and writes: the enums,
//! the `PermissionValue` union, and the `Permission` and `RunOnOsLogin`
//! structs. The other types of that file (`App`, `PageHandler`, ...) are not
//! used by these traits and are not written here.
//!
//! Enumerators without an explicit value in the mojom count from 0 in
//! declaration order, which gives the discriminants below.

/// `app_management.mojom.AppType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AppType {
    Unknown = 0,
    Arc = 1,
    Crostini = 2,
    ChromeApp = 3,
    Web = 4,
    PluginVm = 5,
    Remote = 6,
    Borealis = 7,
    SystemWeb = 8,
    Extension = 9,
    Bruschetta = 10,
}

/// `app_management.mojom.PermissionType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PermissionType {
    Unknown = 0,
    Camera = 1,
    Location = 2,
    Microphone = 3,
    Notifications = 4,
    Contacts = 5,
    Storage = 6,
    Printing = 7,
    FileHandling = 8,
}

/// `app_management.mojom.TriState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TriState {
    Allow = 0,
    Block = 1,
    Ask = 2,
}

/// The tag of [`PermissionValue`], `PermissionValueDataView::Tag`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionValueTag {
    BoolValue,
    TristateValue,
}

/// `app_management.mojom.PermissionValue`: a union of a bool and a `TriState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionValue {
    BoolValue(bool),
    TristateValue(TriState),
}

/// `app_management.mojom.Permission`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Permission {
    pub permission_type: PermissionType,
    pub value: PermissionValue,
    /// If the permission is managed by an enterprise policy.
    pub is_managed: bool,
    /// `string? details`.
    pub details: Option<String>,
}

/// `app_management.mojom.InstallReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InstallReason {
    Unknown = 0,
    System = 1,
    Policy = 2,
    Oem = 3,
    Default = 4,
    Sync = 5,
    User = 6,
    SubApp = 7,
    Kiosk = 8,
    CommandLine = 9,
}

/// `app_management.mojom.InstallSource`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InstallSource {
    Unknown = 0,
    System = 1,
    Sync = 2,
    PlayStore = 3,
    ChromeWebStore = 4,
    Browser = 5,
}

/// `app_management.mojom.WindowMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WindowMode {
    Unknown = 0,
    Window = 1,
    Browser = 2,
    TabbedWindow = 3,
}

/// `app_management.mojom.RunOnOsLoginMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RunOnOsLoginMode {
    Unknown = 0,
    NotRun = 1,
    Windowed = 2,
}

/// `app_management.mojom.RunOnOsLogin`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunOnOsLogin {
    pub login_mode: RunOnOsLoginMode,
    /// If the run on os login mode is controlled by a policy.
    pub is_managed: bool,
}
