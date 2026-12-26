// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `crypto::obsolete::Sha1`: SHA-1 and HMAC-SHA1. SHA-1 is obsolete. It is kept
//! for the uses that still depend on it.

use crate::primitives::ObsoletePrimitives;
use crypto_s1::primitives::HashState;
use crypto_s1::secure_util::secure_mem_equal;

/// `crypto::obsolete::kSha1Size`.
pub const SHA1_SIZE: usize = 20;

/// `crypto::obsolete::Sha1`: an incremental SHA-1 hash.
///
/// The hash is started by [`Sha1::new`] and needs the primitives that compute
/// it, so each call that starts a hash takes them.
pub struct Sha1 {
    state: Box<dyn HashState>,
}

impl Sha1 {
    /// `Sha1::kSize`.
    pub const SIZE: usize = SHA1_SIZE;

    /// `Sha1::Sha1()`: starts a hash.
    ///
    /// # Panics
    ///
    /// Panics if the primitive cannot start the hash (`CHECK` in C++).
    pub fn new(primitives: &dyn ObsoletePrimitives) -> Self {
        Self {
            state: primitives.sha1_start(),
        }
    }

    /// `Sha1::Update`, for both the `std::string_view` and the span overloads.
    pub fn update(&mut self, data: &[u8]) {
        // The primitive checks its own result, as `CHECK(EVP_DigestUpdate)` does.
        self.state.update(data);
    }

    /// `Sha1::Finish(span<uint8_t, kSize>)`: writes the digest to `result`.
    ///
    /// # Panics
    ///
    /// Panics if the primitive does not return a digest of [`SHA1_SIZE`] bytes
    /// (`CHECK` in C++).
    pub fn finish_into(&mut self, result: &mut [u8; SHA1_SIZE]) {
        let digest = self.state.finish();
        assert_eq!(digest.len(), SHA1_SIZE, "EVP_DigestFinal failed");
        result.copy_from_slice(&digest);
    }

    /// `Sha1::Finish()`: returns the digest.
    ///
    /// # Panics
    ///
    /// As [`Sha1::finish_into`].
    pub fn finish(&mut self) -> [u8; SHA1_SIZE] {
        let mut result = [0; SHA1_SIZE];
        self.finish_into(&mut result);
        result
    }

    /// `Sha1::Hash`, for both the `std::string_view` and the span overloads.
    ///
    /// # Panics
    ///
    /// As [`Sha1::new`] and [`Sha1::finish`].
    pub fn hash(primitives: &dyn ObsoletePrimitives, data: &[u8]) -> [u8; SHA1_SIZE] {
        let mut hasher = Self::new(primitives);
        hasher.update(data);
        hasher.finish()
    }

    /// `Sha1::SignHmac`: an HMAC-SHA1 tag over `data` using `key`.
    ///
    /// # Panics
    ///
    /// Panics if the primitive does not return a tag of [`SHA1_SIZE`] bytes
    /// (`CHECK` in C++).
    pub fn sign_hmac(
        primitives: &dyn ObsoletePrimitives,
        key: &[u8],
        data: &[u8],
    ) -> [u8; SHA1_SIZE] {
        let mut state = primitives.hmac_sha1_start(key);
        state.update(data);
        let mac = state.finish();
        assert_eq!(mac.len(), SHA1_SIZE, "HMAC failed");
        let mut result = [0; SHA1_SIZE];
        result.copy_from_slice(&mac);
        result
    }

    /// `Sha1::VerifyHmac`: true if `hmac` is the tag of `data` under `key`. The
    /// comparison takes the same time whatever the result.
    ///
    /// # Panics
    ///
    /// As [`Sha1::sign_hmac`].
    #[must_use]
    pub fn verify_hmac(
        primitives: &dyn ObsoletePrimitives,
        key: &[u8],
        data: &[u8],
        hmac: &[u8; SHA1_SIZE],
    ) -> bool {
        secure_mem_equal(&Self::sign_hmac(primitives, key, data), hmac)
    }

    /// `Sha1::MakeSha1HasherForTesting`.
    pub fn make_sha1_hasher_for_testing(primitives: &dyn ObsoletePrimitives) -> Self {
        Self::new(primitives)
    }

    /// `Sha1::HashForTesting`.
    pub fn hash_for_testing(primitives: &dyn ObsoletePrimitives, data: &[u8]) -> [u8; SHA1_SIZE] {
        Self::hash(primitives, data)
    }

    /// `Sha1::SignHmacForTesting`.
    pub fn sign_hmac_for_testing(
        primitives: &dyn ObsoletePrimitives,
        key: &[u8],
        data: &[u8],
    ) -> [u8; SHA1_SIZE] {
        Self::sign_hmac(primitives, key, data)
    }

    /// `Sha1::VerifyHmacForTesting`.
    #[must_use]
    pub fn verify_hmac_for_testing(
        primitives: &dyn ObsoletePrimitives,
        key: &[u8],
        data: &[u8],
        hmac: &[u8; SHA1_SIZE],
    ) -> bool {
        Self::verify_hmac(primitives, key, data, hmac)
    }
}

impl Clone for Sha1 {
    /// The copy constructor and `operator=(const Sha1&)`: copies the state, as
    /// `EVP_MD_CTX_copy_ex` does.
    fn clone(&self) -> Self {
        Self {
            state: self.state.clone_state(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{hex, panics, FakeObsolete};

    #[test]
    fn known_answer() {
        let input = "The quick brown fox jumps over the lazy dog";
        let expected = hex("2fd4e1c67a2d28fced849ee1bb76e7391b93eb12");
        let fake = FakeObsolete::new(|t| {
            t.sha1.push((input.as_bytes().to_vec(), expected.clone()));
        });
        assert_eq!(Sha1::hash(&fake, input.as_bytes()).to_vec(), expected);
    }

    #[test]
    fn streaming_matches_one_shot() {
        let input = "The quick brown fox jumps over the lazy dog";
        let expected = hex("2fd4e1c67a2d28fced849ee1bb76e7391b93eb12");
        let fake = FakeObsolete::new(|t| {
            t.sha1.push((input.as_bytes().to_vec(), expected.clone()));
        });
        let mut hasher = Sha1::new(&fake);
        hasher.update(&input.as_bytes()[..10]);
        // The copy has the same state, so it gets the same digest from the rest.
        let mut copy = hasher.clone();
        hasher.update(&input.as_bytes()[10..]);
        copy.update(&input.as_bytes()[10..]);
        let mut out = [0; SHA1_SIZE];
        hasher.finish_into(&mut out);
        assert_eq!(out.to_vec(), expected);
        assert_eq!(copy.finish().to_vec(), expected);
    }

    #[test]
    fn hmac_known_answer() {
        let fake = FakeObsolete::new(|t| {
            t.hmac.push((
                vec![0x0b; 20],
                b"Hi There".to_vec(),
                hex("b617318655057264e28bc0b6fb378c8ef146be00"),
            ));
            t.hmac.push((
                b"Jefe".to_vec(),
                b"what do ya want for nothing?".to_vec(),
                hex("effcdf6ae5eb2fa2d27416d5f184df9c259a7c79"),
            ));
            t.hmac.push((
                vec![0xaa; 20],
                vec![0xdd; 50],
                hex("125d7342b9ac11cd91a39af48aa17b4f63f175d3"),
            ));
            t.hmac.push((
                vec![0xaa; 80],
                b"Test Using Larger Than Block-Size Key - Hash Key First".to_vec(),
                hex("aa4ae5e15272d00e95705637ce8a3b55ed402112"),
            ));
        });

        let cases: [(Vec<u8>, Vec<u8>, &str); 4] = [
            (
                vec![0x0b; 20],
                b"Hi There".to_vec(),
                "b617318655057264e28bc0b6fb378c8ef146be00",
            ),
            (
                b"Jefe".to_vec(),
                b"what do ya want for nothing?".to_vec(),
                "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79",
            ),
            (
                vec![0xaa; 20],
                vec![0xdd; 50],
                "125d7342b9ac11cd91a39af48aa17b4f63f175d3",
            ),
            (
                vec![0xaa; 80],
                b"Test Using Larger Than Block-Size Key - Hash Key First".to_vec(),
                "aa4ae5e15272d00e95705637ce8a3b55ed402112",
            ),
        ];
        for (key, data, expected) in cases {
            let result = Sha1::sign_hmac(&fake, &key, &data);
            assert_eq!(result.to_vec(), hex(expected));
            assert!(Sha1::verify_hmac(&fake, &key, &data, &result));
        }
    }

    #[test]
    fn hmac_verify_failures() {
        let key = vec![0xaa; 20];
        let data = vec![0xdd; 50];
        let tag_bytes = hex("125d7342b9ac11cd91a39af48aa17b4f63f175d3");
        // The tags that the wrong key and the wrong data give. They are not
        // equal to `tag_bytes`, which is what the check relies on.
        let mut wrong_key = key.clone();
        wrong_key[0] ^= 0x01;
        let mut wrong_data = data.clone();
        wrong_data[0] ^= 0x01;
        let fake = FakeObsolete::new(|t| {
            t.hmac.push((key.clone(), data.clone(), tag_bytes.clone()));
            t.hmac
                .push((wrong_key.clone(), data.clone(), vec![0x11; 20]));
            t.hmac
                .push((key.clone(), wrong_data.clone(), vec![0x22; 20]));
        });
        let tag = Sha1::sign_hmac(&fake, &key, &data);
        assert!(Sha1::verify_hmac(&fake, &key, &data, &tag));

        let mut bad_first_byte = tag;
        bad_first_byte[0] ^= 0x01;
        assert!(!Sha1::verify_hmac(&fake, &key, &data, &bad_first_byte));

        let mut bad_last_byte = tag;
        bad_last_byte[SHA1_SIZE - 1] ^= 0x80;
        assert!(!Sha1::verify_hmac(&fake, &key, &data, &bad_last_byte));

        assert!(!Sha1::verify_hmac(&fake, &wrong_key, &data, &tag));
        assert!(!Sha1::verify_hmac(&fake, &key, &wrong_data, &tag));
    }

    #[test]
    fn hmac_empty_inputs() {
        let expected = hex("fbdb1d1b18aa6c08324b7d64b71fb76370690e1d");
        let non_empty = b"data";
        let empty_key_tag_bytes = hex("257d2c35443af1e2fe590bcf71d7cfc2e7253310");
        let empty_data_tag_bytes = hex("f4c2c7ad50fbb334463a8ca9d4e539a2007ffe10");
        let fake = FakeObsolete::new(|t| {
            t.hmac.push((Vec::new(), Vec::new(), expected.clone()));
            t.hmac
                .push((Vec::new(), non_empty.to_vec(), empty_key_tag_bytes.clone()));
            t.hmac
                .push((non_empty.to_vec(), Vec::new(), empty_data_tag_bytes.clone()));
        });
        let empty_tag = Sha1::sign_hmac(&fake, &[], &[]);
        assert_eq!(empty_tag.to_vec(), expected);
        assert!(Sha1::verify_hmac(&fake, &[], &[], &empty_tag));

        let empty_key_tag = Sha1::sign_hmac(&fake, &[], non_empty);
        assert!(Sha1::verify_hmac(&fake, &[], non_empty, &empty_key_tag));
        assert_ne!(empty_key_tag, empty_tag);

        let empty_data_tag = Sha1::sign_hmac(&fake, non_empty, &[]);
        assert!(Sha1::verify_hmac(&fake, non_empty, &[], &empty_data_tag));
        assert_ne!(empty_data_tag, empty_tag);
    }

    #[test]
    fn hmac_for_testing() {
        let key = vec![0xaa; 20];
        let data = vec![0xdd; 50];
        let fake = FakeObsolete::new(|t| {
            t.hmac.push((
                key.clone(),
                data.clone(),
                hex("125d7342b9ac11cd91a39af48aa17b4f63f175d3"),
            ));
        });
        let mut tag = Sha1::sign_hmac_for_testing(&fake, &key, &data);
        assert!(Sha1::verify_hmac_for_testing(&fake, &key, &data, &tag));
        tag[0] ^= 0x01;
        assert!(!Sha1::verify_hmac_for_testing(&fake, &key, &data, &tag));
    }

    #[test]
    fn finish_with_wrong_digest_size_panics() {
        // A primitive that returns the wrong size is a CHECK failure in C++.
        let fake = FakeObsolete::new(|t| {
            t.sha1.push((b"x".to_vec(), vec![1, 2, 3]));
        });
        assert!(panics(|| {
            let _ = Sha1::hash(&fake, b"x");
        }));
    }
}
