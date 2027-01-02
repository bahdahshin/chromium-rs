// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/ownership/owner_key_util.{h,cc}`.
//!
//! The NSS objects of the C++ (`PK11SlotInfo`, `SECKEYPrivateKey`) are the
//! associated types [`OwnerKeyUtil::Slot`] and [`OwnerKeyUtil::Key`]. The
//! file system and the slot lookups are the calls of the trait, which the caller
//! supplies.

/// `ownership::PublicKey`: the binary key, and whether it is saved on disk.
#[derive(Debug, PartialEq, Eq)]
pub struct PublicKey {
    is_persisted: bool,
    data: Vec<u8>,
}

impl Clone for PublicKey {
    /// `PublicKey::clone()`: a new key with the same bytes and the same state.
    fn clone(&self) -> Self {
        Self::new(self.is_persisted, self.data.clone())
    }
}

impl PublicKey {
    /// `PublicKey(bool is_persisted, std::vector<uint8_t> data)`. `is_persisted`
    /// is true for keys that were loaded from disk and false for new keys.
    pub fn new(is_persisted: bool, data: Vec<u8>) -> Self {
        Self { is_persisted, data }
    }

    /// `data()`: the binary representation of the key.
    pub fn data(&mut self) -> &mut Vec<u8> {
        &mut self.data
    }

    /// `is_empty()`.
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// `is_persisted()`: true if the key was read from the filesystem or was
    /// already saved on disk. False for recently generated keys that still need
    /// to be sent to session_manager for saving on disk.
    pub fn is_persisted(&self) -> bool {
        self.is_persisted
    }

    /// `mark_persisted()`: the key was saved on disk.
    pub fn mark_persisted(&mut self) {
        self.is_persisted = true;
    }

    /// `as_string()`: the bytes of the key. The C++ copies them into a
    /// `std::string`, which may hold any bytes, so they are returned as bytes.
    pub fn as_string(&self) -> &[u8] {
        &self.data
    }
}

/// `ownership::PrivateKey`: a private key that is taken out once, with
/// [`PrivateKey::extract_key`].
#[derive(Debug)]
pub struct PrivateKey<K> {
    key: Option<K>,
}

impl<K> PrivateKey<K> {
    /// `PrivateKey(crypto::ScopedSECKEYPrivateKey key)`.
    pub fn new(key: K) -> Self {
        Self { key: Some(key) }
    }

    /// `PrivateKey(nullptr)`: a holder without a key.
    pub fn empty() -> Self {
        Self { key: None }
    }

    /// `ExtractKey()`: takes the key out. Later calls, and [`PrivateKey::key`],
    /// see no key.
    pub fn extract_key(&mut self) -> Option<K> {
        self.key.take()
    }

    /// `key()`: the key, or `None` once it was extracted.
    pub fn key(&self) -> Option<&K> {
        self.key.as_ref()
    }
}

/// `ownership::OwnerKeyUtil`: the calls that read and create the owner keys.
pub trait OwnerKeyUtil {
    /// `PK11SlotInfo`.
    type Slot;
    /// `crypto::ScopedSECKEYPrivateKey`. The keys are shared with the task that
    /// signs a policy on a background thread, so they must be `Send` and `Sync`.
    type Key: Send + Sync + 'static;

    /// `ImportPublicKey()`: reads the public key from the file system. `None` on
    /// failure.
    fn import_public_key(&self) -> Option<PublicKey>;

    /// `GenerateKeyPair()`: generates a new key pair in `slot`. `None` on failure.
    fn generate_key_pair(&self, slot: &Self::Slot) -> Option<Self::Key>;

    /// `FindPrivateKeyInSlot()`: looks for the private key that belongs to `key`
    /// in `slot`. `None` if it cannot be found. The caller takes ownership.
    fn find_private_key_in_slot(&self, key: &[u8], slot: &Self::Slot) -> Option<Self::Key>;

    /// `IsPublicKeyPresent()`: whether the public key is present in the file system.
    fn is_public_key_present(&self) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_key_persistence_and_bytes() {
        let mut key = PublicKey::new(false, vec![1, 0, 255]);
        assert!(!key.is_persisted());
        assert!(!key.is_empty());
        assert_eq!(&[1u8, 0, 255][..], key.as_string());
        key.mark_persisted();
        assert!(key.is_persisted());
        key.data().push(7);
        assert_eq!(&[1u8, 0, 255, 7][..], key.as_string());
    }

    #[test]
    fn public_key_clone_keeps_state_and_is_independent() {
        let original = PublicKey::new(true, vec![9]);
        let mut copy = original.clone();
        assert!(copy.is_persisted());
        copy.mark_persisted();
        copy.data().clear();
        assert!(copy.is_empty());
        assert_eq!(&[9u8][..], original.as_string());
    }

    #[test]
    fn empty_public_key_is_empty() {
        let key = PublicKey::new(true, Vec::new());
        assert!(key.is_empty());
        assert!(key.is_persisted());
    }

    #[test]
    fn private_key_is_extracted_once() {
        let mut key = PrivateKey::new("handle");
        assert_eq!(Some(&"handle"), key.key());
        assert_eq!(Some("handle"), key.extract_key());
        assert_eq!(None, key.key());
        assert_eq!(None, key.extract_key());
    }

    struct FakeUtil {
        present: bool,
    }

    impl OwnerKeyUtil for FakeUtil {
        type Slot = u32;
        type Key = String;

        fn import_public_key(&self) -> Option<PublicKey> {
            self.present.then(|| PublicKey::new(true, vec![4, 2]))
        }

        fn generate_key_pair(&self, slot: &u32) -> Option<String> {
            Some(format!("generated in {slot}"))
        }

        fn find_private_key_in_slot(&self, key: &[u8], slot: &u32) -> Option<String> {
            (key == [4, 2] && *slot == 1).then(|| "found".to_owned())
        }

        fn is_public_key_present(&self) -> bool {
            self.present
        }
    }

    #[test]
    fn owner_key_util_calls_the_supplied_implementation() {
        let util = FakeUtil { present: true };
        assert!(util.is_public_key_present());
        assert_eq!(
            Some(PublicKey::new(true, vec![4, 2])),
            util.import_public_key()
        );
        assert_eq!(
            Some("generated in 3".to_owned()),
            util.generate_key_pair(&3)
        );
        assert_eq!(
            Some("found".to_owned()),
            util.find_private_key_in_slot(&[4, 2], &1)
        );
        assert_eq!(None, util.find_private_key_in_slot(&[4, 2], &2));

        let absent = FakeUtil { present: false };
        assert!(!absent.is_public_key_present());
        assert_eq!(None, absent.import_public_key());
    }
}
