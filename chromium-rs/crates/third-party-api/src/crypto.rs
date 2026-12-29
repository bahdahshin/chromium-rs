// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Cryptography. Ports never implement any of this themselves.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HashKind {
    Sha1,
    Sha256,
    Sha384,
    Sha512,
}

/// Hashes and message authentication.
pub trait Digest {
    fn hash(&self, kind: HashKind, data: &[u8]) -> Vec<u8>;
    fn hmac(&self, kind: HashKind, key: &[u8], data: &[u8]) -> Vec<u8>;
    /// `crypto::HkdfSha256` and similar.
    fn hkdf(&self, kind: HashKind, secret: &[u8], salt: &[u8], info: &[u8], len: usize) -> Vec<u8>;
}

/// `crypto::Aead`: authenticated encryption with one key.
pub trait Aead {
    fn seal(&self, plaintext: &[u8], nonce: &[u8], additional_data: &[u8]) -> Vec<u8>;
    /// `None` if the data was changed.
    fn open(&self, ciphertext: &[u8], nonce: &[u8], additional_data: &[u8]) -> Option<Vec<u8>>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SignatureKind {
    RsaPkcs1Sha1,
    RsaPkcs1Sha256,
    RsaPssSha256,
    EcdsaSha256,
    Ed25519,
}

/// `crypto::SignatureVerifier`. The key is a DER SubjectPublicKeyInfo.
pub trait Verifier {
    fn verify(&self, kind: SignatureKind, public_key: &[u8], data: &[u8], signature: &[u8])
        -> bool;
}

/// A private key that signs.
pub trait Signer {
    fn kind(&self) -> SignatureKind;
    fn public_key(&self) -> Vec<u8>;
    fn sign(&self, data: &[u8]) -> Option<Vec<u8>>;
}

/// `crypto::RandBytes`.
pub trait SecureRandom {
    fn fill(&self, out: &mut [u8]);
}
