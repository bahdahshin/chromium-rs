// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `crypto::obsolete::Md5`: an incremental MD5 hash. MD5 is obsolete. It is kept
//! for the uses that still depend on it.

use crate::primitives::ObsoletePrimitives;
use crypto_s1::primitives::HashState;

/// `crypto::obsolete::kMd5Size`.
pub const MD5_SIZE: usize = 16;

/// `crypto::obsolete::Md5`: an incremental MD5 hash.
pub struct Md5 {
    state: Box<dyn HashState>,
}

impl Md5 {
    /// `Md5::kSize`.
    pub const SIZE: usize = MD5_SIZE;

    /// `Md5::Md5()`: starts a hash.
    ///
    /// # Panics
    ///
    /// Panics if the primitive cannot start the hash (`CHECK` in C++).
    pub fn new(primitives: &dyn ObsoletePrimitives) -> Self {
        Self {
            state: primitives.md5_start(),
        }
    }

    /// `Md5::Update`, for both the `std::string_view` and the span overloads.
    pub fn update(&mut self, data: &[u8]) {
        // The primitive checks its own result, as `CHECK(EVP_DigestUpdate)` does.
        self.state.update(data);
    }

    /// `Md5::Finish(span<uint8_t, kSize>)`: writes the digest to `result`.
    ///
    /// # Panics
    ///
    /// Panics if the primitive does not return a digest of [`MD5_SIZE`] bytes
    /// (`CHECK` in C++).
    pub fn finish_into(&mut self, result: &mut [u8; MD5_SIZE]) {
        let digest = self.state.finish();
        assert_eq!(digest.len(), MD5_SIZE, "EVP_DigestFinal failed");
        result.copy_from_slice(&digest);
    }

    /// `Md5::Finish()`: returns the digest.
    ///
    /// # Panics
    ///
    /// As [`Md5::finish_into`].
    pub fn finish(&mut self) -> [u8; MD5_SIZE] {
        let mut result = [0; MD5_SIZE];
        self.finish_into(&mut result);
        result
    }

    /// `Md5::Hash`, for both the `std::string_view` and the span overloads.
    ///
    /// # Panics
    ///
    /// As [`Md5::new`] and [`Md5::finish`].
    pub fn hash(primitives: &dyn ObsoletePrimitives, data: &[u8]) -> [u8; MD5_SIZE] {
        let mut hasher = Self::new(primitives);
        hasher.update(data);
        hasher.finish()
    }

    /// `Md5::MakeMd5HasherForTesting`.
    pub fn make_md5_hasher_for_testing(primitives: &dyn ObsoletePrimitives) -> Self {
        Self::new(primitives)
    }

    /// `Md5::HashForTesting`.
    pub fn hash_for_testing(primitives: &dyn ObsoletePrimitives, data: &[u8]) -> [u8; MD5_SIZE] {
        Self::hash(primitives, data)
    }
}

impl Clone for Md5 {
    /// The copy constructor and `operator=(const Md5&)`: copies the state, as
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
        let expected = hex("9e107d9d372bb6826bd81d3542a419d6");
        let fake = FakeObsolete::new();
        assert_eq!(Md5::hash(&fake, input.as_bytes()).to_vec(), expected);
    }

    #[test]
    fn hash_for_testing_matches_hash() {
        let fake = FakeObsolete::new();
        assert_eq!(
            Md5::hash_for_testing(&fake, b"abc"),
            Md5::hash(&fake, b"abc")
        );
        assert_eq!(
            Md5::hash(&fake, b"abc").to_vec(),
            hex("900150983cd24fb0d6963f7d28e17f72")
        );
    }

    #[test]
    fn finish_with_wrong_digest_size_panics() {
        let fake = FakeObsolete::with_wrong_digest_size();
        assert!(panics(|| {
            let _ = Md5::hash(&fake, b"x");
        }));
    }
}
