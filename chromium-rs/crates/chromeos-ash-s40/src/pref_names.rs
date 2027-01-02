// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/pref_names.{h,cc}`. The names are
//! stored in user preferences, so they must not change.

pub const CRYPTAUTH_GCM_REGISTRATION_ID: &str = "cryptauth.gcm_registration_id";
pub const CRYPTAUTH_DEVICE_REGISTRY: &str = "cryptauth.device_registry";
pub const CRYPTAUTH_KEY_REGISTRY: &str = "cryptauth.key_registry";
pub const CRYPTAUTH_LAST_ENROLLED_CLIENT_APP_METADATA_HASH: &str =
    "cryptauth.enrollment.last_enrolled_client_app_metadata_hash";
pub const CRYPTAUTH_LAST_SYNCED_ENCRYPTED_LOCAL_DEVICE_METADATA: &str =
    "cryptauth.device_sync.last_synced_encrypted_local_device_metadata";
pub const CRYPTAUTH_LAST_SYNCED_GROUP_PUBLIC_KEY: &str =
    "cryptauth.device_sync.last_synced_group_public_key";
pub const CRYPTAUTH_LAST_SYNCED_UNENCRYPTED_LOCAL_DEVICE_METADATA: &str =
    "cryptauth.device_sync.last_synced_unencrypted_local_device_metadata";
pub const CRYPTAUTH_BLUETOOTH_ADDRESS_PROVIDED_DURING_LAST_SYNC: &str =
    "cryptauth.device_sync.last_bluetooth_address";
pub const CRYPTAUTH_ATTESTATION_CERTIFICATES_LAST_GENERATED_TIMESTAMP: &str =
    "cryptauth.device_sync.attestation_certificates_last_generated_timestamp";
pub const CRYPTAUTH_SCHEDULER_CLIENT_DIRECTIVE: &str = "cryptauth.scheduler.client_directive";
pub const CRYPTAUTH_SCHEDULER_NEXT_ENROLLMENT_REQUEST_CLIENT_METADATA: &str =
    "cryptauth.scheduler.next_enrollment_request_client_metadata";
pub const CRYPTAUTH_SCHEDULER_NEXT_DEVICE_SYNC_REQUEST_CLIENT_METADATA: &str =
    "cryptauth.scheduler.next_device_sync_request_client_metadata";
pub const CRYPTAUTH_SCHEDULER_LAST_ENROLLMENT_ATTEMPT_TIME: &str =
    "cryptauth.scheduler.last_enrollment_attempt_time";
pub const CRYPTAUTH_SCHEDULER_LAST_DEVICE_SYNC_ATTEMPT_TIME: &str =
    "cryptauth.scheduler.last_device_sync_attempt_time";
pub const CRYPTAUTH_SCHEDULER_LAST_SUCCESSFUL_ENROLLMENT_TIME: &str =
    "cryptauth.scheduler.last_successful_enrollment_time";
pub const CRYPTAUTH_SCHEDULER_LAST_SUCCESSFUL_DEVICE_SYNC_TIME: &str =
    "cryptauth.scheduler.last_device_sync_enrollment_time";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_stable() {
        assert_eq!(
            CRYPTAUTH_GCM_REGISTRATION_ID,
            "cryptauth.gcm_registration_id"
        );
        assert_eq!(
            CRYPTAUTH_SCHEDULER_LAST_SUCCESSFUL_DEVICE_SYNC_TIME,
            "cryptauth.scheduler.last_device_sync_enrollment_time"
        );
    }
}
