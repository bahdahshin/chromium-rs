// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_store/
//! encrypt_decrypt_interface.h`.
//!
//! C++ overloads the two methods on the plain and the secure text types. Rust
//! names each variant separately.

use components_password_manager_s1::browser::password_string::PasswordString;
use crypto_s1::process_bound_string::SecureU16String;

/// `EncryptionResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncryptionResult {
    /// Success.
    Success,
    /// Failure for a specific item (e.g. the encrypted value was manually moved
    /// from another machine, and can't be decrypted on this machine). This is
    /// presumed to be a permanent failure.
    ItemFailure,
    /// A service-level failure (e.g. on a platform using a keyring, the keyring is
    /// temporarily unavailable). This is presumed to be a temporary failure.
    ServiceFailure,
}

/// `EncryptDecryptInterface`.
pub trait EncryptDecryptInterface {
    /// Encrypts `plain_text`, setting `cipher_text`. On failure `cipher_text` is
    /// left unchanged. This is the UTF-16 variant of `EncryptedString`.
    #[must_use]
    fn encrypted_string(&self, plain_text: &[u16], cipher_text: &mut Vec<u8>) -> EncryptionResult;

    /// Encrypts `plain_text`, setting `cipher_text`. On failure `cipher_text` is
    /// left unchanged. This is the secure-buffer variant of `EncryptedString`.
    #[must_use]
    fn encrypted_secure_string(
        &self,
        plain_text: &SecureU16String,
        cipher_text: &mut Vec<u8>,
    ) -> EncryptionResult;

    /// Decrypts `cipher_text`, setting `plain_text`. On failure `plain_text` is
    /// left unchanged. This is the UTF-16 variant of `DecryptedString`.
    #[must_use]
    fn decrypted_string(&self, cipher_text: &[u8], plain_text: &mut Vec<u16>) -> EncryptionResult;

    /// Decrypts `cipher_text`, setting `plain_text`. On failure `plain_text` is
    /// left unchanged. This is the `PasswordString` variant of `DecryptedString`.
    #[must_use]
    fn decrypted_password_string(
        &self,
        cipher_text: &[u8],
        plain_text: &mut PasswordString,
    ) -> EncryptionResult;
}
