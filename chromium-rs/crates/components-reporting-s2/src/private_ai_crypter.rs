// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/private_ai/crypto/crypter.h` and `.cc`.
//!
//! The AEAD is AES-256-GCM, which the C++ takes from BoringSSL. Here it is
//! the [`AeadLibrary`] that the caller gives to [`Crypter::new`]: this crate
//! has no AES implementation of its own.

use crypto_s2::aead::{self, AeadLibrary, Algorithm};

/// `kMaxSequence`: the largest sequence number. A larger one makes every
/// operation fail. It is far larger than any exchange reaches.
const MAX_SEQUENCE: u32 = (1 << 24) - 1;

/// The padding is a multiple of this many bytes.
const PADDING_GRANULARITY: usize = 32;

/// The nonce of [`aead::Algorithm::Aes256Gcm`].
const NONCE_LEN: usize = 12;

/// `Materialize`: a copy of the key, as an array. The keys are already arrays
/// here, so this is a copy.
fn materialize(key: &[u8; 32]) -> [u8; 32] {
    *key
}

/// `ConstructNonce`: the nonce for `counter`. Eight zero bytes, then the
/// counter in big-endian order. Returns `None` if the counter is too large.
fn construct_nonce(counter: u32) -> Option<[u8; NONCE_LEN]> {
    if counter > MAX_SEQUENCE {
        return None;
    }
    let mut nonce = [0u8; NONCE_LEN];
    nonce[8..].copy_from_slice(&counter.to_be_bytes());
    Some(nonce)
}

/// `private_ai::Crypter`: handles the post-handshake encryption of messages.
pub struct Crypter<L: AeadLibrary> {
    lib: L,
    read_key: [u8; 32],
    write_key: [u8; 32],
    read_sequence_num: u32,
    write_sequence_num: u32,
}

impl<L: AeadLibrary> Crypter<L> {
    /// Creates a crypter that uses `lib` for AES-256-GCM.
    pub fn new(lib: L, read_key: &[u8; 32], write_key: &[u8; 32]) -> Self {
        Self {
            lib,
            read_key: materialize(read_key),
            write_key: materialize(write_key),
            read_sequence_num: 0,
            write_sequence_num: 0,
        }
    }

    /// `Encrypt`: encrypts `plaintext`. Returns the ciphertext, or `None` on
    /// error.
    ///
    /// # Panics
    ///
    /// If the padded length overflows, which the C++ `NOTREACHED`s. Also if
    /// the library rejects the key.
    pub fn encrypt(&mut self, plaintext: &[u8]) -> Option<Vec<u8>> {
        // Messages will be padded in order to round their length up to a
        // multiple of PADDING_GRANULARITY. Padding consists of a number of
        // zero bytes appended to the message, and the final byte in the message
        // is the number of zeros.
        let padded_size = plaintext
            .len()
            .checked_add(1)
            .and_then(|size| size.checked_add(PADDING_GRANULARITY - 1))
            .map(|size| size & !(PADDING_GRANULARITY - 1));
        let Some(padded_size) = padded_size else {
            panic!("the padded size of a message must not overflow");
        };
        assert!(
            padded_size > plaintext.len(),
            "the padding must not be empty"
        );
        let num_zeros = padded_size - plaintext.len() - 1;

        let mut padded_message = vec![0u8; padded_size];
        padded_message[..plaintext.len()].copy_from_slice(plaintext);
        // The number of added zeros has to fit in a single byte.
        debug_assert!(num_zeros < 256);
        let last = padded_size - 1;
        padded_message[last] = u8::try_from(num_zeros).unwrap_or(u8::MAX);

        let counter = self.write_sequence_num;
        self.write_sequence_num = self.write_sequence_num.wrapping_add(1);
        let nonce = construct_nonce(counter)?;
        let aead = aead::Aead::new(&self.lib, Algorithm::Aes256Gcm, &self.write_key);
        aead.seal_legacy(&padded_message, &nonce, &[])
    }

    /// `Decrypt`: decrypts `ciphertext`. Returns the plaintext, or `None` on
    /// error. A failure does not advance the read sequence number.
    pub fn decrypt(&mut self, ciphertext: &[u8]) -> Option<Vec<u8>> {
        let nonce = construct_nonce(self.read_sequence_num)?;
        let mut plaintext = aead::open(
            &self.lib,
            Algorithm::Aes256Gcm,
            &self.read_key,
            ciphertext,
            &nonce,
            &[],
        )?;
        self.read_sequence_num = self.read_sequence_num.wrapping_add(1);

        // The last byte is the number of padding bytes before it.
        let &last = plaintext.last()?;
        let padding_length = usize::from(last);
        if padding_length + 1 > plaintext.len() {
            return None;
        }
        let new_len = plaintext.len() - padding_length - 1;
        plaintext.truncate(new_len);
        Some(plaintext)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for AES-256-GCM in the tests of this crate. It is not a
    /// cipher: the key stream and the tag are made with a simple keyed mix, so
    /// that a wrong key, a changed ciphertext and a wrong nonce all fail to
    /// open. The real library is not part of this crate.
    #[derive(Clone, Copy, Debug, Default)]
    struct FakeAead;

    const TAG_LEN: usize = 16;

    fn mix(mut state: u64, bytes: &[u8]) -> u64 {
        for &byte in bytes {
            state ^= u64::from(byte);
            state = state.wrapping_mul(0x0000_0100_0000_01b3);
            state ^= state >> 29;
        }
        state
    }

    fn seed(key: &[u8], nonce: &[u8], aad: &[u8]) -> u64 {
        let state = mix(0xcbf2_9ce4_8422_2325, key);
        let state = mix(state, nonce);
        mix(state, aad)
    }

    fn xor_stream(seed: u64, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(data.len());
        let mut state = seed;
        for chunk in data.chunks(8) {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^= z >> 31;
            for (byte, key_byte) in chunk.iter().zip(z.to_le_bytes()) {
                out.push(byte ^ key_byte);
            }
        }
        out
    }

    fn tag(seed: u64, ciphertext: &[u8]) -> [u8; TAG_LEN] {
        let first = mix(seed, ciphertext).to_le_bytes();
        let second = mix(seed ^ 0x5555_5555_5555_5555, ciphertext).to_le_bytes();
        let mut out = [0u8; TAG_LEN];
        out[..8].copy_from_slice(&first);
        out[8..].copy_from_slice(&second);
        out
    }

    impl AeadLibrary for FakeAead {
        type Context = Vec<u8>;

        fn key_length(&self, _algorithm: Algorithm) -> usize {
            32
        }

        fn nonce_length(&self, _algorithm: Algorithm) -> usize {
            NONCE_LEN
        }

        fn max_overhead(&self, _algorithm: Algorithm) -> usize {
            TAG_LEN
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
            let seed = seed(ctx, nonce, additional_data);
            let mut out = xor_stream(seed, plaintext);
            let tag = tag(seed, &out);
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
            let body_len = ciphertext.len().checked_sub(TAG_LEN)?;
            let (body, received_tag) = ciphertext.split_at(body_len);
            let seed = seed(ctx, nonce, additional_data);
            if tag(seed, body) != received_tag {
                return None;
            }
            Some(xor_stream(seed, body))
        }
    }

    const KEY1: [u8; 32] = [1; 32];
    const KEY2: [u8; 32] = [2; 32];

    fn crypters() -> (Crypter<FakeAead>, Crypter<FakeAead>) {
        (
            Crypter::new(FakeAead, &KEY1, &KEY2),
            Crypter::new(FakeAead, &KEY2, &KEY1),
        )
    }

    /// Tests that a message can be encrypted and then successfully decrypted.
    #[test]
    fn encrypt_decrypt() {
        let (mut crypter1, mut crypter2) = crypters();
        let original_message = vec![3u8, 4, 5, 6];
        let message = crypter1.encrypt(&original_message);
        let message = message.expect("encrypt");
        assert_ne!(message, original_message);
        let decrypted_message = crypter2.decrypt(&message);
        assert_eq!(decrypted_message, Some(original_message));
    }

    /// Tests that an empty message can be encrypted and decrypted.
    #[test]
    fn encrypt_decrypt_empty() {
        let (mut crypter1, mut crypter2) = crypters();
        let original_message: Vec<u8> = Vec::new();
        let message = crypter1.encrypt(&original_message).expect("encrypt");
        // Encrypting an empty message should not be a no-op.
        assert_ne!(message, original_message);
        let decrypted_message = crypter2.decrypt(&message);
        assert_eq!(decrypted_message, Some(original_message));
    }

    /// Tests that decryption fails if the wrong key is used.
    #[test]
    fn bad_key() {
        let mut crypter1 = Crypter::new(FakeAead, &KEY1, &KEY2);
        let key3 = [3u8; 32];
        let mut crypter2 = Crypter::new(FakeAead, &key3, &KEY1);
        let message = vec![3u8, 4, 5, 6];
        let encrypted = crypter1.encrypt(&message).expect("encrypt");
        assert_eq!(crypter2.decrypt(&encrypted), None);
    }

    /// Tests that decryption fails if the ciphertext is modified.
    #[test]
    fn corrupted_ciphertext() {
        let (mut crypter1, mut crypter2) = crypters();
        let message = vec![3u8, 4, 5, 6];
        let mut encrypted = crypter1.encrypt(&message).expect("encrypt");
        if let Some(first) = encrypted.first_mut() {
            *first ^= 1;
        }
        assert_eq!(crypter2.decrypt(&encrypted), None);
    }

    /// Tests encryption and decryption for a range of message sizes to check
    /// the padding logic.
    #[test]
    fn padding() {
        for i in 0..40usize {
            let (mut crypter1, mut crypter2) = crypters();
            let original_message = vec![i as u8; i];
            let message = crypter1.encrypt(&original_message).expect("encrypt");
            if !original_message.is_empty() {
                assert_ne!(message, original_message);
            }
            let decrypted_message = crypter2.decrypt(&message);
            assert_eq!(decrypted_message, Some(original_message), "size {i}");
        }
    }

    #[test]
    fn nonce_is_big_endian_counter_after_zeros() {
        assert_eq!(
            Some([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2]),
            construct_nonce(0x0102)
        );
        assert_eq!(None, construct_nonce(MAX_SEQUENCE + 1));
        assert!(construct_nonce(MAX_SEQUENCE).is_some());
    }
}
