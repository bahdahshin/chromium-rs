// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Profile separation policies.
//!
//! Ports `components/policy/core/browser/signin/profile_separation_policies.h`
//! and `.cc`.

/// Values of the profile separation setting (`ProfileSeparationSettings`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u16)]
pub enum ProfileSeparationSettings {
    Suggested = 0,
    Enforced = 1,
    Disabled = 2,
}

/// Values of the data migration setting (`ProfileSeparationDataMigrationSettings`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u16)]
pub enum ProfileSeparationDataMigrationSettings {
    /// Let users decide to bring existing browsing data into their managed
    /// profile.
    UserOptIn = 1,
    /// Suggest to users to bring their existing data in the managed profile and
    /// give them a choice not to.
    UserOptOut = 2,
    /// Users cannot bring existing browsing data in their managed profile.
    AlwaysSeparate = 3,
}

/// The profile separation policies. The values are kept as the integers that
/// the policies hold, since the policy values are not checked against the
/// enums here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileSeparationPolicies {
    managed_accounts_signin_restrictions: Option<String>,
    profile_separation_settings: Option<i32>,
    profile_separation_data_migration_settings: Option<i32>,
}

impl ProfileSeparationPolicies {
    /// Creates the policies from the two profile separation values.
    pub fn new(
        profile_separation_settings: i32,
        profile_separation_data_migration_settings: Option<i32>,
    ) -> Self {
        Self {
            managed_accounts_signin_restrictions: None,
            profile_separation_settings: Some(profile_separation_settings),
            profile_separation_data_migration_settings,
        }
    }

    /// Creates the policies from the managed accounts sign-in restrictions.
    pub fn from_managed_accounts_signin_restrictions(
        managed_accounts_signin_restrictions: &str,
    ) -> Self {
        Self {
            managed_accounts_signin_restrictions: Some(
                managed_accounts_signin_restrictions.to_owned(),
            ),
            profile_separation_settings: None,
            profile_separation_data_migration_settings: None,
        }
    }

    /// Creates the policies from all three values, which may each be unset.
    pub fn from_all(
        profile_separation_settings: Option<i32>,
        profile_separation_data_migration_settings: Option<i32>,
        managed_accounts_signin_restrictions: Option<String>,
    ) -> Self {
        Self {
            managed_accounts_signin_restrictions,
            profile_separation_settings,
            profile_separation_data_migration_settings,
        }
    }

    /// Returns true if no policy is set.
    pub fn empty(&self) -> bool {
        self.managed_accounts_signin_restrictions.is_none()
            && self.profile_separation_settings.is_none()
            && self.profile_separation_data_migration_settings.is_none()
    }

    /// Returns true if there is no conflict between legacy and newer policy
    /// values. If the managed accounts sign-in restrictions are set, both
    /// `profile_separation_settings` and
    /// `profile_separation_data_migration_settings` should not be set and vice
    /// versa.
    pub fn valid(&self) -> bool {
        self.empty()
            || (self.managed_accounts_signin_restrictions.is_some()
                != (self.profile_separation_settings.is_some()
                    || self.profile_separation_data_migration_settings.is_some()))
    }

    pub fn managed_accounts_signin_restrictions(&self) -> Option<&str> {
        self.managed_accounts_signin_restrictions.as_deref()
    }

    pub fn profile_separation_settings(&self) -> Option<i32> {
        self.profile_separation_settings
    }

    pub fn profile_separation_data_migration_settings(&self) -> Option<i32> {
        self.profile_separation_data_migration_settings
    }
}
