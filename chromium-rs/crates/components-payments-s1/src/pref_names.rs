// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Preference names of supervised users, from
//! `components/supervised_user/core/common/pref_names.h`.
//!
//! The C++ names are in the `prefs` namespace, and the constants keep their
//! values. The constants that are under `BUILDFLAG(ENABLE_EXTENSIONS_CORE)` are
//! defined here, as Linux and ChromeOS have extensions. The one that is only
//! for Windows, macOS and Linux is a function, see
//! [`locally_parent_approved_extensions_migration_state`].

/// A bool pref that keeps whether the child status for this profile was
/// already successfully checked via ChildAccountService.
pub const CHILD_ACCOUNT_STATUS_KNOWN: &str = "child_account_status_known";

/// The email address associated with the google account of the custodian of
/// the supervised user, set when the supervised user is created.
pub const SUPERVISED_USER_CUSTODIAN_EMAIL: &str = "profile.managed.custodian_email";

/// The display name associated with the google account of the custodian of the
/// supervised user.
pub const SUPERVISED_USER_CUSTODIAN_NAME: &str = "profile.managed.custodian_name";

/// The obfuscated gaia id associated with the google account of the custodian
/// of the supervised user.
pub const SUPERVISED_USER_CUSTODIAN_OBFUSCATED_GAIA_ID: &str =
    "profile.managed.custodian_obfuscated_gaia_id";

/// The URL of the profile image associated with the google account of the
/// custodian of the supervised user.
pub const SUPERVISED_USER_CUSTODIAN_PROFILE_IMAGE_URL: &str =
    "profile.managed.custodian_profile_image_url";

/// The URL of the profile associated with the google account of the custodian
/// of the supervised user.
pub const SUPERVISED_USER_CUSTODIAN_PROFILE_URL: &str = "profile.managed.custodian_profile_url";

/// The email address associated with the google account of the secondary
/// custodian of the supervised user, set when the supervised user is created.
pub const SUPERVISED_USER_SECOND_CUSTODIAN_EMAIL: &str = "profile.managed.second_custodian_email";

/// The display name associated with the google account of the secondary
/// custodian of the supervised user.
pub const SUPERVISED_USER_SECOND_CUSTODIAN_NAME: &str = "profile.managed.second_custodian_name";

/// The obfuscated gaia id associated with the google account of the secondary
/// custodian of the supervised user.
pub const SUPERVISED_USER_SECOND_CUSTODIAN_OBFUSCATED_GAIA_ID: &str =
    "profile.managed.second_custodian_obfuscated_gaia_id";

/// The URL of the profile image associated with the google account of the
/// secondary custodian of the supervised user.
pub const SUPERVISED_USER_SECOND_CUSTODIAN_PROFILE_IMAGE_URL: &str =
    "profile.managed.second_custodian_profile_image_url";

/// The URL of the profile associated with the google account of the secondary
/// custodian of the supervised user.
pub const SUPERVISED_USER_SECOND_CUSTODIAN_PROFILE_URL: &str =
    "profile.managed.second_custodian_profile_url";

/// Whether the supervised user may approve extension permission requests. Only
/// valid if the skip-parent-approval flow is disabled.
pub const SUPERVISED_USER_EXTENSIONS_MAY_REQUEST_PERMISSIONS: &str =
    "profile.managed.extensions_may_request_permissions";

/// Whether extensions can be installed without parental approval, under the
/// updated supervised user extension handling flow. Only valid if the
/// skip-parent-approval flow is enabled.
pub const SKIP_PARENT_APPROVAL_TO_INSTALL_EXTENSIONS: &str =
    "profile.managed.skip_parent_approval_to_install_extensions";

/// A dictionary that maps extension ids to the approved version of the
/// extension for a supervised user. Missing extensions are not approved.
pub const SUPERVISED_USER_APPROVED_EXTENSIONS: &str = "profile.managed.approved_extensions";

/// The supervised user ID.
///
/// This pref is being deprecated (b/342097235).
pub const SUPERVISED_USER_ID: &str = "profile.managed_user_id";

/// An integer pref with the day id (number of days since origin of time) when
/// supervised user metrics were last recorded.
pub const SUPERVISED_USER_METRICS_DAY_ID: &str = "supervised_user.metrics.day_id";

/// Settings that can be modified both by a supervised user and their manager.
pub const SUPERVISED_USER_SHARED_SETTINGS: &str = "profile.managed.shared_settings";

/// The pref that stores the state of the local extension parent approval
/// migration. It exists on Windows, macOS and Linux, and not on ChromeOS. The
/// value is the name of the pref on those systems, and `None` on ChromeOS.
pub const fn locally_parent_approved_extensions_migration_state(
    is_chromeos: bool,
) -> Option<&'static str> {
    if is_chromeos {
        None
    } else {
        Some("profile.managed.locally_parent_approved_extensions_migration_state")
    }
}

/// A dictionary pref with the extension ids that are treated as
/// parent-approved on a desktop device. Populated on Windows, Linux and macOS.
pub const SUPERVISED_USER_LOCALLY_PARENT_APPROVED_EXTENSIONS: &str =
    "profile.managed.locally_parent_approved_extensions";

/// A string pref with the family member role of the primary account, as
/// `kids_management::FamilyRole`, or the default empty role if the account is
/// not in a Family group.
pub const FAMILY_LINK_USER_MEMBER_ROLE: &str = "profile.family_member_role";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_have_cpp_values() {
        assert_eq!("child_account_status_known", CHILD_ACCOUNT_STATUS_KNOWN);
        assert_eq!("profile.managed_user_id", SUPERVISED_USER_ID);
        assert_eq!("profile.family_member_role", FAMILY_LINK_USER_MEMBER_ROLE);
        assert_eq!(
            "profile.managed.second_custodian_obfuscated_gaia_id",
            SUPERVISED_USER_SECOND_CUSTODIAN_OBFUSCATED_GAIA_ID
        );
    }

    #[test]
    fn migration_state_is_not_on_chromeos() {
        assert_eq!(
            None,
            locally_parent_approved_extensions_migration_state(true)
        );
        assert_eq!(
            Some("profile.managed.locally_parent_approved_extensions_migration_state"),
            locally_parent_approved_extensions_migration_state(false)
        );
    }
}
