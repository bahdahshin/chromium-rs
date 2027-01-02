// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/nearby_sharing/certificates/constants.h`.

use chromium_base::time::TimeDelta;

/// `kNearbyShareCertificateValidityPeriod`.
pub const CERTIFICATE_VALIDITY_PERIOD: TimeDelta = TimeDelta::from_days(3);
/// `kNearbyShareMaxPrivateCertificateValidityBoundOffset`.
pub const MAX_PRIVATE_CERTIFICATE_VALIDITY_BOUND_OFFSET: TimeDelta = TimeDelta::from_hours(2);
/// `kNearbySharePublicCertificateValidityBoundOffsetTolerance`.
pub const PUBLIC_CERTIFICATE_VALIDITY_BOUND_OFFSET_TOLERANCE: TimeDelta =
    TimeDelta::from_minutes(30);
/// `kNearbyShareNumPrivateCertificates`.
pub const NUM_PRIVATE_CERTIFICATES: usize = 3;
/// `kNearbyShareNumBytesAuthenticationTokenHash`.
pub const NUM_BYTES_AUTHENTICATION_TOKEN_HASH: usize = 6;
/// `kNearbyShareNumBytesAesGcmKey`.
pub const NUM_BYTES_AES_GCM_KEY: usize = 32;
/// `kNearbyShareNumBytesAesGcmIv`.
pub const NUM_BYTES_AES_GCM_IV: usize = 12;
/// `kNearbyShareNumBytesAesCtrIv`.
pub const NUM_BYTES_AES_CTR_IV: usize = 16;
/// `kNearbyShareNumBytesSecretKey`.
pub const NUM_BYTES_SECRET_KEY: usize = 32;
/// `kNearbyShareNumBytesMetadataEncryptionKey`.
pub const NUM_BYTES_METADATA_ENCRYPTION_KEY: usize = 14;
/// `kNearbyShareNumBytesMetadataEncryptionKeySalt`.
pub const NUM_BYTES_METADATA_ENCRYPTION_KEY_SALT: usize = 2;
/// `kNearbyShareNumBytesMetadataEncryptionKeyTag`.
pub const NUM_BYTES_METADATA_ENCRYPTION_KEY_TAG: usize = 32;
/// `kNearbyShareNumBytesCertificateId`.
pub const NUM_BYTES_CERTIFICATE_ID: usize = 32;
/// `kNearbyShareNumBytesRandomSignature`.
pub const NUM_BYTES_RANDOM_SIGNATURE: usize = 72;
/// `kNearbyShareMaxNumMetadataEncryptionKeySalts`.
pub const MAX_NUM_METADATA_ENCRYPTION_KEY_SALTS: usize = 32768;
/// `kNearbyShareMaxNumMetadataEncryptionKeySaltGenerationRetries`.
pub const MAX_NUM_METADATA_ENCRYPTION_KEY_SALT_GENERATION_RETRIES: usize = 128;
/// `kNearbyShareSenderVerificationPrefix`: the byte 0x01.
pub const SENDER_VERIFICATION_PREFIX: u8 = 0x01;
/// `kNearbyShareReceiverVerificationPrefix`: the byte 0x02.
pub const RECEIVER_VERIFICATION_PREFIX: u8 = 0x02;
/// `kNearbyShareCertificateStorageMaxNumInitializeAttempts`.
pub const CERTIFICATE_STORAGE_MAX_NUM_INITIALIZE_ATTEMPTS: usize = 3;
/// `kNearbySharePublicCertificateDownloadPeriod`.
pub const PUBLIC_CERTIFICATE_DOWNLOAD_PERIOD: TimeDelta = TimeDelta::from_hours(12);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_header() {
        assert_eq!(CERTIFICATE_VALIDITY_PERIOD, TimeDelta::from_days(3));
        assert_eq!(
            PUBLIC_CERTIFICATE_DOWNLOAD_PERIOD,
            TimeDelta::from_hours(12)
        );
        assert_eq!(NUM_PRIVATE_CERTIFICATES, 3);
        assert_eq!(NUM_BYTES_RANDOM_SIGNATURE, 72);
        assert_eq!(MAX_NUM_METADATA_ENCRYPTION_KEY_SALTS, 32768);
        assert_eq!(SENDER_VERIFICATION_PREFIX, 1);
        assert_eq!(RECEIVER_VERIFICATION_PREFIX, 2);
    }
}
