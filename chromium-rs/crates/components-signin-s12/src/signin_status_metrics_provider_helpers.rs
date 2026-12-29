// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/browser/signin_status_metrics_provider_helpers.{h,cc}`.
//!
//! Structures and common code used to regularly emit metrics about sign-in and
//! sync status of all opened profiles. The `UmaHistogram*` calls go to a
//! [`Histograms`] recorder that the caller passes in.

use chromium_base::metrics::Histograms;

/// Possible sign-in or sync status of all profiles open during one snapshot.
/// For `MixedProfiles`, at least one signed-in profile and at least one
/// signed-out profile were open. Some statuses are not applicable to all
/// platforms.
///
/// These values are persisted to logs. Entries should not be renumbered and
/// numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SigninOrSyncStatus {
    /// All profiles signed in / syncing, with no error.
    AllProfiles = 0,
    /// All profiles signed out / not syncing (no errors are possible).
    NoProfiles = 1,
    /// Mix of different states across profiles. For example if a profile is
    /// signed in without error and another signed in with error.
    MixedProfiles = 2,
    /// No loaded profiles.
    Unknown = 3,
    /// All profiles with signin/sync error.
    /// Note: this is only supported for signin. It is not supported for Sync,
    /// and this value is not currently used for Sync. Profiles with Sync error
    /// are reported as not syncing.
    AllProfilesInError = 4,
}

/// `kMaxValue`.
pub const SIGNIN_OR_SYNC_STATUS_MAX_VALUE: i64 = SigninOrSyncStatus::AllProfilesInError as i64;

/// Provides information relating to the status of profiles in the embedder:
/// how many are open, how many are signed in, and how many are syncing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProfilesStatus {
    pub num_opened_profiles: usize,
    /// A profile with error is counted in `num_signed_in_profiles_with_error`
    /// but not in `num_signed_in_profiles`.
    pub num_signed_in_profiles: usize,
    pub num_signed_in_profiles_with_error: usize,
    /// Profiles with sync active (no sync error).
    pub num_syncing_profiles: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SingleProfileSigninStatus {
    SignedIn,
    SignedInWithError,
    SignedOut,
}

/// Returns the appropriate status if there are `opened_profiles` total, of
/// which `profiles_in_state` are in the state.
fn get_status(
    opened_profiles: usize,
    profiles_in_state: usize,
    profiles_in_error: usize,
) -> SigninOrSyncStatus {
    assert!(
        profiles_in_state.saturating_add(profiles_in_error) <= opened_profiles,
        "profile counts exceed the opened profiles"
    );
    if opened_profiles == 0 {
        return SigninOrSyncStatus::Unknown;
    }
    if opened_profiles == profiles_in_state {
        return SigninOrSyncStatus::AllProfiles;
    }
    if opened_profiles == profiles_in_error {
        return SigninOrSyncStatus::AllProfilesInError;
    }
    if profiles_in_state == 0 && profiles_in_error == 0 {
        return SigninOrSyncStatus::NoProfiles;
    }
    SigninOrSyncStatus::MixedProfiles
}

/// Uses `profiles_status` to identify whether all, some, or no profiles are
/// signed-in and emits that to the appropriate histogram. Does the same with
/// sync status to the sync histogram.
///
/// # Panics
///
/// Panics if the counts of `profiles_status` do not fit together, or if the
/// sync status would be `AllProfilesInError`.
pub fn emit_histograms(profiles_status: &ProfilesStatus, histograms: &Histograms) {
    histograms.record(
        "UMA.ProfileSignInStatusV2",
        get_status(
            profiles_status.num_opened_profiles,
            profiles_status.num_signed_in_profiles,
            profiles_status.num_signed_in_profiles_with_error,
        ) as i64,
    );

    // Sync paused users are lumped with syncing users for this histogram.
    let sync_status = get_status(
        profiles_status.num_opened_profiles,
        profiles_status.num_syncing_profiles,
        // Sync paused users are lumped with non-syncing users for this histogram.
        0,
    );
    assert_ne!(sync_status, SigninOrSyncStatus::AllProfilesInError);
    histograms.record("UMA.ProfileSyncStatusV2", sync_status as i64);
}

/// Updates `profiles_status` to incorporate another opened profile that is
/// `signin_status` and `syncing`.
pub fn update_profiles_status_based_on_sign_in_and_sync_status(
    profiles_status: &mut ProfilesStatus,
    signin_status: SingleProfileSigninStatus,
    syncing: bool,
) {
    profiles_status.num_opened_profiles += 1;
    match signin_status {
        SingleProfileSigninStatus::SignedIn => {
            profiles_status.num_signed_in_profiles += 1;
        }
        SingleProfileSigninStatus::SignedInWithError => {
            profiles_status.num_signed_in_profiles_with_error += 1;
        }
        SingleProfileSigninStatus::SignedOut => {}
    }

    if syncing {
        profiles_status.num_syncing_profiles += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use SigninOrSyncStatus::{AllProfiles, AllProfilesInError, MixedProfiles, NoProfiles, Unknown};

    fn profiles(
        opened: usize,
        signed_in: usize,
        signed_in_with_error: usize,
        syncing: usize,
    ) -> ProfilesStatus {
        ProfilesStatus {
            num_opened_profiles: opened,
            num_signed_in_profiles: signed_in,
            num_signed_in_profiles_with_error: signed_in_with_error,
            num_syncing_profiles: syncing,
        }
    }

    /// Each case: profiles, expected sign-in bucket, expected sync bucket.
    #[test]
    fn histogram_emit() {
        let cases = [
            (profiles(0, 0, 0, 0), Unknown, Unknown),
            (profiles(1, 0, 0, 0), NoProfiles, NoProfiles),
            (profiles(1, 1, 0, 0), AllProfiles, NoProfiles),
            (profiles(1, 0, 0, 1), NoProfiles, AllProfiles),
            (profiles(1, 1, 0, 1), AllProfiles, AllProfiles),
            (profiles(2, 0, 0, 0), NoProfiles, NoProfiles),
            (profiles(2, 0, 0, 1), NoProfiles, MixedProfiles),
            (profiles(2, 0, 0, 2), NoProfiles, AllProfiles),
            (profiles(2, 1, 0, 0), MixedProfiles, NoProfiles),
            (profiles(2, 1, 0, 1), MixedProfiles, MixedProfiles),
            (profiles(2, 1, 0, 2), MixedProfiles, AllProfiles),
            (profiles(2, 2, 0, 0), AllProfiles, NoProfiles),
            (profiles(2, 2, 0, 1), AllProfiles, MixedProfiles),
            (profiles(2, 2, 0, 2), AllProfiles, AllProfiles),
            (profiles(2, 0, 2, 0), AllProfilesInError, NoProfiles),
            (profiles(2, 1, 1, 0), MixedProfiles, NoProfiles),
            (profiles(2, 0, 2, 1), AllProfilesInError, MixedProfiles),
            (profiles(2, 1, 1, 1), MixedProfiles, MixedProfiles),
            (profiles(2, 0, 2, 2), AllProfilesInError, AllProfiles),
            (profiles(2, 1, 1, 2), MixedProfiles, AllProfiles),
        ];
        for (status, expected_signin, expected_sync) in cases {
            let histograms = Histograms::default();
            emit_histograms(&status, &histograms);
            assert_eq!(
                histograms.samples("UMA.ProfileSignInStatusV2"),
                vec![expected_signin as i64],
                "{status:?}"
            );
            assert_eq!(
                histograms.samples("UMA.ProfileSyncStatusV2"),
                vec![expected_sync as i64],
                "{status:?}"
            );
        }
    }

    #[test]
    fn update_profiles_status_tracks_each_profile() {
        let mut status = ProfilesStatus::default();
        update_profiles_status_based_on_sign_in_and_sync_status(
            &mut status,
            SingleProfileSigninStatus::SignedOut,
            false,
        );
        assert_eq!(status, profiles(1, 0, 0, 0));

        update_profiles_status_based_on_sign_in_and_sync_status(
            &mut status,
            SingleProfileSigninStatus::SignedInWithError,
            false,
        );
        assert_eq!(status, profiles(2, 0, 1, 0));

        update_profiles_status_based_on_sign_in_and_sync_status(
            &mut status,
            SingleProfileSigninStatus::SignedIn,
            false,
        );
        assert_eq!(status, profiles(3, 1, 1, 0));

        update_profiles_status_based_on_sign_in_and_sync_status(
            &mut status,
            SingleProfileSigninStatus::SignedOut,
            false,
        );
        assert_eq!(status, profiles(4, 1, 1, 0));

        // This scenario cannot happen in practice.
        update_profiles_status_based_on_sign_in_and_sync_status(
            &mut status,
            SingleProfileSigninStatus::SignedOut,
            true,
        );
        assert_eq!(status, profiles(5, 1, 1, 1));
    }
}
