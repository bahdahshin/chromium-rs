// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/nigori/nigori_state_unittest.cc`: the 13 tests.
//!
//! The Nigori keys are the real `components-sync-s3` keys, with the reference
//! primitives of `crypto-s1`. The key pairs and the HPKE operations use
//! [`TestLib`], which is not BoringSSL. Its X25519 keys are not X25519 values,
//! and its HPKE seals the plaintext unchanged, so these tests check what this
//! crate does with the keys and with the HPKE calls, and not the secrecy of the
//! encryption. The library is a copy of the one of `components-sync-s5`, whose
//! test module is private to that crate.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use chromium_proto::components::sync::protocol::nigori_local_data::NigoriModel;
use chromium_proto::components::sync::protocol::nigori_specifics::{
    CrossUserSharingPublicKey as CrossUserSharingPublicKeyProto,
    NigoriSpecifics_KeyDerivationMethod, NigoriSpecifics_PassphraseType,
};
use components_password_manager_s3::keystore_keys_cryptographer::KeystoreKeysCryptographer;
use components_sync_s1::base::time::time_to_proto_time;
use components_sync_s3::engine::cryptographer::Cryptographer;
use components_sync_s3::model::crypto::key_derivation_params::KeyDerivationParams;
use components_sync_s3::model::crypto::nigori::{Nigori as S3Nigori, NigoriPassKey};
use components_sync_s4::nigori::cross_user_sharing_public_key::CrossUserSharingPublicKey;
use components_sync_s4::nigori::cross_user_sharing_public_private_key_pair::CrossUserSharingPublicPrivateKeyPair;
use components_sync_s4::nigori::nigori_key_bag::{Nigori, NigoriFactory};
use components_sync_s5::cryptographer_impl::CryptographerImpl;
use crypto_s1::reference::ReferencePrimitives;
use crypto_s2::hpke::HpkeLibrary;
use crypto_s2::kem::Kem;
use crypto_s2::keypair::{Algorithm, Curve, KeyId, KeyLibrary};
use third_party_api::crypto::SecureRandom;

use super::*;

/// The collaborators of the Nigori keys, which the C++ takes from its globals.
struct Env {
    primitives: ReferencePrimitives,
    rng: CountingRandom,
    clock: TestClock,
    features: FeatureList,
    histograms: Histograms,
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
struct CountingRandom(Cell<u8>);

impl SecureRandom for CountingRandom {
    fn fill(&self, out: &mut [u8]) {
        for byte in out {
            let next = self.0.get().wrapping_add(1);
            self.0.set(next);
            *byte = next;
        }
    }
}

/// A key of `components-sync-s3`, with its collaborators.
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

/// The stand-in X25519 key of [`TestLib`]. Its public part is a fixed transform
/// of the private part, and a key made from a public value has no private part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FakeKey {
    private: [u8; 32],
    public: [u8; 32],
}

/// The counter that makes the private keys of [`TestLib`] differ.
static NEXT_KEY: AtomicU64 = AtomicU64::new(1);

/// The public part of a fake key: the private part with every bit inverted.
fn fake_public(private: &[u8; 32]) -> [u8; 32] {
    let mut public = *private;
    for byte in &mut public {
        *byte ^= 0xFF;
    }
    public
}

/// The HPKE KEM of [`TestLib`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FakeHpkeKem {
    X25519,
    MlKem768,
}

/// The HPKE AEAD of [`TestLib`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FakeHpkeAead {
    ChaCha20Poly1305,
    Aes128Gcm,
    Aes256Gcm,
}

/// The library of the tests: the Nigori factory, the key library and the HPKE
/// library, all of them stand-ins except the Nigori keys.
#[derive(Default)]
pub(crate) struct TestLib {
    env: Rc<Env>,
}

impl NigoriFactory for TestLib {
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

impl KeyLibrary for TestLib {
    type Key = FakeKey;

    fn key_id(&self, _key: &FakeKey) -> KeyId {
        KeyId::X25519
    }

    fn ec_curve(&self, _key: &FakeKey) -> Option<Curve> {
        None
    }

    fn key_bits(&self, _key: &FakeKey) -> usize {
        256
    }

    fn key_size(&self, _key: &FakeKey) -> usize {
        32
    }

    fn ec_order_bits(&self, _curve: Curve) -> usize {
        0
    }

    fn generate_rsa(&self, _bits: usize) -> Option<FakeKey> {
        None
    }

    fn generate(&self, algorithm: Algorithm) -> Option<FakeKey> {
        if !matches!(algorithm, Algorithm::X25519) {
            return None;
        }
        let counter = NEXT_KEY.fetch_add(1, Ordering::Relaxed);
        let mut private = [0u8; 32];
        private[..8].copy_from_slice(&counter.to_le_bytes());
        Some(FakeKey {
            private,
            public: fake_public(&private),
        })
    }

    fn private_key_info_from_bytes(
        &self,
        _input: &[u8],
        _algorithms: &[Algorithm],
    ) -> Option<FakeKey> {
        None
    }

    fn subject_public_key_info_from_bytes(
        &self,
        _input: &[u8],
        _algorithms: &[Algorithm],
    ) -> Option<FakeKey> {
        None
    }

    fn rsa_private_key_from_bytes(&self, _input: &[u8]) -> Option<FakeKey> {
        None
    }

    fn parse_ec_p256_private_key(&self, _input: &mut &[u8]) -> Option<FakeKey> {
        None
    }

    fn ec_private_scalar_from_bytes(&self, _curve: Curve, _scalar: &[u8]) -> Option<FakeKey> {
        None
    }

    fn raw_private_key_from_bytes(&self, algorithm: Algorithm, raw: &[u8]) -> Option<FakeKey> {
        if !matches!(algorithm, Algorithm::X25519) {
            return None;
        }
        let private = <[u8; 32]>::try_from(raw).ok()?;
        Some(FakeKey {
            private,
            public: fake_public(&private),
        })
    }

    fn private_seed_from_bytes(&self, _algorithm: Algorithm, _seed: &[u8]) -> Option<FakeKey> {
        None
    }

    /// A public key has no private part here, so the private part is zero.
    fn raw_public_key_from_bytes(&self, algorithm: Algorithm, raw: &[u8]) -> Option<FakeKey> {
        if !matches!(algorithm, Algorithm::X25519) {
            return None;
        }
        let public = <[u8; 32]>::try_from(raw).ok()?;
        Some(FakeKey {
            private: [0u8; 32],
            public,
        })
    }

    fn ec_uncompressed_point_from_bytes(&self, _curve: Curve, _point: &[u8]) -> Option<FakeKey> {
        None
    }

    fn ec_compressed_point_from_bytes(&self, _curve: Curve, _point: &[u8]) -> Option<FakeKey> {
        None
    }

    fn rsa_public_key_from_components(&self, _n: &[u8], _e: &[u8]) -> Option<FakeKey> {
        None
    }

    fn copy_public_key(&self, _key: &FakeKey) -> Option<FakeKey> {
        None
    }

    fn marshal_private_key(&self, _key: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_public_key(&self, _key: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_rsa_private_key(&self, _key: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_ec_p256_private_key(&self, _key: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_ec_private_scalar(&self, _key: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_ec_uncompressed_point(&self, _key: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn raw_private_key(&self, key: &FakeKey) -> Option<Vec<u8>> {
        Some(key.private.to_vec())
    }

    fn raw_public_key(&self, key: &FakeKey) -> Option<Vec<u8>> {
        Some(key.public.to_vec())
    }

    fn private_seed(&self, _key: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn rsa_exponent(&self, _key: &FakeKey) -> Vec<u8> {
        Vec::new()
    }

    fn rsa_modulus(&self, _key: &FakeKey) -> Vec<u8> {
        Vec::new()
    }

    fn ecdh(&self, _ours: &FakeKey, _theirs: &FakeKey, _out: &mut [u8]) -> bool {
        false
    }

    fn x25519(&self, _out: &mut [u8; 32], _private_key: &[u8; 32], _peer: &[u8; 32]) -> bool {
        false
    }

    fn rsa_oaep_sha1_encrypt(&self, _key: &FakeKey, _plaintext: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn rsa_oaep_sha1_decrypt(&self, _key: &FakeKey, _ciphertext: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn kem_secret_len(&self, _kem: Kem) -> usize {
        0
    }

    fn kem_ciphertext_len(&self, _kem: Kem) -> usize {
        0
    }

    fn kem_decapsulate(
        &self,
        _kem: Kem,
        _key: &FakeKey,
        _ciphertext: &[u8],
        _secret: &mut [u8],
    ) -> bool {
        false
    }

    fn kem_encapsulate(
        &self,
        _kem: Kem,
        _key: &FakeKey,
        _ciphertext: &mut [u8],
        _secret: &mut [u8],
    ) -> bool {
        false
    }

    fn ecdsa_sig_from_der(&self, _der: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        None
    }

    fn ecdsa_sig_to_der(&self, _r: &[u8], _s: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

impl HpkeLibrary for TestLib {
    type Kem = FakeHpkeKem;
    type Aead = FakeHpkeAead;
    /// The raw private key, which is checked for size.
    type HpkeKey = usize;
    /// The HPKE context has no state here.
    type Context = ();

    fn kem_x25519_hkdf_sha256(&self) -> FakeHpkeKem {
        FakeHpkeKem::X25519
    }

    fn kem_mlkem768(&self) -> FakeHpkeKem {
        FakeHpkeKem::MlKem768
    }

    fn aead_chacha20_poly1305(&self) -> FakeHpkeAead {
        FakeHpkeAead::ChaCha20Poly1305
    }

    fn aead_aes_128_gcm(&self) -> FakeHpkeAead {
        FakeHpkeAead::Aes128Gcm
    }

    fn aead_aes_256_gcm(&self) -> FakeHpkeAead {
        FakeHpkeAead::Aes256Gcm
    }

    fn kem_enc_len(&self, kem: FakeHpkeKem) -> usize {
        match kem {
            FakeHpkeKem::X25519 => 32,
            FakeHpkeKem::MlKem768 => 1088,
        }
    }

    fn key_init(&self, kem: FakeHpkeKem, raw_private_key: &[u8]) -> Option<usize> {
        let size = match kem {
            FakeHpkeKem::X25519 => 32,
            FakeHpkeKem::MlKem768 => 64,
        };
        (raw_private_key.len() == size).then_some(size)
    }

    /// The encapsulated secret is a constant of the real size.
    fn setup_sender(
        &self,
        kem: FakeHpkeKem,
        _aead: FakeHpkeAead,
        _peer_public_key: &[u8],
        _info: &[u8],
    ) -> Option<(Vec<u8>, ())> {
        Some((vec![0xee; self.kem_enc_len(kem)], ()))
    }

    fn setup_auth_sender(
        &self,
        _sender_key: &usize,
        _aead: FakeHpkeAead,
        _peer_public_key: &[u8],
        _info: &[u8],
    ) -> Option<(Vec<u8>, ())> {
        Some((vec![0xee; 32], ()))
    }

    fn setup_recipient(
        &self,
        _key: &usize,
        _aead: FakeHpkeAead,
        _enc: &[u8],
        _info: &[u8],
    ) -> Option<()> {
        Some(())
    }

    fn setup_auth_recipient(
        &self,
        _key: &usize,
        _aead: FakeHpkeAead,
        _enc: &[u8],
        _info: &[u8],
        _peer_public_key: &[u8],
    ) -> Option<()> {
        Some(())
    }

    /// The plaintext is not sealed: see the module documentation.
    fn ctx_seal(&self, _ctx: &mut (), plaintext: &[u8], _ad: &[u8]) -> Option<Vec<u8>> {
        Some(plaintext.to_vec())
    }

    /// The ciphertext is not opened: see the module documentation.
    fn ctx_open(&self, _ctx: &mut (), ciphertext: &[u8], _ad: &[u8]) -> Option<Vec<u8>> {
        Some(ciphertext.to_vec())
    }
}

pub(crate) fn new_lib() -> Rc<TestLib> {
    Rc::new(TestLib::default())
}

fn pbkdf2() -> KeyDerivationParams {
    KeyDerivationParams::create_for_pbkdf2()
}

type Pair = CrossUserSharingPublicPrivateKeyPair<FakeKey>;

/// The model of the C++ test that makes a cryptographer with two cross user
/// sharing key pairs, versions 5 and 6, and stores it in a local proto.
fn model_with_two_key_pairs(lib: &Rc<TestLib>) -> (NigoriModel, [u8; 32]) {
    let mut cryptographer = CryptographerImpl::create_empty(lib.clone());
    cryptographer.set_cross_user_sharing_key_pair(Pair::generate_new_key_pair(&**lib), 5);
    cryptographer.set_cross_user_sharing_key_pair(Pair::generate_new_key_pair(&**lib), 6);
    assert!(cryptographer.has_cross_user_sharing_key_pair(5));
    assert!(cryptographer.has_cross_user_sharing_key_pair(6));
    let model = NigoriModel {
        cryptographer_data: Some(cryptographer.to_local_proto()),
        ..Default::default()
    };
    let raw_public_key = cryptographer
        .get_cross_user_sharing_key_pair(5)
        .get_raw_public_key(&**lib);
    (model, raw_public_key)
}

#[test]
fn should_convert_custom_passphrase_state_to_specifics() {
    let lib = new_lib();
    let now = TestClock::default().now();
    let mut state = NigoriState::new(lib.clone());
    state.passphrase_type = NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE;
    state.encrypt_everything = true;
    state.custom_passphrase_time = now;
    state.custom_passphrase_key_derivation_params = Some(KeyDerivationParams::create_for_pbkdf2());

    let key_name = state
        .cryptographer
        .rotate_primary_key_by_derivation(b"key1", &KeyDerivationParams::create_for_pbkdf2());
    assert!(!key_name.is_empty());

    let specifics = state.to_specifics_proto();
    assert_eq!(
        specifics.passphrase_type(),
        NigoriSpecifics_PassphraseType::CUSTOM_PASSPHRASE.0
    );
    assert!(specifics.keybag_is_frozen());
    assert_eq!(specifics.encryption_keybag().key_name(), key_name.as_str());
    assert_eq!(
        specifics.custom_passphrase_key_derivation_method(),
        NigoriSpecifics_KeyDerivationMethod::PBKDF2_HMAC_SHA1_1003.0
    );
    assert!(specifics.keystore_decryptor_token.is_none());
    assert!(specifics.keystore_migration_time.is_none());
    assert_eq!(specifics.custom_passphrase_time(), time_to_proto_time(now));
}

#[test]
fn should_convert_keystore_state_to_specifics() {
    // Note that in practice having a NigoriState with two keystore keys and yet
    // a primary encryption key that is neither of them is not realistic. However,
    // it serves this test well to verify that a) which key is used to encrypt the
    // keybag and b) which key is used to encrypt the keystore decryptor token.
    let lib = new_lib();
    let now = TestClock::default().now();
    let keystore_key1 = b"keystorekey1".to_vec();
    let keystore_key2 = b"keystorekey2".to_vec();
    let primary_key = b"primarykey";

    let mut state = NigoriState::new(lib.clone());
    state.keystore_keys_cryptographer = KeystoreKeysCryptographer::from_keystore_keys(
        &*lib,
        &[keystore_key1.clone(), keystore_key2.clone()],
    );
    state.passphrase_type = NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE;
    state.keystore_migration_time = now;
    state.cryptographer = CryptographerImpl::create_empty(lib.clone());
    state
        .cryptographer
        .rotate_primary_key_by_derivation(&keystore_key1, &pbkdf2());
    let last_keystore_key_name = state
        .cryptographer
        .rotate_primary_key_by_derivation(&keystore_key2, &pbkdf2());
    let primary_encryption_key_name = state
        .cryptographer
        .rotate_primary_key_by_derivation(primary_key, &pbkdf2());

    assert!(!last_keystore_key_name.is_empty());
    assert!(!primary_encryption_key_name.is_empty());
    assert_ne!(primary_encryption_key_name, last_keystore_key_name);

    let specifics = state.to_specifics_proto();
    assert_eq!(
        specifics.passphrase_type(),
        NigoriSpecifics_PassphraseType::KEYSTORE_PASSPHRASE.0
    );
    assert!(specifics.keybag_is_frozen());
    assert_eq!(
        specifics.encryption_keybag().key_name(),
        primary_encryption_key_name.as_str()
    );
    assert!(specifics.keystore_decryptor_token.is_some());
    assert_eq!(
        specifics.keystore_decryptor_token().key_name(),
        last_keystore_key_name.as_str()
    );
    assert!(specifics.custom_passphrase_time.is_none());
    assert!(specifics.custom_passphrase_key_derivation_method.is_none());
    assert_eq!(specifics.keystore_migration_time(), time_to_proto_time(now));
}

#[test]
fn should_convert_public_key_state_to_specifics() {
    let lib = new_lib();
    let mut state = NigoriState::new(lib.clone());
    let primary_encryption_key_name = state
        .cryptographer
        .rotate_primary_key_by_derivation(b"primarykey", &pbkdf2());
    assert!(!primary_encryption_key_name.is_empty());
    let key = [0xDEu8; 32];
    state.cross_user_sharing_public_key = CrossUserSharingPublicKey::create_by_import(&key);
    state.cross_user_sharing_key_pair_version = Some(1);

    let specifics = state.to_specifics_proto();

    assert_eq!(
        specifics
            .cross_user_sharing_public_key()
            .x25519_public_key(),
        key.as_slice()
    );
    assert_eq!(specifics.cross_user_sharing_public_key().version(), 1);
}

#[test]
fn should_contain_public_key_in_local_proto() {
    let lib = new_lib();
    let key_pair_version = 1;
    let mut state = NigoriState::new(lib.clone());
    let primary_encryption_key_name = state
        .cryptographer
        .rotate_primary_key_by_derivation(b"primarykey", &pbkdf2());
    assert!(!primary_encryption_key_name.is_empty());
    state
        .cryptographer
        .set_cross_user_sharing_key_pair(Pair::generate_new_key_pair(&*lib), key_pair_version);
    let key = [0xDEu8; 32];
    state.cross_user_sharing_public_key = CrossUserSharingPublicKey::create_by_import(&key);
    state.cross_user_sharing_key_pair_version = Some(key_pair_version);

    let nigori_model = state.to_local_proto().expect("no binary keystore keys");

    assert_eq!(
        nigori_model
            .cross_user_sharing_public_key()
            .x25519_public_key(),
        key.as_slice()
    );
    assert_eq!(nigori_model.cross_user_sharing_public_key().version(), 1);
}

#[test]
fn should_clone_public_key() {
    let lib = new_lib();
    let mut state = NigoriState::new(lib.clone());
    let key = [0xDEu8; 32];
    state.cross_user_sharing_public_key = CrossUserSharingPublicKey::create_by_import(&key);
    state.cross_user_sharing_key_pair_version = Some(1);

    let cloned_state = state.clone_state();

    assert_eq!(
        cloned_state
            .cross_user_sharing_public_key
            .as_ref()
            .map(CrossUserSharingPublicKey::get_raw_public_key),
        state
            .cross_user_sharing_public_key
            .as_ref()
            .map(CrossUserSharingPublicKey::get_raw_public_key)
    );
    assert_eq!(
        cloned_state.cross_user_sharing_key_pair_version,
        state.cross_user_sharing_key_pair_version
    );
}

#[test]
fn should_set_cross_user_public_key_version_in_create_from_local_proto_and_be_able_to_encrypt() {
    let lib = new_lib();
    let (mut nigori_model, raw_public_key) = model_with_two_key_pairs(&lib);
    let public_key = CrossUserSharingPublicKeyProto {
        x25519_public_key: Some(raw_public_key.to_vec()),
        version: Some(5),
        ..Default::default()
    };
    nigori_model.cross_user_sharing_public_key = Some(public_key);

    let state = NigoriState::create_from_local_proto(lib.clone(), &nigori_model);

    let encrypted_message = state.cryptographer.auth_encrypt_for_cross_user_sharing(
        b"should encrypt this message",
        &Pair::generate_new_key_pair(&*lib).get_raw_public_key(&*lib),
    );

    let encrypted_message = encrypted_message.expect("encryption with key version 5");
    assert_eq!(encrypted_message.sender_key_version, 5);
}

#[test]
fn should_return_empty_on_encrypt_if_cross_user_public_key_version_is_not_set() {
    let lib = new_lib();
    let (nigori_model, _) = model_with_two_key_pairs(&lib);

    let state = NigoriState::create_from_local_proto(lib.clone(), &nigori_model);

    let encrypted_message = state.cryptographer.auth_encrypt_for_cross_user_sharing(
        b"should encrypt this message",
        &Pair::generate_new_key_pair(&*lib).get_raw_public_key(&*lib),
    );

    assert!(encrypted_message.is_none());
}

#[test]
fn should_return_needs_generate_cross_user_sharing_key_pair() {
    let lib = new_lib();
    let mut state = NigoriState::new(lib.clone());
    let key_name = state
        .cryptographer
        .rotate_primary_key_by_derivation(b"key1", &pbkdf2());
    assert!(!key_name.is_empty());

    // There is no public key, so the key pair needs to be generated.
    assert!(state.needs_generate_cross_user_sharing_key_pair());

    // Initialize the correct key pair.
    let key_pair = Pair::generate_new_key_pair(&*lib);
    state.cross_user_sharing_public_key =
        CrossUserSharingPublicKey::create_by_import(&key_pair.get_raw_public_key(&*lib));
    state.cross_user_sharing_key_pair_version = Some(0);
    state
        .cryptographer
        .set_cross_user_sharing_key_pair(key_pair, 0);
    assert!(!state.needs_generate_cross_user_sharing_key_pair());

    // Corrupt the key pair.
    state.cross_user_sharing_public_key = CrossUserSharingPublicKey::create_by_import(
        &Pair::generate_new_key_pair(&*lib).get_raw_public_key(&*lib),
    );
    assert!(state.needs_generate_cross_user_sharing_key_pair());

    // Set pending keys which should prevent generating key pair.
    state.pending_keys = Some(Default::default());
    assert!(!state.needs_generate_cross_user_sharing_key_pair());
}

#[test]
fn should_return_needs_generate_cross_user_sharing_key_pair_when_invalid() {
    let lib = new_lib();
    let mut state = NigoriState::new(lib.clone());
    let key_name = state
        .cryptographer
        .rotate_primary_key_by_derivation(b"key1", &pbkdf2());
    assert!(!key_name.is_empty());

    // There is no public key, so the key pair needs to be generated.
    assert!(state.needs_generate_cross_user_sharing_key_pair());

    // Initialize only public key and keep the private key missing.
    let key_pair = Pair::generate_new_key_pair(&*lib);
    state.cross_user_sharing_public_key =
        CrossUserSharingPublicKey::create_by_import(&key_pair.get_raw_public_key(&*lib));
    state.cross_user_sharing_key_pair_version = Some(0);
    assert!(state.needs_generate_cross_user_sharing_key_pair());
}

#[test]
fn should_keep_unset_timestamps_null_in_create_from_local_proto() {
    let lib = new_lib();
    let nigori_model = NigoriModel::default();
    assert!(nigori_model.keystore_migration_time.is_none());
    assert!(nigori_model.custom_passphrase_time.is_none());

    let state = NigoriState::create_from_local_proto(lib.clone(), &nigori_model);
    assert!(state.keystore_migration_time.is_null());
    assert!(state.custom_passphrase_time.is_null());

    let round_tripped = state.to_local_proto().expect("no binary keystore keys");
    assert!(round_tripped.keystore_migration_time.is_none());
    assert!(round_tripped.custom_passphrase_time.is_none());
}

#[test]
fn should_treat_zero_timestamps_as_null_in_create_from_local_proto() {
    let lib = new_lib();
    let nigori_model = NigoriModel {
        keystore_migration_time: Some(0),
        custom_passphrase_time: Some(0),
        ..Default::default()
    };

    let state = NigoriState::create_from_local_proto(lib.clone(), &nigori_model);
    assert!(state.keystore_migration_time.is_null());
    assert!(state.custom_passphrase_time.is_null());

    let round_tripped = state.to_local_proto().expect("no binary keystore keys");
    assert!(round_tripped.keystore_migration_time.is_none());
    assert!(round_tripped.custom_passphrase_time.is_none());
}

#[test]
fn should_preserve_non_zero_timestamps_in_create_from_local_proto() {
    let lib = new_lib();
    let keystore_migration_time = Time::UNIX_EPOCH + TimeDelta::from_millis(123456);
    let custom_passphrase_time = Time::UNIX_EPOCH + TimeDelta::from_millis(789012);

    let mut original_state = NigoriState::new(lib.clone());
    original_state.keystore_migration_time = keystore_migration_time;
    original_state.custom_passphrase_time = custom_passphrase_time;

    let restored_state = NigoriState::create_from_local_proto(
        lib.clone(),
        &original_state
            .to_local_proto()
            .expect("no binary keystore keys"),
    );
    assert_eq!(
        restored_state.keystore_migration_time,
        keystore_migration_time
    );
    assert_eq!(
        restored_state.custom_passphrase_time,
        custom_passphrase_time
    );
}
