// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/payments/core/secure_payment_confirmation_credential.h`
//! and `.cc`.

/// `SecurePaymentConfirmationCredential`. It is not `Clone`, as the C++ copy
/// constructor is deleted.
#[derive(Debug, Default)]
pub struct SecurePaymentConfirmationCredential {
    pub credential_id: Vec<u8>,
    pub relying_party_id: String,
    pub user_id: Vec<u8>,
}

impl SecurePaymentConfirmationCredential {
    /// `SecurePaymentConfirmationCredential(credential_id, relying_party_id,
    /// user_id)`.
    pub fn new(credential_id: Vec<u8>, relying_party_id: String, user_id: Vec<u8>) -> Self {
        Self {
            credential_id,
            relying_party_id,
            user_id,
        }
    }

    /// `IsValid`: checks the credential of an existing credential, which may not
    /// have a user ID.
    pub fn is_valid(&self) -> bool {
        !self.credential_id.is_empty() && !self.relying_party_id.is_empty()
    }

    /// `IsValidNewCredential`: checks a newly created credential, which needs a
    /// user ID.
    pub fn is_valid_new_credential(&self) -> bool {
        self.is_valid() && !self.user_id.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_credential_is_not_valid() {
        let credential = SecurePaymentConfirmationCredential::default();
        assert!(!credential.is_valid());
        assert!(!credential.is_valid_new_credential());
    }

    #[test]
    fn existing_credential_needs_no_user_id() {
        let credential =
            SecurePaymentConfirmationCredential::new(vec![1], "example.com".to_owned(), Vec::new());
        assert!(credential.is_valid());
        assert!(!credential.is_valid_new_credential());
    }

    #[test]
    fn new_credential_needs_a_user_id() {
        let credential =
            SecurePaymentConfirmationCredential::new(vec![1], "example.com".to_owned(), vec![2]);
        assert!(credential.is_valid_new_credential());
    }

    #[test]
    fn empty_relying_party_is_not_valid() {
        let credential = SecurePaymentConfirmationCredential::new(vec![1], String::new(), vec![2]);
        assert!(!credential.is_valid());
    }
}
