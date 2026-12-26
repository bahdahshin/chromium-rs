// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The cryptographic primitives that this crate calls.
//!
//! The primitives are BoringSSL in Chromium. They are not ported here: the caller
//! supplies an implementation of [`Primitives`]. The logic around each call (sizes,
//! checks, streaming state) is in this crate.

use crate::hash::HashKind;

/// An incremental hash in progress, such as `EVP_MD_CTX`.
pub trait HashState {
    fn update(&mut self, data: &[u8]);
    /// Returns the digest and ends the hash. Calling it again is not allowed.
    fn finish(&mut self) -> Vec<u8>;
    fn digest_size(&self) -> usize;
    /// Copies the state, as `EVP_MD_CTX_copy_ex` does.
    fn clone_state(&self) -> Box<dyn HashState>;
}

/// An incremental HMAC in progress, such as `HMAC_CTX`.
pub trait HmacState {
    fn update(&mut self, data: &[u8]);
    /// Returns the MAC, whose length is the digest size of the hash.
    fn finish(&mut self) -> Vec<u8>;
}

/// The primitives. Every method is a single library call.
///
/// Inputs are checked by this crate before the call, so an implementation may
/// assume the sizes are valid (for example, an AES key of 16 or 32 bytes).
pub trait Primitives {
    /// `EVP_DigestInit` for `kind`.
    fn hash_start(&self, kind: HashKind) -> Box<dyn HashState>;
    /// `HMAC_Init_ex` for `kind` and `key`.
    fn hmac_start(&self, kind: HashKind, key: &[u8]) -> Box<dyn HmacState>;
    /// `HKDF`. Returns false on failure.
    fn hkdf(&self, kind: HashKind, secret: &[u8], salt: &[u8], info: &[u8], out: &mut [u8])
        -> bool;
    /// `PKCS5_PBKDF2_HMAC_SHA1`. Returns false on failure.
    fn pbkdf2_hmac_sha1(
        &self,
        password: &[u8],
        salt: &[u8],
        iterations: u32,
        out: &mut [u8],
    ) -> bool;
    /// `EVP_PBE_scrypt`. Returns false on failure.
    fn scrypt(
        &self,
        password: &[u8],
        salt: &[u8],
        params: &crate::kdf::ScryptParams,
        out: &mut [u8],
    ) -> bool;
    /// AES-CBC encryption with PKCS#7 padding. The key is 16 or 32 bytes.
    fn aes_cbc_encrypt(&self, key: &[u8], iv: &[u8; 16], plaintext: &[u8]) -> Vec<u8>;
    /// AES-CBC decryption. Returns `None` if the padding is not valid.
    fn aes_cbc_decrypt(&self, key: &[u8], iv: &[u8; 16], ciphertext: &[u8]) -> Option<Vec<u8>>;
    /// AES-CTR with a 128-bit big-endian counter. `input` and `output` have the
    /// same length. Returns false if the key size is not supported.
    fn aes_ctr(&self, key: &[u8], counter: &[u8; 16], input: &[u8], output: &mut [u8]) -> bool;
    /// `ERR_clear_error`: empties the library's error queue for this thread.
    fn clear_errors(&self);
}
