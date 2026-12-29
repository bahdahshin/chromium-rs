// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/ecdh_key_exchange.{h,cc}`: an ECDH key exchange over
//! P-384, and AES-256-GCM with the key that the exchange derives.
//!
//! Differences from the C++:
//! - The BoringSSL calls are the traits of `crypto-s2` and `crypto-s1`, which
//!   the caller supplies: the [`KeyLibrary`] for the keys, the [`AeadLibrary`]
//!   for AES-GCM, and the [`Primitives`] for HKDF. The C++ uses the process
//!   library.
//! - The C++ takes the nonce from `crypto::RandBytesAsArray`. Here the caller
//!   passes the [`SecureRandom`].
//! - The C++ `LOG(ERROR)` on an invalid peer key is not written.

use chromium_base::strings::base64_encode;
use crypto_s1::hash::HashKind;
use crypto_s1::kdf::hkdf;
use crypto_s1::primitives::Primitives;
use crypto_s1::random::rand_bytes_as_array;
use crypto_s2::aead::{Aead, AeadLibrary, Algorithm as AeadAlgorithm};
use crypto_s2::kex::ecdh_p384;
use crypto_s2::keypair::{KeyLibrary, PrivateKey, PublicKey};
use third_party_api::crypto::SecureRandom;

/// `kEcdhP384SizeBytes`: the size of the shared secret.
const ECDH_P384_SIZE_BYTES: usize = 48;
/// `kAesGcmIvSizeBytes`: the nonce of AES-GCM.
const AES_GCM_IV_SIZE_BYTES: usize = 12;
/// `kHkdfInfo`.
const HKDF_INFO: &[u8] = b"Chromoting ECDH AES Crypter";

/// `EcdhKeyExchange::AesGcmCrypter`: AES-256-GCM with the derived key.
pub struct AesGcmCrypter<'a, A: AeadLibrary> {
    /// `context_`: the AEAD context, which holds the key.
    context: Aead<'a, A>,
}

impl<'a, A: AeadLibrary> AesGcmCrypter<'a, A> {
    /// `AesGcmCrypter(DerivedKey)`: the context is set up with `derived_key`.
    fn new(aead_library: &'a A, derived_key: &[u8; 32]) -> Self {
        Self {
            context: Aead::new(aead_library, AeadAlgorithm::Aes256Gcm, derived_key),
        }
    }

    /// `Encrypt`. Returns the ciphertext with a random IV in front of it, or
    /// `None` on failure.
    pub fn encrypt(&self, rng: &dyn SecureRandom, plaintext: &[u8]) -> Option<Vec<u8>> {
        let nonce: [u8; AES_GCM_IV_SIZE_BYTES] = rand_bytes_as_array(rng);
        let ciphertext = self.context.seal(plaintext, &nonce, &[]);
        if ciphertext.is_empty() {
            return None;
        }
        let mut result = Vec::with_capacity(nonce.len() + ciphertext.len());
        result.extend_from_slice(&nonce);
        result.extend_from_slice(&ciphertext);
        Some(result)
    }

    /// `Decrypt`. `ciphertext_iv` holds the IV in front of the ciphertext.
    /// Returns the plaintext, or `None` on failure.
    pub fn decrypt(&self, ciphertext_iv: &[u8]) -> Option<Vec<u8>> {
        if ciphertext_iv.len() < AES_GCM_IV_SIZE_BYTES {
            return None;
        }
        let (nonce, ciphertext) = ciphertext_iv.split_at(AES_GCM_IV_SIZE_BYTES);
        self.context.open(ciphertext, nonce, &[])
    }
}

/// `remoting::EcdhKeyExchange`.
pub struct EcdhKeyExchange<K> {
    /// `private_key_`: the ECDH private key.
    private_key: PrivateKey<K>,
    /// `public_key_bytes_`: the raw public key, for the exchange.
    public_key_bytes: Vec<u8>,
}

impl<K: Clone> EcdhKeyExchange<K> {
    /// `EcdhKeyExchange()`. Generates a P-384 key.
    pub fn new<L: KeyLibrary<Key = K>>(key_library: &L) -> Self {
        let private_key = PrivateKey::generate_ec_p384(key_library);
        let public_key_bytes = private_key.to_uncompressed_x962_point(key_library);
        Self {
            private_key,
            public_key_bytes,
        }
    }

    /// `PublicKeyBase64`: the public key, Base64 encoded.
    pub fn public_key_base64(&self) -> String {
        base64_encode(&self.public_key_bytes)
    }

    /// `public_key_bytes()`: the raw public key.
    pub fn public_key_bytes(&self) -> &[u8] {
        &self.public_key_bytes
    }

    /// `CreateAesGcmCrypter`. Derives the shared secret from the private key
    /// and `peer_public_key_bytes`, then the AES-GCM key with HKDF-SHA256.
    /// Returns `None` if the peer key is not a P-384 point.
    pub fn create_aes_gcm_crypter<'a, L, A>(
        &self,
        key_library: &L,
        aead_library: &'a A,
        primitives: &dyn Primitives,
        peer_public_key_bytes: &[u8],
    ) -> Option<AesGcmCrypter<'a, A>>
    where
        L: KeyLibrary<Key = K>,
        A: AeadLibrary,
    {
        let peer_public_key = PublicKey::from_ec_p384_point(key_library, peer_public_key_bytes)?;

        let mut shared_secret = [0_u8; ECDH_P384_SIZE_BYTES];
        ecdh_p384(
            key_library,
            &peer_public_key,
            &self.private_key,
            &mut shared_secret,
        );

        let mut derived_key = [0_u8; 32];
        hkdf(
            primitives,
            HashKind::Sha256,
            &shared_secret,
            /*salt=*/ &[],
            HKDF_INFO,
            &mut derived_key,
        );

        Some(AesGcmCrypter::new(aead_library, &derived_key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::{hmac, Alg, ReferencePrimitives};
    use crypto_s2::aead::{AeadLibrary, Algorithm as AeadAlgorithm};
    use crypto_s2::kem::Kem;
    use crypto_s2::keypair::{Algorithm as KeyAlgorithm, Curve, KeyId};
    use std::sync::atomic::{AtomicU64, Ordering};

    /// The modulus of the stand-in group: 2^61 - 1, a prime.
    const GROUP_MODULUS: u64 = (1 << 61) - 1;
    /// The generator of the stand-in group.
    const GROUP_GENERATOR: u64 = 3;
    /// The uncompressed point: 0x04, then X and Y, 48 bytes each.
    const POINT_LEN: usize = 1 + 48 + 48;
    /// The shared secret has 48 bytes; the value of the group takes the last 8.
    const TAG_LEN: usize = 16;

    /// Counts the keys that the fake generates, so that each one differs.
    static KEY_COUNTER: AtomicU64 = AtomicU64::new(1);

    /// `x^e mod GROUP_MODULUS`, by square and multiply.
    fn mod_pow(base: u64, mut exponent: u64) -> u64 {
        let mut result = 1_u128;
        let mut square = u128::from(base);
        let modulus = u128::from(GROUP_MODULUS);
        while exponent > 0 {
            if exponent & 1 == 1 {
                result = result * square % modulus;
            }
            square = square * square % modulus;
            exponent >>= 1;
        }
        result as u64
    }

    /// The stand-in for the P-384 key of `EVP_PKEY`. A key holds its private
    /// exponent when it was generated, and always its public value.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(super) struct FakeKey {
        private: Option<u64>,
        public: u64,
    }

    /// The stand-in P-384 key library. The key agreement is Diffie-Hellman in
    /// a 61-bit group, so both sides compute the same secret, as with ECDH.
    /// It is not P-384 and not secure; it only lets the tests of this crate
    /// run the exchange. Every other call of the library returns its failure
    /// value.
    #[derive(Debug, Default)]
    pub(super) struct FakeKeyLibrary;

    /// Encodes a public value as an uncompressed point: 0x04, then the value in
    /// the last 8 bytes of X, then zeros.
    fn encode_point(public: u64) -> Vec<u8> {
        let mut point = vec![0_u8; POINT_LEN];
        point[0] = 0x04;
        point[41..49].copy_from_slice(&public.to_be_bytes());
        point
    }

    /// Decodes a point of [`encode_point`]. Any other point is rejected.
    fn decode_point(point: &[u8]) -> Option<u64> {
        if point.len() != POINT_LEN || point[0] != 0x04 {
            return None;
        }
        if point[1..41].iter().any(|&byte| byte != 0) || point[49..].iter().any(|&byte| byte != 0) {
            return None;
        }
        let mut value = [0_u8; 8];
        value.copy_from_slice(&point[41..49]);
        let public = u64::from_be_bytes(value);
        (public > 1 && public < GROUP_MODULUS).then_some(public)
    }

    impl KeyLibrary for FakeKeyLibrary {
        type Key = FakeKey;

        fn key_id(&self, _key: &FakeKey) -> KeyId {
            KeyId::Ec
        }
        fn ec_curve(&self, _key: &FakeKey) -> Option<Curve> {
            Some(Curve::P384)
        }
        fn key_bits(&self, _key: &FakeKey) -> usize {
            384
        }
        fn key_size(&self, _key: &FakeKey) -> usize {
            POINT_LEN
        }
        fn ec_order_bits(&self, _curve: Curve) -> usize {
            384
        }
        fn generate_rsa(&self, _bits: usize) -> Option<FakeKey> {
            None
        }
        fn generate(&self, algorithm: KeyAlgorithm) -> Option<FakeKey> {
            if !matches!(algorithm, KeyAlgorithm::EcP384) {
                return None;
            }
            let counter = KEY_COUNTER.fetch_add(1, Ordering::Relaxed);
            let private = counter.wrapping_mul(0x9e37_79b9_7f4a_7c15) % (GROUP_MODULUS - 3) + 2;
            Some(FakeKey {
                private: Some(private),
                public: mod_pow(GROUP_GENERATOR, private),
            })
        }
        fn private_key_info_from_bytes(&self, _: &[u8], _: &[KeyAlgorithm]) -> Option<FakeKey> {
            None
        }
        fn subject_public_key_info_from_bytes(
            &self,
            _: &[u8],
            _: &[KeyAlgorithm],
        ) -> Option<FakeKey> {
            None
        }
        fn rsa_private_key_from_bytes(&self, _: &[u8]) -> Option<FakeKey> {
            None
        }
        fn parse_ec_p256_private_key(&self, _: &mut &[u8]) -> Option<FakeKey> {
            None
        }
        fn ec_private_scalar_from_bytes(&self, _: Curve, _: &[u8]) -> Option<FakeKey> {
            None
        }
        fn raw_private_key_from_bytes(&self, _: KeyAlgorithm, _: &[u8]) -> Option<FakeKey> {
            None
        }
        fn private_seed_from_bytes(&self, _: KeyAlgorithm, _: &[u8]) -> Option<FakeKey> {
            None
        }
        fn raw_public_key_from_bytes(&self, _: KeyAlgorithm, _: &[u8]) -> Option<FakeKey> {
            None
        }
        fn ec_uncompressed_point_from_bytes(&self, curve: Curve, point: &[u8]) -> Option<FakeKey> {
            if curve != Curve::P384 {
                return None;
            }
            decode_point(point).map(|public| FakeKey {
                private: None,
                public,
            })
        }
        fn ec_compressed_point_from_bytes(&self, _: Curve, _: &[u8]) -> Option<FakeKey> {
            None
        }
        fn rsa_public_key_from_components(&self, _: &[u8], _: &[u8]) -> Option<FakeKey> {
            None
        }
        fn copy_public_key(&self, key: &FakeKey) -> Option<FakeKey> {
            Some(FakeKey {
                private: None,
                public: key.public,
            })
        }
        fn marshal_private_key(&self, _: &FakeKey) -> Option<Vec<u8>> {
            None
        }
        fn marshal_public_key(&self, _: &FakeKey) -> Option<Vec<u8>> {
            None
        }
        fn marshal_rsa_private_key(&self, _: &FakeKey) -> Option<Vec<u8>> {
            None
        }
        fn marshal_ec_p256_private_key(&self, _: &FakeKey) -> Option<Vec<u8>> {
            None
        }
        fn marshal_ec_private_scalar(&self, _: &FakeKey) -> Option<Vec<u8>> {
            None
        }
        fn marshal_ec_uncompressed_point(&self, key: &FakeKey) -> Option<Vec<u8>> {
            Some(encode_point(key.public))
        }
        fn raw_private_key(&self, _: &FakeKey) -> Option<Vec<u8>> {
            None
        }
        fn raw_public_key(&self, _: &FakeKey) -> Option<Vec<u8>> {
            None
        }
        fn private_seed(&self, _: &FakeKey) -> Option<Vec<u8>> {
            None
        }
        fn rsa_exponent(&self, _: &FakeKey) -> Vec<u8> {
            Vec::new()
        }
        fn rsa_modulus(&self, _: &FakeKey) -> Vec<u8> {
            Vec::new()
        }
        fn ecdh(&self, ours: &FakeKey, theirs: &FakeKey, out: &mut [u8]) -> bool {
            let Some(private) = ours.private else {
                return false;
            };
            out.fill(0);
            let shared = mod_pow(theirs.public, private);
            let Some(tail) = out
                .len()
                .checked_sub(8)
                .and_then(|start| out.get_mut(start..))
            else {
                return false;
            };
            tail.copy_from_slice(&shared.to_be_bytes());
            true
        }
        fn x25519(&self, _: &mut [u8; 32], _: &[u8; 32], _: &[u8; 32]) -> bool {
            false
        }
        fn rsa_oaep_sha1_encrypt(&self, _: &FakeKey, _: &[u8]) -> Option<Vec<u8>> {
            None
        }
        fn rsa_oaep_sha1_decrypt(&self, _: &FakeKey, _: &[u8]) -> Option<Vec<u8>> {
            None
        }
        fn kem_secret_len(&self, _: Kem) -> usize {
            0
        }
        fn kem_ciphertext_len(&self, _: Kem) -> usize {
            0
        }
        fn kem_decapsulate(&self, _: Kem, _: &FakeKey, _: &[u8], _: &mut [u8]) -> bool {
            false
        }
        fn kem_encapsulate(&self, _: Kem, _: &FakeKey, _: &mut [u8], _: &mut [u8]) -> bool {
            false
        }
        fn ecdsa_sig_from_der(&self, _: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
            None
        }
        fn ecdsa_sig_to_der(&self, _: &[u8], _: &[u8]) -> Option<Vec<u8>> {
            None
        }
    }

    /// The stand-in AEAD. The stream is HMAC-SHA-256 over the nonce and a block
    /// counter, and the tag is HMAC-SHA-256 over the nonce, the additional data
    /// and the ciphertext, truncated to 16 bytes. It has the shape of AES-GCM
    /// (nonce, tag at the end), and it detects a changed ciphertext, but it is
    /// not AES-GCM.
    pub(super) struct FakeAead;

    /// XORs `input` with the stream of `key` and `nonce`.
    fn keystream_xor(key: &[u8], nonce: &[u8], input: &[u8]) -> Vec<u8> {
        let mut output = Vec::with_capacity(input.len());
        for (block_index, chunk) in input.chunks(32).enumerate() {
            let mut message = nonce.to_vec();
            message.extend_from_slice(&(block_index as u64).to_be_bytes());
            let block = hmac(Alg::Sha256, key, &message);
            output.extend(chunk.iter().zip(block).map(|(byte, pad)| byte ^ pad));
        }
        output
    }

    /// The tag over the nonce, the additional data and the ciphertext.
    fn tag(key: &[u8], nonce: &[u8], additional_data: &[u8], ciphertext: &[u8]) -> Vec<u8> {
        let mut message = nonce.to_vec();
        message.extend_from_slice(&(additional_data.len() as u64).to_be_bytes());
        message.extend_from_slice(additional_data);
        message.extend_from_slice(ciphertext);
        let mut mac = hmac(Alg::Sha256, key, &message);
        mac.truncate(TAG_LEN);
        mac
    }

    impl AeadLibrary for FakeAead {
        type Context = Vec<u8>;

        fn key_length(&self, _: AeadAlgorithm) -> usize {
            32
        }
        fn nonce_length(&self, _: AeadAlgorithm) -> usize {
            12
        }
        fn max_overhead(&self, _: AeadAlgorithm) -> usize {
            TAG_LEN
        }
        fn init(&self, _: AeadAlgorithm, key: &[u8]) -> Option<Vec<u8>> {
            Some(key.to_vec())
        }
        fn seal(
            &self,
            key: &Vec<u8>,
            nonce: &[u8],
            plaintext: &[u8],
            additional_data: &[u8],
        ) -> Option<Vec<u8>> {
            let mut ciphertext = keystream_xor(key, nonce, plaintext);
            let mac = tag(key, nonce, additional_data, &ciphertext);
            ciphertext.extend_from_slice(&mac);
            Some(ciphertext)
        }
        fn open(
            &self,
            key: &Vec<u8>,
            nonce: &[u8],
            ciphertext: &[u8],
            additional_data: &[u8],
        ) -> Option<Vec<u8>> {
            let body_len = ciphertext.len().checked_sub(TAG_LEN)?;
            let (body, received_tag) = ciphertext.split_at(body_len);
            if tag(key, nonce, additional_data, body) != received_tag {
                return None;
            }
            Some(keystream_xor(key, nonce, body))
        }
    }

    /// A random source that counts, so that each nonce differs.
    struct CountingRandom(std::cell::Cell<u8>);

    impl SecureRandom for CountingRandom {
        fn fill(&self, out: &mut [u8]) {
            for byte in out {
                let value = self.0.get();
                self.0.set(value.wrapping_add(1));
                *byte = value;
            }
        }
    }

    fn make_crypter_pair<'a>(
        lib: &FakeKeyLibrary,
        aead: &'a FakeAead,
        primitives: &ReferencePrimitives,
    ) -> (
        EcdhKeyExchange<FakeKey>,
        EcdhKeyExchange<FakeKey>,
        AesGcmCrypter<'a, FakeAead>,
        AesGcmCrypter<'a, FakeAead>,
    ) {
        let key_exchange_1 = EcdhKeyExchange::new(lib);
        let key_exchange_2 = EcdhKeyExchange::new(lib);
        let crypter_1 = key_exchange_1
            .create_aes_gcm_crypter(lib, aead, primitives, key_exchange_2.public_key_bytes())
            .expect("the peer key is valid");
        let crypter_2 = key_exchange_2
            .create_aes_gcm_crypter(lib, aead, primitives, key_exchange_1.public_key_bytes())
            .expect("the peer key is valid");
        (key_exchange_1, key_exchange_2, crypter_1, crypter_2)
    }

    #[test]
    fn encrypt_and_decrypt() {
        let lib = FakeKeyLibrary;
        let aead = FakeAead;
        let primitives = ReferencePrimitives;
        let rng = CountingRandom(std::cell::Cell::new(0));
        let (_, _, host_crypter, client_crypter) = make_crypter_pair(&lib, &aead, &primitives);
        let message = "Hello, World!";
        let ciphertext = host_crypter
            .encrypt(&rng, message.as_bytes())
            .expect("the message encrypts");
        let plaintext = client_crypter
            .decrypt(&ciphertext)
            .expect("the message decrypts");
        assert_eq!(String::from_utf8_lossy(&plaintext), message);
    }

    #[test]
    fn decrypt_fails_with_wrong_crypter() {
        let lib = FakeKeyLibrary;
        let aead = FakeAead;
        let primitives = ReferencePrimitives;
        let rng = CountingRandom(std::cell::Cell::new(0));
        let key_exchange_1 = EcdhKeyExchange::new(&lib);
        let key_exchange_2 = EcdhKeyExchange::new(&lib);
        let key_exchange_3 = EcdhKeyExchange::new(&lib);

        let crypter1 = key_exchange_1.create_aes_gcm_crypter(
            &lib,
            &aead,
            &primitives,
            key_exchange_2.public_key_bytes(),
        );
        assert!(crypter1.is_some());
        let crypter3 = key_exchange_3.create_aes_gcm_crypter(
            &lib,
            &aead,
            &primitives,
            key_exchange_2.public_key_bytes(),
        );
        assert!(crypter3.is_some());
        let (Some(crypter1), Some(crypter3)) = (crypter1, crypter3) else {
            return;
        };

        let message = "Hello, World!";
        let ciphertext = crypter1
            .encrypt(&rng, message.as_bytes())
            .expect("the message encrypts");
        // Decryption fails, as crypter3 used a different key pair.
        assert!(crypter3.decrypt(&ciphertext).is_none());
    }

    #[test]
    fn create_aes_gcm_crypter_fails_with_invalid_peer_key() {
        let lib = FakeKeyLibrary;
        let aead = FakeAead;
        let primitives = ReferencePrimitives;
        let key_exchange = EcdhKeyExchange::new(&lib);
        let invalid_key = vec![0_u8; 32];
        assert!(key_exchange
            .create_aes_gcm_crypter(&lib, &aead, &primitives, &invalid_key)
            .is_none());
    }

    #[test]
    fn decrypt_fails_with_truncated_ciphertext() {
        let lib = FakeKeyLibrary;
        let aead = FakeAead;
        let primitives = ReferencePrimitives;
        let (_, _, _, client_crypter) = make_crypter_pair(&lib, &aead, &primitives);
        // The IV is 12 bytes, so anything less than that is invalid.
        let truncated_ciphertext = vec![0_u8; 11];
        assert!(client_crypter.decrypt(&truncated_ciphertext).is_none());
    }

    #[test]
    fn decrypt_fails_with_tampered_ciphertext() {
        let lib = FakeKeyLibrary;
        let aead = FakeAead;
        let primitives = ReferencePrimitives;
        let rng = CountingRandom(std::cell::Cell::new(0));
        let (_, _, host_crypter, client_crypter) = make_crypter_pair(&lib, &aead, &primitives);
        let message = "Hello, World!";
        let mut ciphertext = host_crypter
            .encrypt(&rng, message.as_bytes())
            .expect("the message encrypts");
        // Flip a bit of the last byte.
        if let Some(last) = ciphertext.last_mut() {
            *last ^= 1;
        }
        assert!(client_crypter.decrypt(&ciphertext).is_none());
    }

    #[test]
    fn encrypt_and_decrypt_empty_message() {
        let lib = FakeKeyLibrary;
        let aead = FakeAead;
        let primitives = ReferencePrimitives;
        let rng = CountingRandom(std::cell::Cell::new(0));
        let (_, _, host_crypter, client_crypter) = make_crypter_pair(&lib, &aead, &primitives);
        let message = "";
        let ciphertext = host_crypter
            .encrypt(&rng, message.as_bytes())
            .expect("the message encrypts");
        let plaintext = client_crypter
            .decrypt(&ciphertext)
            .expect("the message decrypts");
        assert_eq!(plaintext.len(), 0);
        assert_eq!(String::from_utf8_lossy(&plaintext), message);
    }

    #[test]
    fn public_key_base64_returns_valid_base64() {
        let lib = FakeKeyLibrary;
        let key_exchange = EcdhKeyExchange::new(&lib);
        let public_key = key_exchange.public_key_base64();
        assert!(!public_key.is_empty());
        let decoded_key =
            chromium_base::strings::base64_decode(&public_key).expect("the key is Base64");
        assert_eq!(decoded_key, key_exchange.public_key_bytes());
    }
}
