// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/nigori/cross_user_sharing_keys.h` and `.cc`.

use std::collections::BTreeMap;

use chromium_proto::components::sync::protocol::nigori_local_data::CrossUserSharingKeys as CrossUserSharingKeysProto;
use chromium_proto::components::sync::protocol::nigori_specifics::CrossUserSharingPrivateKey;
use crypto_s2::keypair::KeyLibrary;

use super::cross_user_sharing_public_private_key_pair::{
    CrossUserSharingPublicPrivateKeyPair, X25519_PRIVATE_KEY_LEN,
};

/// The key pairs of the user, by version. The key library is a parameter of the
/// functions that make or read a key, as the C++ code uses the global BoringSSL.
pub struct CrossUserSharingKeys<K: Clone> {
    key_pairs_map: BTreeMap<u32, CrossUserSharingPublicPrivateKeyPair<K>>,
}

impl<K: Clone> Default for CrossUserSharingKeys<K> {
    fn default() -> Self {
        Self::create_empty()
    }
}

impl<K: Clone> CrossUserSharingKeys<K> {
    pub fn create_empty() -> Self {
        Self {
            key_pairs_map: BTreeMap::new(),
        }
    }

    /// Makes the keys of `proto`. The entries that cannot be added are skipped.
    pub fn create_from_proto<L: KeyLibrary<Key = K>>(
        lib: &L,
        proto: &CrossUserSharingKeysProto,
    ) -> Self {
        let mut output = Self::create_empty();
        for key in &proto.private_key {
            // The C++ logs the entries that cannot be added.
            let _ = output.add_key_pair_from_proto(lib, key);
        }
        output
    }

    pub fn to_proto(&self) -> CrossUserSharingKeysProto {
        let mut output = CrossUserSharingKeysProto::default();
        for (version, key_pair) in &self.key_pairs_map {
            output.private_key.push(CrossUserSharingPrivateKey {
                version: Some(*version as i32),
                x25519_private_key: Some(key_pair.get_raw_private_key().to_vec()),
                ..Default::default()
            });
        }
        output
    }

    /// The copy of the keys. Each pair is made again from its raw private key.
    pub fn clone_keys<L: KeyLibrary<Key = K>>(&self, lib: &L) -> Self {
        let mut copy = Self::create_empty();
        for (version, key_pair) in &self.key_pairs_map {
            copy.set_key_pair(
                CrossUserSharingPublicPrivateKeyPair::from_raw_private_key(
                    lib,
                    &key_pair.get_raw_private_key(),
                ),
                *version,
            );
        }
        copy
    }

    pub fn size(&self) -> usize {
        self.key_pairs_map.len()
    }

    pub fn has_key_pair(&self, key_pair_version: u32) -> bool {
        self.key_pairs_map.contains_key(&key_pair_version)
    }

    pub fn set_key_pair(
        &mut self,
        key_pair: CrossUserSharingPublicPrivateKeyPair<K>,
        version: u32,
    ) {
        self.key_pairs_map.insert(version, key_pair);
    }

    /// Adds the key pair of `key`. `false` if its private key does not have the
    /// length of an X25519 private key.
    pub fn add_key_pair_from_proto<L: KeyLibrary<Key = K>>(
        &mut self,
        lib: &L,
        key: &CrossUserSharingPrivateKey,
    ) -> bool {
        let Some(raw) = key.x25519_private_key.as_deref() else {
            return false;
        };
        let Ok(fixed_key) = <[u8; X25519_PRIVATE_KEY_LEN]>::try_from(raw) else {
            return false;
        };
        let version = key.version() as u32;
        self.set_key_pair(
            CrossUserSharingPublicPrivateKeyPair::from_raw_private_key(lib, &fixed_key),
            version,
        );
        true
    }

    /// The key pair of `version`.
    ///
    /// # Panics
    ///
    /// Panics if there is no key pair of `version`, as the C++ `CHECK` does.
    pub fn get_key_pair(&self, version: u32) -> &CrossUserSharingPublicPrivateKeyPair<K> {
        match self.key_pairs_map.get(&version) {
            Some(key_pair) => key_pair,
            None => panic!("no key pair of version {version}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nigori::test_support::{FakeKey, FakeKeyLibrary};

    fn lib() -> FakeKeyLibrary {
        FakeKeyLibrary
    }

    /// Makes a key set with the key pairs of `versions`.
    fn keys_with_versions(versions: &[u32]) -> CrossUserSharingKeys<FakeKey> {
        let mut keys = CrossUserSharingKeys::create_empty();
        for version in versions {
            keys.set_key_pair(
                CrossUserSharingPublicPrivateKeyPair::generate_new_key_pair(&lib()),
                *version,
            );
        }
        keys
    }

    #[test]
    fn should_create_empty() {
        let keys: CrossUserSharingKeys<FakeKey> = CrossUserSharingKeys::create_empty();
        assert_eq!(0, keys.size());
        assert!(!keys.has_key_pair(0));
    }

    #[test]
    fn should_convert_empty_to_proto() {
        let keys: CrossUserSharingKeys<FakeKey> = CrossUserSharingKeys::create_empty();
        assert_eq!(CrossUserSharingKeysProto::default(), keys.to_proto());
    }

    #[test]
    fn should_create_empty_from_proto() {
        let keys = CrossUserSharingKeys::<FakeKey>::create_from_proto(
            &lib(),
            &CrossUserSharingKeysProto::default(),
        );
        assert_eq!(0, keys.size());
    }

    #[test]
    fn should_create_non_empty_from_proto() {
        let original_keys = keys_with_versions(&[0, 1]);
        assert_eq!(2, original_keys.size());
        let restored_keys =
            CrossUserSharingKeys::create_from_proto(&lib(), &original_keys.to_proto());
        assert_eq!(2, restored_keys.size());
        assert!(restored_keys.has_key_pair(0));
        assert!(restored_keys.has_key_pair(1));
    }

    #[test]
    fn should_create_non_empty_from_partially_invalid_proto() {
        let original_keys = keys_with_versions(&[0, 1]);
        let mut malformed_proto = original_keys.to_proto();
        assert_eq!(2, malformed_proto.private_key.len());
        for private_key in &mut malformed_proto.private_key {
            if private_key.version() == 1 {
                private_key.x25519_private_key = Some(b"malformed-key".to_vec());
                break;
            }
        }
        let restored_keys = CrossUserSharingKeys::create_from_proto(&lib(), &malformed_proto);
        assert_eq!(1, restored_keys.size());
        assert!(restored_keys.has_key_pair(0));
        assert!(!restored_keys.has_key_pair(1));
    }

    #[test]
    fn should_clone_with_key_pairs() {
        let original_keys = keys_with_versions(&[0, 1]);
        let cloned_keys = original_keys.clone_keys(&lib());
        assert!(cloned_keys.has_key_pair(0));
        assert!(cloned_keys.has_key_pair(1));
    }

    #[test]
    fn should_set_key_pair() {
        let keys = keys_with_versions(&[0]);
        assert!(keys.has_key_pair(0));
    }

    #[test]
    fn should_add_multiple_key_pairs() {
        let keys = keys_with_versions(&[0, 1, 3]);
        assert!(keys.has_key_pair(0));
        assert!(keys.has_key_pair(1));
        assert!(keys.has_key_pair(3));
    }

    #[test]
    fn should_create_non_empty_key_pairs_from_proto() {
        let original_keys = keys_with_versions(&[0, 1]);
        let restored_keys =
            CrossUserSharingKeys::create_from_proto(&lib(), &original_keys.to_proto());
        assert!(restored_keys.has_key_pair(0));
        assert!(restored_keys.has_key_pair(1));
    }

    #[test]
    fn should_replace_preexisting_key_pair() {
        let mut keys = keys_with_versions(&[0, 1]);
        let raw_existing_private_key0 = keys.get_key_pair(0).get_raw_private_key();
        let raw_existing_private_key1 = keys.get_key_pair(1).get_raw_private_key();
        // Replaces the existing key pair.
        keys.set_key_pair(
            CrossUserSharingPublicPrivateKeyPair::generate_new_key_pair(&lib()),
            0,
        );
        assert_ne!(
            raw_existing_private_key0,
            keys.get_key_pair(0).get_raw_private_key()
        );
        assert_eq!(
            raw_existing_private_key1,
            keys.get_key_pair(1).get_raw_private_key()
        );
    }
}
