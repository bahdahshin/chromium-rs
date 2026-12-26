// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/pin_internal.cc`: the two PIN/UV Auth Protocols, one and
//! two, which are the implementations of [`Protocol`]. The interface and the
//! subcommands are in `device_fido_s3::pin_internal`.
//!
//! The C++ file calls BoringSSL for AES-CBC without padding, for the random
//! bytes and for the key agreement. Here the hashes, the HMAC and the HKDF come
//! from [`Primitives`], the key agreement from `crypto_s2::kex`, and the random
//! bytes from [`SecureRandom`]. AES-CBC without padding is not in
//! `Primitives`, which pads, so it is the trait [`RawAesCbc`].
//!
//! The C++ `DCHECK`s on the lengths of the keys are `debug_assert!`s. For
//! an input that is too short, the port returns an empty result, since the input
//! can come from a device.

use crypto_s1::hash::HashKind;
use crypto_s1::primitives::Primitives;
use crypto_s1::secure_util::secure_mem_equal;
use crypto_s2::keypair::{KeyLibrary, PrivateKey, PublicKey};
use device_fido_s1::fido_constants::{PinUvAuthProtocol, P256_X962_LENGTH};
use device_fido_s3::pin::KeyAgreementResponse;
use device_fido_s3::pin_internal::{Protocol, ProtocolVersions};
use third_party_api::crypto::SecureRandom;

/// `ProtocolV1::kSharedKeySize`.
const SHARED_KEY_SIZE: usize = 32;
/// `ProtocolV1::kSignatureSize`.
const V1_SIGNATURE_SIZE: usize = 16;
/// `ProtocolV2::kAESKeyLength`.
const AES_KEY_LENGTH: usize = 32;
/// `ProtocolV2::kHMACKeyLength`.
const HMAC_KEY_LENGTH: usize = 32;
/// `ProtocolV2::kSharedKeyLength`.
const V2_SHARED_KEY_LENGTH: usize = AES_KEY_LENGTH + HMAC_KEY_LENGTH;
/// `ProtocolV2::kPINUVAuthTokenLength`.
const PIN_UV_AUTH_TOKEN_LENGTH: usize = 32;
/// `crypto::hash::kSha256Size`.
const SHA256_SIZE: usize = 32;
/// The AES block size, `AES_BLOCK_SIZE` of BoringSSL. It is not in the source
/// tree, so it was not compared with it.
const AES_BLOCK_SIZE: usize = 16;

/// AES-CBC with a 256-bit key and no padding. The C++ calls BoringSSL's
/// `EVP_aes_256_cbc` with `EVP_CIPHER_CTX_set_padding(0)`. The caller supplies
/// this. The length of `plaintext` and `ciphertext` is a multiple of the block
/// size, and `iv` is 16 bytes.
pub trait RawAesCbc {
    /// Encrypts `plaintext` under `key` and `iv`, without padding.
    fn encrypt(&self, key: &[u8], iv: &[u8; AES_BLOCK_SIZE], plaintext: &[u8]) -> Vec<u8>;

    /// Decrypts `ciphertext` under `key` and `iv`, without padding.
    fn decrypt(&self, key: &[u8], iv: &[u8; AES_BLOCK_SIZE], ciphertext: &[u8]) -> Vec<u8>;
}

/// The library and the primitives that the protocols use.
pub struct PinCrypto<'a, L: KeyLibrary> {
    /// The key library, for key generation and key agreement.
    pub lib: &'a L,
    /// The hashes, the HMAC and the HKDF.
    pub primitives: &'a dyn Primitives,
    /// AES-CBC without padding.
    pub aes: &'a dyn RawAesCbc,
    /// The random bytes of the IVs.
    pub random: &'a dyn SecureRandom,
}

impl<L: KeyLibrary> Clone for PinCrypto<'_, L> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<L: KeyLibrary> Copy for PinCrypto<'_, L> {}

/// `SHA-256` of `data`, with the primitives.
fn sha256(primitives: &dyn Primitives, data: &[u8]) -> Vec<u8> {
    let mut hash = primitives.hash_start(HashKind::Sha256);
    hash.update(data);
    hash.finish()
}

/// `crypto::hmac::SignSha256(key, data)`.
fn hmac_sha256(primitives: &dyn Primitives, key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut hmac = primitives.hmac_start(HashKind::Sha256, key);
    hmac.update(data);
    hmac.finish()
}

/// `Protocol::Encapsulate()`, shared by both protocols. It makes a key pair,
/// derives the shared key with `calculate_shared_key`, and returns the public
/// point. The C++ version calls `CalculateSharedKey` virtually, so each
/// protocol passes its own.
fn encapsulate<L: KeyLibrary>(
    crypto: &PinCrypto<'_, L>,
    peers_key: &KeyAgreementResponse<L::Key>,
    out_shared_key: &mut Vec<u8>,
    calculate_shared_key: impl Fn(PrivateKey<L::Key>, PublicKey<L::Key>) -> Vec<u8>,
) -> [u8; P256_X962_LENGTH]
where
    L::Key: Clone,
{
    let key = PrivateKey::generate_ec_p256(crypto.lib);
    *out_shared_key = calculate_shared_key(key.clone(), peers_key.key.clone());

    let point = key.to_uncompressed_x962_point(crypto.lib);
    let mut x962 = [0u8; P256_X962_LENGTH];
    // The point of a P-256 key is always 65 bytes, as the C++ CHECK requires.
    x962.copy_from_slice(&point);
    x962
}

/// `ProtocolV1`: CTAP2.1 PIN/UV Auth Protocol One (6.5.10).
pub struct ProtocolV1<'a, L: KeyLibrary> {
    crypto: PinCrypto<'a, L>,
}

impl<'a, L: KeyLibrary> ProtocolV1<'a, L> {
    /// Makes the protocol from its library and primitives.
    pub fn new(crypto: PinCrypto<'a, L>) -> Self {
        Self { crypto }
    }
}

impl<L: KeyLibrary> ProtocolV1<'_, L>
where
    L::Key: Clone,
{
    /// `ProtocolV1::CalculateSharedKey()`: SHA-256 of the ECDH secret.
    fn shared_key(&self, ours: PrivateKey<L::Key>, theirs: PublicKey<L::Key>) -> Vec<u8> {
        let mut shared_value = [0u8; 32];
        crypto_s2::kex::ecdh_p256(self.crypto.lib, &theirs, &ours, &mut shared_value);
        sha256(self.crypto.primitives, &shared_value)
    }
}

impl<L: KeyLibrary> Protocol<L::Key> for ProtocolV1<'_, L>
where
    L::Key: Clone,
{
    fn encapsulate(
        &self,
        peers_key: &KeyAgreementResponse<L::Key>,
        out_shared_key: &mut Vec<u8>,
    ) -> [u8; P256_X962_LENGTH] {
        encapsulate(&self.crypto, peers_key, out_shared_key, |ours, theirs| {
            self.shared_key(ours, theirs)
        })
    }

    fn encrypt(&self, shared_key: &[u8], plaintext: &[u8]) -> Vec<u8> {
        debug_assert_eq!(plaintext.len() % AES_BLOCK_SIZE, 0);
        debug_assert_eq!(shared_key.len(), SHARED_KEY_SIZE);
        self.crypto
            .aes
            .encrypt(shared_key, &[0u8; AES_BLOCK_SIZE], plaintext)
    }

    fn decrypt(&self, shared_key: &[u8], ciphertext: &[u8]) -> Vec<u8> {
        debug_assert_eq!(ciphertext.len() % AES_BLOCK_SIZE, 0);
        debug_assert_eq!(shared_key.len(), SHARED_KEY_SIZE);
        self.crypto
            .aes
            .decrypt(shared_key, &[0u8; AES_BLOCK_SIZE], ciphertext)
    }

    /// The HMAC of `data`, truncated to 16 bytes. `key` may be the shared secret
    /// or a PIN/UV Auth Token.
    fn authenticate(&self, key: &[u8], data: &[u8]) -> Vec<u8> {
        debug_assert_eq!(key.len() % AES_BLOCK_SIZE, 0);
        let mut signature = hmac_sha256(self.crypto.primitives, key, data);
        signature.truncate(V1_SIGNATURE_SIZE);
        signature
    }

    fn verify(&self, key: &[u8], data: &[u8], signature: &[u8]) -> bool {
        if signature.len() != V1_SIGNATURE_SIZE {
            return false;
        }
        let computed_signature = self.authenticate(key, data);
        secure_mem_equal(signature, &computed_signature)
    }

    fn calculate_shared_key(&self, ours: PrivateKey<L::Key>, theirs: PublicKey<L::Key>) -> Vec<u8> {
        self.shared_key(ours, theirs)
    }
}

/// `ProtocolV2`: CTAP2.1 PIN/UV Auth Protocol Two (6.5.11). It inherits
/// `Encapsulate` from [`ProtocolV1`], and overrides the other operations.
pub struct ProtocolV2<'a, L: KeyLibrary> {
    crypto: PinCrypto<'a, L>,
}

impl<'a, L: KeyLibrary> ProtocolV2<'a, L> {
    /// Makes the protocol from its library and primitives.
    pub fn new(crypto: PinCrypto<'a, L>) -> Self {
        Self { crypto }
    }
}

/// `ProtocolV2::GetHMACSubKey()`: the first 32 bytes of the shared key.
fn hmac_sub_key(shared_key: &[u8]) -> &[u8] {
    debug_assert_eq!(shared_key.len(), V2_SHARED_KEY_LENGTH);
    shared_key.get(..HMAC_KEY_LENGTH).unwrap_or_default()
}

/// `ProtocolV2::GetAESSubKey()`: the last 32 bytes of the shared key.
fn aes_sub_key(shared_key: &[u8]) -> &[u8] {
    debug_assert_eq!(shared_key.len(), V2_SHARED_KEY_LENGTH);
    shared_key.get(HMAC_KEY_LENGTH..).unwrap_or_default()
}

impl<L: KeyLibrary> ProtocolV2<'_, L>
where
    L::Key: Clone,
{
    /// `ProtocolV2::CalculateSharedKey()`: the HMAC key and the AES key, by HKDF
    /// of the ECDH secret.
    fn shared_key(&self, ours: PrivateKey<L::Key>, theirs: PublicKey<L::Key>) -> Vec<u8> {
        let mut shared_value = [0u8; 32];
        crypto_s2::kex::ecdh_p256(self.crypto.lib, &theirs, &ours, &mut shared_value);

        let mut shared_key = vec![0u8; V2_SHARED_KEY_LENGTH];
        let (hmac_key, aes_key) = shared_key.split_at_mut(SHA256_SIZE);
        let hkdf_ok_hmac = self.crypto.primitives.hkdf(
            HashKind::Sha256,
            &shared_value,
            &[],
            b"CTAP2 HMAC key",
            hmac_key,
        );
        let hkdf_ok_aes = self.crypto.primitives.hkdf(
            HashKind::Sha256,
            &shared_value,
            &[],
            b"CTAP2 AES key",
            aes_key,
        );
        assert!(hkdf_ok_hmac && hkdf_ok_aes, "HKDF failed");
        shared_key
    }
}

impl<L: KeyLibrary> Protocol<L::Key> for ProtocolV2<'_, L>
where
    L::Key: Clone,
{
    fn encapsulate(
        &self,
        peers_key: &KeyAgreementResponse<L::Key>,
        out_shared_key: &mut Vec<u8>,
    ) -> [u8; P256_X962_LENGTH] {
        encapsulate(&self.crypto, peers_key, out_shared_key, |ours, theirs| {
            self.shared_key(ours, theirs)
        })
    }

    /// Encrypts `plaintext` with a random IV, and returns the IV followed by the
    /// ciphertext.
    fn encrypt(&self, shared_key: &[u8], plaintext: &[u8]) -> Vec<u8> {
        debug_assert_eq!(plaintext.len() % AES_BLOCK_SIZE, 0);
        let aes_key = aes_sub_key(shared_key);

        let mut iv = [0u8; AES_BLOCK_SIZE];
        self.crypto.random.fill(&mut iv);
        let ciphertext = self.crypto.aes.encrypt(aes_key, &iv, plaintext);

        let mut result = Vec::with_capacity(AES_BLOCK_SIZE + ciphertext.len());
        result.extend_from_slice(&iv);
        result.extend_from_slice(&ciphertext);
        result
    }

    /// Decrypts `input`, which is the IV followed by the ciphertext. The C++
    /// `CHECK` on the IV's length is an empty result here.
    fn decrypt(&self, shared_key: &[u8], input: &[u8]) -> Vec<u8> {
        debug_assert_eq!(input.len() % AES_BLOCK_SIZE, 0);
        let aes_key = aes_sub_key(shared_key);
        let Some((iv, ciphertext)) = input.split_first_chunk::<AES_BLOCK_SIZE>() else {
            return Vec::new();
        };
        self.crypto.aes.decrypt(aes_key, iv, ciphertext)
    }

    /// The HMAC of `data` with the HMAC key, or with a PIN/UV Auth Token of 32
    /// bytes. Other key sizes are not valid, and give an empty result.
    fn authenticate(&self, key: &[u8], data: &[u8]) -> Vec<u8> {
        let hmac_key = if key.len() == V2_SHARED_KEY_LENGTH {
            hmac_sub_key(key)
        } else if key.len() == PIN_UV_AUTH_TOKEN_LENGTH {
            key
        } else {
            debug_assert!(false, "invalid PIN/UV Auth key length");
            return Vec::new();
        };
        hmac_sha256(self.crypto.primitives, hmac_key, data)
    }

    fn verify(&self, key: &[u8], data: &[u8], signature: &[u8]) -> bool {
        if signature.len() != SHA256_SIZE {
            return false;
        }
        let computed_signature = self.authenticate(key, data);
        if computed_signature.len() != SHA256_SIZE {
            return false;
        }
        secure_mem_equal(signature, &computed_signature)
    }

    fn calculate_shared_key(&self, ours: PrivateKey<L::Key>, theirs: PublicKey<L::Key>) -> Vec<u8> {
        self.shared_key(ours, theirs)
    }
}

/// `pin::ProtocolVersion()`: the two protocol implementations, which are
/// [`ProtocolV1`] and [`ProtocolV2`].
pub struct PinProtocols<'a, L: KeyLibrary> {
    v1: ProtocolV1<'a, L>,
    v2: ProtocolV2<'a, L>,
}

impl<'a, L: KeyLibrary> PinProtocols<'a, L> {
    /// Makes both protocols from the same library and primitives.
    pub fn new(crypto: PinCrypto<'a, L>) -> Self {
        Self {
            v1: ProtocolV1::new(crypto),
            v2: ProtocolV2::new(crypto),
        }
    }
}

impl<L: KeyLibrary> ProtocolVersions<L::Key> for PinProtocols<'_, L>
where
    L::Key: Clone,
{
    fn protocol_version(&self, protocol: PinUvAuthProtocol) -> &dyn Protocol<L::Key> {
        match protocol {
            PinUvAuthProtocol::V1 => &self.v1,
            PinUvAuthProtocol::V2 => &self.v2,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use crypto_s1::reference::ReferencePrimitives;
    use crypto_s2::kem::Kem;
    use crypto_s2::keypair::{Algorithm, Curve, KeyId, KeyLibrary};

    use super::*;

    /// A key library for these tests. The protocols take one as a type, but
    /// these tests make no keys, so every method gives its failure value.
    struct NoKeys;

    impl KeyLibrary for NoKeys {
        type Key = ();

        fn key_id(&self, _key: &()) -> KeyId {
            KeyId::Other
        }
        fn ec_curve(&self, _key: &()) -> Option<Curve> {
            None
        }
        fn key_bits(&self, _key: &()) -> usize {
            0
        }
        fn key_size(&self, _key: &()) -> usize {
            0
        }
        fn ec_order_bits(&self, _curve: Curve) -> usize {
            0
        }
        fn generate_rsa(&self, _bits: usize) -> Option<()> {
            None
        }
        fn generate(&self, _algorithm: Algorithm) -> Option<()> {
            None
        }
        fn private_key_info_from_bytes(
            &self,
            _input: &[u8],
            _algorithms: &[Algorithm],
        ) -> Option<()> {
            None
        }
        fn subject_public_key_info_from_bytes(
            &self,
            _input: &[u8],
            _algorithms: &[Algorithm],
        ) -> Option<()> {
            None
        }
        fn rsa_private_key_from_bytes(&self, _input: &[u8]) -> Option<()> {
            None
        }
        fn parse_ec_p256_private_key(&self, _input: &mut &[u8]) -> Option<()> {
            None
        }
        fn ec_private_scalar_from_bytes(&self, _curve: Curve, _scalar: &[u8]) -> Option<()> {
            None
        }
        fn raw_private_key_from_bytes(&self, _algorithm: Algorithm, _raw: &[u8]) -> Option<()> {
            None
        }
        fn private_seed_from_bytes(&self, _algorithm: Algorithm, _seed: &[u8]) -> Option<()> {
            None
        }
        fn raw_public_key_from_bytes(&self, _algorithm: Algorithm, _raw: &[u8]) -> Option<()> {
            None
        }
        fn ec_uncompressed_point_from_bytes(&self, _curve: Curve, _point: &[u8]) -> Option<()> {
            None
        }
        fn ec_compressed_point_from_bytes(&self, _curve: Curve, _point: &[u8]) -> Option<()> {
            None
        }
        fn rsa_public_key_from_components(&self, _n: &[u8], _e: &[u8]) -> Option<()> {
            None
        }
        fn copy_public_key(&self, _key: &()) -> Option<()> {
            None
        }
        fn marshal_private_key(&self, _key: &()) -> Option<Vec<u8>> {
            None
        }
        fn marshal_public_key(&self, _key: &()) -> Option<Vec<u8>> {
            None
        }
        fn marshal_rsa_private_key(&self, _key: &()) -> Option<Vec<u8>> {
            None
        }
        fn marshal_ec_p256_private_key(&self, _key: &()) -> Option<Vec<u8>> {
            None
        }
        fn marshal_ec_private_scalar(&self, _key: &()) -> Option<Vec<u8>> {
            None
        }
        fn marshal_ec_uncompressed_point(&self, _key: &()) -> Option<Vec<u8>> {
            None
        }
        fn raw_private_key(&self, _key: &()) -> Option<Vec<u8>> {
            None
        }
        fn raw_public_key(&self, _key: &()) -> Option<Vec<u8>> {
            None
        }
        fn private_seed(&self, _key: &()) -> Option<Vec<u8>> {
            None
        }
        fn rsa_exponent(&self, _key: &()) -> Vec<u8> {
            Vec::new()
        }
        fn rsa_modulus(&self, _key: &()) -> Vec<u8> {
            Vec::new()
        }
        fn ecdh(&self, _ours: &(), _theirs: &(), _out: &mut [u8]) -> bool {
            false
        }
        fn x25519(&self, _out: &mut [u8; 32], _private_key: &[u8; 32], _peer: &[u8; 32]) -> bool {
            false
        }
        fn rsa_oaep_sha1_encrypt(&self, _key: &(), _plaintext: &[u8]) -> Option<Vec<u8>> {
            None
        }
        fn rsa_oaep_sha1_decrypt(&self, _key: &(), _ciphertext: &[u8]) -> Option<Vec<u8>> {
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
            _key: &(),
            _ciphertext: &[u8],
            _secret: &mut [u8],
        ) -> bool {
            false
        }
        fn kem_encapsulate(
            &self,
            _kem: Kem,
            _key: &(),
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

    /// A random source that counts up. It is not random, and the tests do not
    /// need it to be.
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

    /// AES-256-CBC without padding, from the padded primitive of the reference
    /// crate. The first blocks of a padded encryption are the unpadded blocks.
    /// For a decryption, a block that decrypts to the padding is appended: its
    /// plaintext is the padding XOR the last block, so the padded decryption of
    /// the extended input has the unpadded plaintext in front of the padding.
    struct TestRawAes;

    impl RawAesCbc for TestRawAes {
        fn encrypt(&self, key: &[u8], iv: &[u8; AES_BLOCK_SIZE], plaintext: &[u8]) -> Vec<u8> {
            let mut out = ReferencePrimitives.aes_cbc_encrypt(key, iv, plaintext);
            out.truncate(plaintext.len());
            out
        }

        fn decrypt(&self, key: &[u8], iv: &[u8; AES_BLOCK_SIZE], ciphertext: &[u8]) -> Vec<u8> {
            let Some(last) = ciphertext
                .len()
                .checked_sub(AES_BLOCK_SIZE)
                .and_then(|start| ciphertext.get(start..))
            else {
                return Vec::new();
            };
            let padding_xor_last: Vec<u8> = last.iter().map(|byte| byte ^ 0x10).collect();
            let block =
                ReferencePrimitives.aes_cbc_encrypt(key, &[0u8; AES_BLOCK_SIZE], &padding_xor_last);
            let mut extended = ciphertext.to_vec();
            extended.extend_from_slice(&block[..AES_BLOCK_SIZE]);
            ReferencePrimitives
                .aes_cbc_decrypt(key, iv, &extended)
                .unwrap_or_default()
        }
    }

    /// The plaintext of the C++ `EncryptDecrypt` test, with its NUL byte.
    const PLAINTEXT: &[u8] = b"pinprotocoltestpinprotocoltest_\0";
    /// The message of the C++ `AuthenticateVerify` test, with its NUL byte.
    const MESSAGE: &[u8] = b"pin protocol test\0";

    /// A shared key of `len` bytes. The C++ tests take it from `Encapsulate`,
    /// which makes a P-256 key. These tests give it directly.
    fn shared_key(len: usize) -> Vec<u8> {
        (1..=len).map(|i| u8::try_from(i).unwrap_or(0)).collect()
    }

    /// Runs `run` with the crypto of the tests.
    fn with_crypto<R>(run: impl FnOnce(PinCrypto<'_, NoKeys>) -> R) -> R {
        let lib = NoKeys;
        let random = CountingRandom(Cell::new(0));
        run(PinCrypto {
            lib: &lib,
            primitives: &ReferencePrimitives,
            aes: &TestRawAes,
            random: &random,
        })
    }

    /// The C++ `EncryptDecrypt` test: the ciphertext is not empty, and it
    /// decrypts to the plaintext.
    fn encrypt_decrypt<P: Protocol<()>>(protocol: &P, key: &[u8], ciphertext_len: usize) {
        let ciphertext = protocol.encrypt(key, PLAINTEXT);
        assert_eq!(ciphertext.len(), ciphertext_len);
        assert_eq!(protocol.decrypt(key, &ciphertext), PLAINTEXT);
    }

    /// The C++ `AuthenticateVerify` test: the MAC verifies, and a changed MAC
    /// does not.
    fn authenticate_verify<P: Protocol<()>>(protocol: &P, key: &[u8], mac_len: usize) {
        let mac = protocol.authenticate(key, MESSAGE);
        assert_eq!(mac.len(), mac_len);
        assert!(protocol.verify(key, MESSAGE, &mac));
        let mut changed = mac;
        changed[0] ^= 1;
        assert!(!protocol.verify(key, MESSAGE, &changed));
    }

    #[test]
    fn v1_encrypt_decrypt() {
        with_crypto(|crypto| {
            encrypt_decrypt(
                &ProtocolV1::new(crypto),
                &shared_key(SHARED_KEY_SIZE),
                PLAINTEXT.len(),
            );
        });
    }

    #[test]
    fn v2_encrypt_decrypt() {
        with_crypto(|crypto| {
            encrypt_decrypt(
                &ProtocolV2::new(crypto),
                &shared_key(V2_SHARED_KEY_LENGTH),
                AES_BLOCK_SIZE + PLAINTEXT.len(),
            );
        });
    }

    #[test]
    fn v1_authenticate_verify() {
        with_crypto(|crypto| {
            authenticate_verify(
                &ProtocolV1::new(crypto),
                &shared_key(SHARED_KEY_SIZE),
                V1_SIGNATURE_SIZE,
            );
        });
    }

    #[test]
    fn v2_authenticate_verify() {
        with_crypto(|crypto| {
            authenticate_verify(
                &ProtocolV2::new(crypto),
                &shared_key(V2_SHARED_KEY_LENGTH),
                SHA256_SIZE,
            );
        });
    }

    #[test]
    fn v2_authenticate_with_a_token_uses_the_key_itself() {
        // A PIN/UV Auth Token is the HMAC key. The shared key's HMAC key is its
        // first 32 bytes, so both give the same MAC.
        with_crypto(|crypto| {
            let protocol = ProtocolV2::new(crypto);
            let key = shared_key(V2_SHARED_KEY_LENGTH);
            let token = &key[..HMAC_KEY_LENGTH];
            assert_eq!(
                protocol.authenticate(token, MESSAGE),
                protocol.authenticate(&key, MESSAGE)
            );
        });
    }
}
