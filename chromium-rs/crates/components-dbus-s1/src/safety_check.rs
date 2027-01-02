// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safety_check/safety_check.h` and `.cc`.

use chromium_base::time::TimeDelta;
use components_prefs_s2::pref_service::PrefService;

/// The pref of Safe Browsing. `prefs::kSafeBrowsingEnabled` in C++.
pub const SAFE_BROWSING_ENABLED_PREF: &str = "safebrowsing.enabled";
/// The pref of enhanced Safe Browsing. `prefs::kSafeBrowsingEnhanced` in C++.
pub const SAFE_BROWSING_ENHANCED_PREF: &str = "safebrowsing.enhanced";

/// Returns how long an unused site permission must be unused before it is
/// revoked: 30 days.
pub fn get_unused_site_permissions_revocation_clean_up_threshold() -> TimeDelta {
    TimeDelta::from_days(30)
}

/// The state of the passwords check. `safety_check::PasswordsStatus` in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasswordsStatus {
    /// `kChecking`.
    Checking = 0,
    /// `kSafe`.
    Safe = 1,
    /// `kCompromisedExist`.
    CompromisedExist = 2,
    /// `kOffline`.
    Offline = 3,
    /// `kNoPasswords`.
    NoPasswords = 4,
    /// `kSignedOut`.
    SignedOut = 5,
    /// `kQuotaLimit`.
    QuotaLimit = 6,
    /// `kError`.
    Error = 7,
    /// `kFeatureUnavailable`.
    FeatureUnavailable = 8,
    /// `kWeakPasswordsExist`.
    WeakPasswordsExist = 9,
    /// `kReusedPasswordsExist`.
    ReusedPasswordsExist = 10,
    /// `kMutedCompromisedExist`.
    MutedCompromisedExist = 11,
}

impl PasswordsStatus {
    /// `kMaxValue`, the largest status.
    pub const MAX_VALUE: Self = Self::MutedCompromisedExist;
}

/// The state of Safe Browsing. `safety_check::SafeBrowsingStatus` in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SafeBrowsingStatus {
    /// `kChecking`.
    Checking = 0,
    /// `kEnabled`.
    Enabled = 1,
    /// `kDisabled`.
    Disabled = 2,
    /// `kDisabledByAdmin`.
    DisabledByAdmin = 3,
    /// `kDisabledByExtension`.
    DisabledByExtension = 4,
    /// `kEnabledStandard`.
    EnabledStandard = 5,
    /// `kEnabledEnhanced`.
    EnabledEnhanced = 6,
    /// `kEnabledStandardAvailableEnhanced`.
    EnabledStandardAvailableEnhanced = 7,
}

impl SafeBrowsingStatus {
    /// `kMaxValue`, the largest status.
    pub const MAX_VALUE: Self = Self::EnabledStandardAvailableEnhanced;
}

/// The state of the browser update. `safety_check::UpdateStatus` in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateStatus {
    /// `kChecking`.
    Checking = 0,
    /// `kUpdated`.
    Updated = 1,
    /// `kUpdating`.
    Updating = 2,
    /// `kRelaunch`.
    Relaunch = 3,
    /// `kDisabledByAdmin`.
    DisabledByAdmin = 4,
    /// `kFailedOffline`.
    FailedOffline = 5,
    /// `kFailed`.
    Failed = 6,
    /// `kUnknown`.
    Unknown = 7,
    /// `kOutdated`.
    Outdated = 8,
    /// `kUpdateToRollbackVersionDisallowed`.
    UpdateToRollbackVersionDisallowed = 9,
}

impl UpdateStatus {
    /// `kMaxValue`, the largest status.
    pub const MAX_VALUE: Self = Self::UpdateToRollbackVersionDisallowed;
}

/// Returns the Safe Browsing state from its two prefs, and from the
/// management state of the standard pref.
///
/// If a pref is not registered in `pref_service`, it is treated as not managed
/// and not controlled by an extension.
pub fn check_safe_browsing(pref_service: &PrefService) -> SafeBrowsingStatus {
    let enabled_pref = pref_service.find_preference(SAFE_BROWSING_ENABLED_PREF);
    let is_sb_enabled = pref_service.get_boolean(SAFE_BROWSING_ENABLED_PREF);
    let is_sb_managed = enabled_pref.as_ref().is_some_and(|pref| pref.is_managed());
    if is_sb_enabled && pref_service.get_boolean(SAFE_BROWSING_ENHANCED_PREF) {
        return SafeBrowsingStatus::EnabledEnhanced;
    }
    if is_sb_enabled && is_sb_managed {
        return SafeBrowsingStatus::EnabledStandard;
    }
    if is_sb_enabled && !is_sb_managed {
        return SafeBrowsingStatus::EnabledStandardAvailableEnhanced;
    }
    if is_sb_managed {
        return SafeBrowsingStatus::DisabledByAdmin;
    }
    if enabled_pref
        .as_ref()
        .is_some_and(|pref| pref.is_extension_controlled())
    {
        return SafeBrowsingStatus::DisabledByExtension;
    }
    SafeBrowsingStatus::Disabled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revocation_threshold_is_thirty_days() {
        assert_eq!(
            get_unused_site_permissions_revocation_clean_up_threshold(),
            TimeDelta::from_days(30)
        );
    }

    #[test]
    fn max_values_are_the_last_entries() {
        assert_eq!(PasswordsStatus::MAX_VALUE as i32, 11);
        assert_eq!(SafeBrowsingStatus::MAX_VALUE as i32, 7);
        assert_eq!(UpdateStatus::MAX_VALUE as i32, 9);
    }
}
