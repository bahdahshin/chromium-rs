// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/os_crypt/async/browser/key_provider.h`.

use crate::os_crypt_async::common::encryptor::Key;

/// Why a provider could not give a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyError {
    /// The provider cannot give a key, and the failure is permanent: the system
    /// does not support it, or a permanent failure happened. Callers may then
    /// think data encrypted with a key from this provider is lost. Return
    /// `TemporarilyUnavailable` when there is any doubt.
    PermanentlyUnavailable,
    /// The provider gave a key before, but the key is unavailable now, for example
    /// the keychain is locked, authentication failed, or an integrity check failed.
    TemporarilyUnavailable,
}

/// Receives the tag and the key, or the error. `base::OnceCallback` in C++.
pub type KeyCallback = Box<dyn FnOnce(String, Result<Key, KeyError>)>;

/// Provides the keys that `OSCryptAsync` uses. Keys are for cryptographic
/// operations and their storage only, not for data encryption.
///
/// The methods take `&self`, so a provider that keeps state uses interior
/// mutability.
pub trait KeyProvider {
    /// Gives a non-empty tag and a valid key to `callback`, or an error. The tag
    /// identifies data encrypted with the key, so it is the same for the same
    /// provider. The provider generates the key if it needs to.
    fn get_key(&self, callback: KeyCallback);

    /// Returns true if the key should be used for encrypting new data. The key is
    /// always used for decrypting data that it encrypted before.
    fn use_for_encryption(&self) -> bool;
}
