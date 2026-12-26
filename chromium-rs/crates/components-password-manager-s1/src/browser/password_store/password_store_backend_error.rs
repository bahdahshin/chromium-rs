// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_store/password_store_backend_error.h`
//! and `password_store_backend_error.cc`.
//!
//! The `android_backend_api_error` field is defined only for Android, and is
//! not ported.

/// The type of an error of the password store backend. The values are
/// persisted to logs. Values 5 and 6 were deprecated in C++ and are not
/// defined here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PasswordStoreBackendErrorType {
    Uncategorized = 0,
    /// An authentication error for which the resolution intent has been
    /// received.
    AuthErrorResolvable = 1,
    /// An authentication error for which no resolution intent has been
    /// received.
    AuthErrorUnresolvable = 2,
    /// A Keychain error that prevents the store from decrypting passwords. Used
    /// on Mac.
    KeychainError = 3,
    /// On-device encryption users only: the encryption key is missing.
    KeyRetrievalRequired = 4,
    /// Used on Android.
    EmptySecurityDomain = 7,
    /// Used on Android.
    IrretrievableSecurityDomain = 8,
    /// The passphrase is required to continue with e.g. saving.
    NeedsPassphrase = 9,
    /// The operation was cancelled, for example by a sync state change or
    /// shutdown.
    Cancelled = 10,
}

impl PasswordStoreBackendErrorType {
    pub const MIN_VALUE: Self = Self::Uncategorized;
    pub const MAX_VALUE: Self = Self::Cancelled;
}

/// `PasswordStoreBackendError`: the type of an error, and nothing else on
/// Linux.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PasswordStoreBackendError {
    /// The type of the error.
    pub r#type: PasswordStoreBackendErrorType,
}

impl PasswordStoreBackendError {
    /// `PasswordStoreBackendError(PasswordStoreBackendErrorType error_type)`.
    pub fn new(error_type: PasswordStoreBackendErrorType) -> Self {
        Self { r#type: error_type }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_type_values() {
        assert_eq!(PasswordStoreBackendErrorType::MIN_VALUE as i32, 0);
        assert_eq!(
            PasswordStoreBackendErrorType::KeyRetrievalRequired as i32,
            4
        );
        assert_eq!(PasswordStoreBackendErrorType::MAX_VALUE as i32, 10);
    }

    #[test]
    fn constructor_sets_type() {
        let error = PasswordStoreBackendError::new(PasswordStoreBackendErrorType::Cancelled);
        assert_eq!(error.r#type, PasswordStoreBackendErrorType::Cancelled);
        assert_eq!(error, error.clone());
    }
}
