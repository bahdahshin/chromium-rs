// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/test/fake_cryptographer.h` and `.cc`.
//!
//! The C++ fake stores the raw decrypted bytes in the blob of the encrypted
//! data. The blob of the protocol message is a string here, so the bytes are
//! stored base64-encoded after the `key_name@@` prefix. The prefix check and
//! the corrupted-blob rule are the same as in C++.
//!
//! The cross-user sharing methods join the plaintext with a public key, as the
//! C++ fake does. The fake has no key agreement: its public key is 32 bytes
//! that are unique to each instance, and nothing is encrypted.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};

use chromium_base::strings::{base64_decode, base64_encode};
use chromium_proto::components::sync::protocol::encryption::EncryptedData;
use components_sync_s3::engine::cryptographer::{CrossUserSharingAuthEncryptedData, Cryptographer};

/// `kSeparator`: between the key name and the payload of a blob.
const SEPARATOR: &str = "@@";

/// The length of an X25519 public key, `X25519_PUBLIC_VALUE_LEN`.
const RAW_PUBLIC_KEY_LEN: usize = 32;

/// Gives each fake a different public key. The value is a counter, mixed with
/// the SplitMix64 step, so that keys differ between instances.
static NEXT_PUBLIC_KEY_SEED: AtomicU64 = AtomicU64::new(1);

/// Returns a new 32-byte value for the public key of a fake.
fn new_raw_public_key() -> [u8; RAW_PUBLIC_KEY_LEN] {
    let mut key = [0u8; RAW_PUBLIC_KEY_LEN];
    let seed = NEXT_PUBLIC_KEY_SEED.fetch_add(1, Ordering::Relaxed);
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    for chunk in key.chunks_exact_mut(8) {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        chunk.copy_from_slice(&z.to_le_bytes());
    }
    key
}

#[derive(Debug, Default)]
struct KeyState {
    known_key_names: BTreeSet<String>,
    primary_key_name: String,
}

/// `FakeCryptographer`: a cryptographer whose keys are only names. A key name
/// that is known can decrypt the data that it encrypted.
///
/// The state is in a `RefCell`, so that a test can change the keys while the
/// worker holds the same cryptographer through an `Rc`, as the C++ test changes
/// the cryptographer that the worker points to.
#[derive(Debug)]
pub struct FakeCryptographer {
    keys: RefCell<KeyState>,
    /// `cross_user_sharing_key_pair_`: the raw public key of the fake.
    cross_user_sharing_raw_public_key: [u8; RAW_PUBLIC_KEY_LEN],
    /// `cross_user_sharing_key_version_`.
    cross_user_sharing_key_version: Cell<u32>,
}

impl Default for FakeCryptographer {
    fn default() -> Self {
        Self {
            keys: RefCell::default(),
            cross_user_sharing_raw_public_key: new_raw_public_key(),
            cross_user_sharing_key_version: Cell::new(0),
        }
    }
}

impl FakeCryptographer {
    /// The default constructor: no keys.
    pub fn new() -> Self {
        Self::default()
    }

    /// `GetCrossUserSharingRawPublicKey`.
    pub fn get_cross_user_sharing_raw_public_key(&self) -> [u8; RAW_PUBLIC_KEY_LEN] {
        self.cross_user_sharing_raw_public_key
    }

    /// `SelectPrimaryCrossUserSharingKeyVersion`.
    pub fn select_primary_cross_user_sharing_key_version(&self, version: u32) {
        self.cross_user_sharing_key_version.set(version);
    }

    /// `FromSinglePrimaryKey`: one key, which is also the primary key.
    pub fn from_single_primary_key(key_name: &str) -> Self {
        let cryptographer = Self::new();
        cryptographer.add_encryption_key(key_name);
        cryptographer.select_primary_encryption_key(key_name);
        cryptographer
    }

    /// `AddEncryptionKey`.
    pub fn add_encryption_key(&self, key_name: &str) {
        debug_assert!(!key_name.is_empty());
        self.keys
            .borrow_mut()
            .known_key_names
            .insert(key_name.to_owned());
    }

    /// `SelectPrimaryEncryptionKey`. The key must be known.
    pub fn select_primary_encryption_key(&self, key_name: &str) {
        let mut keys = self.keys.borrow_mut();
        debug_assert!(keys.known_key_names.contains(key_name));
        keys.primary_key_name = key_name.to_owned();
    }

    /// `InvalidatePrimaryEncryptionKey`: no primary key, so nothing can be
    /// encrypted until one is selected again.
    pub fn invalidate_primary_encryption_key(&self) {
        self.keys.borrow_mut().primary_key_name.clear();
    }
}

impl Cryptographer for FakeCryptographer {
    fn can_encrypt(&self) -> bool {
        !self.keys.borrow().primary_key_name.is_empty()
    }

    fn can_decrypt(&self, encrypted: &EncryptedData) -> bool {
        self.keys
            .borrow()
            .known_key_names
            .contains(encrypted.key_name.as_deref().unwrap_or(""))
    }

    fn get_primary_encryption_key_name(&self) -> String {
        self.keys.borrow().primary_key_name.clone()
    }

    fn encrypt_string(&self, decrypted: &[u8], encrypted: &mut EncryptedData) -> bool {
        let keys = self.keys.borrow();
        if keys.primary_key_name.is_empty() {
            return false;
        }
        encrypted.key_name = Some(keys.primary_key_name.clone());
        encrypted.blob = Some(format!(
            "{}{SEPARATOR}{}",
            keys.primary_key_name,
            base64_encode(decrypted)
        ));
        true
    }

    fn decrypt_to_bytes(&self, encrypted: &EncryptedData, decrypted: &mut Vec<u8>) -> bool {
        let key_name = encrypted.key_name.as_deref().unwrap_or("");
        if !self.keys.borrow().known_key_names.contains(key_name) {
            return false;
        }
        let prefix = format!("{key_name}{SEPARATOR}");
        let Some(payload) = encrypted
            .blob
            .as_deref()
            .unwrap_or("")
            .strip_prefix(prefix.as_str())
        else {
            // Corrupted blob.
            return false;
        };
        let Some(bytes) = base64_decode(payload) else {
            // Corrupted payload.
            return false;
        };
        *decrypted = bytes;
        true
    }

    fn auth_encrypt_for_cross_user_sharing(
        &self,
        plaintext: &[u8],
        recipient_public_key: &[u8],
    ) -> Option<CrossUserSharingAuthEncryptedData> {
        // The recipient's public key, then the plaintext. The sender's private
        // key is left out, as in the C++ fake.
        let mut ciphertext = Vec::with_capacity(recipient_public_key.len() + plaintext.len());
        ciphertext.extend_from_slice(recipient_public_key);
        ciphertext.extend_from_slice(plaintext);
        Some(CrossUserSharingAuthEncryptedData::new(
            ciphertext,
            self.cross_user_sharing_key_version.get(),
        ))
    }

    fn auth_decrypt_for_cross_user_sharing(
        &self,
        encrypted_data: &[u8],
        _sender_public_key: &[u8],
        _recipient_key_version: u32,
    ) -> Option<Vec<u8>> {
        // The blob starts with the recipient's public key. The sender's key and
        // the recipient key version are not checked, as in the C++ fake.
        let (prefix, payload) = encrypted_data.split_at_checked(RAW_PUBLIC_KEY_LEN)?;
        if prefix != self.cross_user_sharing_raw_public_key {
            return None;
        }
        Some(payload.to_vec())
    }
}
