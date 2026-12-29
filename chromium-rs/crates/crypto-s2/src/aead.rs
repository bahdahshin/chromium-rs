// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `crypto/aead.h` and `crypto/aead.cc`: authenticated encryption with
//! associated data.
//!
//! The library is supplied by the caller through [`AeadLibrary`]. [`Aead`] keeps
//! one library context, so repeated calls with one key skip the setup.

use crate::check_bool;

/// `crypto::aead::Algorithm`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
    Aes128CtrHmacSha256,
    Aes128Gcm,
    Aes256Gcm,
    Aes256GcmSiv,
    ChaCha20Poly1305,
}

/// The BoringSSL AEAD functions.
///
/// The context is an `EVP_AEAD_CTX`, which holds a key. The methods return
/// `None` where the C++ call returns 0. Sizes are the library's, so
/// `key_length` is what `EVP_AEAD_key_length` gives.
pub trait AeadLibrary {
    /// An `EVP_AEAD_CTX` that holds a key.
    type Context;

    /// `EVP_AEAD_key_length`.
    fn key_length(&self, algorithm: Algorithm) -> usize;
    /// `EVP_AEAD_nonce_length`.
    fn nonce_length(&self, algorithm: Algorithm) -> usize;
    /// `EVP_AEAD_max_overhead`.
    fn max_overhead(&self, algorithm: Algorithm) -> usize;
    /// `EVP_AEAD_CTX_init` with the default tag length. `key` has the length
    /// that `key_length` gives.
    fn init(&self, algorithm: Algorithm, key: &[u8]) -> Option<Self::Context>;
    /// `EVP_AEAD_CTX_seal`. Returns the ciphertext with its tag.
    fn seal(
        &self,
        ctx: &Self::Context,
        nonce: &[u8],
        plaintext: &[u8],
        additional_data: &[u8],
    ) -> Option<Vec<u8>>;
    /// `EVP_AEAD_CTX_open`. Returns the plaintext if the tag checks out.
    fn open(
        &self,
        ctx: &Self::Context,
        nonce: &[u8],
        ciphertext: &[u8],
        additional_data: &[u8],
    ) -> Option<Vec<u8>>;
}

/// `AeadForAlgorithm`. The library takes the [`Algorithm`] directly, so this is
/// the identity.
#[must_use]
pub fn aead_for_algorithm(algorithm: Algorithm) -> Algorithm {
    algorithm
}

/// `crypto::aead::KeySizeFor`.
pub fn key_size_for<L: AeadLibrary>(lib: &L, algorithm: Algorithm) -> usize {
    lib.key_length(aead_for_algorithm(algorithm))
}

/// `crypto::aead::NonceSizeFor`.
pub fn nonce_size_for<L: AeadLibrary>(lib: &L, algorithm: Algorithm) -> usize {
    lib.nonce_length(aead_for_algorithm(algorithm))
}

/// `crypto::aead::Seal`: a one-shot seal.
///
/// # Panics
///
/// Panics if `key` or `nonce` has the wrong size for `algorithm`.
pub fn seal<L: AeadLibrary>(
    lib: &L,
    algorithm: Algorithm,
    key: &[u8],
    plaintext: &[u8],
    nonce: &[u8],
    associated_data: &[u8],
) -> Vec<u8> {
    let aead = Aead::new(lib, algorithm, key);
    aead.seal(plaintext, nonce, associated_data)
}

/// `crypto::aead::Open`: a one-shot open. Returns `None` if authentication fails.
///
/// # Panics
///
/// Panics if `key` or `nonce` has the wrong size for `algorithm`.
pub fn open<L: AeadLibrary>(
    lib: &L,
    algorithm: Algorithm,
    key: &[u8],
    ciphertext: &[u8],
    nonce: &[u8],
    associated_data: &[u8],
) -> Option<Vec<u8>> {
    let aead = Aead::new(lib, algorithm, key);
    aead.open(ciphertext, nonce, associated_data)
}

/// `crypto::Aead`: an AEAD context for one key.
///
/// The C++ class is not copyable, so this type is not `Clone` either.
pub struct Aead<'a, L: AeadLibrary> {
    lib: &'a L,
    algorithm: Algorithm,
    ctx: L::Context,
}

impl<'a, L: AeadLibrary> Aead<'a, L> {
    /// `Aead::AES_128_CTR_HMAC_SHA256`: the algorithm names of the C++ class.
    pub const AES_128_CTR_HMAC_SHA256: Algorithm = Algorithm::Aes128CtrHmacSha256;
    /// `Aead::AES_256_GCM`.
    pub const AES_256_GCM: Algorithm = Algorithm::Aes256Gcm;
    /// `Aead::AES_256_GCM_SIV`.
    pub const AES_256_GCM_SIV: Algorithm = Algorithm::Aes256GcmSiv;
    /// `Aead::CHACHA20_POLY1305`.
    pub const CHACHA20_POLY1305: Algorithm = Algorithm::ChaCha20Poly1305;

    /// `Aead::Aead(algorithm, key)`.
    ///
    /// # Panics
    ///
    /// Panics if `key` does not have the key size of `algorithm`, or if the
    /// library rejects the key.
    pub fn new(lib: &'a L, algorithm: Algorithm, key: &[u8]) -> Self {
        check_bool(
            key.len() == lib.key_length(algorithm),
            "CHECK_EQ(key.size(), EVP_AEAD_key_length)",
        );
        let ctx = lib.init(algorithm, key);
        let Some(ctx) = ctx else {
            panic!("CHECK(EVP_AEAD_CTX_init) failed");
        };
        Self {
            lib,
            algorithm,
            ctx,
        }
    }

    /// `Aead::Seal` with spans. Returns the ciphertext with its tag.
    ///
    /// # Panics
    ///
    /// Panics if `nonce` has the wrong size, if the plaintext length plus the
    /// overhead overflows, or if the library fails.
    pub fn seal(&self, plaintext: &[u8], nonce: &[u8], additional_data: &[u8]) -> Vec<u8> {
        self.seal_impl(plaintext, nonce, additional_data)
    }

    /// `Aead::Seal` with `std::string_view` (the legacy overload). Returns the
    /// ciphertext, or `None` where the C++ returns false and clears the output.
    ///
    /// # Panics
    ///
    /// Panics if `nonce` has the wrong size, or if the lengths overflow.
    pub fn seal_legacy(
        &self,
        plaintext: &[u8],
        nonce: &[u8],
        additional_data: &[u8],
    ) -> Option<Vec<u8>> {
        self.check_max_output(plaintext.len());
        self.seal_impl_opt(plaintext, nonce, additional_data)
    }

    /// `Aead::Open` with spans. Returns `None` if authentication fails.
    ///
    /// # Panics
    ///
    /// Panics if `nonce` has the wrong size.
    pub fn open(&self, ciphertext: &[u8], nonce: &[u8], additional_data: &[u8]) -> Option<Vec<u8>> {
        self.open_impl(ciphertext, nonce, additional_data)
    }

    /// `Aead::Open` with `std::string_view` (the legacy overload). Returns the
    /// plaintext, or `None` where the C++ returns false and clears the output.
    ///
    /// # Panics
    ///
    /// Panics if `nonce` has the wrong size.
    pub fn open_legacy(
        &self,
        ciphertext: &[u8],
        nonce: &[u8],
        additional_data: &[u8],
    ) -> Option<Vec<u8>> {
        self.open_impl(ciphertext, nonce, additional_data)
    }

    /// `Aead::KeyLength`.
    pub fn key_length(&self) -> usize {
        key_size_for(self.lib, self.algorithm)
    }

    /// `Aead::NonceLength`.
    pub fn nonce_length(&self) -> usize {
        nonce_size_for(self.lib, self.algorithm)
    }

    /// Checks the C++ `CheckAdd(plaintext.size(), EVP_AEAD_max_overhead)`.
    fn check_max_output(&self, plaintext_len: usize) {
        assert!(
            plaintext_len
                .checked_add(self.lib.max_overhead(self.algorithm))
                .is_some(),
            "CheckAdd overflowed"
        );
    }

    /// The private `Aead::Seal` with a span output. Here it returns the bytes
    /// that the library wrote.
    fn seal_impl(&self, plaintext: &[u8], nonce: &[u8], additional_data: &[u8]) -> Vec<u8> {
        self.check_max_output(plaintext.len());
        let Some(ciphertext) = self.seal_impl_opt(plaintext, nonce, additional_data) else {
            panic!("CHECK(output_length) failed");
        };
        ciphertext
    }

    /// Seals after the size checks. `None` if the library fails.
    fn seal_impl_opt(
        &self,
        plaintext: &[u8],
        nonce: &[u8],
        additional_data: &[u8],
    ) -> Option<Vec<u8>> {
        assert!(
            nonce.len() == self.nonce_length(),
            "CHECK_EQ(NonceLength(), nonce.size())"
        );
        self.lib.seal(&self.ctx, nonce, plaintext, additional_data)
    }

    /// The private `Aead::Open` with a span output.
    fn open_impl(
        &self,
        ciphertext: &[u8],
        nonce: &[u8],
        additional_data: &[u8],
    ) -> Option<Vec<u8>> {
        assert!(
            nonce.len() == self.nonce_length(),
            "CHECK_EQ(NonceLength(), nonce.size())"
        );
        self.lib.open(&self.ctx, nonce, ciphertext, additional_data)
    }
}

#[cfg(test)]
mod tests;
