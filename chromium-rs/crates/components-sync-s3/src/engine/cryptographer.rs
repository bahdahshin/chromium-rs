// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/cryptographer.h` and `.cc`.
//!
//! The C++ strings that hold encrypted or decrypted data may contain any
//! bytes, so the port uses byte slices and vectors for them.

use chromium_proto::components::sync::protocol::encryption::EncryptedData;
use chromium_proto::wire::Message;

/// `Cryptographer::CrossUserSharingAuthEncryptedData`: data encrypted and
/// authenticated for cross-user sharing with the sender's key pair at
/// `sender_key_version`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CrossUserSharingAuthEncryptedData {
    pub ciphertext: Vec<u8>,
    pub sender_key_version: u32,
}

impl CrossUserSharingAuthEncryptedData {
    /// The two-argument constructor.
    pub fn new(ciphertext: Vec<u8>, sender_key_version: u32) -> Self {
        Self {
            ciphertext,
            sender_key_version,
        }
    }
}

/// `Cryptographer`: encrypts and decrypts sync data with the keys it holds.
pub trait Cryptographer {
    /// `CanEncrypt`: whether [`Cryptographer::encrypt_string`] can work. This
    /// usually means that a primary encryption key is available and there are
    /// no pending keys.
    fn can_encrypt(&self) -> bool;

    /// `CanDecrypt`: whether the key named in `encrypted` is one of the known
    /// keys. [`Cryptographer::decrypt_to_bytes`] can still fail if the blob is
    /// corrupted.
    fn can_decrypt(&self, encrypted: &EncryptedData) -> bool;

    /// `GetPrimaryEncryptionKeyName`: a name that identifies the key used for
    /// encryption.
    fn get_primary_encryption_key_name(&self) -> String;

    /// `EncryptString`: encrypts `decrypted` into `encrypted`. Returns false on
    /// error, which includes the case where [`Cryptographer::can_encrypt`] is
    /// false.
    fn encrypt_string(&self, decrypted: &[u8], encrypted: &mut EncryptedData) -> bool;

    /// `DecryptToString`: decrypts `encrypted` into `decrypted`. Returns false
    /// on error, which includes the case where [`Cryptographer::can_decrypt`]
    /// would return false.
    fn decrypt_to_bytes(&self, encrypted: &EncryptedData, decrypted: &mut Vec<u8>) -> bool;

    /// `AuthEncryptForCrossUserSharing`: encrypts `plaintext` with Auth HPKE to
    /// `recipient_public_key`, with the current sender's authentication key.
    /// Returns `None` on failure.
    fn auth_encrypt_for_cross_user_sharing(
        &self,
        plaintext: &[u8],
        recipient_public_key: &[u8],
    ) -> Option<CrossUserSharingAuthEncryptedData>;

    /// `AuthDecryptForCrossUserSharing`: decrypts `encrypted_data` with the keys
    /// of `recipient_key_version`, and checks that `sender_public_key` was the
    /// sender's key. Returns `None` on failure.
    fn auth_decrypt_for_cross_user_sharing(
        &self,
        encrypted_data: &[u8],
        sender_public_key: &[u8],
        recipient_key_version: u32,
    ) -> Option<Vec<u8>>;

    /// `Cryptographer::Encrypt` for a protocol message: serializes `message`,
    /// then calls [`Cryptographer::encrypt_string`]. A message with a missing
    /// required field is not serialized, and the result is false.
    fn encrypt<M: Message>(&self, message: &M, encrypted: &mut EncryptedData) -> bool
    where
        Self: Sized,
    {
        if !message.is_initialized() {
            return false;
        }
        self.encrypt_string(&message.encode(), encrypted)
    }

    /// `Cryptographer::Decrypt` for a protocol message: decrypts `encrypted`,
    /// then parses the result into `message`. On success the message is replaced
    /// by the parsed one. On failure the message is left unchanged, whereas the
    /// C++ `ParseFromString` may leave a partly parsed message behind.
    fn decrypt<M: Message>(&self, encrypted: &EncryptedData, message: &mut M) -> bool
    where
        Self: Sized,
    {
        let mut plaintext = Vec::new();
        if !self.decrypt_to_bytes(encrypted, &mut plaintext) {
            return false;
        }
        match M::decode(&plaintext) {
            Ok(parsed) => {
                *message = parsed;
                true
            }
            Err(_) => false,
        }
    }
}
