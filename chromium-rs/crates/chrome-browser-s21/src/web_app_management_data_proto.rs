// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Plain Rust form of the messages in
//! `chrome/browser/web_applications/proto/web_app_management_data.proto`.
//!
//! The C++ classes are generated at build time and are not in the source tree,
//! so this module holds the fields of the messages as plain structs. Proto2
//! `optional` message fields are `Option`: `has_system()` is `is_some()`, and
//! `mutable_system()` is `get_or_insert_default()`. A proto2 `optional bool`
//! is `Option<bool>`, so `has_is_placeholder()` is `is_some()` and
//! `is_placeholder()` is `unwrap_or(false)`. Repeated strings are `Vec<String>`.
//!
//! Binary encoding (`SerializeAsString`) is not part of this module.

/// `web_app.proto.SystemSourceData`, and the other messages with only
/// `repeated string install_urls = 1`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UrlSourceData {
    /// `install_urls`.
    pub install_urls: Vec<String>,
}

/// `web_app.proto.SystemSourceData`.
pub type SystemSourceData = UrlSourceData;
/// `web_app.proto.DefaultSourceData`.
pub type DefaultSourceData = UrlSourceData;
/// `web_app.proto.SubAppSourceData`.
pub type SubAppSourceData = UrlSourceData;
/// `web_app.proto.OemSourceData`.
pub type OemSourceData = UrlSourceData;
/// `web_app.proto.OneDriveIntegrationSourceData`.
pub type OneDriveIntegrationSourceData = UrlSourceData;
/// `web_app.proto.ApsDefaultSourceData`.
pub type ApsDefaultSourceData = UrlSourceData;

/// `web_app.proto.PolicySourceData`, and `KioskSourceData`, which has the same
/// fields.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaceholderSourceData {
    /// `install_urls`.
    pub install_urls: Vec<String>,
    /// `optional bool is_placeholder`.
    pub is_placeholder: Option<bool>,
}

/// `web_app.proto.PolicySourceData`.
pub type PolicySourceData = PlaceholderSourceData;
/// `web_app.proto.KioskSourceData`.
pub type KioskSourceData = PlaceholderSourceData;

/// `web_app.proto.WebAppStoreSourceData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebAppStoreSourceData {
    /// `install_urls`.
    pub install_urls: Vec<String>,
    /// `additional_policy_ids`.
    pub additional_policy_ids: Vec<String>,
}

/// A message with no fields: `SyncSourceData`, `IwaShimlessRmaSourceData`,
/// `IwaPolicySourceData`, `IwaUserInstalledSourceData` and
/// `UserInstalledSourceData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EmptySourceData {}

/// `web_app.proto.SyncSourceData`.
pub type SyncSourceData = EmptySourceData;
/// `web_app.proto.IwaShimlessRmaSourceData`.
pub type IwaShimlessRmaSourceData = EmptySourceData;
/// `web_app.proto.IwaPolicySourceData`.
pub type IwaPolicySourceData = EmptySourceData;
/// `web_app.proto.IwaUserInstalledSourceData`.
pub type IwaUserInstalledSourceData = EmptySourceData;
/// `web_app.proto.UserInstalledSourceData`.
pub type UserInstalledSourceData = EmptySourceData;

/// `web_app.proto.ManagementData`. Field numbers 1 to 15 in the .proto; 8 is
/// reserved and has no field here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ManagementData {
    /// `system` (1).
    pub system: Option<SystemSourceData>,
    /// `policy` (2).
    pub policy: Option<PolicySourceData>,
    /// `web_app_store` (3).
    pub web_app_store: Option<WebAppStoreSourceData>,
    /// `sync` (4).
    pub sync: Option<SyncSourceData>,
    /// `default_source` (5).
    pub default_source: Option<DefaultSourceData>,
    /// `sub_app` (6).
    pub sub_app: Option<SubAppSourceData>,
    /// `kiosk` (7).
    pub kiosk: Option<KioskSourceData>,
    /// `oem` (9).
    pub oem: Option<OemSourceData>,
    /// `one_drive_integration` (10).
    pub one_drive_integration: Option<OneDriveIntegrationSourceData>,
    /// `aps_default` (11).
    pub aps_default: Option<ApsDefaultSourceData>,
    /// `iwa_shimless_rma` (12).
    pub iwa_shimless_rma: Option<IwaShimlessRmaSourceData>,
    /// `iwa_policy` (13).
    pub iwa_policy: Option<IwaPolicySourceData>,
    /// `iwa_user_installed` (14).
    pub iwa_user_installed: Option<IwaUserInstalledSourceData>,
    /// `user_installed` (15).
    pub user_installed: Option<UserInstalledSourceData>,
}
