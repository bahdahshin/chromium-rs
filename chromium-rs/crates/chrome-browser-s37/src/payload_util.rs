// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/tab/payload_util.{h,cc}`.
//!
//! The AEAD library (`crypto::aead`) and the random bytes come from outside
//! this crate, so they are passed in: the AEAD as an `AeadLibrary`, and the
//! random bytes as a `SecureRandom`.

use chrome_browser_s18::tab_storage_id::{storage_id_to_blob, StorageId};
use crypto_s1::random::{rand_bytes_as_array, rand_bytes_as_vector};
use crypto_s2::aead::{self, AeadLibrary, Algorithm};
use third_party_api::crypto::SecureRandom;

/// Key length of `AES_128_CTR_HMAC_SHA256`, checked against the library.
const KEY_LENGTH: usize = 48;
/// Nonce length of `AES_128_CTR_HMAC_SHA256`, checked against the library.
const NONCE_LENGTH: usize = 12;

const ALGORITHM: Algorithm = Algorithm::Aes128CtrHmacSha256;

/// `tabs::GenerateKeyForOtrPayloads()`. Panics if the library's key size is
/// not `KEY_LENGTH`, as the C++ `CHECK_EQ` does.
pub fn generate_key_for_otr_payloads<L: AeadLibrary>(lib: &L, rng: &dyn SecureRandom) -> Vec<u8> {
    assert_eq!(
        KEY_LENGTH,
        aead::key_size_for(lib, ALGORITHM),
        "the AEAD key size is not {KEY_LENGTH}"
    );
    rand_bytes_as_vector(rng, KEY_LENGTH)
}

/// `tabs::SealPayload()`. Returns the ciphertext with its tag, followed by
/// the nonce. `None` if the key has the wrong size or sealing fails.
pub fn seal_payload<L: AeadLibrary>(
    lib: &L,
    rng: &dyn SecureRandom,
    key: &[u8],
    payload: &[u8],
    storage_id: StorageId,
) -> Option<Vec<u8>> {
    // C++: CHECK_EQ(kKeyLength, crypto::aead::KeySizeFor(AES_128_CTR_HMAC_SHA256))
    // in the static lambda of SealPayload(), which runs before the key check.
    assert_eq!(
        KEY_LENGTH,
        aead::key_size_for(lib, ALGORITHM),
        "the AEAD key size is not {KEY_LENGTH}"
    );
    // C++: CHECK_EQ(kNonceLength, crypto::aead::NonceSizeFor(...)) in the same lambda.
    assert_eq!(
        NONCE_LENGTH,
        aead::nonce_size_for(lib, ALGORITHM),
        "the AEAD nonce size is not {NONCE_LENGTH}"
    );
    if key.len() != KEY_LENGTH {
        return None;
    }
    let nonce: [u8; NONCE_LENGTH] = rand_bytes_as_array(rng);
    let sealed = aead::seal(
        lib,
        ALGORITHM,
        key,
        payload,
        &nonce,
        &storage_id_to_blob(storage_id),
    );
    if sealed.is_empty() {
        return None;
    }
    // The result has exactly the capacity it needs, as the C++ reserves it.
    let mut bytes = Vec::with_capacity(sealed.len() + nonce.len());
    bytes.extend_from_slice(&sealed);
    bytes.extend_from_slice(&nonce);
    Some(bytes)
}

/// `tabs::OpenPayload()`. `encrypted_payload` is what `seal_payload` returned.
/// `None` if the key has the wrong size, the nonce is missing, or the payload
/// does not authenticate.
pub fn open_payload<L: AeadLibrary>(
    lib: &L,
    key: &[u8],
    encrypted_payload: &[u8],
    storage_id: StorageId,
) -> Option<Vec<u8>> {
    if key.len() != KEY_LENGTH {
        return None;
    }
    let nonce_length = aead::nonce_size_for(lib, ALGORITHM);
    let payload_end = encrypted_payload.len().checked_sub(nonce_length)?;
    let (payload, nonce) = encrypted_payload.split_at(payload_end);
    aead::open(
        lib,
        ALGORITHM,
        key,
        payload,
        nonce,
        &storage_id_to_blob(storage_id),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::{TestRandom, UnguessableToken};
    use crypto_s1::reference::{hmac, Alg};
    use std::cell::Cell;

    /// A test-only AEAD that uses the real HMAC-SHA256 of the reference
    /// implementation for the key stream and the tag. It is not AES, so
    /// it only checks the behaviour of the port.
    struct TestAead;

    const TEST_TAG_LENGTH: usize = 16;

    fn keystream_xor(key: &[u8], nonce: &[u8], text: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(text.len());
        for (index, chunk) in text.chunks(32).enumerate() {
            let mut block_input = nonce.to_vec();
            block_input.extend_from_slice(&(index as u32).to_be_bytes());
            let block = hmac(Alg::Sha256, key, &block_input);
            out.extend(chunk.iter().zip(block).map(|(byte, k)| byte ^ k));
        }
        out
    }

    fn tag(key: &[u8], nonce: &[u8], associated_data: &[u8], ciphertext: &[u8]) -> Vec<u8> {
        let mut input = (associated_data.len() as u64).to_be_bytes().to_vec();
        input.extend_from_slice(associated_data);
        input.extend_from_slice(nonce);
        input.extend_from_slice(ciphertext);
        let mut mac = hmac(Alg::Sha256, key, &input);
        mac.truncate(TEST_TAG_LENGTH);
        mac
    }

    impl AeadLibrary for TestAead {
        type Context = Vec<u8>;

        fn key_length(&self, _algorithm: Algorithm) -> usize {
            KEY_LENGTH
        }
        fn nonce_length(&self, _algorithm: Algorithm) -> usize {
            NONCE_LENGTH
        }
        fn max_overhead(&self, _algorithm: Algorithm) -> usize {
            TEST_TAG_LENGTH
        }
        fn init(&self, _algorithm: Algorithm, key: &[u8]) -> Option<Vec<u8>> {
            (key.len() == KEY_LENGTH).then(|| key.to_vec())
        }
        fn seal(
            &self,
            ctx: &Vec<u8>,
            nonce: &[u8],
            plaintext: &[u8],
            additional_data: &[u8],
        ) -> Option<Vec<u8>> {
            if nonce.len() != NONCE_LENGTH {
                return None;
            }
            let mut out = keystream_xor(ctx, nonce, plaintext);
            let mac = tag(ctx, nonce, additional_data, &out);
            out.extend_from_slice(&mac);
            Some(out)
        }
        fn open(
            &self,
            ctx: &Vec<u8>,
            nonce: &[u8],
            ciphertext: &[u8],
            additional_data: &[u8],
        ) -> Option<Vec<u8>> {
            if nonce.len() != NONCE_LENGTH || ciphertext.len() < TEST_TAG_LENGTH {
                return None;
            }
            let (body, received) = ciphertext.split_at(ciphertext.len() - TEST_TAG_LENGTH);
            if tag(ctx, nonce, additional_data, body) != received {
                return None;
            }
            Some(keystream_xor(ctx, nonce, body))
        }
    }

    /// Bytes that differ from one call to the next.
    struct CountingRandom(Cell<u8>);

    impl SecureRandom for CountingRandom {
        fn fill(&self, out: &mut [u8]) {
            for byte in out.iter_mut() {
                let next = self.0.get().wrapping_add(1);
                self.0.set(next);
                *byte = next;
            }
        }
    }

    fn rng() -> CountingRandom {
        CountingRandom(Cell::new(0))
    }

    fn storage_id() -> StorageId {
        UnguessableToken::create(&TestRandom(Cell::new(7)))
    }

    #[test]
    fn generate_key_for_otr_payloads() {
        let random = rng();
        let key1 = super::generate_key_for_otr_payloads(&TestAead, &random);
        let key2 = super::generate_key_for_otr_payloads(&TestAead, &random);
        assert_eq!(key1.len(), aead::key_size_for(&TestAead, ALGORITHM));
        assert_eq!(key2.len(), aead::key_size_for(&TestAead, ALGORITHM));
        assert_ne!(key1, key2);
    }

    #[test]
    fn seal_and_open_payload() {
        let random = rng();
        let key = super::generate_key_for_otr_payloads(&TestAead, &random);
        let payload = vec![1, 2, 3, 4, 5];
        let id = storage_id();
        let sealed = seal_payload(&TestAead, &random, &key, &payload, id);
        let Some(sealed) = sealed else {
            panic!("sealing failed");
        };
        assert!(!sealed.is_empty());
        assert_eq!(open_payload(&TestAead, &key, &sealed, id), Some(payload));
    }

    #[test]
    fn open_payload_with_bad_key() {
        let random = rng();
        let key = super::generate_key_for_otr_payloads(&TestAead, &random);
        let bad_key = super::generate_key_for_otr_payloads(&TestAead, &random);
        let id = storage_id();
        let sealed = seal_payload(&TestAead, &random, &key, &[1, 2, 3, 4, 5], id);
        let Some(sealed) = sealed else {
            panic!("sealing failed");
        };
        assert_eq!(open_payload(&TestAead, &bad_key, &sealed, id), None);
    }

    #[test]
    fn open_payload_with_truncated_payload() {
        let random = rng();
        let key = super::generate_key_for_otr_payloads(&TestAead, &random);
        let id = storage_id();
        let sealed = seal_payload(&TestAead, &random, &key, &[1, 2, 3, 4, 5], id);
        let Some(mut sealed) = sealed else {
            panic!("sealing failed");
        };
        // Truncate the sealed payload by 1 byte (removing part of the nonce).
        sealed.pop();
        assert_eq!(open_payload(&TestAead, &key, &sealed, id), None);
    }

    #[test]
    fn seal_and_open_empty_payload() {
        let random = rng();
        let key = super::generate_key_for_otr_payloads(&TestAead, &random);
        let id = storage_id();
        let sealed = seal_payload(&TestAead, &random, &key, &[], id);
        let Some(sealed) = sealed else {
            panic!("sealing failed");
        };
        assert!(!sealed.is_empty());
        assert_eq!(open_payload(&TestAead, &key, &sealed, id), Some(Vec::new()));
    }

    #[test]
    fn seal_payload_allocates_exact_capacity() {
        let random = rng();
        let key = super::generate_key_for_otr_payloads(&TestAead, &random);
        let payload = vec![0xAB; 4096];
        let id = storage_id();
        let sealed = seal_payload(&TestAead, &random, &key, &payload, id);
        let Some(sealed) = sealed else {
            panic!("sealing failed");
        };
        assert_eq!(sealed.capacity(), sealed.len());
        assert_eq!(open_payload(&TestAead, &key, &sealed, id), Some(payload));
    }

    #[test]
    fn seal_payload_with_invalid_key_size() {
        let random = rng();
        let payload = [1, 2, 3, 4, 5];
        let id = storage_id();
        assert_eq!(seal_payload(&TestAead, &random, &[], &payload, id), None);
        let truncated_key = [1, 2, 3];
        assert_eq!(
            seal_payload(&TestAead, &random, &truncated_key, &payload, id),
            None
        );
    }

    #[test]
    fn open_payload_with_invalid_key_size() {
        let random = rng();
        let key = super::generate_key_for_otr_payloads(&TestAead, &random);
        let id = storage_id();
        let sealed = seal_payload(&TestAead, &random, &key, &[1, 2, 3, 4, 5], id);
        let Some(sealed) = sealed else {
            panic!("sealing failed");
        };
        assert_eq!(open_payload(&TestAead, &[], &sealed, id), None);
        let truncated_key = [1, 2, 3];
        assert_eq!(open_payload(&TestAead, &truncated_key, &sealed, id), None);
        let oversized_key = vec![0u8; key.len() + 1];
        assert_eq!(open_payload(&TestAead, &oversized_key, &sealed, id), None);
    }
}
