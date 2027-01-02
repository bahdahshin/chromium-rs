// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/ownership/ownership_histograms.{h,cc}`: the
//! owner key events that ChromeOS records in the
//! `ChromeOS.Ownership.OwnerKeyUmaEvent` histogram.

use chromium_base::metrics::Histograms;

/// `ash::kOwnerKeyHistogramName`.
pub const OWNER_KEY_HISTOGRAM_NAME: &str = "ChromeOS.Ownership.OwnerKeyUmaEvent";

/// `ash::OwnerKeyEvent`: the events of the owner key code. Each one is recorded
/// with a success flag, and turned into an [`OwnerKeyUmaEvent`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnerKeyEvent {
    /// DeviceSettingsService was null, owner key was not loaded.
    DeviceSettingsServiceIsNull,
    /// Managed device finished key loading.
    ManagedDevice,
    /// Consumer device finished key loading.
    OwnerHasKeys,
    /// ChromeOS decided to establish consumer ownership.
    EstablishingConsumerOwnership,
    /// ChromeOS decided to re-generate the lost owner key based on the data
    /// from device policies.
    RegeneratingOwnerKeyBasedOnPolicy,
    /// A user was categorized as not an owner based on the data from device
    /// policies.
    UserNotAnOwnerBasedOnPolicy,
    /// ChromeOS decided to generate a new key or re-generate the lost owner key
    /// based on the data from local state.
    RegeneratingOwnerKeyBasedOnLocalState,
    /// A user was categorized as not an owner based on the data from local
    /// state.
    UserNotAnOwnerBasedOnLocalState,
    /// ChromeOS assumed that a user is not an owner based on the lack of data.
    UnsureUserNotAnOwner,
    /// New owner key was generated.
    OwnerKeyGenerated,
    /// Failed to generate new owner key.
    FailedToGenerateOwnerKey,
    /// Started signing policies.
    StartSigningPolicy,
    /// Finished signing policies.
    SignedPolicy,
    /// Finished storing policies.
    StoredPolicy,
    /// A user was categorized as not an owner based on the user type.
    UserNotAnOwnerBasedOnUserType,
    /// A user was categorized as not an owner because the user name was empty,
    /// this is not expected to happen.
    UserNotAnOwnerBasedOnEmptyUsername,
    /// ChromeOS decided to establish consumer ownership when there was no
    /// indication that it's the first user, but also no public key, no policies
    /// and no local state entry.
    UnsureTakeOwnership,
    /// ChromeOS attempted to generate the owner key in the private slot.
    PrivateSlotKeyGeneration,
    /// ChromeOS attempted to generate the owner key in the public slot.
    PublicSlotKeyGeneration,
    /// ChromeOS started migrating the owner key from the public to the private
    /// slot (the outcome is collected as kOwnerKeyGenerated and other counters).
    MigrationToPrivateSlotStarted,
    /// ChromeOS started migrating the owner key from the private to the public
    /// slot (the outcome is collected as kOwnerKeyGenerated and other counters).
    MigrationToPublicSlotStarted,
    /// session_manager notified Chrome that it finished saving the owner key
    /// (potentially unsuccessfully).
    OwnerKeySet,
    /// ChromeOS started deleting the old owner key.
    OldOwnerKeyCleanUpStarted,
    /// Tracks whether the owner key was found in the public or private slot.
    OwnerKeyInPublicSlot,
}

/// `ash::OwnerKeyUmaEvent`: the values that are recorded in the histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum OwnerKeyUmaEvent {
    /// DeviceSettingsService was null, owner key was not loaded.
    DeviceSettingsServiceIsNull = 0,
    /// Managed device successfully loaded the public owner key.
    ManagedDeviceSuccess = 1,
    /// Managed device failed to load the public owner key.
    ManagedDeviceFail = 2,
    /// Consumer owner user successfully loaded both public and private keys.
    OwnerHasKeysSuccess = 3,
    /// Consumer owner received both public and private keys, but at least one
    /// of them wasn't actually loaded.
    OwnerHasKeysFail = 4,
    /// ChromeOS decided to establish consumer ownership when there was no
    /// existing public key.
    EstablishingConsumerOwnershipSuccess = 5,
    /// ChromeOS decided to establish consumer ownership when there was an
    /// existing public key.
    EstablishingConsumerOwnershipFail = 6,
    /// ChromeOS decided to re-generate the lost owner key based on the data from
    /// device policies after the public key was found (the private part is what
    /// was lost).
    RegeneratingOwnerKeyBasedOnPolicySuccess = 7,
    /// ChromeOS decided to re-generate the lost owner key based on the data from
    /// device policies and the public key was also not found.
    RegeneratingOwnerKeyBasedOnPolicyFail = 8,
    /// A user was categorized as not an owner based on the data from device
    /// policies, the public key was successfully loaded.
    UserNotAnOwnerBasedOnPolicySuccess = 9,
    /// A user was categorized as not an owner based on the data from device
    /// policies, the public key failed to load.
    UserNotAnOwnerBasedOnPolicyFail = 10,
    /// ChromeOS decided to generate a new key or re-generate the lost owner key
    /// based on the data from local state and the public key was not present.
    RegeneratingOwnerKeyBasedOnLocalStateSuccess = 11,
    /// ChromeOS decided to generate a new key or re-generate the lost owner key
    /// based on the data from local state after the public key was found.
    RegeneratingOwnerKeyBasedOnLocalStateFail = 12,
    /// A user was categorized as not an owner based on the data from local
    /// state, the public key was successfully loaded.
    UserNotAnOwnerBasedOnLocalStateSuccess = 13,
    /// A user was categorized as not an owner based on the data from local
    /// state, the public key failed to load.
    UserNotAnOwnerBasedOnLocalStateFail = 14,
    /// ChromeOS assumed that a user is not an owner based on the lack of data,
    /// the public key was successfully loaded.
    UnsureUserNotAnOwnerSuccess = 15,
    /// ChromeOS assumed that a user is not an owner based on the lack of data,
    /// the public key failed to load.
    UnsureUserNotAnOwnerFail = 16,
    /// New owner key was generated on the first attempt.
    OwnerKeyGeneratedSuccess = 17,
    /// New owner key was generated after 1+ failures.
    OwnerKeyGeneratedFail = 18,
    /// Failed to generate new owner key, at least the old public key was
    /// returned.
    FailedToGenerateOwnerKeySuccess = 19,
    /// Failed to generate new owner key, the old public key also failed to load
    /// (or was not present).
    FailedToGenerateOwnerKeyFail = 20,
    /// Successfully started signing policies.
    StartSigningPolicySuccess = 21,
    /// Failed to start signing policies.
    StartSigningPolicyFail = 22,
    /// Successfully signed policies.
    SignedPolicySuccess = 23,
    /// Failed to sign policies.
    SignedPolicyFail = 24,
    /// Successfully stored policies.
    StoredPolicySuccess = 25,
    /// Failed to store policies.
    StoredPolicyFail = 26,
    /// A user was categorized as not an owner based on the user type, the public
    /// key was successfully loaded.
    UserNotAnOwnerBasedOnUserTypeSuccess = 27,
    /// A user was categorized as not an owner based on the user type, the public
    /// key failed to load.
    UserNotAnOwnerBasedOnUserTypeFail = 28,
    /// A user was categorized as not an owner because the user name was empty,
    /// the public key was successfully loaded.
    UserNotAnOwnerBasedOnEmptyUsernameSuccess = 29,
    /// A user was categorized as not an owner because the user name was empty,
    /// the public key failed to load.
    UserNotAnOwnerBasedOnEmptyUsernameFail = 30,
    /// ChromeOS decided to establish consumer ownership when there was no
    /// indication that it's the first user, but also no public key, no policies
    /// and no local state entry.
    UnsureTakeOwnership = 31,
    /// ChromeOS successfully generated the owner key in the private slot.
    PrivateSlotKeyGenerationSuccess = 32,
    /// ChromeOS failed to generate the owner key in the private slot.
    PrivateSlotKeyGenerationFail = 33,
    /// ChromeOS successfully generated the owner key in the public slot.
    PublicSlotKeyGenerationSuccess = 34,
    /// ChromeOS failed to generate the owner key in the public slot.
    PublicSlotKeyGenerationFail = 35,
    /// ChromeOS started migrating the owner key from the public to the private
    /// slot.
    MigrationToPrivateSlotStarted = 36,
    /// ChromeOS started migrating the owner key from the private to the public
    /// slot.
    MigrationToPublicSlotStarted = 37,
    /// session_manager notified Chrome that it finished saving the owner key
    /// successfully.
    OwnerKeySetSuccess = 38,
    /// session_manager notified Chrome that it failed to save the owner key on
    /// disk.
    OwnerKeySetFail = 39,
    /// ChromeOS started deleting the old owner key.
    OldOwnerKeyCleanUpStarted = 40,
    /// The owner key was found in the public slot.
    OwnerKeyInPublicSlotTrue = 41,
    /// The owner key was found in the private slot.
    OwnerKeyInPublicSlotFalse = 42,
}

/// `ash::OwnerKeyUmaEvent::kMaxValue`.
pub const OWNER_KEY_UMA_EVENT_MAX_VALUE: OwnerKeyUmaEvent =
    OwnerKeyUmaEvent::OwnerKeyInPublicSlotFalse;

/// `ash::(anonymous)::ConvertToUmaEvent`.
fn convert_to_uma_event(event: OwnerKeyEvent, success: bool) -> OwnerKeyUmaEvent {
    use OwnerKeyEvent as E;
    use OwnerKeyUmaEvent as U;
    if success {
        match event {
            E::DeviceSettingsServiceIsNull => U::DeviceSettingsServiceIsNull,
            E::ManagedDevice => U::ManagedDeviceSuccess,
            E::OwnerHasKeys => U::OwnerHasKeysSuccess,
            E::EstablishingConsumerOwnership => U::EstablishingConsumerOwnershipSuccess,
            E::RegeneratingOwnerKeyBasedOnPolicy => U::RegeneratingOwnerKeyBasedOnPolicySuccess,
            E::UserNotAnOwnerBasedOnPolicy => U::UserNotAnOwnerBasedOnPolicySuccess,
            E::RegeneratingOwnerKeyBasedOnLocalState => {
                U::RegeneratingOwnerKeyBasedOnLocalStateSuccess
            }
            E::UserNotAnOwnerBasedOnLocalState => U::UserNotAnOwnerBasedOnLocalStateSuccess,
            E::UnsureUserNotAnOwner => U::UnsureUserNotAnOwnerSuccess,
            E::OwnerKeyGenerated => U::OwnerKeyGeneratedSuccess,
            E::FailedToGenerateOwnerKey => U::FailedToGenerateOwnerKeySuccess,
            E::StartSigningPolicy => U::StartSigningPolicySuccess,
            E::SignedPolicy => U::SignedPolicySuccess,
            E::StoredPolicy => U::StoredPolicySuccess,
            E::UserNotAnOwnerBasedOnUserType => U::UserNotAnOwnerBasedOnUserTypeSuccess,
            E::UserNotAnOwnerBasedOnEmptyUsername => U::UserNotAnOwnerBasedOnEmptyUsernameSuccess,
            E::UnsureTakeOwnership => U::UnsureTakeOwnership,
            E::PrivateSlotKeyGeneration => U::PrivateSlotKeyGenerationSuccess,
            E::PublicSlotKeyGeneration => U::PublicSlotKeyGenerationSuccess,
            E::MigrationToPrivateSlotStarted => U::MigrationToPrivateSlotStarted,
            E::MigrationToPublicSlotStarted => U::MigrationToPublicSlotStarted,
            E::OwnerKeySet => U::OwnerKeySetSuccess,
            E::OldOwnerKeyCleanUpStarted => U::OldOwnerKeyCleanUpStarted,
            E::OwnerKeyInPublicSlot => U::OwnerKeyInPublicSlotTrue,
        }
    } else {
        match event {
            E::DeviceSettingsServiceIsNull => U::DeviceSettingsServiceIsNull,
            E::ManagedDevice => U::ManagedDeviceFail,
            E::OwnerHasKeys => U::OwnerHasKeysFail,
            E::EstablishingConsumerOwnership => U::EstablishingConsumerOwnershipFail,
            E::RegeneratingOwnerKeyBasedOnPolicy => U::RegeneratingOwnerKeyBasedOnPolicyFail,
            E::UserNotAnOwnerBasedOnPolicy => U::UserNotAnOwnerBasedOnPolicyFail,
            E::RegeneratingOwnerKeyBasedOnLocalState => {
                U::RegeneratingOwnerKeyBasedOnLocalStateFail
            }
            E::UserNotAnOwnerBasedOnLocalState => U::UserNotAnOwnerBasedOnLocalStateFail,
            E::UnsureUserNotAnOwner => U::UnsureUserNotAnOwnerFail,
            E::OwnerKeyGenerated => U::OwnerKeyGeneratedFail,
            E::FailedToGenerateOwnerKey => U::FailedToGenerateOwnerKeyFail,
            E::StartSigningPolicy => U::StartSigningPolicyFail,
            E::SignedPolicy => U::SignedPolicyFail,
            E::StoredPolicy => U::StoredPolicyFail,
            E::UserNotAnOwnerBasedOnUserType => U::UserNotAnOwnerBasedOnUserTypeFail,
            E::UserNotAnOwnerBasedOnEmptyUsername => U::UserNotAnOwnerBasedOnEmptyUsernameFail,
            E::UnsureTakeOwnership => U::UnsureTakeOwnership,
            E::PrivateSlotKeyGeneration => U::PrivateSlotKeyGenerationFail,
            E::PublicSlotKeyGeneration => U::PublicSlotKeyGenerationFail,
            E::MigrationToPrivateSlotStarted => U::MigrationToPrivateSlotStarted,
            E::MigrationToPublicSlotStarted => U::MigrationToPublicSlotStarted,
            E::OwnerKeySet => U::OwnerKeySetFail,
            E::OldOwnerKeyCleanUpStarted => U::OldOwnerKeyCleanUpStarted,
            E::OwnerKeyInPublicSlot => U::OwnerKeyInPublicSlotFalse,
        }
    }
}

/// `ash::RecordOwnerKeyEvent`: records the event in
/// [`OWNER_KEY_HISTOGRAM_NAME`] as an enumeration value.
pub fn record_owner_key_event(histograms: &Histograms, event: OwnerKeyEvent, success: bool) {
    let value = convert_to_uma_event(event, success) as i32;
    histograms.record(OWNER_KEY_HISTOGRAM_NAME, i64::from(value));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn histogram_name() {
        assert_eq!(
            OWNER_KEY_HISTOGRAM_NAME,
            "ChromeOS.Ownership.OwnerKeyUmaEvent"
        );
    }

    #[test]
    fn max_value() {
        assert_eq!(OWNER_KEY_UMA_EVENT_MAX_VALUE as i32, 42);
    }

    #[test]
    fn success_and_failure_values() {
        assert_eq!(
            convert_to_uma_event(OwnerKeyEvent::ManagedDevice, true),
            OwnerKeyUmaEvent::ManagedDeviceSuccess
        );
        assert_eq!(
            convert_to_uma_event(OwnerKeyEvent::ManagedDevice, false),
            OwnerKeyUmaEvent::ManagedDeviceFail
        );
        assert_eq!(
            convert_to_uma_event(OwnerKeyEvent::OwnerKeyInPublicSlot, true),
            OwnerKeyUmaEvent::OwnerKeyInPublicSlotTrue
        );
        assert_eq!(
            convert_to_uma_event(OwnerKeyEvent::OwnerKeyInPublicSlot, false),
            OwnerKeyUmaEvent::OwnerKeyInPublicSlotFalse
        );
        assert_eq!(
            convert_to_uma_event(OwnerKeyEvent::OwnerKeySet, false),
            OwnerKeyUmaEvent::OwnerKeySetFail
        );
    }

    #[test]
    fn events_without_outcome_ignore_success() {
        for event in [
            OwnerKeyEvent::DeviceSettingsServiceIsNull,
            OwnerKeyEvent::UnsureTakeOwnership,
            OwnerKeyEvent::MigrationToPrivateSlotStarted,
            OwnerKeyEvent::MigrationToPublicSlotStarted,
            OwnerKeyEvent::OldOwnerKeyCleanUpStarted,
        ] {
            assert_eq!(
                convert_to_uma_event(event, true),
                convert_to_uma_event(event, false),
                "{event:?}"
            );
        }
    }

    #[test]
    fn record_writes_the_enum_value() {
        let histograms = Histograms::default();
        record_owner_key_event(&histograms, OwnerKeyEvent::OwnerKeyGenerated, true);
        record_owner_key_event(&histograms, OwnerKeyEvent::OwnerKeyGenerated, false);
        record_owner_key_event(
            &histograms,
            OwnerKeyEvent::DeviceSettingsServiceIsNull,
            true,
        );
        assert_eq!(
            histograms.samples(OWNER_KEY_HISTOGRAM_NAME),
            vec![17, 18, 0]
        );
        assert_eq!(histograms.total(OWNER_KEY_HISTOGRAM_NAME), 3);
    }

    #[test]
    fn every_event_has_a_value_in_range() {
        let events = [
            OwnerKeyEvent::DeviceSettingsServiceIsNull,
            OwnerKeyEvent::ManagedDevice,
            OwnerKeyEvent::OwnerHasKeys,
            OwnerKeyEvent::EstablishingConsumerOwnership,
            OwnerKeyEvent::RegeneratingOwnerKeyBasedOnPolicy,
            OwnerKeyEvent::UserNotAnOwnerBasedOnPolicy,
            OwnerKeyEvent::RegeneratingOwnerKeyBasedOnLocalState,
            OwnerKeyEvent::UserNotAnOwnerBasedOnLocalState,
            OwnerKeyEvent::UnsureUserNotAnOwner,
            OwnerKeyEvent::OwnerKeyGenerated,
            OwnerKeyEvent::FailedToGenerateOwnerKey,
            OwnerKeyEvent::StartSigningPolicy,
            OwnerKeyEvent::SignedPolicy,
            OwnerKeyEvent::StoredPolicy,
            OwnerKeyEvent::UserNotAnOwnerBasedOnUserType,
            OwnerKeyEvent::UserNotAnOwnerBasedOnEmptyUsername,
            OwnerKeyEvent::UnsureTakeOwnership,
            OwnerKeyEvent::PrivateSlotKeyGeneration,
            OwnerKeyEvent::PublicSlotKeyGeneration,
            OwnerKeyEvent::MigrationToPrivateSlotStarted,
            OwnerKeyEvent::MigrationToPublicSlotStarted,
            OwnerKeyEvent::OwnerKeySet,
            OwnerKeyEvent::OldOwnerKeyCleanUpStarted,
            OwnerKeyEvent::OwnerKeyInPublicSlot,
        ];
        for event in events {
            for success in [true, false] {
                let value = convert_to_uma_event(event, success) as i32;
                assert!((0..=42).contains(&value), "{event:?} {success}");
            }
        }
    }
}
