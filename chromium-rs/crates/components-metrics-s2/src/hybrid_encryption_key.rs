// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/base/hybrid_encryption_key.{h,cc}`.
//!
//! The C++ class uses BoringSSL through `crypto::keypair` and `crypto::hpke`.
//! Here the library is a type parameter: any [`HpkeLibrary`] can be used, and
//! the caller passes it in. The C++ default constructor therefore takes the
//! library. The public key is exported in Tink's keyset format, with the
//! protocol buffers of `chromium-proto`.

use std::rc::Rc;

use chromium_proto::components::signin::public::base::hybrid_encryption_key::{
    HpkeAead, HpkeKdf, HpkeKem, HpkeParams as TinkHpkeParams, HpkePublicKey,
};
use chromium_proto::components::signin::public::base::tink_key::{
    KeyData, KeyData_KeyMaterialType, KeyStatusType, Keyset, Keyset_Key, OutputPrefixType,
};
use chromium_proto::wire::Message;
use crypto_s2::hpke::{self, AeadType, HpkeLibrary, HpkeParams, KdfType, KemType};
use crypto_s2::keypair::{PrivateKey, PublicKey};

/// The HPKE parameters of the key. The Tink parameters that
/// [`HybridEncryptionKey::export_public_key`] writes must match them.
const HPKE_PARAMS: HpkeParams = HpkeParams {
    kem: KemType::X25519HkdfSha256,
    kdf: KdfType::HkdfSha256,
    aead: AeadType::Aes128Gcm,
};

/// The key id of the one key in the exported keyset.
const KEY_ID: u32 = 1;

/// `HybridEncryptionKey`: an X25519 key pair for HPKE, which decrypts data
/// that is encrypted to the exported public key.
pub struct HybridEncryptionKey<L: HpkeLibrary> {
    lib: Rc<L>,
    private_key: PrivateKey<L::Key>,
}

impl<L: HpkeLibrary> HybridEncryptionKey<L> {
    /// Generates a new random key, as the C++ default constructor does.
    ///
    /// # Panics
    ///
    /// Panics if the library cannot generate the key.
    pub fn new(lib: Rc<L>) -> Self {
        let private_key = PrivateKey::generate_x25519(&*lib);
        Self { lib, private_key }
    }

    /// Makes a key from a known X25519 private key, for tests. The C++
    /// `CHECK_IS_TEST()` is not ported: the function is public, and only its
    /// name says that it is for testing.
    pub fn from_private_key_for_testing(lib: Rc<L>, private_key: &[u8; 32]) -> Self {
        let private_key = PrivateKey::from_x25519_private_key(&*lib, private_key);
        Self { lib, private_key }
    }

    /// Decrypts `ciphertext`, which is the encapsulated key and the ciphertext
    /// together. Returns `None` if decryption fails.
    pub fn decrypt(&self, ciphertext: &[u8]) -> Option<Vec<u8>> {
        hpke::open(
            &*self.lib,
            &HPKE_PARAMS,
            &self.private_key,
            ciphertext,
            &[],
            &[],
        )
    }

    /// Returns the public key in a keyset, serialized in Tink's
    /// ProtoKeysetFormat, as a binary protocol buffer.
    pub fn export_public_key(&self) -> Vec<u8> {
        let hpke_public_key = HpkePublicKey {
            version: Some(0),
            params: Some(TinkHpkeParams {
                kem: Some(HpkeKem::DHKEM_X25519_HKDF_SHA256),
                kdf: Some(HpkeKdf::HKDF_SHA256),
                aead: Some(HpkeAead::AES_128_GCM),
                ..TinkHpkeParams::default()
            }),
            public_key: Some(self.get_public_key()),
            ..HpkePublicKey::default()
        };

        let keyset = Keyset {
            primary_key_id: Some(KEY_ID),
            key: vec![Keyset_Key {
                status: Some(KeyStatusType::ENABLED),
                output_prefix_type: Some(OutputPrefixType::RAW),
                key_id: Some(KEY_ID),
                key_data: Some(KeyData {
                    type_url: Some(
                        "type.googleapis.com/google.crypto.tink.HpkePublicKey".to_owned(),
                    ),
                    value: Some(hpke_public_key.encode()),
                    key_material_type: Some(KeyData_KeyMaterialType::ASYMMETRIC_PUBLIC),
                    ..KeyData::default()
                }),
                ..Keyset_Key::default()
            }],
            ..Keyset::default()
        };
        keyset.encode()
    }

    /// Encrypts `plaintext` to this key's public key, for testing. Returns the
    /// encapsulated key and the ciphertext together, or an empty vector if
    /// encryption fails.
    pub fn encrypt_for_testing(&self, plaintext: &[u8]) -> Vec<u8> {
        let public_key = PublicKey::from_private_key(&*self.lib, &self.private_key);
        hpke::seal(&*self.lib, &HPKE_PARAMS, &public_key, plaintext, &[], &[]).unwrap_or_default()
    }

    /// The raw X25519 public key of this key.
    fn get_public_key(&self) -> Vec<u8> {
        let public_key = PublicKey::from_private_key(&*self.lib, &self.private_key);
        public_key.to_x25519_public_key(&*self.lib).to_vec()
    }
}

#[cfg(test)]
mod tests {
    //! Ports of `components/signin/public/base/hybrid_encryption_key_unittest.cc`.
    //!
    //! The X25519 and HPKE primitives are the library's, so the tests use
    //! [`FakeLib`]: a stand-in that is not X25519 or HPKE. Its public key is the
    //! private key with each byte XORed with a constant, and its "Diffie-Hellman"
    //! is XOR. The HPKE layout (the encapsulated key, then the ciphertext) and
    //! the stream cipher are also stand-ins. The tests therefore check what
    //! [`HybridEncryptionKey`] does around the library calls: the split of the
    //! input, the parameters, the keyset layout and the public key export. They do
    //! not check any X25519 or HPKE output against RFC vectors.

    use super::*;
    use crypto_s2::kem::Kem;
    use crypto_s2::keypair::{Algorithm, Curve, KeyId, KeyLibrary};
    use std::cell::Cell;

    /// The XOR mask that turns a stand-in private key into its public key.
    const PUBLIC_MASK: u8 = 0x5a;

    /// `CreateHybridEncryptionKeyForTesting`'s private key.
    const FIXED_PRIVATE_KEY: [u8; 32] = [
        0xbc, 0xb5, 0x51, 0x29, 0x31, 0x10, 0x30, 0xc9, 0xed, 0x26, 0xde, 0xd4, 0xb3, 0xdf, 0x3a,
        0xce, 0x06, 0x8a, 0xee, 0x17, 0xab, 0xce, 0xd7, 0xdb, 0xf3, 0x11, 0xe5, 0xa8, 0xf3, 0xb1,
        0x8e, 0x24,
    ];

    thread_local! {
        /// Counts the keys that the stand-in generates on this thread.
        static GENERATED: Cell<u64> = const { Cell::new(0) };
    }

    /// Returns 32 bytes that differ for each call on this thread.
    fn next_fake_bytes() -> [u8; 32] {
        let n = GENERATED.with(|count| {
            let n = count.get().wrapping_add(1);
            count.set(n);
            n
        });
        let seed = n.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut out = [0_u8; 32];
        for (i, byte) in out.iter_mut().enumerate() {
            let shifted = (seed >> ((i % 8) * 8)) as u8;
            *byte = shifted ^ (i as u8);
        }
        out
    }

    fn xor_bytes(a: &[u8; 32], b: &[u8; 32]) -> [u8; 32] {
        let mut out = [0_u8; 32];
        for ((o, x), y) in out.iter_mut().zip(a).zip(b) {
            *o = x ^ y;
        }
        out
    }

    fn public_of(private: &[u8; 32]) -> [u8; 32] {
        private.map(|byte| byte ^ PUBLIC_MASK)
    }

    /// A stand-in key: 32 bytes, which are the private key or the public key.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(super) struct FakeKey {
        bytes: [u8; 32],
        public: bool,
    }

    /// The stand-in library. It implements [`KeyLibrary`] for X25519 keys and
    /// [`HpkeLibrary`] for the X25519 KEM, and refuses everything else.
    #[derive(Debug)]
    pub(super) struct FakeLib;

    /// The stand-in context: a key stream, and how many blocks it has used.
    #[derive(Debug)]
    pub(super) struct FakeContext {
        key: [u8; 32],
        nonce: u64,
    }

    impl FakeContext {
        fn apply(&mut self, input: &[u8]) -> Vec<u8> {
            let out = input
                .iter()
                .enumerate()
                .map(|(i, byte)| {
                    let index = (i as u64).wrapping_add(self.nonce);
                    byte ^ self.key[(index % 32) as usize] ^ (index as u8)
                })
                .collect();
            self.nonce = self.nonce.wrapping_add(input.len() as u64);
            out
        }
    }

    impl KeyLibrary for FakeLib {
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
            (algorithm == Algorithm::X25519).then(|| FakeKey {
                bytes: next_fake_bytes(),
                public: false,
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
            let bytes = <[u8; 32]>::try_from(raw).ok()?;
            (algorithm == Algorithm::X25519).then_some(FakeKey {
                bytes,
                public: false,
            })
        }

        fn private_seed_from_bytes(&self, _algorithm: Algorithm, _seed: &[u8]) -> Option<FakeKey> {
            None
        }

        fn raw_public_key_from_bytes(&self, algorithm: Algorithm, raw: &[u8]) -> Option<FakeKey> {
            let bytes = <[u8; 32]>::try_from(raw).ok()?;
            (algorithm == Algorithm::X25519).then_some(FakeKey {
                bytes,
                public: true,
            })
        }

        fn ec_uncompressed_point_from_bytes(
            &self,
            _curve: Curve,
            _point: &[u8],
        ) -> Option<FakeKey> {
            None
        }

        fn ec_compressed_point_from_bytes(&self, _curve: Curve, _point: &[u8]) -> Option<FakeKey> {
            None
        }

        fn rsa_public_key_from_components(&self, _n: &[u8], _e: &[u8]) -> Option<FakeKey> {
            None
        }

        fn copy_public_key(&self, key: &FakeKey) -> Option<FakeKey> {
            Some(FakeKey {
                bytes: public_of(&key.bytes),
                public: true,
            })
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
            (!key.public).then(|| key.bytes.to_vec())
        }

        fn raw_public_key(&self, key: &FakeKey) -> Option<Vec<u8>> {
            Some(if key.public {
                key.bytes.to_vec()
            } else {
                public_of(&key.bytes).to_vec()
            })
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

        fn x25519(&self, out: &mut [u8; 32], private_key: &[u8; 32], peer: &[u8; 32]) -> bool {
            *out = xor_bytes(private_key, peer);
            true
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

    impl HpkeLibrary for FakeLib {
        type Kem = ();
        type Aead = ();
        type HpkeKey = FakeKey;
        type Context = FakeContext;

        fn kem_x25519_hkdf_sha256(&self) {}

        fn kem_mlkem768(&self) {}

        fn aead_chacha20_poly1305(&self) {}

        fn aead_aes_128_gcm(&self) {}

        fn aead_aes_256_gcm(&self) {}

        fn kem_enc_len(&self, _kem: ()) -> usize {
            32
        }

        fn key_init(&self, _kem: (), raw_private_key: &[u8]) -> Option<FakeKey> {
            let bytes = <[u8; 32]>::try_from(raw_private_key).ok()?;
            Some(FakeKey {
                bytes,
                public: false,
            })
        }

        fn setup_sender(
            &self,
            _kem: (),
            _aead: (),
            peer_public_key: &[u8],
            _info: &[u8],
        ) -> Option<(Vec<u8>, FakeContext)> {
            let peer = <[u8; 32]>::try_from(peer_public_key).ok()?;
            let ephemeral = next_fake_bytes();
            let enc = public_of(&ephemeral);
            Some((
                enc.to_vec(),
                FakeContext {
                    key: xor_bytes(&ephemeral, &peer),
                    nonce: 0,
                },
            ))
        }

        fn setup_auth_sender(
            &self,
            _sender_key: &FakeKey,
            _aead: (),
            _peer_public_key: &[u8],
            _info: &[u8],
        ) -> Option<(Vec<u8>, FakeContext)> {
            None
        }

        fn setup_recipient(
            &self,
            key: &FakeKey,
            _aead: (),
            enc: &[u8],
            _info: &[u8],
        ) -> Option<FakeContext> {
            let enc = <[u8; 32]>::try_from(enc).ok()?;
            Some(FakeContext {
                key: xor_bytes(&key.bytes, &enc),
                nonce: 0,
            })
        }

        fn setup_auth_recipient(
            &self,
            _key: &FakeKey,
            _aead: (),
            _enc: &[u8],
            _info: &[u8],
            _peer_public_key: &[u8],
        ) -> Option<FakeContext> {
            None
        }

        fn ctx_seal(&self, ctx: &mut FakeContext, plaintext: &[u8], _ad: &[u8]) -> Option<Vec<u8>> {
            Some(ctx.apply(plaintext))
        }

        fn ctx_open(
            &self,
            ctx: &mut FakeContext,
            ciphertext: &[u8],
            _ad: &[u8],
        ) -> Option<Vec<u8>> {
            Some(ctx.apply(ciphertext))
        }
    }

    fn fixed_key() -> HybridEncryptionKey<FakeLib> {
        HybridEncryptionKey::from_private_key_for_testing(Rc::new(FakeLib), &FIXED_PRIVATE_KEY)
    }

    /// `ConstructingNewKeyMakesDifferentKey`.
    #[test]
    fn constructing_new_key_makes_different_key() {
        let key1 = HybridEncryptionKey::new(Rc::new(FakeLib));
        let key2 = HybridEncryptionKey::new(Rc::new(FakeLib));
        assert_ne!(key1.get_public_key(), key2.get_public_key());
    }

    /// `EncryptAndDecrypt`.
    #[test]
    fn encrypt_and_decrypt() {
        let key = fixed_key();
        let plaintext = b"test";
        let ciphertext = key.encrypt_for_testing(plaintext);
        assert_eq!(key.decrypt(&ciphertext), Some(plaintext.to_vec()));
    }

    /// `EncryptAndDecryptEmpty`.
    #[test]
    fn encrypt_and_decrypt_empty() {
        let key = fixed_key();
        let plaintext = b"";
        let ciphertext = key.encrypt_for_testing(plaintext);
        assert_eq!(key.decrypt(&ciphertext), Some(Vec::new()));
    }

    /// `InvalidCiphertextTooShort`.
    #[test]
    fn invalid_ciphertext_too_short() {
        let key = fixed_key();
        assert_eq!(key.decrypt(&[0, 1, 2]), None);
    }

    /// `ExportPublicKeyStoresCorrectKeyBytes`. The C++ test compares the key
    /// with [`HybridEncryptionKey::get_public_key`], not with fixed bytes, so
    /// no X25519 output is needed here.
    #[test]
    fn export_public_key_stores_correct_key_bytes() {
        let key = fixed_key();
        let exported = key.export_public_key();
        let keyset = Keyset::decode(&exported).expect("the keyset decodes");
        assert_eq!(keyset.key.len(), 1);

        let key_data = keyset.key[0].key_data.as_ref().expect("key data");
        let value = key_data.value.as_deref().expect("key data value");
        let hpke_key = HpkePublicKey::decode(value).expect("the HPKE key decodes");
        assert_eq!(
            hpke_key.public_key.as_deref(),
            Some(key.get_public_key().as_slice())
        );
    }
}
