// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/web_app_management_type.{h,cc}`.
//!
//! Installations of web apps have different sources of management. The set of
//! sources is a [`WebAppManagementTypes`] (the C++ `base::EnumSet`, here a
//! `BTreeSet`, which iterates in the same order as the enum).

use std::collections::BTreeSet;
use std::fmt;

/// `WebAppManagement::Type`. The order of the variants is the priority order,
/// and the discriminants are the values of the C++ enumerators (0 to 13).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WebAppManagementType {
    System = 0,
    IwaShimlessRma = 1,
    Kiosk = 2,
    Policy = 3,
    IwaPolicy = 4,
    Oem = 5,
    SubApp = 6,
    WebAppStore = 7,
    OneDriveIntegration = 8,
    Sync = 9,
    UserInstalled = 10,
    IwaUserInstalled = 11,
    ApsDefault = 12,
    Default = 13,
}

/// `WebAppManagement::kMinValue`.
pub const MIN_VALUE: WebAppManagementType = WebAppManagementType::System;
/// `WebAppManagement::kMaxValue`.
pub const MAX_VALUE: WebAppManagementType = WebAppManagementType::Default;

/// Every value of [`WebAppManagementType`], in declaration order.
pub const ALL_WEB_APP_MANAGEMENT_TYPES: [WebAppManagementType; 14] = [
    WebAppManagementType::System,
    WebAppManagementType::IwaShimlessRma,
    WebAppManagementType::Kiosk,
    WebAppManagementType::Policy,
    WebAppManagementType::IwaPolicy,
    WebAppManagementType::Oem,
    WebAppManagementType::SubApp,
    WebAppManagementType::WebAppStore,
    WebAppManagementType::OneDriveIntegration,
    WebAppManagementType::Sync,
    WebAppManagementType::UserInstalled,
    WebAppManagementType::IwaUserInstalled,
    WebAppManagementType::ApsDefault,
    WebAppManagementType::Default,
];

/// `WebAppManagementTypes`: `base::EnumSet<WebAppManagement::Type>`.
pub type WebAppManagementTypes = BTreeSet<WebAppManagementType>;

/// `WebAppManagementTypes::All()`.
pub fn all_web_app_management_types() -> WebAppManagementTypes {
    ALL_WEB_APP_MANAGEMENT_TYPES.into_iter().collect()
}

impl fmt::Display for WebAppManagementType {
    /// `operator<<(std::ostream&, WebAppManagement::Type)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::System => "System",
            Self::Kiosk => "Kiosk",
            Self::Policy => "Policy",
            Self::Oem => "OEM",
            Self::SubApp => "SubApp",
            Self::WebAppStore => "WebAppStore",
            Self::OneDriveIntegration => "OneDriveIntegration",
            Self::Sync => "Sync",
            Self::UserInstalled => "UserInstalled",
            Self::IwaShimlessRma => "IwaShimlessRma",
            Self::IwaPolicy => "IwaPolicy",
            Self::IwaUserInstalled => "IwaUserInstalled",
            Self::ApsDefault => "ApsDefault",
            Self::Default => "Default",
        };
        f.write_str(name)
    }
}

/// `IsIwaType`: whether the source installs an isolated web app.
pub fn is_iwa_type(record_type: WebAppManagementType) -> bool {
    match record_type {
        WebAppManagementType::System
        | WebAppManagementType::Kiosk
        | WebAppManagementType::Policy
        | WebAppManagementType::Oem
        | WebAppManagementType::SubApp
        | WebAppManagementType::WebAppStore
        | WebAppManagementType::OneDriveIntegration
        | WebAppManagementType::Sync
        | WebAppManagementType::UserInstalled
        | WebAppManagementType::ApsDefault
        | WebAppManagementType::Default => false,
        WebAppManagementType::IwaPolicy
        | WebAppManagementType::IwaShimlessRma
        | WebAppManagementType::IwaUserInstalled => true,
    }
}

fn set_of(types: &[WebAppManagementType]) -> WebAppManagementTypes {
    types.iter().copied().collect()
}

/// `kUserUninstallableSources`: management types that the user can uninstall.
pub fn user_uninstallable_sources() -> WebAppManagementTypes {
    set_of(&[
        WebAppManagementType::Default,
        WebAppManagementType::ApsDefault,
        WebAppManagementType::Sync,
        WebAppManagementType::UserInstalled,
        WebAppManagementType::WebAppStore,
        WebAppManagementType::SubApp,
        WebAppManagementType::Oem,
        WebAppManagementType::OneDriveIntegration,
        WebAppManagementType::IwaUserInstalled,
        WebAppManagementType::IwaShimlessRma,
    ])
}

/// `kNotUserUninstallableSources`, the counterpart of
/// [`user_uninstallable_sources`].
pub fn not_user_uninstallable_sources() -> WebAppManagementTypes {
    set_of(&[
        WebAppManagementType::System,
        WebAppManagementType::Kiosk,
        WebAppManagementType::Policy,
        WebAppManagementType::IwaPolicy,
    ])
}

/// `kUserDrivenInstallSources`: management types from a user web app install.
pub fn user_driven_install_sources() -> WebAppManagementTypes {
    set_of(&[
        WebAppManagementType::Sync,
        WebAppManagementType::UserInstalled,
        WebAppManagementType::WebAppStore,
        WebAppManagementType::OneDriveIntegration,
        WebAppManagementType::IwaUserInstalled,
    ])
}

/// `kSourcesWithInstallUrls`: management types that store per-source
/// `install_urls` in `ManagementData`.
pub fn sources_with_install_urls() -> WebAppManagementTypes {
    set_of(&[
        WebAppManagementType::System,
        WebAppManagementType::Kiosk,
        WebAppManagementType::Policy,
        WebAppManagementType::Oem,
        WebAppManagementType::SubApp,
        WebAppManagementType::WebAppStore,
        WebAppManagementType::OneDriveIntegration,
        WebAppManagementType::ApsDefault,
        WebAppManagementType::Default,
    ])
}

/// `kSourcesWithoutInstallUrls`, the counterpart of
/// [`sources_with_install_urls`].
pub fn sources_without_install_urls() -> WebAppManagementTypes {
    set_of(&[
        WebAppManagementType::IwaShimlessRma,
        WebAppManagementType::IwaPolicy,
        WebAppManagementType::Sync,
        WebAppManagementType::UserInstalled,
        WebAppManagementType::IwaUserInstalled,
    ])
}

/// `kSourcesWithPlaceholder`: management types that support placeholder
/// installations (`is_placeholder` in `ManagementData`).
pub fn sources_with_placeholder() -> WebAppManagementTypes {
    set_of(&[WebAppManagementType::Kiosk, WebAppManagementType::Policy])
}

/// `kSourcesWithAdditionalPolicyIds`: management types that store
/// `additional_policy_ids` in `ManagementData`.
pub fn sources_with_additional_policy_ids() -> WebAppManagementTypes {
    set_of(&[WebAppManagementType::WebAppStore])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `WebAppManagementTypes, IterateAscending`.
    #[test]
    fn iterate_ascending() {
        let all = all_web_app_management_types();
        assert_eq!(Some(&MIN_VALUE), all.iter().next());
        // These types must be iterated in priority order, ie. the order declared
        // in the enum.
        let mut value = 0;
        for record_type in &all {
            assert_eq!(*record_type as i32, value);
            value += 1;
        }
        assert_eq!(value, 14);
    }

    /// The `static_assert`s of the .cc file.
    #[test]
    fn enum_values_and_counts() {
        assert_eq!(MIN_VALUE as i32, 0);
        assert_eq!(
            MAX_VALUE as i32 + 1,
            all_web_app_management_types().len() as i32
        );
        assert!(all_web_app_management_types().contains(&MIN_VALUE));
        assert!(all_web_app_management_types().contains(&MAX_VALUE));
    }

    /// Each type is in exactly one of the two uninstallable sets.
    #[test]
    fn uninstallable_sets_partition_all_types() {
        let union: WebAppManagementTypes = user_uninstallable_sources()
            .union(&not_user_uninstallable_sources())
            .copied()
            .collect();
        assert_eq!(union, all_web_app_management_types());
        assert!(user_uninstallable_sources()
            .intersection(&not_user_uninstallable_sources())
            .next()
            .is_none());
    }

    /// Each type is in exactly one of the two install-url sets.
    #[test]
    fn install_url_sets_partition_all_types() {
        let union: WebAppManagementTypes = sources_with_install_urls()
            .union(&sources_without_install_urls())
            .copied()
            .collect();
        assert_eq!(union, all_web_app_management_types());
        assert!(sources_with_install_urls()
            .intersection(&sources_without_install_urls())
            .next()
            .is_none());
    }

    #[test]
    fn display_names() {
        assert_eq!(WebAppManagementType::System.to_string(), "System");
        assert_eq!(WebAppManagementType::Oem.to_string(), "OEM");
        assert_eq!(WebAppManagementType::IwaPolicy.to_string(), "IwaPolicy");
        assert_eq!(WebAppManagementType::ApsDefault.to_string(), "ApsDefault");
        assert_eq!(WebAppManagementType::Default.to_string(), "Default");
    }

    #[test]
    fn iwa_types() {
        for record_type in all_web_app_management_types() {
            let expected = matches!(
                record_type,
                WebAppManagementType::IwaPolicy
                    | WebAppManagementType::IwaShimlessRma
                    | WebAppManagementType::IwaUserInstalled
            );
            assert_eq!(is_iwa_type(record_type), expected);
        }
    }
}
