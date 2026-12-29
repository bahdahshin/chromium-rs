// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/web_package/signed_web_bundles/signed_web_bundle_id.h` and `.cc`.
//!
//! The base32 encoder and decoder of the C++ code are in `base32.rs`, which is
//! not in the source tree. They are taken as a [`Base32Rs`] implementation.

use components_autofill_s13::base32::{base32_decode, base32_encode, Base32EncodePolicy, Base32Rs};
use components_autofill_s7::ecdsa_p256_public_key::EcdsaP256PublicKey;
use components_autofill_s7::ed25519_public_key::Ed25519PublicKey;
use third_party_api::crypto::SecureRandom;

/// `kTypeSuffixLength`.
const TYPE_SUFFIX_LENGTH: usize = 3;
/// `kProxyModeKeyLength`. It has the size of an Ed25519 public key.
const PROXY_MODE_KEY_LENGTH: usize = 32;
/// `Ed25519PublicKey::kLength`.
const ED25519_KEY_LENGTH: usize = 32;
/// `EcdsaP256PublicKey::kLength`.
const ECDSA_P256_KEY_LENGTH: usize = 33;

const PROXY_MODE_DECODED_ID_LENGTH: usize = PROXY_MODE_KEY_LENGTH + TYPE_SUFFIX_LENGTH;
const ED25519_DECODED_ID_LENGTH: usize = ED25519_KEY_LENGTH + TYPE_SUFFIX_LENGTH;
const ECDSA_P256_DECODED_ID_LENGTH: usize = ECDSA_P256_KEY_LENGTH + TYPE_SUFFIX_LENGTH;

/// `(decoded_length * 8).div_ceil(5)`: the length of the encoded ID without padding.
const fn encoded_length(decoded_length: usize) -> usize {
    (decoded_length * 8).div_ceil(5)
}

const PROXY_MODE_ENCODED_ID_LENGTH: usize = encoded_length(PROXY_MODE_DECODED_ID_LENGTH);
const ED25519_ENCODED_ID_LENGTH: usize = encoded_length(ED25519_DECODED_ID_LENGTH);
const ECDSA_P256_ENCODED_ID_LENGTH: usize = encoded_length(ECDSA_P256_DECODED_ID_LENGTH);

type TypeSuffix = [u8; TYPE_SUFFIX_LENGTH];
const TYPE_PROXY_MODE: TypeSuffix = [0x00, 0x00, 0x02];
const TYPE_ED25519_PUBLIC_KEY: TypeSuffix = [0x00, 0x01, 0x02];
const TYPE_ECDSA_P256_PUBLIC_KEY: TypeSuffix = [0x00, 0x02, 0x02];

/// `SignedWebBundleId::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Type {
    /// Development only (the so-called proxy mode).
    ProxyMode,
    Ed25519PublicKey,
    EcdsaP256PublicKey,
}

/// `web_package::SignedWebBundleId`. A value always wraps a correctly formatted
/// ID, since the only ways to build one check the format.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SignedWebBundleId {
    // The field order gives the same ordering as the defaulted `operator<=>`:
    // the type first, then the encoded ID.
    type_: Type,
    encoded_id: String,
}

impl SignedWebBundleId {
    /// `SignedWebBundleId::Create`. Parses a base32 ID, and returns the error
    /// message of the C++ code when the ID is not valid.
    pub fn create<B: Base32Rs>(base32: &B, encoded_id: &str) -> Result<Self, String> {
        let len = encoded_id.len();
        if len != ED25519_ENCODED_ID_LENGTH && len != ECDSA_P256_ENCODED_ID_LENGTH {
            return Err(format!(
                "The signed web bundle ID must be exactly {ED25519_ENCODED_ID_LENGTH} \
                 characters long (for Ed25519) or {ECDSA_P256_ENCODED_ID_LENGTH} characters \
                 long (for ECDSA P-256), but was {len} characters long."
            ));
        }
        if !encoded_id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || (b'2'..=b'7').contains(&c))
        {
            return Err(
                "The signed web bundle ID must only contain lowercase ASCII characters and \
                 digits between 2 and 7 (without any padding)."
                    .to_owned(),
            );
        }
        // Base32 decode the ID as an array.
        let decoded_id = base32_decode(base32, encoded_id.to_ascii_uppercase().as_bytes());
        if decoded_id.len() < TYPE_SUFFIX_LENGTH {
            return Err(
                "The signed web bundle ID could not be decoded from its base32 representation."
                    .to_owned(),
            );
        }
        let type_suffix = &decoded_id[decoded_id.len() - TYPE_SUFFIX_LENGTH..];
        if type_suffix == TYPE_PROXY_MODE {
            if decoded_id.len() == PROXY_MODE_DECODED_ID_LENGTH {
                return Ok(Self::new(Type::ProxyMode, encoded_id));
            }
            return Err(format!(
                "A ProxyMode signed web bundle ID must be exactly {PROXY_MODE_ENCODED_ID_LENGTH} \
                 characters long, but was {len} characters long."
            ));
        }
        if type_suffix == TYPE_ED25519_PUBLIC_KEY {
            if decoded_id.len() == ED25519_DECODED_ID_LENGTH {
                return Ok(Self::new(Type::Ed25519PublicKey, encoded_id));
            }
            return Err(format!(
                "An Ed25519 signed web bundle ID must be exactly {ED25519_ENCODED_ID_LENGTH} \
                 characters long, but was {len} characters long."
            ));
        }
        if type_suffix == TYPE_ECDSA_P256_PUBLIC_KEY {
            if decoded_id.len() == ECDSA_P256_DECODED_ID_LENGTH {
                return Ok(Self::new(Type::EcdsaP256PublicKey, encoded_id));
            }
            return Err(format!(
                "An ECDSA P-256 signed web bundle ID must be exactly \
                 {ECDSA_P256_ENCODED_ID_LENGTH} characters long, but was {len} characters long."
            ));
        }
        Err("The signed web bundle ID has an unknown type.".to_owned())
    }

    /// `SignedWebBundleId::CreateForPublicKey(const Ed25519PublicKey&)`.
    ///
    /// # Panics
    ///
    /// Panics if the key has no bytes, which only a key made by
    /// [`Ed25519PublicKey::from_default_construct_tag`] has.
    pub fn create_for_ed25519_public_key<B: Base32Rs>(
        base32: &B,
        public_key: &Ed25519PublicKey,
    ) -> Self {
        let key = public_key.bytes().expect("Ed25519PublicKey has no bytes");
        let mut decoded_id = Vec::with_capacity(ED25519_DECODED_ID_LENGTH);
        decoded_id.extend_from_slice(key);
        decoded_id.extend_from_slice(&TYPE_ED25519_PUBLIC_KEY);
        Self::new(
            Type::Ed25519PublicKey,
            &encode_lowercase(base32, &decoded_id),
        )
    }

    /// `SignedWebBundleId::CreateForPublicKey(const EcdsaP256PublicKey&)`.
    ///
    /// # Panics
    ///
    /// Panics if the key has no bytes, which only a key made by
    /// [`EcdsaP256PublicKey::from_default_construct_tag`] has.
    pub fn create_for_ecdsa_p256_public_key<B: Base32Rs>(
        base32: &B,
        public_key: &EcdsaP256PublicKey,
    ) -> Self {
        let key = public_key.bytes().expect("EcdsaP256PublicKey has no bytes");
        let mut decoded_id = Vec::with_capacity(ECDSA_P256_DECODED_ID_LENGTH);
        decoded_id.extend_from_slice(key);
        decoded_id.extend_from_slice(&TYPE_ECDSA_P256_PUBLIC_KEY);
        Self::new(
            Type::EcdsaP256PublicKey,
            &encode_lowercase(base32, &decoded_id),
        )
    }

    /// `SignedWebBundleId::CreateForProxyMode`.
    pub fn create_for_proxy_mode<B: Base32Rs>(
        base32: &B,
        data: &[u8; PROXY_MODE_KEY_LENGTH],
    ) -> Self {
        let mut decoded_id = Vec::with_capacity(PROXY_MODE_DECODED_ID_LENGTH);
        decoded_id.extend_from_slice(data);
        decoded_id.extend_from_slice(&TYPE_PROXY_MODE);
        Self::new(Type::ProxyMode, &encode_lowercase(base32, &decoded_id))
    }

    /// `SignedWebBundleId::CreateRandomForProxyMode`.
    pub fn create_random_for_proxy_mode<B: Base32Rs>(rng: &dyn SecureRandom, base32: &B) -> Self {
        let mut random_bytes = [0u8; PROXY_MODE_KEY_LENGTH];
        rng.fill(&mut random_bytes);
        Self::create_for_proxy_mode(base32, &random_bytes)
    }

    /// `is_for_proxy_mode()`.
    pub fn is_for_proxy_mode(&self) -> bool {
        self.type_ == Type::ProxyMode
    }

    /// `type()`.
    pub fn type_(&self) -> Type {
        self.type_
    }

    /// `id()`: the encoded ID.
    pub fn id(&self) -> &str {
        &self.encoded_id
    }

    fn new(type_: Type, encoded_id: &str) -> Self {
        Self {
            type_,
            encoded_id: encoded_id.to_owned(),
        }
    }
}

/// `operator<<`: writes the encoded ID.
impl std::fmt::Display for SignedWebBundleId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.encoded_id)
    }
}

/// Encodes without padding, and lowercases the result.
fn encode_lowercase<B: Base32Rs>(base32: &B, decoded_id: &[u8]) -> String {
    base32_encode(base32, decoded_id, Base32EncodePolicy::OmitPadding).to_ascii_lowercase()
}

#[cfg(test)]
mod tests;
