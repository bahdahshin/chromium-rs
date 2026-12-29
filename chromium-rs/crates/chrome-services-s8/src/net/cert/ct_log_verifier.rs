// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the parts of `net/cert/ct_log_verifier.{h,cc}` that check an SCT:
//! `CTLogVerifier::Create`, `CTLogVerifier::Verify`, and the helpers they use.
//!
//! `ct_log_verifier.cc` is in no slice. Not ported here: `VerifySignedTreeHead`,
//! `VerifyConsistencyProof` and `VerifyAuditProof`, which check tree heads and
//! Merkle proofs and are not used by the extractor.
//!
//! The C++ parses the key with `crypto::keypair::PublicKey` and verifies the
//! signature with `crypto::sign::Verify`. Here the key is read from its DER
//! SubjectPublicKeyInfo, and the signature check is the trait `Verifier`, which
//! the caller supplies. The C++ keeps only the RSA and ECDSA kinds, so a key of
//! any other type gives `None`, as `Create` gives `nullptr`.

use std::sync::Arc;

use net_cert_s2::ct_sct_to_string::{SSL_SIGN_ECDSA_SECP256R1_SHA256, SSL_SIGN_RSA_PKCS1_SHA256};
use net_cert_s2::signed_certificate_timestamp::{SignedCertificateTimestamp, SignedEntryData};
use third_party_api::crypto::{Digest, HashKind, SignatureKind, Verifier};

use super::ct_objects_extractor::Cbs;
use super::ct_serialization::{encode_signed_entry, encode_v1_sct_signed_data};

/// The size of a SHA-256 hash, `crypto::hash::kSha256Size`.
const SHA256_SIZE: usize = 32;

const TAG_INTEGER: u8 = 0x02;
const TAG_BIT_STRING: u8 = 0x03;
const TAG_NULL: u8 = 0x05;
const TAG_OBJECT: u8 = 0x06;
const TAG_SEQUENCE: u8 = 0x30;

/// `id-ecPublicKey`, 1.2.840.10045.2.1.
const OID_EC_PUBLIC_KEY: &[u8] = &[0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x02, 0x01];
/// `rsaEncryption`, 1.2.840.113549.1.1.1.
const OID_RSA_ENCRYPTION: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x01, 0x01];
/// `prime256v1` (P-256), 1.2.840.10045.3.1.7.
const OID_PRIME256V1: &[u8] = &[0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x03, 0x01, 0x07];
/// `secp224r1` (P-224), 1.3.132.0.33.
const OID_SECP224R1: &[u8] = &[0x2B, 0x81, 0x04, 0x00, 0x21];
/// `secp384r1` (P-384), 1.3.132.0.34.
const OID_SECP384R1: &[u8] = &[0x2B, 0x81, 0x04, 0x00, 0x22];
/// `secp521r1` (P-521), 1.3.132.0.35.
const OID_SECP521R1: &[u8] = &[0x2B, 0x81, 0x04, 0x00, 0x23];

/// The smallest RSA modulus that `IsRsa2048OrGreater` accepts, in bits.
const MIN_RSA_MODULUS_BITS: usize = 2048;

/// `CTLogVerifier`: checks the signatures of one log.
#[derive(Debug)]
pub struct CtLogVerifier {
    /// The SHA-256 of the log's public key, which is the log ID of its SCTs.
    key_id: Vec<u8>,
    description: String,
    /// The DER SubjectPublicKeyInfo of the log's key.
    public_key: Vec<u8>,
    signature_kind: SignatureKind,
}

/// Reads the kind of a SubjectPublicKeyInfo, as `CTLogVerifier::Create` does.
/// Returns the signature kind for an RSA key of at least 2048 bits, or for an
/// EC key on a named curve. Any other key gives `None`.
fn signature_kind_for_spki(spki: &[u8]) -> Option<SignatureKind> {
    let mut outer = Cbs::new(spki);
    let mut spki_cbs = Cbs::new(outer.get_asn1(TAG_SEQUENCE)?);
    if outer.len() != 0 {
        return None;
    }
    let mut algorithm = Cbs::new(spki_cbs.get_asn1(TAG_SEQUENCE)?);
    let oid = algorithm.get_asn1(TAG_OBJECT)?;
    let key_bits = spki_cbs.get_asn1(TAG_BIT_STRING)?;
    if spki_cbs.len() != 0 {
        return None;
    }

    if oid == OID_EC_PUBLIC_KEY {
        let curve = algorithm.get_asn1(TAG_OBJECT)?;
        if algorithm.len() != 0 {
            return None;
        }
        let named = [OID_PRIME256V1, OID_SECP224R1, OID_SECP384R1, OID_SECP521R1];
        if !named.contains(&curve) {
            return None;
        }
        return Some(SignatureKind::EcdsaSha256);
    }

    if oid == OID_RSA_ENCRYPTION {
        // The parameters of an RSA key are NULL.
        let mut parameters = algorithm;
        if !parameters.get_asn1(TAG_NULL)?.is_empty() || parameters.len() != 0 {
            return None;
        }
        // The first byte of a bit string counts its unused bits, which must be
        // zero for a key.
        let (&unused_bits, key_bytes) = key_bits.split_first()?;
        if unused_bits != 0 {
            return None;
        }
        let mut rsa_key = Cbs::new(key_bytes);
        let mut rsa_sequence = Cbs::new(rsa_key.get_asn1(TAG_SEQUENCE)?);
        if rsa_key.len() != 0 {
            return None;
        }
        let modulus = rsa_sequence.get_asn1(TAG_INTEGER)?;
        rsa_sequence.get_asn1(TAG_INTEGER)?;
        if rsa_sequence.len() != 0 {
            return None;
        }
        return if modulus_bits(modulus) >= MIN_RSA_MODULUS_BITS {
            Some(SignatureKind::RsaPkcs1Sha256)
        } else {
            None
        };
    }

    None
}

/// The number of bits in an RSA modulus, from its big-endian DER integer. A
/// leading zero byte, which DER uses to keep a number positive, is not counted.
fn modulus_bits(modulus: &[u8]) -> usize {
    let first_significant = modulus.iter().position(|&byte| byte != 0);
    match first_significant {
        None => 0,
        Some(index) => {
            let significant = &modulus[index..];
            let top_byte = significant[0];
            (significant.len() - 1) * 8 + (8 - top_byte.leading_zeros() as usize)
        }
    }
}

impl CtLogVerifier {
    /// `CTLogVerifier::Create`: a verifier for the log whose key is
    /// `public_key`, a DER SubjectPublicKeyInfo. The log ID is the SHA-256 of
    /// `public_key`, computed by `digest`. Returns `None` if the key is not an
    /// RSA key of at least 2048 bits or an EC key on a named curve.
    pub fn create(
        digest: &dyn Digest,
        public_key: &[u8],
        description: String,
    ) -> Option<Arc<Self>> {
        let signature_kind = signature_kind_for_spki(public_key)?;
        let key_id = digest.hash(HashKind::Sha256, public_key);
        if key_id.len() != SHA256_SIZE {
            return None;
        }
        Some(Arc::new(Self {
            key_id,
            description,
            public_key: public_key.to_vec(),
            signature_kind,
        }))
    }

    /// The log ID, the SHA-256 of the public key.
    pub fn key_id(&self) -> &[u8] {
        &self.key_id
    }

    /// The description given to `create`.
    pub fn description(&self) -> &str {
        &self.description
    }

    /// The DER SubjectPublicKeyInfo of the log's key.
    pub fn public_key(&self) -> &[u8] {
        &self.public_key
    }

    /// The signature kind of the log's key.
    pub fn signature_kind(&self) -> SignatureKind {
        self.signature_kind
    }

    /// `CTLogVerifier::Verify`: true if `sct` was issued by this log for
    /// `entry`. The log ID must match, the signature scheme must be the one
    /// of the key, and the signature must verify over the encoded SCT data.
    /// `verifier` performs the signature check.
    pub fn verify(
        &self,
        verifier: &dyn Verifier,
        entry: &SignedEntryData,
        sct: &SignedCertificateTimestamp,
    ) -> bool {
        if sct.log_id != self.key_id || !self.signature_parameters_match(&sct.signature) {
            return false;
        }
        let Some(serialized_log_entry) = encode_signed_entry(entry) else {
            return false;
        };
        let Some(serialized_data) =
            encode_v1_sct_signed_data(sct.timestamp, &serialized_log_entry, &sct.extensions)
        else {
            return false;
        };
        self.verify_signature(verifier, &serialized_data, &sct.signature.signature_data)
    }

    /// `SignatureParametersMatch`: the scheme of the signature must be the one
    /// that this log's key uses.
    fn signature_parameters_match(
        &self,
        signature: &net_cert_s2::signed_certificate_timestamp::DigitallySigned,
    ) -> bool {
        match self.signature_kind {
            SignatureKind::RsaPkcs1Sha256 => {
                signature.signature_parameters_match(SSL_SIGN_RSA_PKCS1_SHA256)
            }
            // RFC 6962 uses the TLS 1.2 meaning of this code point, ECDSA with
            // SHA-256 on any curve, so it is not limited to P-256 keys.
            SignatureKind::EcdsaSha256 => {
                signature.signature_parameters_match(SSL_SIGN_ECDSA_SECP256R1_SHA256)
            }
            _ => false,
        }
    }

    /// `VerifySignature`: the signature check of the key over `data`.
    fn verify_signature(&self, verifier: &dyn Verifier, data: &[u8], signature: &[u8]) -> bool {
        verifier.verify(self.signature_kind, &self.public_key, data, signature)
    }
}
