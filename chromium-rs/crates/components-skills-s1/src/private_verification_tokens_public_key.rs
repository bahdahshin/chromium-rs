// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/private_verification_tokens/common/private_verification_tokens_public_key.h`
//! and `.cc`.

use chromium_base::time::Time;
use crypto_s1::hash::SHA256_SIZE;
use crypto_s1::primitives::Primitives;
use url_s3::origin::Origin;

/// `private_verification_tokens::PrivateVerificationTokensPublicKey`: a public
/// key of an issuer, with its SHA-256 key id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrivateVerificationTokensPublicKey {
    issuer: Origin,
    /// Serialized public key.
    public_key: Vec<u8>,
    /// Serialized public key proof.
    public_key_proof: Vec<u8>,
    /// The full key id: the SHA-256 hash of `public_key`.
    key_id: [u8; SHA256_SIZE],
    expiration: Time,
    version: u32,
}

impl PrivateVerificationTokensPublicKey {
    /// Creates a public key. The key id is computed with `primitives`, as
    /// `crypto::hash::Sha256` is in C++. The data is kept as bytes.
    pub fn new(
        primitives: &dyn Primitives,
        issuer: Origin,
        public_key: Vec<u8>,
        public_key_proof: Vec<u8>,
        expiration: Time,
        version: u32,
    ) -> Self {
        let key_id = crypto_s1::hash::sha256(primitives, &public_key);
        Self {
            issuer,
            public_key,
            public_key_proof,
            key_id,
            expiration,
            version,
        }
    }

    pub fn issuer(&self) -> &Origin {
        &self.issuer
    }

    pub fn public_key(&self) -> &[u8] {
        &self.public_key
    }

    pub fn public_key_proof(&self) -> &[u8] {
        &self.public_key_proof
    }

    pub fn key_id(&self) -> &[u8; SHA256_SIZE] {
        &self.key_id
    }

    /// `truncated_key_id`: the last byte of the key id.
    pub fn truncated_key_id(&self) -> u8 {
        self.key_id[SHA256_SIZE - 1]
    }

    pub fn expiration(&self) -> Time {
        self.expiration
    }

    pub fn version(&self) -> u32 {
        self.version
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::TimeDelta;
    use crypto_s1::reference::ReferencePrimitives;
    use url_parse_s1::{gurl, Url};

    use super::*;

    #[test]
    fn create() {
        let issuer = Origin::create(&Url::default(), &gurl("https://a.example"));
        let public_key: Vec<u8> = vec![2, 3, 6, 8];
        let proof: Vec<u8> = vec![1, 2, 3, 4];
        let version: u32 = 3;
        let expiration = Time::UNIX_EPOCH + TimeDelta::from_millis(42);
        let pvt_key = PrivateVerificationTokensPublicKey::new(
            &ReferencePrimitives,
            issuer.clone(),
            public_key.clone(),
            proof.clone(),
            expiration,
            version,
        );
        assert_eq!(*pvt_key.issuer(), issuer);
        assert_eq!(pvt_key.public_key(), public_key.as_slice());
        assert_eq!(pvt_key.public_key_proof(), proof.as_slice());
        // sha256 hash of {2,3,6,8} is
        // 0b5360a0e755a6c4b905a1b66307d6ea7715a2f2596bcb574f81fa5f58367a10
        // least significant byte in decimal is 16
        assert_eq!(pvt_key.truncated_key_id(), 16);
        assert_eq!(pvt_key.expiration(), expiration);
        assert_eq!(pvt_key.version(), version);
    }
}
