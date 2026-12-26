// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/crypto/key_derivation_params.h` and `.cc`.

use components_sync_s1::base::passphrase_enums::KeyDerivationMethod;

/// `KeyDerivationParams`: the method that derives the Nigori keys from the
/// passphrase, and for scrypt the salt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyDerivationParams {
    method: KeyDerivationMethod,
    /// Empty unless the method is scrypt. The salt may hold any bytes.
    scrypt_salt: Vec<u8>,
}

impl KeyDerivationParams {
    fn new(method: KeyDerivationMethod, scrypt_salt: &[u8]) -> Self {
        Self {
            method,
            scrypt_salt: scrypt_salt.to_vec(),
        }
    }

    /// `CreateForPbkdf2`.
    pub fn create_for_pbkdf2() -> Self {
        Self::new(KeyDerivationMethod::Pbkdf2HmacSha1_1003, &[])
    }

    /// `CreateForScrypt`.
    pub fn create_for_scrypt(salt: &[u8]) -> Self {
        Self::new(KeyDerivationMethod::Scrypt8192_8_11, salt)
    }

    /// `method`.
    pub fn method(&self) -> KeyDerivationMethod {
        self.method
    }

    /// `scrypt_salt`. The C++ DCHECKs that the method is scrypt; the port
    /// returns the (empty) salt of another method in a build without debug
    /// assertions.
    pub fn scrypt_salt(&self) -> &[u8] {
        debug_assert_eq!(self.method, KeyDerivationMethod::Scrypt8192_8_11);
        &self.scrypt_salt
    }
}
