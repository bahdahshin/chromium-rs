// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/enterprise/connectors/device_trust/key_management/core/persistence/metrics_utils.{h,cc}`.

use chromium_base::metrics::Histograms;

/// `KeyPersistenceError`. The values match the DTKeyPersistenceError UMA enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyPersistenceError {
    LockPersistenceStorageFailed = 0,
    OpenPersistenceStorageFailed = 1,
    ReadPersistenceStorageFailed = 2,
    WritePersistenceStorageFailed = 3,
    RetrievePersistenceStoragePermissionsFailed = 4,
    InvalidPermissionsForPersistenceStorage = 5,
    JsonFormatSigningKeyPairFailed = 6,
    DeleteKeyPairFailed = 7,
    InvalidTrustLevel = 8,
    InvalidSigningKeyPairFormat = 9,
    KeyPairMissingTrustLevel = 10,
    KeyPairMissingSigningKey = 11,
    InvalidSigningKey = 12,
    FailureDecodingSigningKey = 13,
    CreateSigningKeyFromWrappedFailed = 14,
    GenerateOsSigningKeyFailed = 15,
    GenerateHardwareSigningKeyFailed = 16,
}

impl KeyPersistenceError {
    /// `kMaxValue`: the largest value of the enum.
    pub const MAX_VALUE: Self = Self::GenerateHardwareSigningKeyFailed;
}

/// `KeyPersistenceOperation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyPersistenceOperation {
    CheckPermissions = 0,
    StoreKeyPair = 1,
    LoadKeyPair = 2,
    CreateKeyPair = 3,
}

impl KeyPersistenceOperation {
    /// `kMaxValue`: the largest value of the enum.
    pub const MAX_VALUE: Self = Self::CreateKeyPair;
}

/// `OperationToVariant`: the name of the operation in the histogram name.
fn operation_to_variant(operation: KeyPersistenceOperation) -> &'static str {
    match operation {
        KeyPersistenceOperation::CheckPermissions => "CheckPermissions",
        KeyPersistenceOperation::StoreKeyPair => "StoreKeyPair",
        KeyPersistenceOperation::LoadKeyPair => "LoadKeyPair",
        KeyPersistenceOperation::CreateKeyPair => "CreateKeyPair",
    }
}

/// `RecordError`: records `error` under
/// `Enterprise.DeviceTrust.Persistence.<operation>.Error`.
pub fn record_error(
    histograms: &Histograms,
    operation: KeyPersistenceOperation,
    error: KeyPersistenceError,
) {
    let name = format!(
        "Enterprise.DeviceTrust.Persistence.{}.Error",
        operation_to_variant(operation)
    );
    histograms.record(&name, error as i64);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_under_the_operation_name() {
        let histograms = Histograms::default();
        record_error(
            &histograms,
            KeyPersistenceOperation::LoadKeyPair,
            KeyPersistenceError::InvalidSigningKey,
        );
        record_error(
            &histograms,
            KeyPersistenceOperation::CreateKeyPair,
            KeyPersistenceError::GenerateHardwareSigningKeyFailed,
        );
        assert_eq!(
            histograms.samples("Enterprise.DeviceTrust.Persistence.LoadKeyPair.Error"),
            vec![12]
        );
        assert_eq!(
            histograms.samples("Enterprise.DeviceTrust.Persistence.CreateKeyPair.Error"),
            vec![16]
        );
    }
}
