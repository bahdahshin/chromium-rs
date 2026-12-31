// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/cable/noise.{h,cc}`: the symmetric state of the Noise
//! protocol for the caBLE handshake.
//!
//! The hash, HKDF and P-256 operations come from `device_fido_cable_3::traits::
//! Crypto`, so this module has no crypto of its own.
//!
//! `EncryptAndHash` and `DecryptAndHash` seal and open with the transcript hash
//! as the associated data. They take the AEAD library as a parameter, the
//! `crypto::aead` trait of `crypto-s2`, because `Crypto::aes256_gcm_seal` takes
//! no associated data.
//!
//! Differences from the C++:
//! - `device::Noise` is not the `NoiseState` trait of `device-fido-cable-3`,
//!   because that trait has no way to carry the `Crypto` implementation and
//!   `NoiseState` requires the AEAD methods. `Noise` is an inherent type.
//! - `Init` takes a name that fits in 32 bytes, as the C++ `CHECK` requires.
//!   A longer name is cut to 32 bytes here, and all names of this protocol
//!   are shorter.

use crypto_s2::aead::{open, seal, AeadLibrary, Algorithm};
use device_fido_cable_3::constants::P256_X962_LENGTH;
use device_fido_cable_3::traits::{Crypto, NoiseHandshakeType};

/// `device::Noise`.
pub struct Noise<'a, C: Crypto> {
    crypto: &'a C,
    /// `chaining_key_`.
    chaining_key: [u8; 32],
    /// `h_`: the handshake hash.
    h: [u8; 32],
    /// `symmetric_key_`.
    symmetric_key: [u8; 32],
    /// `symmetric_nonce_`.
    symmetric_nonce: u32,
}

/// `ProtocolNameForHandshakeType`.
fn protocol_name(handshake: NoiseHandshakeType) -> &'static str {
    match handshake {
        NoiseHandshakeType::NKpsk0 => "Noise_NKpsk0_P256_AESGCM_SHA256",
        NoiseHandshakeType::KNpsk0 => "Noise_KNpsk0_P256_AESGCM_SHA256",
        NoiseHandshakeType::NK => "Noise_NK_P256_AESGCM_SHA256",
    }
}

/// `HKDF2(ck, ikm)`: two 32-byte outputs of HKDF-SHA256 with `ck` as the salt.
fn hkdf2<C: Crypto>(crypto: &C, ck: &[u8; 32], ikm: &[u8]) -> ([u8; 32], [u8; 32]) {
    let mut output = [0u8; 64];
    crypto.hkdf_sha256(&mut output, ikm, ck, &[]);
    let mut a = [0u8; 32];
    let mut b = [0u8; 32];
    a.copy_from_slice(&output[..32]);
    b.copy_from_slice(&output[32..]);
    (a, b)
}

impl<'a, C: Crypto> Noise<'a, C> {
    /// The default constructor.
    pub fn new(crypto: &'a C) -> Self {
        Self {
            crypto,
            chaining_key: [0; 32],
            h: [0; 32],
            symmetric_key: [0; 32],
            symmetric_nonce: 0,
        }
    }

    /// `Init(type)`.
    pub fn init(&mut self, handshake: NoiseHandshakeType) {
        let name = protocol_name(handshake).as_bytes();
        self.chaining_key = [0; 32];
        let len = name.len().min(32);
        self.chaining_key[..len].copy_from_slice(&name[..len]);
        self.h = self.chaining_key;
    }

    /// `MixHash(in)`: `h = SHA-256(h || in)`.
    pub fn mix_hash(&mut self, data: &[u8]) {
        let mut input = Vec::with_capacity(self.h.len() + data.len());
        input.extend_from_slice(&self.h);
        input.extend_from_slice(data);
        self.h = self.crypto.sha256(&input);
    }

    /// `MixKey(ikm)`.
    pub fn mix_key(&mut self, ikm: &[u8]) {
        let (chaining_key, temp_k) = hkdf2(self.crypto, &self.chaining_key, ikm);
        self.chaining_key = chaining_key;
        self.initialize_key(temp_k);
    }

    /// `MixKeyAndHash(ikm)`.
    pub fn mix_key_and_hash(&mut self, ikm: &[u8]) {
        let mut output = [0u8; 96];
        self.crypto
            .hkdf_sha256(&mut output, ikm, &self.chaining_key, &[]);
        let mut chaining_key = [0u8; 32];
        let mut hash = [0u8; 32];
        let mut key = [0u8; 32];
        chaining_key.copy_from_slice(&output[..32]);
        hash.copy_from_slice(&output[32..64]);
        key.copy_from_slice(&output[64..]);
        self.chaining_key = chaining_key;
        self.mix_hash(&hash);
        self.initialize_key(key);
    }

    /// `MixHashPoint(point)`: mixes the uncompressed encoding of a P-256 point.
    pub fn mix_hash_point(&mut self, point: &C::Point) {
        let x962: [u8; P256_X962_LENGTH] = self.crypto.p256_point_to_uncompressed(point);
        self.mix_hash(&x962);
    }

    /// `handshake_hash()`.
    pub fn handshake_hash(&self) -> [u8; 32] {
        self.h
    }

    /// `traffic_keys()`: the two keys that HKDF gives for the chaining key.
    pub fn traffic_keys(&self) -> ([u8; 32], [u8; 32]) {
        hkdf2(self.crypto, &self.chaining_key, &[])
    }

    /// `InitializeKey(key)`: sets the key and resets the nonce.
    fn initialize_key(&mut self, key: [u8; 32]) {
        self.symmetric_key = key;
        self.symmetric_nonce = 0;
    }

    /// The 12-byte nonce of the next AEAD operation: the counter in big-endian
    /// order in the first four bytes. The counter then advances, also when an
    /// open fails, as the C++ does. It wraps, as `uint32_t` does.
    fn next_nonce(&mut self) -> [u8; 12] {
        let mut nonce = [0u8; 12];
        nonce[..4].copy_from_slice(&self.symmetric_nonce.to_be_bytes());
        self.symmetric_nonce = self.symmetric_nonce.wrapping_add(1);
        nonce
    }

    /// `EncryptAndHash(plaintext)`: seals `plaintext` with the handshake hash
    /// as the associated data, then mixes the ciphertext into the hash.
    pub fn encrypt_and_hash<L: AeadLibrary>(&mut self, aead: &L, plaintext: &[u8]) -> Vec<u8> {
        let nonce = self.next_nonce();
        let ciphertext = seal(
            aead,
            Algorithm::Aes256Gcm,
            &self.symmetric_key,
            plaintext,
            &nonce,
            &self.h,
        );
        self.mix_hash(&ciphertext);
        ciphertext
    }

    /// `DecryptAndHash(ciphertext)`: opens `ciphertext` with the handshake hash
    /// as the associated data. The ciphertext is mixed into the hash only when
    /// it opens. `None` when authentication fails.
    pub fn decrypt_and_hash<L: AeadLibrary>(
        &mut self,
        aead: &L,
        ciphertext: &[u8],
    ) -> Option<Vec<u8>> {
        let nonce = self.next_nonce();
        let plaintext = open(
            aead,
            Algorithm::Aes256Gcm,
            &self.symmetric_key,
            ciphertext,
            &nonce,
            &self.h,
        )?;
        self.mix_hash(ciphertext);
        Some(plaintext)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `Crypto` whose operations return zeros. The tests below only use the
    /// state that `init` sets, so no operation is computed.
    struct StubCrypto;

    impl Crypto for StubCrypto {
        type Key = ();
        type Point = ();
        fn sha256(&self, _: &[u8]) -> [u8; 32] {
            [0; 32]
        }
        fn hmac_sha256(&self, _: &[u8], _: &[u8]) -> [u8; 32] {
            [0; 32]
        }
        fn hkdf_sha256(&self, out: &mut [u8], _: &[u8], _: &[u8], _: &[u8]) {
            out.fill(0);
        }
        fn aes256_encrypt_block(&self, _: &[u8; 32], block: &[u8; 16]) -> [u8; 16] {
            *block
        }
        fn aes256_decrypt_block(&self, _: &[u8; 32], block: &[u8; 16]) -> [u8; 16] {
            *block
        }
        fn aes256_gcm_seal(&self, _: &[u8; 32], _: &[u8; 12], plaintext: &[u8]) -> Vec<u8> {
            plaintext.to_vec()
        }
        fn aes256_gcm_open(
            &self,
            _: &[u8; 32],
            _: &[u8; 12],
            ciphertext: &[u8],
        ) -> Option<Vec<u8>> {
            Some(ciphertext.to_vec())
        }
        fn p256_key_from_seed(&self, _: &[u8; 32]) -> Option<()> {
            Some(())
        }
        fn p256_generate_key(&self) -> Option<()> {
            Some(())
        }
        fn p256_public_uncompressed(&self, _: &()) -> [u8; 65] {
            [0; 65]
        }
        fn p256_public_compressed(&self, _: &()) -> [u8; 33] {
            [0; 33]
        }
        fn p256_point_from_x962(&self, _: &[u8]) -> Option<()> {
            Some(())
        }
        fn p256_point_to_uncompressed(&self, _: &()) -> [u8; 65] {
            [0; 65]
        }
        fn p256_ecdh(&self, _: &(), _: &()) -> Option<[u8; 32]> {
            Some([0; 32])
        }
    }

    #[test]
    fn protocol_names_are_fixed() {
        assert_eq!(
            protocol_name(NoiseHandshakeType::NK),
            "Noise_NK_P256_AESGCM_SHA256"
        );
        assert_eq!(
            protocol_name(NoiseHandshakeType::KNpsk0),
            "Noise_KNpsk0_P256_AESGCM_SHA256"
        );
    }

    #[test]
    fn init_sets_handshake_hash_to_padded_name() {
        let crypto = StubCrypto;
        let mut noise = Noise::new(&crypto);
        noise.init(NoiseHandshakeType::NKpsk0);
        let h = noise.handshake_hash();
        let name = b"Noise_NKpsk0_P256_AESGCM_SHA256";
        assert_eq!(&h[..name.len()], name);
        assert!(h[name.len()..].iter().all(|&b| b == 0));
    }
}

#[cfg(test)]
mod aead_tests {
    use std::cell::RefCell;

    use super::*;

    /// A stand-in for BoringSSL's AES-256-GCM that is only a keyed, checked
    /// transform: the tag covers the key, the nonce, the associated data and
    /// the ciphertext. It records the nonces that it was given.
    #[derive(Default)]
    struct FakeAead {
        nonces: RefCell<Vec<[u8; 12]>>,
    }

    const TAG_LENGTH: usize = 16;

    /// A tag over the parts, which changes when any byte of a part changes.
    fn tag(key: &[u8], nonce: &[u8], ad: &[u8], body: &[u8]) -> Vec<u8> {
        let mut tag = vec![0u8; TAG_LENGTH];
        let parts = [key, nonce, ad, body];
        for (part_index, part) in parts.iter().enumerate() {
            for (i, byte) in part.iter().enumerate() {
                let slot = (i + part_index * 5) % TAG_LENGTH;
                tag[slot] = tag[slot]
                    .wrapping_mul(31)
                    .wrapping_add(*byte)
                    .wrapping_add(1);
            }
        }
        tag
    }

    impl AeadLibrary for FakeAead {
        type Context = Vec<u8>;

        fn key_length(&self, _algorithm: Algorithm) -> usize {
            32
        }

        fn nonce_length(&self, _algorithm: Algorithm) -> usize {
            12
        }

        fn max_overhead(&self, _algorithm: Algorithm) -> usize {
            TAG_LENGTH
        }

        fn init(&self, _algorithm: Algorithm, key: &[u8]) -> Option<Vec<u8>> {
            Some(key.to_vec())
        }

        fn seal(
            &self,
            ctx: &Vec<u8>,
            nonce: &[u8],
            plaintext: &[u8],
            additional_data: &[u8],
        ) -> Option<Vec<u8>> {
            self.nonces.borrow_mut().push(nonce.try_into().ok()?);
            let body: Vec<u8> = plaintext
                .iter()
                .enumerate()
                .map(|(i, byte)| byte ^ ctx[i % ctx.len()])
                .collect();
            let mut sealed = body.clone();
            sealed.extend(tag(ctx, nonce, additional_data, &body));
            Some(sealed)
        }

        fn open(
            &self,
            ctx: &Vec<u8>,
            nonce: &[u8],
            ciphertext: &[u8],
            additional_data: &[u8],
        ) -> Option<Vec<u8>> {
            self.nonces.borrow_mut().push(nonce.try_into().ok()?);
            let split = ciphertext.len().checked_sub(TAG_LENGTH)?;
            let (body, received_tag) = ciphertext.split_at(split);
            if tag(ctx, nonce, additional_data, body) != received_tag {
                return None;
            }
            Some(
                body.iter()
                    .enumerate()
                    .map(|(i, byte)| byte ^ ctx[i % ctx.len()])
                    .collect(),
            )
        }
    }

    /// A `Crypto` whose hash is a fixed function, so that the transcript hash
    /// changes with its input. It is only a stand-in for SHA-256 here.
    struct HashCrypto;

    impl Crypto for HashCrypto {
        type Key = ();
        type Point = ();
        fn sha256(&self, data: &[u8]) -> [u8; 32] {
            let mut out = [0u8; 32];
            for (i, byte) in data.iter().enumerate() {
                out[i % 32] = out[i % 32]
                    .wrapping_mul(7)
                    .wrapping_add(*byte)
                    .wrapping_add(3);
            }
            out
        }
        fn hmac_sha256(&self, _: &[u8], _: &[u8]) -> [u8; 32] {
            [0; 32]
        }
        fn hkdf_sha256(&self, out: &mut [u8], secret: &[u8], salt: &[u8], info: &[u8]) {
            for (i, byte) in out.iter_mut().enumerate() {
                let source = secret.get(i % secret.len().max(1)).copied().unwrap_or(0);
                let salt_byte = salt.get(i % salt.len().max(1)).copied().unwrap_or(0);
                let info_byte = info.get(i % info.len().max(1)).copied().unwrap_or(0);
                *byte = source ^ salt_byte ^ info_byte ^ (i as u8);
            }
        }
        fn aes256_encrypt_block(&self, _: &[u8; 32], block: &[u8; 16]) -> [u8; 16] {
            *block
        }
        fn aes256_decrypt_block(&self, _: &[u8; 32], block: &[u8; 16]) -> [u8; 16] {
            *block
        }
        fn aes256_gcm_seal(&self, _: &[u8; 32], _: &[u8; 12], plaintext: &[u8]) -> Vec<u8> {
            plaintext.to_vec()
        }
        fn aes256_gcm_open(
            &self,
            _: &[u8; 32],
            _: &[u8; 12],
            ciphertext: &[u8],
        ) -> Option<Vec<u8>> {
            Some(ciphertext.to_vec())
        }
        fn p256_key_from_seed(&self, _: &[u8; 32]) -> Option<()> {
            Some(())
        }
        fn p256_generate_key(&self) -> Option<()> {
            Some(())
        }
        fn p256_public_uncompressed(&self, _: &()) -> [u8; 65] {
            [0; 65]
        }
        fn p256_public_compressed(&self, _: &()) -> [u8; 33] {
            [0; 33]
        }
        fn p256_point_from_x962(&self, _: &[u8]) -> Option<()> {
            Some(())
        }
        fn p256_point_to_uncompressed(&self, _: &()) -> [u8; 65] {
            [0; 65]
        }
        fn p256_ecdh(&self, _: &(), _: &()) -> Option<[u8; 32]> {
            Some([0; 32])
        }
    }

    /// A noise state after `MixKey`, so that the key is set.
    fn keyed_noise<'a>(crypto: &'a HashCrypto) -> Noise<'a, HashCrypto> {
        let mut noise = Noise::new(crypto);
        noise.init(NoiseHandshakeType::KNpsk0);
        noise.mix_key(b"shared secret");
        noise
    }

    #[test]
    fn encrypt_then_decrypt_round_trips() {
        let crypto = HashCrypto;
        let aead = FakeAead::default();
        let mut sender = keyed_noise(&crypto);
        let mut receiver = keyed_noise(&crypto);

        let ciphertext = sender.encrypt_and_hash(&aead, b"hello");
        assert_eq!(ciphertext.len(), b"hello".len() + TAG_LENGTH);
        let plaintext = receiver.decrypt_and_hash(&aead, &ciphertext);
        assert_eq!(plaintext.as_deref(), Some(&b"hello"[..]));
        assert_eq!(sender.handshake_hash(), receiver.handshake_hash());
    }

    #[test]
    fn encrypt_mixes_the_ciphertext_into_the_hash() {
        let crypto = HashCrypto;
        let aead = FakeAead::default();
        let mut noise = keyed_noise(&crypto);
        let before = noise.handshake_hash();

        let ciphertext = noise.encrypt_and_hash(&aead, b"data");

        let mut expected = Noise::new(&crypto);
        expected.h = before;
        expected.mix_hash(&ciphertext);
        assert_eq!(noise.handshake_hash(), expected.handshake_hash());
    }

    #[test]
    fn nonce_counts_up_big_endian() {
        let crypto = HashCrypto;
        let aead = FakeAead::default();
        let mut noise = keyed_noise(&crypto);
        noise.encrypt_and_hash(&aead, b"a");
        noise.encrypt_and_hash(&aead, b"b");
        let nonces = aead.nonces.borrow();
        assert_eq!(nonces[0], [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(nonces[1], [0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn handshake_hash_is_the_associated_data() {
        let crypto = HashCrypto;
        let aead = FakeAead::default();
        let mut sender = keyed_noise(&crypto);
        let ciphertext = sender.encrypt_and_hash(&aead, b"hello");

        // The receiver has a different transcript, so it cannot open the data.
        let mut receiver = keyed_noise(&crypto);
        receiver.mix_hash(b"another message");
        assert_eq!(receiver.decrypt_and_hash(&aead, &ciphertext), None);
    }

    #[test]
    fn failed_decrypt_does_not_mix_the_hash_but_advances_the_nonce() {
        let crypto = HashCrypto;
        let aead = FakeAead::default();
        let mut receiver = keyed_noise(&crypto);
        let before = receiver.handshake_hash();

        assert_eq!(receiver.decrypt_and_hash(&aead, &[1, 2, 3]), None);
        assert_eq!(receiver.handshake_hash(), before);
        assert_eq!(receiver.symmetric_nonce, 1);
    }
}
