// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/enterprise/encryption/chunked_encryptor.{h,cc}`.
//!
//! A file is encrypted in chunks. Each file has a header with a random salt
//! and a random nonce prefix. The per-file key is derived from the master key
//! and the salt with HKDF-SHA256. Each chunk is sealed with AES-256-GCM-SIV,
//! and its nonce is the nonce prefix, the chunk index and a last-chunk flag.
//!
//! The HKDF and the random bytes come from the caller, as [`Primitives`] and
//! [`SecureRandom`]. The AEAD comes from the caller as an [`AeadLibrary`].

use crypto_s1::hash::HashKind;
use crypto_s1::kdf::hkdf_array;
use crypto_s1::primitives::Primitives;
use crypto_s1::process_bound_string::ProcessBoundString;
use crypto_s1::random::rand_bytes_as_array;
use crypto_s2::aead::{Aead, AeadLibrary, Algorithm};
use third_party_api::crypto::SecureRandom;

/// `kKeySize`.
pub const KEY_SIZE: usize = 32;
/// `kNonceSize`.
pub const NONCE_SIZE: usize = 12;
/// `kAuthTagSize`.
pub const AUTH_TAG_SIZE: usize = 16;
/// `kNoncePrefixSize`.
pub const NONCE_PREFIX_SIZE: usize = 7;
/// `kSaltSize`.
pub const SALT_SIZE: usize = KEY_SIZE;
/// `kHeaderSize`: the size byte, the salt and the nonce prefix.
pub const HEADER_SIZE: usize = 1 + SALT_SIZE + NONCE_PREFIX_SIZE;
/// The value of the size byte at the start of the header.
const HEADER_SIZE_BYTE: u8 = HEADER_SIZE as u8;
const _: () = assert!(HEADER_SIZE <= 255, "Header size must fit in a single byte");
/// `kChunkDataSize`.
pub const CHUNK_DATA_SIZE: usize = 4096;
/// `kEncryptedChunkSize`.
pub const ENCRYPTED_CHUNK_SIZE: usize = CHUNK_DATA_SIZE + AUTH_TAG_SIZE;

/// `network::enterprise_encryption::EncryptionContext`: the derived key and
/// the nonce prefix of one file.
pub struct EncryptionContext {
    /// `derived_key`. `crypto::ProcessBoundString` is built with
    /// `encrypted = true`, as the C++ default is.
    pub derived_key: ProcessBoundString,
    /// `nonce_prefix`.
    pub nonce_prefix: [u8; NONCE_PREFIX_SIZE],
}

impl EncryptionContext {
    /// `EncryptionContext(span key, span nonce_prefix)`.
    pub fn new(key: &[u8; KEY_SIZE], nonce_prefix: &[u8; NONCE_PREFIX_SIZE]) -> Self {
        Self {
            derived_key: ProcessBoundString::new(key, true),
            nonce_prefix: *nonce_prefix,
        }
    }
}

/// `network::enterprise_encryption::EncryptionError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncryptionError {
    /// `kSuccess`.
    Success = 0,
    /// `kInvalidKey`: the key is empty or not `KEY_SIZE` bytes long.
    InvalidKey = 1,
    /// `kInvalidHeader`: the header is malformed or of the wrong size.
    InvalidHeader = 2,
    /// `kDecryptionFailed`: the AEAD open failed (tag mismatch), or the data is
    /// too short.
    DecryptionFailed = 3,
}

/// `kMaxValue`.
pub const MAX_VALUE: EncryptionError = EncryptionError::DecryptionFailed;

/// `CreateHeader`: returns the header of a new file and its context. The salt
/// and then the nonce prefix are drawn from `rng`.
pub fn create_header(
    primitives: &dyn Primitives,
    rng: &dyn SecureRandom,
    key_value: &[u8],
) -> Result<(Vec<u8>, EncryptionContext), EncryptionError> {
    if key_value.len() != KEY_SIZE {
        return Err(EncryptionError::InvalidKey);
    }
    // Populate header with header size, random salt and random nonce prefix.
    let salt: [u8; SALT_SIZE] = rand_bytes_as_array(rng);
    let nonce_prefix: [u8; NONCE_PREFIX_SIZE] = rand_bytes_as_array(rng);
    let mut header = Vec::with_capacity(HEADER_SIZE);
    header.push(HEADER_SIZE_BYTE);
    header.extend_from_slice(&salt);
    header.extend_from_slice(&nonce_prefix);
    // Derive per-file key using key_value and salt.
    let derived_key = hkdf_array::<KEY_SIZE>(primitives, HashKind::Sha256, key_value, &salt, &[]);
    Ok((header, EncryptionContext::new(&derived_key, &nonce_prefix)))
}

/// `ParseHeader`: reads the header of a file and returns its context.
pub fn parse_header(
    primitives: &dyn Primitives,
    header: &[u8],
    key_value: &[u8],
) -> Result<EncryptionContext, EncryptionError> {
    if key_value.len() != KEY_SIZE {
        return Err(EncryptionError::InvalidKey);
    }
    // Read in and check header size.
    let Some((&size_byte, rest)) = header.split_first() else {
        return Err(EncryptionError::InvalidHeader);
    };
    if size_byte != HEADER_SIZE_BYTE {
        return Err(EncryptionError::InvalidHeader);
    }
    // Read salt and nonce prefix.
    let salt: [u8; SALT_SIZE] = rest
        .get(..SALT_SIZE)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or(EncryptionError::InvalidHeader)?;
    let nonce_prefix: [u8; NONCE_PREFIX_SIZE] = rest
        .get(SALT_SIZE..SALT_SIZE + NONCE_PREFIX_SIZE)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or(EncryptionError::InvalidHeader)?;
    // Create derived key for file-specific encryption/decryption.
    let derived_key = hkdf_array::<KEY_SIZE>(primitives, HashKind::Sha256, key_value, &salt, &[]);
    Ok(EncryptionContext::new(&derived_key, &nonce_prefix))
}

/// `network::enterprise_encryption::ChunkedEncryptor`: seals and opens the
/// chunks of one file.
pub struct ChunkedEncryptor<'a, L: AeadLibrary> {
    nonce_prefix: [u8; NONCE_PREFIX_SIZE],
    aead: Aead<'a, L>,
}

impl<'a, L: AeadLibrary> ChunkedEncryptor<'a, L> {
    /// `ChunkedEncryptor(const EncryptionContext&)`. The AEAD is AES-256-GCM-SIV
    /// with the derived key.
    pub fn new(lib: &'a L, encryption_context: &EncryptionContext) -> Self {
        let key = encryption_context.derived_key.secure_value();
        Self {
            nonce_prefix: encryption_context.nonce_prefix,
            aead: Aead::new(lib, Algorithm::Aes256GcmSiv, key.as_slice()),
        }
    }

    /// `CreateNonce`: the nonce prefix, then the chunk index and the last-chunk
    /// flag, both big-endian.
    pub fn create_nonce(&self, chunk_index: u32, is_last_chunk: bool) -> [u8; NONCE_SIZE] {
        let mut nonce = [0u8; NONCE_SIZE];
        let index_end = NONCE_PREFIX_SIZE + 4;
        nonce[..NONCE_PREFIX_SIZE].copy_from_slice(&self.nonce_prefix);
        nonce[NONCE_PREFIX_SIZE..index_end].copy_from_slice(&chunk_index.to_be_bytes());
        nonce[NONCE_SIZE - 1] = if is_last_chunk { 0x01 } else { 0x00 };
        nonce
    }

    /// `EncryptChunk`: returns the ciphertext with its tag.
    pub fn encrypt_chunk(
        &self,
        plaintext: &[u8],
        chunk_index: u32,
        is_last_chunk: bool,
    ) -> Vec<u8> {
        let nonce = self.create_nonce(chunk_index, is_last_chunk);
        let ciphertext = self.aead.seal(plaintext, &nonce, &[]);
        assert_eq!(
            ciphertext.len(),
            plaintext.len() + AUTH_TAG_SIZE,
            "CHECK_EQ(ciphertext.size(), plaintext.size() + kAuthTagSize)"
        );
        ciphertext
    }

    /// `DecryptChunk`: returns the plaintext if the tag checks out.
    pub fn decrypt_chunk(
        &self,
        ciphertext: &[u8],
        chunk_index: u32,
        is_last_chunk: bool,
    ) -> Result<Vec<u8>, EncryptionError> {
        if ciphertext.len() < AUTH_TAG_SIZE {
            return Err(EncryptionError::DecryptionFailed);
        }
        let nonce = self.create_nonce(chunk_index, is_last_chunk);
        self.aead
            .open(ciphertext, &nonce, &[])
            .ok_or(EncryptionError::DecryptionFailed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::primitives::{HashState, HmacState};
    use std::cell::Cell;

    /// Not HKDF: a fixed mix of the inputs, so that the derived key depends on
    /// the key and the salt, as HKDF's output does.
    struct FakePrimitives;

    impl Primitives for FakePrimitives {
        fn hash_start(&self, _kind: HashKind) -> Box<dyn HashState> {
            unreachable_in_test("hash_start")
        }

        fn hmac_start(&self, _kind: HashKind, _key: &[u8]) -> Box<dyn HmacState> {
            unreachable_in_test("hmac_start")
        }

        fn hkdf(
            &self,
            kind: HashKind,
            secret: &[u8],
            salt: &[u8],
            info: &[u8],
            out: &mut [u8],
        ) -> bool {
            assert_eq!(kind, HashKind::Sha256);
            let mix = secret
                .iter()
                .chain(salt.iter())
                .chain(info.iter())
                .fold(0x5au8, |acc, byte| acc.rotate_left(3) ^ byte);
            for (i, slot) in out.iter_mut().enumerate() {
                *slot = mix.wrapping_add(i as u8);
            }
            true
        }

        fn pbkdf2_hmac_sha1(&self, _: &[u8], _: &[u8], _: u32, _: &mut [u8]) -> bool {
            false
        }

        fn scrypt(
            &self,
            _: &[u8],
            _: &[u8],
            _: &crypto_s1::kdf::ScryptParams,
            _: &mut [u8],
        ) -> bool {
            false
        }

        fn aes_cbc_encrypt(&self, _: &[u8], _: &[u8; 16], _: &[u8]) -> Vec<u8> {
            Vec::new()
        }

        fn aes_cbc_decrypt(&self, _: &[u8], _: &[u8; 16], _: &[u8]) -> Option<Vec<u8>> {
            None
        }

        fn aes_ctr(&self, _: &[u8], _: &[u8; 16], _: &[u8], _: &mut [u8]) -> bool {
            false
        }

        fn clear_errors(&self) {}
    }

    /// Stands in for the random bytes of the library: counts up from 1.
    #[derive(Default)]
    struct CountingRandom {
        next: Cell<u8>,
    }

    impl SecureRandom for CountingRandom {
        fn fill(&self, out: &mut [u8]) {
            for slot in out.iter_mut() {
                let value = self.next.get().wrapping_add(1);
                self.next.set(value);
                *slot = value;
            }
        }
    }

    /// A test double for the AEAD. It is not AES-GCM-SIV: the keystream is a
    /// simple mix of the inputs, and the tag covers the key, nonce, associated
    /// data and ciphertext. It only has to give the properties that the tests
    /// check: a round trip, and a failed open for the wrong nonce or data.
    struct FakeAeadLibrary;

    fn mix_byte(key: &[u8], nonce: &[u8], i: usize) -> u8 {
        let k = key.get(i % key.len().max(1)).copied().unwrap_or(0);
        let n = nonce.get(i % nonce.len().max(1)).copied().unwrap_or(0);
        k ^ n ^ (i as u8).wrapping_mul(7)
    }

    fn fake_tag(key: &[u8], nonce: &[u8], ad: &[u8], ct: &[u8]) -> [u8; AUTH_TAG_SIZE] {
        let mut tag = [0u8; AUTH_TAG_SIZE];
        for (i, byte) in key
            .iter()
            .chain(nonce.iter())
            .chain(ad.iter())
            .chain(ct.iter())
            .enumerate()
        {
            let slot = &mut tag[i % AUTH_TAG_SIZE];
            *slot = slot.rotate_left(5) ^ byte.wrapping_add(i as u8);
        }
        tag
    }

    impl AeadLibrary for FakeAeadLibrary {
        type Context = Vec<u8>;

        fn key_length(&self, _algorithm: Algorithm) -> usize {
            KEY_SIZE
        }

        fn nonce_length(&self, _algorithm: Algorithm) -> usize {
            NONCE_SIZE
        }

        fn max_overhead(&self, _algorithm: Algorithm) -> usize {
            AUTH_TAG_SIZE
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
            let mut out: Vec<u8> = plaintext
                .iter()
                .enumerate()
                .map(|(i, byte)| byte ^ mix_byte(ctx, nonce, i))
                .collect();
            let tag = fake_tag(ctx, nonce, additional_data, &out);
            out.extend_from_slice(&tag);
            Some(out)
        }

        fn open(
            &self,
            ctx: &Vec<u8>,
            nonce: &[u8],
            ciphertext: &[u8],
            additional_data: &[u8],
        ) -> Option<Vec<u8>> {
            let split = ciphertext.len().checked_sub(AUTH_TAG_SIZE)?;
            let (body, tag) = ciphertext.split_at(split);
            if fake_tag(ctx, nonce, additional_data, body).as_slice() != tag {
                return None;
            }
            Some(
                body.iter()
                    .enumerate()
                    .map(|(i, byte)| byte ^ mix_byte(ctx, nonce, i))
                    .collect(),
            )
        }
    }

    fn unreachable_in_test<T>(name: &str) -> T {
        panic!("{name} is not used by the chunked encryptor")
    }

    fn create_test_key() -> Vec<u8> {
        vec![b'A'; KEY_SIZE]
    }

    fn create(key: &[u8]) -> Result<(Vec<u8>, EncryptionContext), EncryptionError> {
        create_header(&FakePrimitives, &CountingRandom::default(), key)
    }

    #[test]
    fn create_header_test() {
        // Empty key check.
        assert_eq!(create(&[]).err(), Some(EncryptionError::InvalidKey));

        let master_key = create_test_key();
        let (header, encryption_context) = create(&master_key).ok().unzip_for_test();
        // Verify sizes.
        assert_eq!(header.len(), HEADER_SIZE);
        assert_eq!(header[0], HEADER_SIZE as u8);
        assert_eq!(encryption_context.nonce_prefix.len(), NONCE_PREFIX_SIZE);
        assert_eq!(encryption_context.derived_key.size(), KEY_SIZE);
    }

    #[test]
    fn parse_header_success() {
        let master_key = create_test_key();
        let (header, original) = create(&master_key).ok().unzip_for_test();

        let parsed = parse_header(&FakePrimitives, &header, &master_key);
        let parsed = parsed.ok().unwrap_for_test();

        // Verify derived data matches.
        assert_eq!(
            parsed.derived_key.secure_value().as_slice(),
            original.derived_key.secure_value().as_slice()
        );
        assert_eq!(parsed.nonce_prefix, original.nonce_prefix);
    }

    #[test]
    fn parse_header_failures() {
        let master_key = create_test_key();

        // Wrong size.
        let short_header = vec![0u8; HEADER_SIZE - 1];
        assert_eq!(
            parse_header(&FakePrimitives, &short_header, &master_key).err(),
            Some(EncryptionError::InvalidHeader)
        );

        // Empty key.
        let mut valid_header = vec![0u8; HEADER_SIZE];
        valid_header[0] = HEADER_SIZE as u8;
        assert_eq!(
            parse_header(&FakePrimitives, &valid_header, &[]).err(),
            Some(EncryptionError::InvalidKey)
        );
    }

    #[test]
    fn create_nonce_structure() {
        let master_key = create_test_key();
        let (_, encryption_context) = create(&master_key).ok().unzip_for_test();
        let encryptor = ChunkedEncryptor::new(&FakeAeadLibrary, &encryption_context);

        let chunk_index = 0x1234_5678;
        let is_last_chunk = true;
        let nonce = encryptor.create_nonce(chunk_index, is_last_chunk);

        // Verify prefix.
        assert_eq!(nonce[..NONCE_PREFIX_SIZE], encryption_context.nonce_prefix);
        // Verify index (Big Endian).
        assert_eq!(
            nonce[NONCE_PREFIX_SIZE..NONCE_PREFIX_SIZE + 4],
            [0x12, 0x34, 0x56, 0x78]
        );
        // Verify flag.
        assert_eq!(nonce[NONCE_SIZE - 1], 0x01);
        // Verify flag for non-last chunk.
        let nonce = encryptor.create_nonce(chunk_index, false);
        assert_eq!(nonce[NONCE_SIZE - 1], 0x00);
    }

    #[test]
    fn encrypt_decrypt_round_trip() {
        let master_key = create_test_key();
        let (_, encryption_context) = create(&master_key).ok().unzip_for_test();
        let encryptor = ChunkedEncryptor::new(&FakeAeadLibrary, &encryption_context);

        let plaintext = b"Test string!";
        // Encrypt operation.
        let ciphertext = encryptor.encrypt_chunk(plaintext, 1, false);
        // Decrypt operation.
        let decrypted = encryptor.decrypt_chunk(&ciphertext, 1, false);
        let decrypted = decrypted.ok().unwrap_for_test();

        // Verify plaintext matches.
        assert_eq!(plaintext.len(), decrypted.len());
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn decrypt_wrong_context() {
        let master_key = create_test_key();
        let (_, encryption_context) = create(&master_key).ok().unzip_for_test();
        let encryptor = ChunkedEncryptor::new(&FakeAeadLibrary, &encryption_context);

        let plaintext = b"Secret";
        let mut ciphertext = encryptor.encrypt_chunk(plaintext, 1, false);

        // Wrong index.
        assert_eq!(
            encryptor.decrypt_chunk(&ciphertext, 2, false).err(),
            Some(EncryptionError::DecryptionFailed)
        );
        // Wrong flag.
        assert_eq!(
            encryptor.decrypt_chunk(&ciphertext, 1, true).err(),
            Some(EncryptionError::DecryptionFailed)
        );
        // Tampered ciphertext.
        ciphertext[0] ^= 0xFF;
        assert_eq!(
            encryptor.decrypt_chunk(&ciphertext, 1, false).err(),
            Some(EncryptionError::DecryptionFailed)
        );
    }

    #[test]
    fn empty_plaintext() {
        let master_key = create_test_key();
        let (_, encryption_context) = create(&master_key).ok().unzip_for_test();
        let encryptor = ChunkedEncryptor::new(&FakeAeadLibrary, &encryption_context);

        // Encrypt empty.
        let ciphertext = encryptor.encrypt_chunk(&[], 0, true);
        assert_eq!(ciphertext.len(), AUTH_TAG_SIZE);
        // Decrypt empty.
        let decrypted = encryptor.decrypt_chunk(&ciphertext, 0, true);
        assert!(decrypted.ok().unwrap_for_test().is_empty());
    }

    /// Helpers that turn an `Option` of a test value into the value. They
    /// stand for `ASSERT_TRUE(has_value())` followed by `value()`.
    trait TestUnwrap<T> {
        fn unwrap_for_test(self) -> T;
    }

    impl<T> TestUnwrap<T> for Option<T> {
        fn unwrap_for_test(self) -> T {
            match self {
                Some(value) => value,
                None => panic!("expected a value"),
            }
        }
    }

    impl<T> TestUnwrap<T> for Result<T, EncryptionError> {
        fn unwrap_for_test(self) -> T {
            match self {
                Ok(value) => value,
                Err(error) => panic!("expected a value, got {error:?}"),
            }
        }
    }

    trait UnzipForTest<A, B> {
        fn unzip_for_test(self) -> (A, B);
    }

    impl<A, B> UnzipForTest<A, B> for Option<(A, B)> {
        fn unzip_for_test(self) -> (A, B) {
            self.unwrap_for_test()
        }
    }

    impl<A, B> UnzipForTest<A, B> for Result<(A, B), EncryptionError> {
        fn unzip_for_test(self) -> (A, B) {
            self.unwrap_for_test()
        }
    }
}
