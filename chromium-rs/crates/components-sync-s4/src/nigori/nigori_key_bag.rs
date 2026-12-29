// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/nigori/nigori_key_bag.h` and `.cc`.
//!
//! The C++ `Nigori` class is in `components-sync-s3`, whose constructors take a
//! `NigoriPassKey` that only tests can make. The key bag takes the operations
//! that it needs as the traits [`Nigori`] and [`NigoriFactory`], which the
//! caller supplies.

use std::collections::BTreeMap;

use chromium_proto::components::sync::protocol::encryption::EncryptedData;
use chromium_proto::components::sync::protocol::nigori_local_data::LocalNigoriKeyBag;
use chromium_proto::components::sync::protocol::nigori_specifics::NigoriKey;
use components_sync_s3::model::crypto::key_derivation_params::KeyDerivationParams;

/// A Nigori key: the operations of the C++ `Nigori` class that the key bag uses.
pub trait Nigori {
    /// The name that identifies the keys.
    fn get_key_name(&self) -> String;

    /// The encryption and MAC keys, as they are exported.
    fn export_keys(&self) -> (Vec<u8>, Vec<u8>);

    /// The encryption of `value`, in Base64.
    fn encrypt(&self, value: &[u8]) -> String;

    /// Decrypts the Base64 `encrypted`. On success `decrypted` is set, and on
    /// failure it is left as it was.
    fn decrypt(&self, encrypted: &str, decrypted: &mut Vec<u8>) -> bool;
}

/// Makes Nigori keys: the C++ `Nigori::CreateByDerivation` and
/// `Nigori::CreateByImport`.
pub trait NigoriFactory {
    type Nigori: Nigori;

    /// Derives the keys from `password`. `None` if the derivation fails.
    fn create_by_derivation(
        &self,
        key_derivation_params: &KeyDerivationParams,
        password: &[u8],
    ) -> Option<Self::Nigori>;

    /// Imports the keys as they were exported. `None` if a key has the wrong size.
    fn create_by_import(&self, encryption_key: &[u8], mac_key: &[u8]) -> Option<Self::Nigori>;
}

/// The Nigori keys of the user, by key name.
#[derive(Debug)]
pub struct NigoriKeyBag<N> {
    nigori_map: BTreeMap<String, N>,
}

fn nigori_to_proto<N: Nigori>(nigori: &N) -> NigoriKey {
    let (encryption_key, mac_key) = nigori.export_keys();
    NigoriKey {
        encryption_key: Some(encryption_key),
        mac_key: Some(mac_key),
        ..Default::default()
    }
}

impl<N: Nigori> NigoriKeyBag<N> {
    pub fn create_empty() -> Self {
        Self {
            nigori_map: BTreeMap::new(),
        }
    }

    /// Makes the bag of `proto`. The keys that are invalid are skipped.
    pub fn create_from_proto<F: NigoriFactory<Nigori = N>>(
        factory: &F,
        proto: &LocalNigoriKeyBag,
    ) -> Self {
        let mut output = Self::create_empty();
        for key in &proto.key {
            // The C++ logs the keys that are invalid.
            let _ = output.add_key_from_proto(factory, key);
        }
        output
    }

    pub fn to_proto(&self) -> LocalNigoriKeyBag {
        LocalNigoriKeyBag {
            key: self.nigori_map.values().map(nigori_to_proto).collect(),
            ..Default::default()
        }
    }

    /// The copy of the bag. Each key is imported again from its exported keys.
    pub fn clone_bag<F: NigoriFactory<Nigori = N>>(&self, factory: &F) -> Self {
        let mut copy = Self::create_empty();
        copy.add_all_unknown_keys_from(factory, self);
        copy
    }

    pub fn size(&self) -> usize {
        self.nigori_map.len()
    }

    pub fn has_key(&self, key_name: &str) -> bool {
        self.nigori_map.contains_key(key_name)
    }

    /// The exported key of `key_name`.
    ///
    /// # Panics
    ///
    /// Panics if there is no such key, as the C++ DCHECK does not allow it.
    pub fn export_key(&self, key_name: &str) -> NigoriKey {
        match self.nigori_map.get(key_name) {
            Some(nigori) => nigori_to_proto(nigori),
            None => panic!("no key named {key_name}"),
        }
    }

    /// Derives a key from `password` and adds it. Returns its name, or an empty
    /// string if the key could not be made.
    pub fn add_key<F: NigoriFactory<Nigori = N>>(
        &mut self,
        factory: &F,
        key_derivation_params: &KeyDerivationParams,
        password: &[u8],
    ) -> String {
        let nigori = factory.create_by_derivation(key_derivation_params, password);
        self.add_nigori(nigori)
    }

    /// Imports the key of `key` and adds it. Returns its name, or an empty string
    /// if the key is invalid.
    pub fn add_key_from_proto<F: NigoriFactory<Nigori = N>>(
        &mut self,
        factory: &F,
        key: &NigoriKey,
    ) -> String {
        let nigori = factory.create_by_import(
            key.encryption_key.as_deref().unwrap_or(&[]),
            key.mac_key.as_deref().unwrap_or(&[]),
        );
        self.add_nigori(nigori)
    }

    /// Adds the keys of `other` that this bag does not have.
    pub fn add_all_unknown_keys_from<F: NigoriFactory<Nigori = N>>(
        &mut self,
        factory: &F,
        other: &Self,
    ) {
        for (key_name, nigori) in &other.nigori_map {
            if self.nigori_map.contains_key(key_name) {
                continue;
            }
            if let Some(copy) = clone_nigori(factory, nigori) {
                self.nigori_map.insert(key_name.clone(), copy);
            }
        }
    }

    /// Encrypts `input` with the key `key_name`.
    ///
    /// # Panics
    ///
    /// Panics if there is no such key, as the C++ `CHECK` does.
    pub fn encrypt_with_key(&self, key_name: &str, input: &[u8]) -> EncryptedData {
        let Some(nigori) = self.nigori_map.get(key_name) else {
            panic!("no key named {key_name}");
        };
        EncryptedData {
            blob: Some(nigori.encrypt(input)),
            key_name: Some(key_name.to_owned()),
            ..Default::default()
        }
    }

    /// Whether the key that `encrypted_input` names is in this bag.
    pub fn can_decrypt(&self, encrypted_input: &EncryptedData) -> bool {
        self.has_key(encrypted_input.key_name.as_deref().unwrap_or(""))
    }

    /// Decrypts `encrypted_input`. `decrypted_output` is cleared first, and it
    /// holds the plaintext when `true` is returned.
    pub fn decrypt(&self, encrypted_input: &EncryptedData, decrypted_output: &mut Vec<u8>) -> bool {
        decrypted_output.clear();
        let Some(nigori) = self
            .nigori_map
            .get(encrypted_input.key_name.as_deref().unwrap_or(""))
        else {
            return false;
        };
        nigori.decrypt(
            encrypted_input.blob.as_deref().unwrap_or(""),
            decrypted_output,
        )
    }

    /// Adds `nigori`, which may be absent, under its key name. A key with a name
    /// that the bag already has is not added. Returns the name, or an empty string.
    ///
    /// # Panics
    ///
    /// Panics if the key has an empty name, as the C++ `CHECK` does.
    fn add_nigori(&mut self, nigori: Option<N>) -> String {
        let Some(nigori) = nigori else {
            return String::new();
        };
        let key_name = nigori.get_key_name();
        assert!(!key_name.is_empty(), "a key must have a name");
        self.nigori_map.entry(key_name.clone()).or_insert(nigori);
        key_name
    }
}

/// Copies `nigori` by exporting and importing its keys. `None` if the import fails.
fn clone_nigori<F: NigoriFactory>(factory: &F, nigori: &F::Nigori) -> Option<F::Nigori> {
    let (encryption_key, mac_key) = nigori.export_keys();
    // The C++ DCHECKs that the copy is made.
    factory.create_by_import(&encryption_key, &mac_key)
}

#[cfg(test)]
mod tests {
    use chromium_base::feature::FeatureList;
    use chromium_base::metrics::Histograms;
    use chromium_base::time::TestClock;
    use components_sync_s3::model::crypto::nigori::{Nigori as S3Nigori, NigoriPassKey};
    use crypto_s1::reference::ReferencePrimitives;
    use third_party_api::crypto::SecureRandom;

    use super::*;

    /// The collaborators of the Nigori keys, which the C++ code takes from its
    /// globals. The reference primitives are the real cryptography.
    struct Env {
        primitives: ReferencePrimitives,
        rng: CountingRandom,
        clock: TestClock,
        features: FeatureList,
        histograms: Histograms,
    }

    impl Env {
        fn new() -> Self {
            Self {
                primitives: ReferencePrimitives,
                rng: CountingRandom::default(),
                clock: TestClock::default(),
                features: FeatureList::default(),
                histograms: Histograms::default(),
            }
        }
    }

    /// A random source that counts. The tests check round trips, not the bytes.
    #[derive(Default)]
    struct CountingRandom(std::cell::Cell<u8>);

    impl SecureRandom for CountingRandom {
        fn fill(&self, out: &mut [u8]) {
            for byte in out {
                let next = self.0.get().wrapping_add(1);
                self.0.set(next);
                *byte = next;
            }
        }
    }

    /// A Nigori of components-sync-s3. The key pass is the one that its tests use.
    struct TestNigori<'a> {
        nigori: S3Nigori,
        env: &'a Env,
    }

    impl Nigori for TestNigori<'_> {
        fn get_key_name(&self) -> String {
            self.nigori.get_key_name(&self.env.primitives)
        }

        fn export_keys(&self) -> (Vec<u8>, Vec<u8>) {
            self.nigori.export_keys()
        }

        fn encrypt(&self, value: &[u8]) -> String {
            self.nigori.encrypt(
                &self.env.features,
                &self.env.primitives,
                &self.env.rng,
                value,
            )
        }

        fn decrypt(&self, encrypted: &str, decrypted: &mut Vec<u8>) -> bool {
            self.nigori
                .decrypt(&self.env.primitives, encrypted, decrypted)
        }
    }

    struct TestFactory<'a> {
        env: &'a Env,
    }

    impl<'a> NigoriFactory for TestFactory<'a> {
        type Nigori = TestNigori<'a>;

        fn create_by_derivation(
            &self,
            key_derivation_params: &KeyDerivationParams,
            password: &[u8],
        ) -> Option<TestNigori<'a>> {
            let nigori = S3Nigori::create_by_derivation(
                NigoriPassKey::for_testing(),
                &self.env.primitives,
                &self.env.histograms,
                &self.env.clock,
                key_derivation_params,
                password,
            );
            Some(TestNigori {
                nigori,
                env: self.env,
            })
        }

        fn create_by_import(
            &self,
            encryption_key: &[u8],
            mac_key: &[u8],
        ) -> Option<TestNigori<'a>> {
            S3Nigori::create_by_import(NigoriPassKey::for_testing(), encryption_key, mac_key).map(
                |nigori| TestNigori {
                    nigori,
                    env: self.env,
                },
            )
        }
    }

    type Bag<'a> = NigoriKeyBag<TestNigori<'a>>;

    fn pbkdf2() -> KeyDerivationParams {
        KeyDerivationParams::create_for_pbkdf2()
    }

    #[test]
    fn should_create_empty() {
        let key_bag = Bag::create_empty();
        assert_eq!(0, key_bag.size());
        assert!(!key_bag.has_key("foo"));
    }

    #[test]
    fn should_add_keys() {
        let env = Env::new();
        let factory = TestFactory { env: &env };
        let mut key_bag = Bag::create_empty();
        assert_eq!(0, key_bag.size());
        let key_name1 = key_bag.add_key(&factory, &pbkdf2(), b"password1");
        assert_ne!("", key_name1);
        assert_eq!(1, key_bag.size());
        assert!(key_bag.has_key(&key_name1));
        let key_name2 = key_bag.add_key(&factory, &pbkdf2(), b"password2");
        assert_ne!("", key_name2);
        assert_ne!(key_name1, key_name2);
        assert_eq!(2, key_bag.size());
        assert!(key_bag.has_key(&key_name1));
        assert!(key_bag.has_key(&key_name2));
    }

    #[test]
    fn should_export_key() {
        let env = Env::new();
        let factory = TestFactory { env: &env };
        let mut key_bag = Bag::create_empty();
        let key_name1 = key_bag.add_key(&factory, &pbkdf2(), b"password1");
        assert_eq!(1, key_bag.size());
        assert_ne!("", key_name1);
        assert!(key_bag.has_key(&key_name1));
        let exported_key = key_bag.export_key(&key_name1);
        // The exported key is importable, and its name matches the original.
        assert_eq!(
            key_name1,
            Bag::create_empty().add_key_from_proto(&factory, &exported_key)
        );
    }

    #[test]
    fn should_convert_empty_to_proto() {
        assert_eq!(LocalNigoriKeyBag::default(), Bag::create_empty().to_proto());
    }

    #[test]
    fn should_convert_non_empty_to_proto() {
        let env = Env::new();
        let factory = TestFactory { env: &env };
        let mut key_bag = Bag::create_empty();
        key_bag.add_key(&factory, &pbkdf2(), b"password1");
        let proto = key_bag.to_proto();
        assert_eq!(1, proto.key.len());
        assert!(!proto.key[0].encryption_key().is_empty());
        assert!(!proto.key[0].mac_key().is_empty());
    }

    #[test]
    fn should_create_empty_from_proto() {
        let env = Env::new();
        let factory = TestFactory { env: &env };
        assert_eq!(
            0,
            Bag::create_from_proto(&factory, &LocalNigoriKeyBag::default()).size()
        );
    }

    #[test]
    fn should_create_non_empty_from_proto() {
        let env = Env::new();
        let factory = TestFactory { env: &env };
        let mut original = Bag::create_empty();
        let key_name1 = original.add_key(&factory, &pbkdf2(), b"password1");
        let key_name2 = original.add_key(&factory, &pbkdf2(), b"password2");
        assert_eq!(2, original.size());
        let restored = Bag::create_from_proto(&factory, &original.to_proto());
        assert_eq!(2, restored.size());
        assert!(restored.has_key(&key_name1));
        assert!(restored.has_key(&key_name2));
    }

    #[test]
    fn should_create_non_empty_from_partially_invalid_proto() {
        let env = Env::new();
        let factory = TestFactory { env: &env };
        let mut original = Bag::create_empty();
        let key_name1 = original.add_key(&factory, &pbkdf2(), b"password1");
        let key_name2 = original.add_key(&factory, &pbkdf2(), b"password2");
        let mut malformed_proto = original.to_proto();
        assert_eq!(2, malformed_proto.key.len());
        malformed_proto.key[1].encryption_key = Some(b"malformed-key".to_vec());
        let restored = Bag::create_from_proto(&factory, &malformed_proto);
        assert_eq!(1, restored.size());
        assert!(restored.has_key(&key_name1));
        assert!(!restored.has_key(&key_name2));
    }

    #[test]
    fn should_clone() {
        let env = Env::new();
        let factory = TestFactory { env: &env };
        let mut original = Bag::create_empty();
        let key_name1 = original.add_key(&factory, &pbkdf2(), b"password1");
        let key_name2 = original.add_key(&factory, &pbkdf2(), b"password2");
        assert_eq!(2, original.size());
        let cloned = original.clone_bag(&factory);
        assert_eq!(2, cloned.size());
        assert!(cloned.has_key(&key_name1));
        assert!(cloned.has_key(&key_name2));
    }

    #[test]
    fn should_encrypt_and_decrypt() {
        let env = Env::new();
        let factory = TestFactory { env: &env };
        let mut key_bag = Bag::create_empty();
        let key_name = key_bag.add_key(&factory, &pbkdf2(), b"password1");
        assert!(key_bag.has_key(&key_name));
        let data = b"qwerty";
        let encrypted_data = key_bag.encrypt_with_key(&key_name, data);
        assert_eq!(Some(key_name.as_str()), encrypted_data.key_name.as_deref());
        let mut decrypted_data = Vec::new();
        assert!(key_bag.can_decrypt(&encrypted_data));
        assert!(key_bag.decrypt(&encrypted_data, &mut decrypted_data));
        assert_eq!(&data[..], &decrypted_data[..]);
    }
}
