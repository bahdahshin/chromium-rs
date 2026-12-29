// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/nigori/keystore_keys_cryptographer.h` and `.cc`:
//! the Nigori keys that are derived from the keystore keys.
//!
//! The C++ `Nigori` keys are made by `Nigori::CreateByDerivation` and
//! `Nigori::CreateByImport`, whose constructors take a `NigoriPassKey`. This
//! port is generic over the factory that makes the keys, as
//! [`NigoriFactory`] from `components-sync-s4`. The caller supplies the
//! factory, so this crate does not make a `NigoriPassKey` itself. Each
//! method that makes keys takes the factory, and `clone` takes it too, since
//! copying a key bag calls the factory.
//!
//! The keystore keys are raw bytes, as the C++ `std::string` is, so they are
//! `Vec<u8>`.

use chromium_proto::components::sync::protocol::encryption::EncryptedData;
use chromium_proto::components::sync::protocol::nigori_specifics::NigoriKey;
use chromium_proto::wire::Message;
use components_sync_s3::model::crypto::key_derivation_params::KeyDerivationParams;
use components_sync_s4::nigori::nigori_key_bag::{Nigori, NigoriFactory, NigoriKeyBag};

/// `KeystoreKeysCryptographer`: the keys derived from the keystore keys.
pub struct KeystoreKeysCryptographer<N: Nigori> {
    /// `key_bag_`: all keys derived from `keystore_keys_`.
    key_bag: NigoriKeyBag<N>,
    /// `last_keystore_key_name_`: used to encrypt the decryptor token. Empty if
    /// there are no keystore keys.
    last_keystore_key_name: String,
    /// `keystore_keys_`.
    keystore_keys: Vec<Vec<u8>>,
}

impl<N: Nigori> KeystoreKeysCryptographer<N> {
    /// `KeystoreKeysCryptographer::CreateEmpty()`.
    pub fn create_empty() -> Self {
        Self {
            key_bag: NigoriKeyBag::create_empty(),
            last_keystore_key_name: String::new(),
            keystore_keys: Vec::new(),
        }
    }

    /// `KeystoreKeysCryptographer::FromKeystoreKeys(keystore_keys)`. Derives a
    /// key from each keystore key, with PBKDF2, using `factory`.
    ///
    /// # Panics
    ///
    /// Panics if a key cannot be derived, as the C++ `CHECK` does.
    pub fn from_keystore_keys<F: NigoriFactory<Nigori = N>>(
        factory: &F,
        keystore_keys: &[Vec<u8>],
    ) -> Self {
        if keystore_keys.is_empty() {
            return Self::create_empty();
        }
        let mut key_bag = NigoriKeyBag::create_empty();
        let mut last_key_name = String::new();
        for key in keystore_keys {
            last_key_name =
                key_bag.add_key(factory, &KeyDerivationParams::create_for_pbkdf2(), key);
            assert!(
                !last_key_name.is_empty(),
                "a keystore key could not be derived"
            );
        }
        Self {
            key_bag,
            last_keystore_key_name: last_key_name,
            keystore_keys: keystore_keys.to_vec(),
        }
    }

    /// `keystore_keys()`.
    pub fn keystore_keys(&self) -> &[Vec<u8>] {
        &self.keystore_keys
    }

    /// `IsEmpty()`.
    pub fn is_empty(&self) -> bool {
        self.keystore_keys.is_empty()
    }

    /// `Clone()`. Copies the key bag with `factory`, as the C++ copies its keys.
    pub fn clone_with_factory<F: NigoriFactory<Nigori = N>>(&self, factory: &F) -> Self {
        Self {
            key_bag: self.key_bag.clone_bag(factory),
            last_keystore_key_name: self.last_keystore_key_name.clone(),
            keystore_keys: self.keystore_keys.clone(),
        }
    }

    /// `GetLastKeystoreKeyName()`: the name of the last keystore key, or an
    /// empty string if `is_empty()`.
    pub fn last_keystore_key_name(&self) -> &str {
        &self.last_keystore_key_name
    }

    /// `EncryptKeystoreDecryptorToken`: encrypts the serialized
    /// `keystore_decryptor_key` with the last keystore key. Returns `None` if
    /// there are no keystore keys.
    pub fn encrypt_keystore_decryptor_token(
        &self,
        keystore_decryptor_key: &NigoriKey,
    ) -> Option<EncryptedData> {
        if self.is_empty() {
            return None;
        }
        Some(self.key_bag.encrypt_with_key(
            &self.last_keystore_key_name,
            &keystore_decryptor_key.encode(),
        ))
    }

    /// `DecryptKeystoreDecryptorToken`: decrypts the token and parses the key.
    /// Returns `None` if the token cannot be decrypted, or the decrypted bytes
    /// are not a `NigoriKey`.
    pub fn decrypt_keystore_decryptor_token(
        &self,
        keystore_decryptor_token: &EncryptedData,
    ) -> Option<NigoriKey> {
        let mut serialized_keystore_decryptor_key = Vec::new();
        if !self.key_bag.decrypt(
            keystore_decryptor_token,
            &mut serialized_keystore_decryptor_key,
        ) {
            return None;
        }
        NigoriKey::decode(&serialized_keystore_decryptor_key).ok()
    }

    /// `GetKeystoreKeybag()`: the keys derived from all keystore keys.
    pub fn get_keystore_keybag(&self) -> &NigoriKeyBag<N> {
        &self.key_bag
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    //! A factory of the Nigori keys of components-sync-s3, for the tests of
    //! this crate. The reference primitives are the real cryptography. The
    //! random source counts, and the tests check round trips, not the bytes.

    use std::cell::Cell;
    use std::rc::Rc;

    use chromium_base::feature::FeatureList;
    use chromium_base::metrics::Histograms;
    use chromium_base::time::TestClock;
    use components_sync_s3::model::crypto::key_derivation_params::KeyDerivationParams;
    use components_sync_s3::model::crypto::nigori::{Nigori as S3Nigori, NigoriPassKey};
    use components_sync_s4::nigori::nigori_key_bag::{Nigori, NigoriFactory};
    use crypto_s1::reference::ReferencePrimitives;
    use third_party_api::crypto::SecureRandom;

    /// The collaborators of the keys, which the C++ takes from its globals.
    pub(crate) struct Env {
        pub(crate) primitives: ReferencePrimitives,
        pub(crate) rng: CountingRandom,
        pub(crate) clock: TestClock,
        pub(crate) features: FeatureList,
        pub(crate) histograms: Histograms,
    }

    impl Default for Env {
        fn default() -> Self {
            Self {
                primitives: ReferencePrimitives,
                rng: CountingRandom::default(),
                clock: TestClock::default(),
                features: FeatureList::default(),
                histograms: Histograms::default(),
            }
        }
    }

    /// A random source that counts.
    #[derive(Default)]
    pub(crate) struct CountingRandom(Cell<u8>);

    impl SecureRandom for CountingRandom {
        fn fill(&self, out: &mut [u8]) {
            for byte in out {
                let next = self.0.get().wrapping_add(1);
                self.0.set(next);
                *byte = next;
            }
        }
    }

    /// A key of components-sync-s3, with its collaborators.
    pub(crate) struct TestNigori {
        nigori: S3Nigori,
        env: Rc<Env>,
    }

    impl Nigori for TestNigori {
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

    /// Makes [`TestNigori`] keys.
    pub(crate) struct TestFactory {
        pub(crate) env: Rc<Env>,
    }

    impl TestFactory {
        pub(crate) fn new() -> Self {
            Self {
                env: Rc::new(Env::default()),
            }
        }
    }

    impl NigoriFactory for TestFactory {
        type Nigori = TestNigori;

        fn create_by_derivation(
            &self,
            key_derivation_params: &KeyDerivationParams,
            password: &[u8],
        ) -> Option<TestNigori> {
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
                env: self.env.clone(),
            })
        }

        fn create_by_import(&self, encryption_key: &[u8], mac_key: &[u8]) -> Option<TestNigori> {
            S3Nigori::create_by_import(NigoriPassKey::for_testing(), encryption_key, mac_key).map(
                |nigori| TestNigori {
                    nigori,
                    env: self.env.clone(),
                },
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keystore_keys_cryptographer::test_support::{TestFactory, TestNigori};

    /// `ComputeKeystoreKeyName`: the name of the key derived from `keystore_key`.
    fn compute_keystore_key_name(factory: &TestFactory, keystore_key: &[u8]) -> String {
        factory
            .create_by_derivation(&KeyDerivationParams::create_for_pbkdf2(), keystore_key)
            .map(|nigori| nigori.get_key_name())
            .unwrap_or_default()
    }

    #[test]
    fn should_create_empty() {
        let cryptographer = KeystoreKeysCryptographer::<TestNigori>::create_empty();
        assert!(cryptographer.is_empty());
        assert!(cryptographer.keystore_keys().is_empty());
        assert!(cryptographer.last_keystore_key_name().is_empty());
        assert_eq!(cryptographer.get_keystore_keybag().size(), 0);
    }

    #[test]
    fn should_create_empty_from_empty_keystore_keys() {
        let factory = TestFactory::new();
        let cryptographer = KeystoreKeysCryptographer::from_keystore_keys(&factory, &[]);
        assert!(cryptographer.is_empty());
        assert!(cryptographer.keystore_keys().is_empty());
    }

    #[test]
    fn should_create_non_empty() {
        let factory = TestFactory::new();
        let keystore_keys = vec![b"key1".to_vec(), b"key2".to_vec()];
        let keystore_key_name1 = compute_keystore_key_name(&factory, &keystore_keys[0]);
        let keystore_key_name2 = compute_keystore_key_name(&factory, &keystore_keys[1]);

        let cryptographer = KeystoreKeysCryptographer::from_keystore_keys(&factory, &keystore_keys);
        assert!(!cryptographer.is_empty());
        assert_eq!(cryptographer.keystore_keys(), keystore_keys.as_slice());
        assert_eq!(cryptographer.last_keystore_key_name(), keystore_key_name2);
        assert!(cryptographer
            .get_keystore_keybag()
            .has_key(&keystore_key_name1));
        assert!(cryptographer
            .get_keystore_keybag()
            .has_key(&keystore_key_name2));
    }

    #[test]
    fn decryptor_token_round_trip_and_empty_case() {
        let factory = TestFactory::new();
        let empty = KeystoreKeysCryptographer::<TestNigori>::create_empty();
        let key = NigoriKey {
            encryption_key: Some(vec![1; 16]),
            mac_key: Some(vec![2; 32]),
            ..Default::default()
        };
        assert!(empty.encrypt_keystore_decryptor_token(&key).is_none());

        let cryptographer =
            KeystoreKeysCryptographer::from_keystore_keys(&factory, &[b"key1".to_vec()]);
        let token = cryptographer.encrypt_keystore_decryptor_token(&key);
        let decrypted =
            token.and_then(|token| cryptographer.decrypt_keystore_decryptor_token(&token));
        assert_eq!(decrypted, Some(key));
    }
}
