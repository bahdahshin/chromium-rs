// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Histograms of the profile registry of the browser actuator.
//!
//! Port of `chrome/browser/browser_actuator/profile_registry/profile_registry_metrics.h`.
//! The C++ header includes `MacTypes.h` for `OSStatus`, which is a signed
//! 32-bit integer (`SInt32`) there; it is `i32` here. The histograms are
//! recorded into the [`Histograms`] handle that the caller passes in.

use chromium_base::metrics::Histograms;

/// `ProfileRegistryServiceCreationResult`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ProfileRegistryServiceCreationResult {
    /// `kCreated`.
    Created = 0,
    /// `kNonDefaultUserDataDir`.
    NonDefaultUserDataDir = 1,
    /// `kMissingKeychainEntitlement`.
    MissingKeychainEntitlement = 2,
    /// `kMissingDependencies`.
    MissingDependencies = 3,
}

impl ProfileRegistryServiceCreationResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::MissingDependencies;
}

/// `ProfileRegistryDeleteReason`. The value 1 was `kAccountSwitched`, which is
/// deprecated in the C++ and has no value here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ProfileRegistryDeleteReason {
    /// `kSignOut`.
    SignOut = 0,
    /// `kLocalDeviceInfoCleared`.
    LocalDeviceInfoCleared = 2,
    /// `kProfileDeleted`.
    ProfileDeleted = 3,
    /// `kForcedEphemeral`.
    ForcedEphemeral = 4,
    /// `kSweepOrphan`.
    SweepOrphan = 5,
    /// `kSweepSignedOut`.
    SweepSignedOut = 6,
    /// `kSweepEphemeral`.
    SweepEphemeral = 7,
    /// `kSweepEntryMismatch`.
    SweepEntryMismatch = 8,
}

impl ProfileRegistryDeleteReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::SweepEntryMismatch;
}

/// `RecordProfileRegistryServiceCreationResult`.
pub fn record_profile_registry_service_creation_result(
    histograms: &Histograms,
    result: ProfileRegistryServiceCreationResult,
) {
    histograms.record(
        "Browser.Actuator.ProfileRegistry.ServiceCreationResult",
        i64::from(result as i32),
    );
}

/// `RecordProfileRegistryKeychainWriteStatus`.
pub fn record_profile_registry_keychain_write_status(histograms: &Histograms, status: i32) {
    histograms.record(
        "Browser.Actuator.ProfileRegistry.Keychain.WriteStatus",
        i64::from(status),
    );
}

/// `RecordProfileRegistryKeychainDeleteStatus`.
pub fn record_profile_registry_keychain_delete_status(histograms: &Histograms, status: i32) {
    histograms.record(
        "Browser.Actuator.ProfileRegistry.Keychain.DeleteStatus",
        i64::from(status),
    );
}

/// `RecordProfileRegistryKeychainReadAllStatus`.
pub fn record_profile_registry_keychain_read_all_status(histograms: &Histograms, status: i32) {
    histograms.record(
        "Browser.Actuator.ProfileRegistry.Keychain.ReadAllStatus",
        i64::from(status),
    );
}

/// `RecordProfileRegistryDeleteReason`.
pub fn record_profile_registry_delete_reason(
    histograms: &Histograms,
    reason: ProfileRegistryDeleteReason,
) {
    histograms.record(
        "Browser.Actuator.ProfileRegistry.DeleteReason",
        i64::from(reason as i32),
    );
}

/// `RecordProfileRegistrySweepRemovedCount`.
pub fn record_profile_registry_sweep_removed_count(histograms: &Histograms, count: i32) {
    histograms.record(
        "Browser.Actuator.ProfileRegistry.Sweep.RemovedCount",
        i64::from(count),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_creation_result_is_recorded_with_its_value() {
        let histograms = Histograms::default();
        record_profile_registry_service_creation_result(
            &histograms,
            ProfileRegistryServiceCreationResult::MissingKeychainEntitlement,
        );
        assert_eq!(
            histograms.samples("Browser.Actuator.ProfileRegistry.ServiceCreationResult"),
            vec![2]
        );
        assert_eq!(ProfileRegistryServiceCreationResult::MAX_VALUE as i32, 3);
    }

    #[test]
    fn keychain_statuses_are_recorded_under_their_names() {
        let histograms = Histograms::default();
        record_profile_registry_keychain_write_status(&histograms, -25299);
        record_profile_registry_keychain_delete_status(&histograms, 0);
        record_profile_registry_keychain_read_all_status(&histograms, -25300);
        assert_eq!(
            histograms.samples("Browser.Actuator.ProfileRegistry.Keychain.WriteStatus"),
            vec![-25299]
        );
        assert_eq!(
            histograms.samples("Browser.Actuator.ProfileRegistry.Keychain.DeleteStatus"),
            vec![0]
        );
        assert_eq!(
            histograms.samples("Browser.Actuator.ProfileRegistry.Keychain.ReadAllStatus"),
            vec![-25300]
        );
    }

    #[test]
    fn delete_reason_values_skip_the_deprecated_one() {
        let histograms = Histograms::default();
        record_profile_registry_delete_reason(
            &histograms,
            ProfileRegistryDeleteReason::LocalDeviceInfoCleared,
        );
        record_profile_registry_delete_reason(
            &histograms,
            ProfileRegistryDeleteReason::SweepEntryMismatch,
        );
        assert_eq!(
            histograms.samples("Browser.Actuator.ProfileRegistry.DeleteReason"),
            vec![2, 8]
        );
        assert_eq!(ProfileRegistryDeleteReason::SignOut as i32, 0);
        assert_eq!(ProfileRegistryDeleteReason::MAX_VALUE as i32, 8);
    }

    #[test]
    fn sweep_count_is_recorded_as_given() {
        let histograms = Histograms::default();
        record_profile_registry_sweep_removed_count(&histograms, 150);
        assert_eq!(
            histograms.samples("Browser.Actuator.ProfileRegistry.Sweep.RemovedCount"),
            vec![150]
        );
    }
}
