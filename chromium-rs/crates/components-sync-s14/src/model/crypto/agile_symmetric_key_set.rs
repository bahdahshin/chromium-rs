// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/crypto/agile_symmetric_key_set.h` and `.cc`.

use std::collections::BTreeMap;

use chromium_base::strings::{base64_decode, base64_encode};
use chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKeySet as ProtoKeySet;
use chromium_proto::components::sync::protocol::encryption::EncryptedData;
use crypto_s1::random::rand_bytes;
use crypto_s2::aead::AeadLibrary;

use super::agile_symmetric_key::{AgileCrypto, AgileSymmetricKey};

/// `AgileSymmetricKeySet`: one primary key for encryption, and the other keys
/// for decryption. It is the analogue of Tink's keyset.
#[derive(Debug, Default)]
pub struct AgileSymmetricKeySet {
    /// Key ID zero is invalid. `primary_key_id` is zero only when `keys` is
    /// empty.
    primary_key_id: u32,
    /// The keys by ID. The map is sorted by ID, as the C++ `flat_map` is.
    keys: BTreeMap<u32, AgileSymmetricKey>,
}

impl AgileSymmetricKeySet {
    /// `CreateEmpty`. Encryption and decryption give `None` until a primary key
    /// is generated or selected.
    pub fn create_empty() -> Self {
        Self::default()
    }

    /// `FromProto`. Returns `None` if the proto is determined invalid.
    pub fn from_proto<L: AeadLibrary>(
        crypto: &AgileCrypto<'_, L>,
        proto: &ProtoKeySet,
    ) -> Option<Self> {
        let mut keyset = Self::create_empty();
        if proto.key.is_empty() && proto.primary_key_id.unwrap_or(0) == 0 {
            // Empty keyset.
            return Some(keyset);
        }
        for key_proto in &proto.key {
            let key_data = key_proto.key_data.clone().unwrap_or_default();
            let Some(key) = AgileSymmetricKey::from_proto(crypto, &key_data) else {
                // A key that cannot be read is tolerated, unless it is the primary
                // one (checked below). This guards against ciphers that are not
                // supported any more, or not yet.
                continue;
            };
            // Key ID zero is invalid (malformed data).
            let key_id = key_proto.key_id.unwrap_or(0);
            if key_id == 0 {
                return None;
            }
            // A duplicated key ID is malformed data: recovering a subset would have
            // unpredictable outcomes, so it is a failure.
            if !keyset.add_key(key, key_id) {
                return None;
            }
        }
        // The primary key must exist and be valid.
        let primary_key_id = proto.primary_key_id.unwrap_or(0);
        if !keyset.keys.contains_key(&primary_key_id) {
            return None;
        }
        keyset.primary_key_id = primary_key_id;
        assert_ne!(keyset.primary_key_id, 0, "CHECK_NE(0, primary_key_id)");
        Some(keyset)
    }

    /// `size()`: the number of keys.
    pub fn size(&self) -> usize {
        self.keys.len()
    }

    /// `primary_key_id()`.
    pub fn primary_key_id(&self) -> u32 {
        self.primary_key_id
    }

    /// `ToProto`.
    pub fn to_proto(&self) -> ProtoKeySet {
        let mut proto = ProtoKeySet::default();
        if self.primary_key_id != 0 {
            proto.primary_key_id = Some(self.primary_key_id);
        }
        for (key_id, key) in &self.keys {
            proto
                .key
                .push(chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKeySet_Key {
                    key_id: Some(*key_id),
                    key_data: Some(key.to_proto()),
                    unknown_fields: Vec::new(),
                });
        }
        proto
    }

    /// `RotatePrimaryToNewlyGeneratedRandomKey`: adds a random key with a new
    /// random ID, and makes it the primary key. Returns the ID.
    ///
    /// # Panics
    ///
    /// Panics if the key cannot be generated, which the C++ code CHECKs.
    pub fn rotate_primary_to_newly_generated_random_key<L: AeadLibrary>(
        &mut self,
        crypto: &AgileCrypto<'_, L>,
    ) -> u32 {
        let mut key_id = 0u32;
        while key_id == 0 || self.keys.contains_key(&key_id) {
            let mut bytes = [0u8; 4];
            rand_bytes(crypto.rng, &mut bytes);
            key_id = u32::from_ne_bytes(bytes);
        }
        let new_key = AgileSymmetricKey::create_random(crypto);
        let Some(new_key) = new_key else {
            panic!("CHECK(new_key) failed");
        };
        assert!(self.add_key(new_key, key_id), "CHECK(AddKey) failed");
        self.primary_key_id = key_id;
        key_id
    }

    /// `Encrypt`: encrypts with the primary key. The output is an
    /// `EncryptedData`: the modern fields for an AEAD key, and the legacy fields
    /// for a legacy Nigori key. Returns `None` if the keyset is empty.
    ///
    /// # Panics
    ///
    /// Panics if the keyset has keys but no valid primary key.
    pub fn encrypt<L: AeadLibrary>(
        &self,
        crypto: &AgileCrypto<'_, L>,
        plaintext: &[u8],
    ) -> Option<EncryptedData> {
        if self.keys.is_empty() {
            return None;
        }
        assert_ne!(self.primary_key_id, 0, "CHECK_NE(primary_key_id, 0)");
        let Some(primary_key) = self.keys.get(&self.primary_key_id) else {
            panic!("CHECK(primary_key) failed");
        };
        let raw_ciphertext = primary_key.encrypt(crypto, plaintext);
        let mut proto = EncryptedData::default();
        let legacy_key_name = primary_key.get_legacy_nigori_key_name(crypto.primitives);
        if !legacy_key_name.is_empty() {
            // Legacy key: only the legacy fields are written.
            proto.key_name = Some(legacy_key_name);
            proto.blob = Some(base64_encode(&raw_ciphertext));
        } else {
            // Modern key: only the modern fields are written.
            proto.blob_v2 = Some(raw_ciphertext);
            proto.key_id_v2 = Some(self.primary_key_id);
        }
        Some(proto)
    }

    /// `Decrypt`: decrypts the payload of `encrypted_data`, with the modern or
    /// the legacy fields. Returns `None` on failure.
    pub fn decrypt<L: AeadLibrary>(
        &self,
        crypto: &AgileCrypto<'_, L>,
        encrypted_data: &EncryptedData,
    ) -> Option<Vec<u8>> {
        if let Some(blob_v2) = &encrypted_data.blob_v2 {
            return self.decrypt_v2(crypto, blob_v2, encrypted_data.key_id_v2.unwrap_or(0));
        }
        let key_name = encrypted_data.key_name.as_deref().unwrap_or_default();
        let blob = encrypted_data.blob.as_deref().unwrap_or_default();
        if !key_name.is_empty() && !blob.is_empty() {
            return self.decrypt_legacy(crypto, key_name, blob);
        }
        None
    }

    /// `DecryptV2`: with a key ID, it looks the key up. Without one, it tries
    /// every key.
    fn decrypt_v2<L: AeadLibrary>(
        &self,
        crypto: &AgileCrypto<'_, L>,
        ciphertext: &[u8],
        key_id: u32,
    ) -> Option<Vec<u8>> {
        if key_id != 0 {
            // Fast path: lookup by key ID.
            // The key is not in this set.
            let key = self.keys.get(&key_id)?;
            return key.decrypt(crypto, ciphertext);
        }
        // Fallback path: try all keys, which keeps working if a future blob does
        // not set the key ID.
        self.keys
            .values()
            .find_map(|key| key.decrypt(crypto, ciphertext))
    }

    /// `DecryptLegacy`: finds the key whose legacy name is `key_name`.
    ///
    /// # Panics
    ///
    /// Panics if `key_name` or `base64_ciphertext` is empty, which the C++ code
    /// CHECKs.
    fn decrypt_legacy<L: AeadLibrary>(
        &self,
        crypto: &AgileCrypto<'_, L>,
        key_name: &str,
        base64_ciphertext: &str,
    ) -> Option<Vec<u8>> {
        assert!(!key_name.is_empty(), "CHECK(!key_name.empty())");
        assert!(
            !base64_ciphertext.is_empty(),
            "CHECK(!base64_ciphertext.empty())"
        );
        for key in self.keys.values() {
            if key.get_legacy_nigori_key_name(crypto.primitives) == key_name {
                // Found the matching legacy key.
                let Some(raw_ciphertext) = base64_decode(base64_ciphertext) else {
                    // A corrupted Base64 payload.
                    return None;
                };
                return key.decrypt(crypto, &raw_ciphertext);
            }
        }
        None
    }

    /// `AddKey`: adds `key` under `key_id`. Returns false if the ID is zero or
    /// already in use.
    fn add_key(&mut self, key: AgileSymmetricKey, key_id: u32) -> bool {
        if key_id == 0 {
            // Invalid key ID.
            return false;
        }
        if self.keys.contains_key(&key_id) {
            return false;
        }
        self.keys.insert(key_id, key);
        true
    }
}

#[cfg(test)]
mod tests;
