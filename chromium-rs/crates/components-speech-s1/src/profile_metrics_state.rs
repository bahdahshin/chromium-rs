// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/profile_metrics/state.{h,cc}`.
//!
//! The C++ functions record UMA histograms globally. Here the histograms are
//! passed in, as a [`Histograms`] of `chromium_base::metrics`.

use chromium_base::metrics::Histograms;

/// `UnconsentedPrimaryAccountType`. The values are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnconsentedPrimaryAccountType {
    Consumer = 0,
    Enterprise = 1,
    Child = 2,
    SignedOut = 3,
}

impl UnconsentedPrimaryAccountType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::SignedOut;
}

/// `StateSuffix`: which clients and profiles a state is recorded for. Each
/// suffix is added to the name of the histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateSuffix {
    /// Recorded for all clients and all their profiles.
    All,
    /// Recorded for all clients on a managed device and all their profiles.
    AllManagedDevice,
    /// Recorded for all clients on an unmanaged device and all their profiles.
    AllUnmanagedDevice,
    /// Recorded for multi-profile users with at least two active profiles, for
    /// all their profiles.
    ActiveMultiProfile,
    /// Recorded for multi-profile users with one active profile, for all their
    /// profiles.
    LatentMultiProfile,
    /// Recorded for multi-profile users with one active profile, only for the
    /// active profile.
    LatentMultiProfileActive,
    /// Recorded for multi-profile users with one active profile, only for the
    /// non-active profiles.
    LatentMultiProfileOthers,
    /// Recorded for single-profile users for their single profile.
    SingleProfile,
    /// Recorded whenever a profile gets deleted.
    UponDeletion,
    /// Recorded for all profiles where the management disclaimer was accepted.
    ManagementDisclaimerAccepted,
    /// Recorded for all profiles where the management disclaimer was not
    /// accepted.
    ManagementDisclaimerNotAccepted,
}

/// `DeleteProfileContext`, from the browser windows and the number of profiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeleteProfileContext {
    WithoutBrowserLast = 0,
    WithoutBrowserAdditional = 1,
    WithBrowserLast = 2,
    WithBrowserAdditional = 3,
}

/// `GetStateSuffix`: the text that is added to the histogram name.
fn get_state_suffix(suffix: StateSuffix) -> &'static str {
    match suffix {
        StateSuffix::All => "_All",
        StateSuffix::AllManagedDevice => "_AllManagedDevice",
        StateSuffix::AllUnmanagedDevice => "_AllUnmanagedDevice",
        StateSuffix::ActiveMultiProfile => "_ActiveMultiProfile",
        StateSuffix::LatentMultiProfile => "_LatentMultiProfile",
        StateSuffix::LatentMultiProfileActive => "_LatentMultiProfileActive",
        StateSuffix::LatentMultiProfileOthers => "_LatentMultiProfileOthers",
        StateSuffix::SingleProfile => "_SingleProfile",
        StateSuffix::UponDeletion => "_UponDeletion",
        StateSuffix::ManagementDisclaimerAccepted => "_ManagementDisclaimerAccepted",
        StateSuffix::ManagementDisclaimerNotAccepted => "_ManagementDisclaimerNotAccepted",
    }
}

/// `LogProfileAccountType`: records the account type of the profile, as an
/// enumeration.
pub fn log_profile_account_type(
    histograms: &Histograms,
    account_type: UnconsentedPrimaryAccountType,
    suffix: StateSuffix,
) {
    histograms.record(
        &format!(
            "Profile.State.UnconsentedPrimaryAccountType{}",
            get_state_suffix(suffix)
        ),
        account_type as i64,
    );
}

/// `LogProfileSyncEnabled`: records whether sync is enabled, as a boolean.
pub fn log_profile_sync_enabled(histograms: &Histograms, sync_enabled: bool, suffix: StateSuffix) {
    histograms.record(
        &format!("Profile.State.SyncEnabled{}", get_state_suffix(suffix)),
        i64::from(sync_enabled),
    );
}

/// `LogProfileDaysSinceLastUse`: records the days since the profile was last
/// used, as a count.
pub fn log_profile_days_since_last_use(
    histograms: &Histograms,
    days_since_last_use: i32,
    suffix: StateSuffix,
) {
    histograms.record(
        &format!("Profile.State.LastUsed{}", get_state_suffix(suffix)),
        i64::from(days_since_last_use),
    );
}

/// `LogProfileDeletionContext`: records whether the deleted profile was the
/// last one, and whether browser windows were open.
pub fn log_profile_deletion_context(
    histograms: &Histograms,
    is_last_profile: bool,
    no_browser_windows: bool,
) {
    let context = if no_browser_windows {
        if is_last_profile {
            DeleteProfileContext::WithoutBrowserLast
        } else {
            DeleteProfileContext::WithoutBrowserAdditional
        }
    } else if is_last_profile {
        DeleteProfileContext::WithBrowserLast
    } else {
        DeleteProfileContext::WithBrowserAdditional
    };
    histograms.record("Profile.DeleteProfileContext", context as i64);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_type_values_and_max() {
        assert_eq!(UnconsentedPrimaryAccountType::Consumer as i64, 0);
        assert_eq!(UnconsentedPrimaryAccountType::Enterprise as i64, 1);
        assert_eq!(UnconsentedPrimaryAccountType::Child as i64, 2);
        assert_eq!(UnconsentedPrimaryAccountType::SignedOut as i64, 3);
        assert_eq!(
            UnconsentedPrimaryAccountType::MAX_VALUE,
            UnconsentedPrimaryAccountType::SignedOut
        );
    }

    #[test]
    fn log_profile_account_type_uses_suffix() {
        let histograms = Histograms::default();
        log_profile_account_type(
            &histograms,
            UnconsentedPrimaryAccountType::Child,
            StateSuffix::SingleProfile,
        );
        assert_eq!(
            histograms.samples("Profile.State.UnconsentedPrimaryAccountType_SingleProfile"),
            vec![2]
        );
    }

    #[test]
    fn log_profile_sync_enabled_records_a_boolean() {
        let histograms = Histograms::default();
        log_profile_sync_enabled(&histograms, true, StateSuffix::All);
        log_profile_sync_enabled(&histograms, false, StateSuffix::All);
        assert_eq!(
            histograms.samples("Profile.State.SyncEnabled_All"),
            vec![1, 0]
        );
    }

    #[test]
    fn log_profile_days_since_last_use_records_the_count() {
        let histograms = Histograms::default();
        log_profile_days_since_last_use(&histograms, 42, StateSuffix::UponDeletion);
        assert_eq!(
            histograms.samples("Profile.State.LastUsed_UponDeletion"),
            vec![42]
        );
    }

    #[test]
    fn log_profile_deletion_context_covers_all_four_cases() {
        let histograms = Histograms::default();
        log_profile_deletion_context(&histograms, true, true);
        log_profile_deletion_context(&histograms, false, true);
        log_profile_deletion_context(&histograms, true, false);
        log_profile_deletion_context(&histograms, false, false);
        assert_eq!(
            histograms.samples("Profile.DeleteProfileContext"),
            vec![0, 1, 2, 3]
        );
    }

    #[test]
    fn suffixes_have_the_histogram_text() {
        assert_eq!(get_state_suffix(StateSuffix::All), "_All");
        assert_eq!(
            get_state_suffix(StateSuffix::ManagementDisclaimerNotAccepted),
            "_ManagementDisclaimerNotAccepted"
        );
    }
}
