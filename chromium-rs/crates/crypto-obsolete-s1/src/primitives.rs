// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The BoringSSL calls that this crate makes for the obsolete hashes and for
//! signatures. The library is not ported here: the caller supplies an
//! implementation of each trait, and the logic around each call is in this crate.

use crypto_s1::primitives::{HashState, HmacState};
use third_party_api::crypto::HashKind;

/// The calls for SHA-1 and MD5, which crypto-s1's [`crypto_s1::primitives::Primitives`]
/// does not offer.
pub trait ObsoletePrimitives {
    /// `EVP_DigestInit` with `EVP_sha1()`.
    fn sha1_start(&self) -> Box<dyn HashState>;
    /// `EVP_DigestInit` with `EVP_md5()`.
    fn md5_start(&self) -> Box<dyn HashState>;
    /// `HMAC_Init_ex` with `EVP_sha1()` and `key`.
    fn hmac_sha1_start(&self, key: &[u8]) -> Box<dyn HmacState>;
}

/// The type of an `EVP_PKEY`, as `EVP_PKEY_id` reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyType {
    /// `EVP_PKEY_RSA`.
    Rsa,
    /// `EVP_PKEY_EC`.
    Ec,
    /// `EVP_PKEY_ED25519`.
    Ed25519,
    /// `EVP_PKEY_ML_DSA_44`.
    MlDsa44,
    /// `EVP_PKEY_ML_DSA_65`.
    MlDsa65,
    /// `EVP_PKEY_ML_DSA_87`.
    MlDsa87,
    /// Any other key type.
    Other,
}

/// An `EVP_MD_CTX` with its `EVP_PKEY_CTX`, from `EVP_DigestSignInit` or
/// `EVP_DigestVerifyInit`.
pub trait DigestContext {
    /// `EVP_DigestSignUpdate` or `EVP_DigestVerifyUpdate`. Returns false on
    /// failure.
    fn update(&mut self, data: &[u8]) -> bool;
    /// `EVP_DigestSignFinal`, which returns the whole signature. `None` on
    /// failure.
    fn sign_final(&mut self) -> Option<Vec<u8>>;
    /// `EVP_DigestVerifyFinal`. True if `signature` is valid.
    fn verify_final(&mut self, signature: &[u8]) -> bool;
    /// `EVP_DigestSign` for a whole message in one call. `None` on failure.
    fn sign_oneshot(&mut self, data: &[u8]) -> Option<Vec<u8>>;
    /// `EVP_DigestVerify` for a whole message in one call. True if
    /// `signature` is valid.
    fn verify_oneshot(&mut self, signature: &[u8], data: &[u8]) -> bool;
    /// Sets RSA-PSS padding, the MGF1 digest `mgf1_md`, and a salt length equal
    /// to the digest size (`EVP_PKEY_CTX_set_rsa_padding`,
    /// `EVP_PKEY_CTX_set_rsa_mgf1_md` and `EVP_PKEY_CTX_set_rsa_pss_saltlen`).
    /// Returns false if any of them fails.
    fn set_rsa_pss(&mut self, mgf1_md: HashKind) -> bool;
}

/// The calls for `crypto::sign`. The key types are supplied by the caller: in
/// Chromium they are `crypto::keypair::PrivateKey` and `PublicKey`.
pub trait SignPrimitives {
    /// The private key, held as an `EVP_PKEY`.
    type PrivateKey;
    /// The public key, held as an `EVP_PKEY`.
    type PublicKey;
    /// `EVP_PKEY_id` of `key`.
    fn private_key_type(&self, key: &Self::PrivateKey) -> KeyType;
    /// `EVP_PKEY_id` of `key`.
    fn public_key_type(&self, key: &Self::PublicKey) -> KeyType;
    /// `EVP_DigestSignInit` with `md`, or with no digest if `md` is `None`.
    fn digest_sign_init(
        &self,
        key: &Self::PrivateKey,
        md: Option<HashKind>,
    ) -> Option<Box<dyn DigestContext>>;
    /// `EVP_DigestVerifyInit` with `md`, or with no digest if `md` is `None`.
    fn digest_verify_init(
        &self,
        key: &Self::PublicKey,
        md: Option<HashKind>,
    ) -> Option<Box<dyn DigestContext>>;
}
