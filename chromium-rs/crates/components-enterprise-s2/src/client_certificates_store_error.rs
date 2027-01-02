// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/enterprise/client_certificates/core/store_error.{h,cc}`.

/// `client_certificates::StoreError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum StoreError {
    Unknown = 0,
    InvalidIdentityName = 1,
    InvalidDatabaseState = 2,
    GetDatabaseEntryFailed = 3,
    ConflictingIdentity = 4,
    CreateKeyFailed = 5,
    SaveKeyFailed = 6,
    InvalidCertificateInput = 7,
    CertificateCommitFailed = 8,
    LoadKeyFailed = 9,
    InvalidFinalIdentityName = 10,
    IdentityNotFound = 11,
    DeleteIdentityFailed = 12,
}

/// `kMaxValue` of `StoreError`.
pub const STORE_ERROR_MAX_VALUE: StoreError = StoreError::DeleteIdentityFailed;

/// `client_certificates::StoreErrorOr`.
pub type StoreErrorOr<T> = Result<T, StoreError>;

/// `client_certificates::StoreErrorToString`.
pub fn store_error_to_string(error: StoreError) -> &'static str {
    match error {
        StoreError::Unknown => "Unknown",
        StoreError::InvalidIdentityName => "InvalidIdentityName",
        StoreError::InvalidDatabaseState => "InvalidDatabaseState",
        StoreError::GetDatabaseEntryFailed => "GetDatabaseEntryFailed",
        StoreError::ConflictingIdentity => "ConflictingIdentity",
        StoreError::CreateKeyFailed => "CreateKeyFailed",
        StoreError::SaveKeyFailed => "SaveKeyFailed",
        StoreError::InvalidCertificateInput => "InvalidCertificateInput",
        StoreError::CertificateCommitFailed => "CertificateCommitFailed",
        StoreError::LoadKeyFailed => "LoadKeyFailed",
        StoreError::InvalidFinalIdentityName => "InvalidFinalIdentityName",
        StoreError::IdentityNotFound => "IdentityNotFound",
        StoreError::DeleteIdentityFailed => "DeleteIdentityFailed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_string_matches_cpp() {
        assert_eq!("Unknown", store_error_to_string(StoreError::Unknown));
        assert_eq!(
            "InvalidIdentityName",
            store_error_to_string(StoreError::InvalidIdentityName)
        );
        assert_eq!(
            "InvalidDatabaseState",
            store_error_to_string(StoreError::InvalidDatabaseState)
        );
        assert_eq!(
            "GetDatabaseEntryFailed",
            store_error_to_string(StoreError::GetDatabaseEntryFailed)
        );
        assert_eq!(
            "ConflictingIdentity",
            store_error_to_string(StoreError::ConflictingIdentity)
        );
        assert_eq!(
            "CreateKeyFailed",
            store_error_to_string(StoreError::CreateKeyFailed)
        );
        assert_eq!(
            "SaveKeyFailed",
            store_error_to_string(StoreError::SaveKeyFailed)
        );
        assert_eq!(
            "InvalidCertificateInput",
            store_error_to_string(StoreError::InvalidCertificateInput)
        );
        assert_eq!(
            "CertificateCommitFailed",
            store_error_to_string(StoreError::CertificateCommitFailed)
        );
        assert_eq!(
            "LoadKeyFailed",
            store_error_to_string(StoreError::LoadKeyFailed)
        );
        assert_eq!(
            "InvalidFinalIdentityName",
            store_error_to_string(StoreError::InvalidFinalIdentityName)
        );
        assert_eq!(
            "IdentityNotFound",
            store_error_to_string(StoreError::IdentityNotFound)
        );
        assert_eq!(
            "DeleteIdentityFailed",
            store_error_to_string(StoreError::DeleteIdentityFailed)
        );
    }

    #[test]
    fn values_and_max() {
        assert_eq!(0, StoreError::Unknown as i32);
        assert_eq!(12, StoreError::DeleteIdentityFailed as i32);
        assert_eq!(StoreError::DeleteIdentityFailed, STORE_ERROR_MAX_VALUE);
    }
}
