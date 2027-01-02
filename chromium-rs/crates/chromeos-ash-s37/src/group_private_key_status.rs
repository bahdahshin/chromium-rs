// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/group_private_key_and_better_together_metadata_status.h`
//! and `.cc`.
//!
//! The two enums are generated from `device_sync.mojom` in `chromium-mojom`,
//! which has the same values as the C++ header. They are re-exported here. The
//! C++ stream operators become functions that return the same text.

pub use chromium_mojom::chromeos::ash::services::device_sync::public::mojom::device_sync::{
    BetterTogetherMetadataStatus, GroupPrivateKeyStatus,
};

const PRIVATE_KEY_STATUS_PREFIX: &str = "[DeviceSyncer group private key status: ";
const BETTER_TOGETHER_METADATA_STATUS_PREFIX: &str =
    "[DeviceSyncer better together metadata status: ";

/// `operator<<(std::ostream&, const GroupPrivateKeyStatus&)`.
pub fn group_private_key_status_to_string(status: GroupPrivateKeyStatus) -> String {
    let text = match status {
        GroupPrivateKeyStatus::kStatusUnavailableBecauseDeviceSyncIsNotInitialized => {
            "Status unavailable because device sync is not initialized]"
        }
        GroupPrivateKeyStatus::kStatusUnavailableBecauseNoDeviceSyncerSet => {
            "Status unavailable because no device syncer is set]"
        }
        GroupPrivateKeyStatus::kWaitingForGroupPrivateKey => {
            "Waiting to receive group private key]"
        }
        GroupPrivateKeyStatus::kNoEncryptedGroupPrivateKeyReceived => {
            "No encrypted group private key received]"
        }
        GroupPrivateKeyStatus::kEncryptedGroupPrivateKeyEmpty => {
            "Encrypted group private key empty]"
        }
        GroupPrivateKeyStatus::kLocalDeviceSyncBetterTogetherKeyMissing => {
            "Local device sync better together key missing]"
        }
        GroupPrivateKeyStatus::kGroupPrivateKeyDecryptionFailed => {
            "Group private key decryption failed]"
        }
        GroupPrivateKeyStatus::kGroupPrivateKeySuccessfullyDecrypted => {
            "Group private key successfully decrypted]"
        }
    };
    format!("{PRIVATE_KEY_STATUS_PREFIX}{text}")
}

/// `operator<<(std::ostream&, const BetterTogetherMetadataStatus&)`.
pub fn better_together_metadata_status_to_string(status: BetterTogetherMetadataStatus) -> String {
    let text = match status {
        BetterTogetherMetadataStatus::kStatusUnavailableBecauseDeviceSyncIsNotInitialized => {
            "Status unavailable because device sync is not initialized]"
        }
        BetterTogetherMetadataStatus::kStatusUnavailableBecauseNoDeviceSyncerSet => {
            "Status unavailable because no device syncer is set]"
        }
        BetterTogetherMetadataStatus::kWaitingToProcessDeviceMetadata => {
            "Waiting to process device metadata]"
        }
        BetterTogetherMetadataStatus::kGroupPrivateKeyMissing => "Group private key is missing]",
        BetterTogetherMetadataStatus::kEncryptedMetadataEmpty => "Encrypted metadata is empty]",
        BetterTogetherMetadataStatus::kMetadataDecrypted => "Metadata decrypted]",
    };
    format!("{BETTER_TOGETHER_METADATA_STATUS_PREFIX}{text}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_private_key_status_text() {
        assert_eq!(
            group_private_key_status_to_string(
                GroupPrivateKeyStatus::kGroupPrivateKeySuccessfullyDecrypted
            ),
            "[DeviceSyncer group private key status: Group private key successfully decrypted]"
        );
        assert_eq!(
            group_private_key_status_to_string(GroupPrivateKeyStatus::kWaitingForGroupPrivateKey),
            "[DeviceSyncer group private key status: Waiting to receive group private key]"
        );
    }

    #[test]
    fn better_together_metadata_status_text() {
        assert_eq!(
            better_together_metadata_status_to_string(
                BetterTogetherMetadataStatus::kMetadataDecrypted
            ),
            "[DeviceSyncer better together metadata status: Metadata decrypted]"
        );
        assert_eq!(
            better_together_metadata_status_to_string(
                BetterTogetherMetadataStatus::kStatusUnavailableBecauseNoDeviceSyncerSet
            ),
            "[DeviceSyncer better together metadata status: Status unavailable because no device syncer is set]"
        );
    }
}
