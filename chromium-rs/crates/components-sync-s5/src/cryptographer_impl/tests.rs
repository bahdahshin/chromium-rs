// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/nigori/cryptographer_impl_unittest.cc`: the 27 tests.
//!
//! The Nigori keys are the real `components-sync-s3` keys, with the reference
//! primitives of `crypto-s1`. The key pairs and the HPKE operations use
//! [`TestLib`], which is not BoringSSL. Its X25519 keys are not X25519 values,
//! and its HPKE seals the plaintext unchanged, so these tests check what this
//! crate does with the keys and with the HPKE calls, and not the secrecy of the
//! encryption. See the crate documentation.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::TestClock;
use chromium_proto::components::sync::protocol::encryption::EncryptedData;
use chromium_proto::components::sync::protocol::nigori_local_data::CryptographerData;
use chromium_proto::components::sync::protocol::nigori_specifics::EncryptionKeys;
use components_sync_s3::engine::cryptographer::Cryptographer;
use components_sync_s3::model::crypto::key_derivation_params::KeyDerivationParams;
use components_sync_s3::model::crypto::nigori::{Nigori as S3Nigori, NigoriPassKey};
use components_sync_s4::nigori::cross_user_sharing_keys::CrossUserSharingKeys;
use components_sync_s4::nigori::cross_user_sharing_public_private_key_pair::CrossUserSharingPublicPrivateKeyPair;
use components_sync_s4::nigori::nigori_key_bag::{Nigori, NigoriFactory, NigoriKeyBag};
use crypto_s1::reference::ReferencePrimitives;
use crypto_s2::hpke::HpkeLibrary;
use crypto_s2::kem::Kem;
use crypto_s2::keypair::{Algorithm, Curve, KeyId, KeyLibrary};
use third_party_api::crypto::SecureRandom;

use super::CryptographerImpl;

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
struct TestNigori {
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
struct FakeKey {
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
enum FakeHpkeKem {
    X25519,
    MlKem768,
}

/// The HPKE AEAD of [`TestLib`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FakeHpkeAead {
    ChaCha20Poly1305,
    Aes128Gcm,
    Aes256Gcm,
}

/// The library of the tests: the Nigori factory, the key library and the HPKE
/// library, all of them stand-ins except the Nigori keys.
#[derive(Default)]
struct TestLib {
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

type Lib = TestLib;
type Pair = CrossUserSharingPublicPrivateKeyPair<FakeKey>;
type Crypto = CryptographerImpl<Lib>;

fn new_lib() -> Rc<Lib> {
    Rc::new(TestLib::default())
}

fn pbkdf2() -> KeyDerivationParams {
    KeyDerivationParams::create_for_pbkdf2()
}

fn new_pair(lib: &Lib) -> Pair {
    CrossUserSharingPublicPrivateKeyPair::generate_new_key_pair(lib)
}

fn public_of(lib: &Lib, pair: &Pair) -> [u8; 32] {
    pair.get_raw_public_key(lib)
}

fn new_empty(lib: &Rc<Lib>) -> Crypto {
    CryptographerImpl::create_empty(lib.clone())
}

fn encrypted_key_name(encrypted: &EncryptedData) -> String {
    encrypted.key_name().to_string()
}

#[test]
fn should_create_empty() {
    let lib = new_lib();
    let cryptographer = new_empty(&lib);
    assert!(!cryptographer.can_encrypt());
    let encrypted = EncryptedData {
        key_name: Some("foo".to_string()),
        blob: Some("bar".to_string()),
        ..Default::default()
    };
    assert!(!cryptographer.can_decrypt(&encrypted));
    let mut output = Vec::new();
    assert!(!cryptographer.decrypt_to_bytes(&encrypted, &mut output));
}

#[test]
fn should_rotate_primary_key_by_derivation() {
    let lib = new_lib();
    let mut cryptographer = new_empty(&lib);
    assert!(!cryptographer.can_encrypt());

    let key_name = cryptographer.rotate_primary_key_by_derivation(b"password1", &pbkdf2());
    assert_ne!(key_name, "");
    assert!(cryptographer.can_encrypt());
    assert_eq!(cryptographer.get_primary_encryption_key_name(), key_name);

    let mut encrypted = EncryptedData::default();
    assert!(cryptographer.encrypt_string(b"foo", &mut encrypted));
    assert_eq!(encrypted_key_name(&encrypted), key_name);
    assert!(cryptographer.can_decrypt(&encrypted));
}

#[test]
fn should_rotate_primary_key_by_derivation_with_existing_key() {
    let lib = new_lib();
    let mut cryptographer = new_empty(&lib);
    let key_name = cryptographer.rotate_primary_key_by_derivation(b"password1", &pbkdf2());
    assert_ne!(key_name, "");

    assert_eq!(
        cryptographer.rotate_primary_key_by_derivation(b"password1", &pbkdf2()),
        key_name
    );
    assert_eq!(cryptographer.get_primary_encryption_key_name(), key_name);
}

#[test]
fn should_rotate_primary_key_by_derivation_to_second_key() {
    let lib = new_lib();
    let mut cryptographer = new_empty(&lib);

    let key_name1 = cryptographer.rotate_primary_key_by_derivation(b"password1", &pbkdf2());
    let key_name2 = cryptographer.rotate_primary_key_by_derivation(b"password2", &pbkdf2());

    assert_ne!(key_name1, "");
    assert_ne!(key_name2, "");
    assert_ne!(key_name1, key_name2);
    assert_eq!(cryptographer.get_primary_encryption_key_name(), key_name2);
}

#[test]
fn should_select_primary_cross_user_sharing_key() {
    let lib = new_lib();
    let mut cryptographer = new_empty(&lib);

    cryptographer.set_cross_user_sharing_key_pair(new_pair(&lib), 4);
    cryptographer.select_primary_cross_user_sharing_key(4);

    let plaintext = b"Sharing is caring";
    let encrypted_message = cryptographer
        .auth_encrypt_for_cross_user_sharing(plaintext, &public_of(&lib, &new_pair(&lib)));

    let encrypted_message = encrypted_message.expect("the primary key pair encrypts");
    assert_eq!(encrypted_message.sender_key_version, 4);
}

#[test]
fn should_fail_on_non_set_encryption_key_pair() {
    let lib = new_lib();
    let mut cryptographer = new_empty(&lib);

    cryptographer.set_cross_user_sharing_key_pair(new_pair(&lib), 4);

    let plaintext = b"Sharing is caring";
    let encrypted_message = cryptographer
        .auth_encrypt_for_cross_user_sharing(plaintext, &public_of(&lib, &new_pair(&lib)));

    assert!(encrypted_message.is_none());
}

#[test]
fn should_fail_on_non_existent_primary_encryption_key_pair() {
    let lib = new_lib();
    let mut cryptographer = new_empty(&lib);

    cryptographer.set_cross_user_sharing_key_pair(new_pair(&lib), 4);
    cryptographer.select_primary_cross_user_sharing_key(3);

    let plaintext = b"Sharing is caring";
    let encrypted_message = cryptographer
        .auth_encrypt_for_cross_user_sharing(plaintext, &public_of(&lib, &new_pair(&lib)));

    assert!(encrypted_message.is_none());
}

#[test]
fn should_serialize_to_and_from_proto() {
    let text1 = b"foo";
    let text2 = b"bar";

    let lib = new_lib();
    let mut original = new_empty(&lib);

    let key_name1 = original.rotate_primary_key_by_derivation(b"password1", &pbkdf2());
    let mut encrypted1 = EncryptedData::default();
    assert!(original.encrypt_string(text1, &mut encrypted1));
    assert_eq!(encrypted_key_name(&encrypted1), key_name1);

    let key_name2 = original.rotate_primary_key_by_derivation(b"password2", &pbkdf2());
    let mut encrypted2 = EncryptedData::default();
    assert!(original.encrypt_string(text2, &mut encrypted2));
    assert_eq!(encrypted_key_name(&encrypted2), key_name2);

    original.set_cross_user_sharing_key_pair(new_pair(&lib), 0);

    // Restore a new cryptographer from proto.
    let restored =
        CryptographerImpl::from_local_proto(lib.clone(), &original.to_local_proto(), false);
    let restored = restored.expect("the proto is valid");
    assert!(restored.can_encrypt());
    assert!(restored.has_cross_user_sharing_key_pair(0));

    let mut decrypted = Vec::new();
    assert!(restored.decrypt_to_bytes(&encrypted1, &mut decrypted));
    assert_eq!(decrypted, text1);
    assert!(restored.decrypt_to_bytes(&encrypted2, &mut decrypted));
    assert_eq!(decrypted, text2);
}

#[test]
fn should_export_primary_key() {
    let lib = new_lib();
    let mut cryptographer = new_empty(&lib);

    let key_name = cryptographer.rotate_primary_key_by_derivation(b"password1", &pbkdf2());
    assert_ne!(key_name, "");
    assert!(cryptographer.can_encrypt());

    let exported_key = cryptographer.export_primary_key();

    // The exported key should be importable, and the resulting key name should
    // match the original.
    let mut bag = NigoriKeyBag::create_empty();
    assert_eq!(bag.add_key_from_proto(&*lib, &exported_key), key_name);
}

#[test]
fn should_set_cross_user_sharing_key_pair() {
    let lib = new_lib();
    let mut cryptographer = new_empty(&lib);
    let key_pair = new_pair(&lib);
    assert!(!cryptographer.has_cross_user_sharing_key_pair(0));

    cryptographer.set_cross_user_sharing_key_pair(key_pair, 0);

    assert!(cryptographer.has_cross_user_sharing_key_pair(0));
}

#[test]
fn should_follow_remote_key_rotation_with_key_continuity() {
    let lib = new_lib();
    let mut cryptographer = new_empty(&lib);
    let key_name_1 = cryptographer.rotate_primary_key_by_derivation(b"password1", &pbkdf2());
    cryptographer.invalidate_primary_encryption_key();
    assert!(!cryptographer.can_encrypt());

    let mut key_bag = NigoriKeyBag::create_empty();
    key_bag.add_key(&*lib, &pbkdf2(), b"password1");
    let key_name_2 = key_bag.add_key(&*lib, &pbkdf2(), b"password2");

    assert!(cryptographer.try_follow_remote_key_rotation(&key_bag, &key_name_2, true));

    assert!(cryptographer.has_key(&key_name_1));
    assert!(cryptographer.has_key(&key_name_2));
    assert!(cryptographer.can_encrypt());
    assert_eq!(cryptographer.get_primary_encryption_key_name(), key_name_2);
}

#[test]
fn should_reject_remote_key_rotation_without_key_continuity_when_enforced() {
    let lib = new_lib();
    let mut cryptographer = new_empty(&lib);
    let key_name_1 = cryptographer.rotate_primary_key_by_derivation(b"password1", &pbkdf2());
    cryptographer.invalidate_primary_encryption_key();
    assert!(!cryptographer.can_encrypt());

    // Keybag is missing `key_name_1`.
    let mut key_bag = NigoriKeyBag::create_empty();
    let key_name_2 = key_bag.add_key(&*lib, &pbkdf2(), b"password2");

    assert!(!cryptographer.try_follow_remote_key_rotation(&key_bag, &key_name_2, true));
    assert!(!cryptographer.has_key(&key_name_2));
    assert!(!cryptographer.can_encrypt());

    // Without key continuity enforcement, the rotation succeeds.
    assert!(cryptographer.try_follow_remote_key_rotation(&key_bag, &key_name_2, false));
    assert!(cryptographer.has_key(&key_name_1));
    assert!(cryptographer.has_key(&key_name_2));
    assert!(cryptographer.can_encrypt());
    assert_eq!(cryptographer.get_primary_encryption_key_name(), key_name_2);
}

#[test]
fn should_emplace_existing_key_pair() {
    let lib = new_lib();
    let mut cryptographer = new_empty(&lib);
    assert!(!cryptographer.has_cross_user_sharing_key_pair(0));
    cryptographer.set_cross_user_sharing_key_pair(new_pair(&lib), 0);
    assert!(cryptographer.has_cross_user_sharing_key_pair(0));

    cryptographer.set_cross_user_sharing_key_pair(new_pair(&lib), 0);

    assert!(cryptographer.has_cross_user_sharing_key_pair(0));
}

#[test]
fn should_replace_cross_user_sharing_keys() {
    let lib = new_lib();
    let mut cryptographer = new_empty(&lib);
    assert!(!cryptographer.has_cross_user_sharing_key_pair(0));
    let mut keys = CrossUserSharingKeys::create_empty();
    keys.set_key_pair(new_pair(&lib), 0);
    keys.set_key_pair(new_pair(&lib), 1);

    cryptographer.replace_cross_user_sharing_keys(keys);

    assert!(cryptographer.has_cross_user_sharing_key_pair(0));
    assert!(cryptographer.has_cross_user_sharing_key_pair(1));
}

#[test]
fn should_overwrite_preexisting_keys() {
    let lib = new_lib();
    let mut cryptographer = new_empty(&lib);
    let mut old_keys = CrossUserSharingKeys::create_empty();
    old_keys.set_key_pair(new_pair(&lib), 0);
    old_keys.set_key_pair(new_pair(&lib), 1);
    cryptographer.replace_cross_user_sharing_keys(old_keys.clone_keys(&*lib));
    cryptographer.select_primary_cross_user_sharing_key(0);
    assert!(cryptographer.has_cross_user_sharing_key_pair(0));
    assert!(cryptographer.has_cross_user_sharing_key_pair(1));
    let recipient_key_pair = new_pair(&lib);
    assert!(cryptographer
        .auth_encrypt_for_cross_user_sharing(b"plaintext", &public_of(&lib, &recipient_key_pair))
        .is_some());

    // Generate a new key pair and replace the pre-existing one with the same
    // version. Version 1 and the selected primary key version should be cleared.
    let mut new_keys = CrossUserSharingKeys::create_empty();
    new_keys.set_key_pair(new_pair(&lib), 0);
    cryptographer.replace_cross_user_sharing_keys(new_keys.clone_keys(&*lib));
    assert!(cryptographer.has_cross_user_sharing_key_pair(0));
    assert!(!cryptographer.has_cross_user_sharing_key_pair(1));
    assert_eq!(
        cryptographer
            .get_cross_user_sharing_key_pair(0)
            .get_raw_private_key(),
        new_keys.get_key_pair(0).get_raw_private_key()
    );
    assert_ne!(
        cryptographer
            .get_cross_user_sharing_key_pair(0)
            .get_raw_private_key(),
        old_keys.get_key_pair(0).get_raw_private_key()
    );
    assert!(cryptographer
        .auth_encrypt_for_cross_user_sharing(b"plaintext", &public_of(&lib, &recipient_key_pair))
        .is_none());
    cryptographer.select_primary_cross_user_sharing_key(0);
    assert!(cryptographer
        .auth_encrypt_for_cross_user_sharing(b"plaintext", &public_of(&lib, &recipient_key_pair))
        .is_some());
}

#[test]
fn should_overwrite_only_one_key_pair() {
    let lib = new_lib();
    let mut cryptographer = new_empty(&lib);
    cryptographer.set_cross_user_sharing_key_pair(new_pair(&lib), 0);
    cryptographer.set_cross_user_sharing_key_pair(new_pair(&lib), 1);

    // Replace only one key with a new value.
    let raw_existing_private_key0 = cryptographer
        .get_cross_user_sharing_key_pair(0)
        .get_raw_private_key();
    let raw_existing_private_key1 = cryptographer
        .get_cross_user_sharing_key_pair(1)
        .get_raw_private_key();
    cryptographer.set_cross_user_sharing_key_pair(new_pair(&lib), 0);
    assert_ne!(
        raw_existing_private_key0,
        cryptographer
            .get_cross_user_sharing_key_pair(0)
            .get_raw_private_key()
    );
    assert_eq!(
        raw_existing_private_key1,
        cryptographer
            .get_cross_user_sharing_key_pair(1)
            .get_raw_private_key()
    );
}

#[test]
fn should_encrypt_and_decrypt_for_cross_user_sharing() {
    let lib = new_lib();
    let mut cryptographer_sender = new_empty(&lib);
    cryptographer_sender.set_cross_user_sharing_key_pair(new_pair(&lib), 0);
    cryptographer_sender.select_primary_cross_user_sharing_key(0);

    let mut cryptographer_recipient = new_empty(&lib);
    cryptographer_recipient.set_cross_user_sharing_key_pair(new_pair(&lib), 0);
    cryptographer_recipient.select_primary_cross_user_sharing_key(0);

    let plaintext = b"Sharing is caring";
    let recipient_public = public_of(
        &lib,
        cryptographer_recipient.get_cross_user_sharing_key_pair(0),
    );
    let encrypted_message = cryptographer_sender
        .auth_encrypt_for_cross_user_sharing(plaintext, &recipient_public)
        .expect("the sender encrypts");
    assert_eq!(encrypted_message.sender_key_version, 0);

    let sender_public = public_of(
        &lib,
        cryptographer_sender.get_cross_user_sharing_key_pair(0),
    );
    let decrypted_message = cryptographer_recipient.auth_decrypt_for_cross_user_sharing(
        &encrypted_message.ciphertext,
        &sender_public,
        0,
    );
    assert_eq!(decrypted_message.as_deref(), Some(plaintext.as_slice()));
}

#[test]
fn should_clear_cross_user_sharing_keys() {
    let lib = new_lib();
    let mut cryptographer = new_empty(&lib);
    cryptographer.set_cross_user_sharing_key_pair(new_pair(&lib), 0);
    cryptographer.set_cross_user_sharing_key_pair(new_pair(&lib), 1);

    cryptographer.clear_all_keys();

    assert!(!cryptographer.has_cross_user_sharing_key_pair(0));
    assert!(!cryptographer.has_cross_user_sharing_key_pair(1));
}

#[test]
fn should_clone_primary_cross_user_sharing_key_version() {
    let lib = new_lib();
    let mut cryptographer = new_empty(&lib);
    cryptographer.set_cross_user_sharing_key_pair(new_pair(&lib), 4);
    cryptographer.select_primary_cross_user_sharing_key(4);

    let cloned = cryptographer.clone();

    let plaintext = b"Sharing is caring";
    let encrypted_message =
        cloned.auth_encrypt_for_cross_user_sharing(plaintext, &public_of(&lib, &new_pair(&lib)));
    let encrypted_message = encrypted_message.expect("the clone encrypts");
    assert_eq!(encrypted_message.sender_key_version, 4);
}

#[test]
fn should_serialize_to_local_proto() {
    let lib = new_lib();
    let mut original = new_empty(&lib);
    let key_name = original.rotate_primary_key_by_derivation(b"password", &pbkdf2());

    let proto = original.to_local_proto();
    assert_eq!(proto.primary_key_name(), key_name);
    assert!(!proto.key_bag().key.is_empty());

    let restored = CryptographerImpl::from_local_proto(lib.clone(), &proto, false);
    let restored = restored.expect("the proto is valid");
    assert_eq!(restored.get_primary_encryption_key_name(), key_name);
    assert!(restored.can_encrypt());
}

#[test]
fn should_return_null_on_invalid_local_proto() {
    let lib = new_lib();
    let proto = CryptographerData {
        primary_key_name: Some("non_existent_key".to_string()),
        ..Default::default()
    };
    // The key bag is empty, so "non_existent_key" is missing.
    let restored = CryptographerImpl::from_local_proto(lib, &proto, false);
    assert!(restored.is_none());
}

#[test]
fn should_return_null_on_local_proto_with_keys_but_no_primary_key() {
    let lib = new_lib();
    let mut original = new_empty(&lib);
    original.rotate_primary_key_by_derivation(b"password", &pbkdf2());
    let mut proto = original.to_local_proto();
    proto.primary_key_name = None;
    assert_eq!(proto.primary_key_name(), "");
    assert!(!proto.key_bag().key.is_empty());

    assert!(CryptographerImpl::from_local_proto(lib.clone(), &proto, false).is_none());
    assert!(CryptographerImpl::from_local_proto(lib, &proto, true).is_none());
}

#[test]
fn should_export_encrypted_key_bag_with_one_key() {
    let lib = new_lib();
    let mut cryptographer = new_empty(&lib);
    let key_name = cryptographer.rotate_primary_key_by_derivation(b"password", &pbkdf2());

    let exported = cryptographer.export_encrypted_key_bag();

    assert!(exported.has_blob());
    assert_eq!(exported.key_name(), key_name);

    let mut decrypted_keys_proto = EncryptionKeys::default();
    assert!(cryptographer.decrypt(&exported, &mut decrypted_keys_proto));
    assert_eq!(decrypted_keys_proto.key.len(), 1);
    let decrypted_key = lib.create_by_import(
        decrypted_keys_proto.key[0].encryption_key(),
        decrypted_keys_proto.key[0].mac_key(),
    );
    let decrypted_key = decrypted_key.expect("the key imports");
    assert_eq!(decrypted_key.get_key_name(), key_name);
}

#[test]
fn should_export_encrypted_key_bag_with_multiple_keys() {
    let lib = new_lib();
    let mut cryptographer = new_empty(&lib);
    let key_name1 = cryptographer.rotate_primary_key_by_derivation(b"password1", &pbkdf2());
    let key_name2 = cryptographer.rotate_primary_key_by_derivation(b"password2", &pbkdf2());

    let exported = cryptographer.export_encrypted_key_bag();

    assert!(exported.has_blob());
    assert_eq!(exported.key_name(), key_name2);

    let mut decrypted_keys_proto = EncryptionKeys::default();
    assert!(cryptographer.decrypt(&exported, &mut decrypted_keys_proto));

    let mut names: Vec<String> = decrypted_keys_proto
        .key
        .iter()
        .filter_map(|key| {
            lib.create_by_import(key.encryption_key(), key.mac_key())
                .map(|nigori| nigori.get_key_name())
        })
        .collect();
    names.sort();
    let mut expected = vec![key_name1, key_name2];
    expected.sort();
    assert_eq!(names, expected);
}

#[test]
fn should_disable_and_enable_primary_key() {
    let lib = new_lib();
    let mut cryptographer = new_empty(&lib);
    let key_name = cryptographer.rotate_primary_key_by_derivation(b"password", &pbkdf2());
    assert!(cryptographer.can_encrypt());
    assert_eq!(cryptographer.get_primary_encryption_key_name(), key_name);

    // Disable primary key.
    cryptographer.invalidate_primary_encryption_key();
    assert!(!cryptographer.can_encrypt());
    assert_eq!(cryptographer.get_primary_encryption_key_name(), "");

    // Keys should still exist (we can still decrypt).
    assert!(cryptographer.has_key(&key_name));

    // Re-enable by deriving/selecting it again.
    cryptographer.rotate_primary_key_by_derivation(b"password", &pbkdf2());
    assert!(cryptographer.can_encrypt());
    assert_eq!(cryptographer.get_primary_encryption_key_name(), key_name);
}

#[test]
fn should_reset_invalidated_state_on_clear_all_keys() {
    let lib = new_lib();
    let mut cryptographer = new_empty(&lib);
    cryptographer.rotate_primary_key_by_derivation(b"password", &pbkdf2());
    assert!(cryptographer.can_encrypt());

    // Invalidate it.
    cryptographer.invalidate_primary_encryption_key();
    assert!(!cryptographer.can_encrypt());

    // Clear all keys (reverts to empty, resets invalidation flag to false).
    cryptographer.clear_all_keys();
    assert!(!cryptographer.can_encrypt()); // Still false because empty.

    // Rotate primary key again -> should CanEncrypt.
    let new_key_name = cryptographer.rotate_primary_key_by_derivation(b"password", &pbkdf2());
    assert!(cryptographer.can_encrypt());
    assert_eq!(
        cryptographer.get_primary_encryption_key_name(),
        new_key_name
    );
}

#[test]
fn should_restore_disabled_primary_key() {
    let lib = new_lib();
    let mut original = new_empty(&lib);
    let key_name = original.rotate_primary_key_by_derivation(b"password", &pbkdf2());

    // Invalidate it.
    original.invalidate_primary_encryption_key();
    assert!(!original.can_encrypt());

    let proto = original.to_local_proto();
    // Under option 2, this should STILL have primary_key_name set to key_name!
    assert_eq!(proto.primary_key_name(), key_name);

    // Restore with invalidated primary key.
    let restored = CryptographerImpl::from_local_proto(lib.clone(), &proto, true);
    let restored = restored.expect("the proto is valid");
    assert!(!restored.can_encrypt());
    assert_eq!(restored.get_primary_encryption_key_name(), "");
    assert_eq!(restored.to_local_proto().primary_key_name(), key_name);
    assert!(restored.has_key(&key_name));
}
