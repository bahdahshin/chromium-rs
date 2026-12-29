// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The library of the nigori tests: the Nigori keys of `components-sync-s3`
//! with the reference primitives of `crypto-s1`, and the key pair and HPKE
//! stand-ins of `components-sync-s5`'s cryptographer tests. Copied from there,
//! because a test module cannot be a dependency.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::TestClock;
use components_sync_s3::model::crypto::key_derivation_params::KeyDerivationParams;
use components_sync_s3::model::crypto::nigori::{Nigori as S3Nigori, NigoriPassKey};
use components_sync_s4::nigori::nigori_key_bag::{Nigori, NigoriFactory};
use crypto_s1::reference::ReferencePrimitives;
use crypto_s2::hpke::HpkeLibrary;
use crypto_s2::kem::Kem;
use crypto_s2::keypair::{Algorithm, Curve, KeyId, KeyLibrary};
use third_party_api::crypto::SecureRandom;

/// The collaborators of the Nigori keys, which the C++ takes from its globals.
pub(super) struct Env {
    pub(super) primitives: ReferencePrimitives,
    pub(super) rng: CountingRandom,
    pub(super) clock: TestClock,
    pub(super) features: FeatureList,
    pub(super) histograms: Histograms,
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
pub(super) struct CountingRandom(Cell<u8>);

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
pub(super) struct TestNigori {
    pub(super) nigori: S3Nigori,
    pub(super) env: Rc<Env>,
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
pub(super) struct FakeKey {
    pub(super) private: [u8; 32],
    pub(super) public: [u8; 32],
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

/// [`fake_public`] for a raw key of any size.
fn fake_public_bytes(private: &[u8]) -> Vec<u8> {
    private.iter().map(|byte| byte ^ 0xFF).collect()
}

/// The HPKE KEM of [`TestLib`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FakeHpkeKem {
    X25519,
    MlKem768,
}

/// The HPKE AEAD of [`TestLib`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FakeHpkeAead {
    ChaCha20Poly1305,
    Aes128Gcm,
    Aes256Gcm,
}

/// The library of the tests: the Nigori factory, the key library and the HPKE
/// library, all of them stand-ins except the Nigori keys.
#[derive(Default)]
pub(super) struct TestLib {
    pub(super) env: Rc<Env>,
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
    /// The raw private key.
    type HpkeKey = Vec<u8>;
    /// The tag that a sealed message ends with: the public keys of the sender,
    /// if the message is authenticated, and of the recipient, and the info.
    type Context = Vec<u8>;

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

    fn key_init(&self, kem: FakeHpkeKem, raw_private_key: &[u8]) -> Option<Vec<u8>> {
        let size = match kem {
            FakeHpkeKem::X25519 => 32,
            FakeHpkeKem::MlKem768 => 64,
        };
        (raw_private_key.len() == size).then(|| raw_private_key.to_vec())
    }

    /// The encapsulated secret is a constant of the real size.
    fn setup_sender(
        &self,
        kem: FakeHpkeKem,
        _aead: FakeHpkeAead,
        peer_public_key: &[u8],
        info: &[u8],
    ) -> Option<(Vec<u8>, Vec<u8>)> {
        let tag = [peer_public_key, info].concat();
        Some((vec![0xee; self.kem_enc_len(kem)], tag))
    }

    fn setup_auth_sender(
        &self,
        sender_key: &Vec<u8>,
        _aead: FakeHpkeAead,
        peer_public_key: &[u8],
        info: &[u8],
    ) -> Option<(Vec<u8>, Vec<u8>)> {
        let tag = [&fake_public_bytes(sender_key), peer_public_key, info].concat();
        Some((vec![0xee; 32], tag))
    }

    fn setup_recipient(
        &self,
        key: &Vec<u8>,
        _aead: FakeHpkeAead,
        _enc: &[u8],
        info: &[u8],
    ) -> Option<Vec<u8>> {
        Some([&fake_public_bytes(key), info].concat())
    }

    fn setup_auth_recipient(
        &self,
        key: &Vec<u8>,
        _aead: FakeHpkeAead,
        _enc: &[u8],
        info: &[u8],
        peer_public_key: &[u8],
    ) -> Option<Vec<u8>> {
        Some([peer_public_key, &fake_public_bytes(key), info].concat())
    }

    /// The plaintext is not encrypted. The tag binds it to the keys.
    fn ctx_seal(&self, ctx: &mut Vec<u8>, plaintext: &[u8], _ad: &[u8]) -> Option<Vec<u8>> {
        Some([plaintext, ctx].concat())
    }

    /// Opens only a message that was sealed for the same keys.
    fn ctx_open(&self, ctx: &mut Vec<u8>, ciphertext: &[u8], _ad: &[u8]) -> Option<Vec<u8>> {
        ciphertext.strip_suffix(ctx.as_slice()).map(<[u8]>::to_vec)
    }
}
