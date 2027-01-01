// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/webid/delegation/jwt_signer.h` and `.cc`: the signers and
//! verifiers of JSON Web Tokens, and the export of public keys as [`Jwk`]s.
//!
//! The C++ calls `crypto::sign::Sign` and `crypto::sign::Verify`. These are
//! not on [`KeyLibrary`], so they are the calls of [`SignLibrary`], which the
//! caller supplies. The ECDSA conversions between DER and the raw `r || s`
//! form are those of `crypto_s2::ecdsa_utils`.
//!
//! The C++ `Signer` and `Verifier` are `base::OnceCallback`s. Here they are
//! boxed `FnOnce` closures, which the caller runs once.

use chromium_base::strings::{base64url_decode, Base64UrlDecodePolicy};
use content_browser_s4::sd_jwt::{Header, Jwk};
use crypto_obsolete_s1::sign::SignatureKind;
use crypto_s2::ecdsa_utils::{
    convert_ecdsa_der_signature_to_raw, convert_ecdsa_raw_signature_to_der,
};
use crypto_s2::keypair::{KeyLibrary, PrivateKey, PublicKey};

#[cfg(test)]
pub(crate) mod test_library;
#[cfg(test)]
mod tests;

/// `kP256CoordSize`: the size of one P-256 coordinate.
const P256_COORD_SIZE: usize = 32;
/// `kEd25519KeySize`.
const ED25519_KEY_SIZE: usize = 32;

/// The signature calls of `crypto::sign` that this file makes. The key handle
/// is [`KeyLibrary::Key`].
pub trait SignLibrary: KeyLibrary {
    /// `crypto::sign::Sign`: a one-shot signature of `data` with the private
    /// `key`. The kind must be one that the key type supports.
    fn sign(&self, kind: SignatureKind, key: &Self::Key, data: &[u8]) -> Vec<u8>;

    /// `crypto::sign::Verify`: true if `signature` is a valid signature of
    /// `data` under the public `key`. The kind must be one that the key type
    /// supports.
    fn verify(&self, kind: SignatureKind, key: &Self::Key, data: &[u8], signature: &[u8]) -> bool;
}

/// `Signer`: signs the JWT signing input. It returns `None` if the key cannot
/// sign.
pub type Signer<'a> = Box<dyn FnOnce(&str) -> Option<Vec<u8>> + 'a>;

/// `Verifier`: checks the signature of the JWT signing input.
pub type Verifier<'a> = Box<dyn FnOnce(&str, &[u8]) -> bool + 'a>;

/// `SignJwtEs256`. The result is the raw `r || s` form of the signature.
fn sign_jwt_es256<L: SignLibrary>(
    lib: &L,
    private_key: &PrivateKey<L::Key>,
    message: &[u8],
) -> Option<Vec<u8>> {
    // The signature unpacking step will not work if the key uses a curve other
    // than P-256.
    if !private_key.is_ec_p256(lib) {
        return None;
    }
    let sig = lib.sign(SignatureKind::EcdsaSha256, private_key.key(), message);
    let public_key = PublicKey::from_private_key(lib, private_key);
    convert_ecdsa_der_signature_to_raw(lib, &public_key, &sig)
}

/// `SignJwtRs256`.
fn sign_jwt_rs256<L: SignLibrary>(
    lib: &L,
    private_key: &PrivateKey<L::Key>,
    message: &[u8],
) -> Option<Vec<u8>> {
    if !private_key.is_rsa(lib) {
        return None;
    }
    Some(lib.sign(SignatureKind::RsaPkcs1Sha256, private_key.key(), message))
}

/// `SignJwtEdDsa`.
fn sign_jwt_eddsa<L: SignLibrary>(
    lib: &L,
    private_key: &PrivateKey<L::Key>,
    message: &[u8],
) -> Option<Vec<u8>> {
    if !private_key.is_ed25519(lib) {
        return None;
    }
    Some(lib.sign(SignatureKind::Ed25519, private_key.key(), message))
}

/// `SignJwtMldsa`: the key must be of the parameter set of `kind`.
fn sign_jwt_mldsa<L: SignLibrary>(
    lib: &L,
    kind: SignatureKind,
    private_key: &PrivateKey<L::Key>,
    message: &[u8],
) -> Option<Vec<u8>> {
    let key_matches = (kind == SignatureKind::MlDsa44 && private_key.is_mldsa44(lib))
        || (kind == SignatureKind::MlDsa65 && private_key.is_mldsa65(lib))
        || (kind == SignatureKind::MlDsa87 && private_key.is_mldsa87(lib));
    if !key_matches {
        return None;
    }
    Some(lib.sign(kind, private_key.key(), message))
}

/// `ExportPublicKeyEs256`.
///
/// # Panics
///
/// Panics if the library does not return the uncompressed P-256 point (`CHECK`
/// in C++).
fn export_public_key_es256<L: KeyLibrary>(
    lib: &L,
    private_key: &PrivateKey<L::Key>,
) -> Option<Jwk> {
    // Uncompressed X9.62 P-256 point format is 0x04 || x (32B) || y (32B), where
    // x and y are fixed-width big-endian coordinates as required by RFC 7518
    // Section 6.2.1.
    let uncompressed = private_key.to_uncompressed_x962_point(lib);
    assert_eq!(uncompressed.len(), 1 + 2 * P256_COORD_SIZE);
    assert_eq!(uncompressed.first(), Some(&0x04));
    let x = uncompressed.get(1..1 + P256_COORD_SIZE)?;
    let y = uncompressed.get(1 + P256_COORD_SIZE..)?;
    Some(Jwk::es256(x, y))
}

/// `ExportPublicKeyRsa256`.
fn export_public_key_rsa256<L: KeyLibrary>(
    lib: &L,
    private_key: &PrivateKey<L::Key>,
) -> Option<Jwk> {
    let public_key = PublicKey::from_private_key(lib, private_key);
    Some(Jwk::rs256(
        &public_key.get_rsa_modulus(lib),
        &public_key.get_rsa_exponent(lib),
    ))
}

/// `ImportPublicKey`: the public key of a JWK, or `None` if the JWK is not one
/// of the supported types or its parameters do not decode.
///
/// The C++ `CHECK`s that the parameters of a type are present. [`Jwk::from_dict`]
/// requires them, so a missing one returns `None` here.
fn import_public_key<L: KeyLibrary>(lib: &L, jwk: &Jwk) -> Option<PublicKey<L::Key>> {
    if jwk.kty() == "OKP" && jwk.crv() == Some("Ed25519") {
        let x = jwk.x()?;
        let x_bytes = base64url_decode(x, Base64UrlDecodePolicy::IgnorePadding)?;
        if x_bytes.len() != ED25519_KEY_SIZE {
            return None;
        }
        let key: [u8; ED25519_KEY_SIZE] = x_bytes.try_into().ok()?;
        Some(PublicKey::from_ed25519_public_key(lib, &key))
    } else if jwk.kty() == "EC" && jwk.crv() == Some("P-256") {
        let x = jwk.x()?;
        let y = jwk.y()?;
        let x_bytes = base64url_decode(x, Base64UrlDecodePolicy::IgnorePadding);
        let y_bytes = base64url_decode(y, Base64UrlDecodePolicy::IgnorePadding);
        let (Some(x_bytes), Some(y_bytes)) = (x_bytes, y_bytes) else {
            return None;
        };
        if x_bytes.len() != P256_COORD_SIZE || y_bytes.len() != P256_COORD_SIZE {
            return None;
        }
        // The uncompressed point: 0x04, then x and y.
        let mut point = Vec::with_capacity(1 + 2 * P256_COORD_SIZE);
        point.push(0x04);
        point.extend_from_slice(&x_bytes);
        point.extend_from_slice(&y_bytes);
        PublicKey::from_ec_p256_point(lib, &point)
    } else if jwk.kty() == "RSA" {
        let n = jwk.n()?;
        let e = jwk.e()?;
        let n_bytes = base64url_decode(n, Base64UrlDecodePolicy::IgnorePadding);
        let e_bytes = base64url_decode(e, Base64UrlDecodePolicy::IgnorePadding);
        let (Some(n_bytes), Some(e_bytes)) = (n_bytes, e_bytes) else {
            return None;
        };
        PublicKey::from_rsa_public_key_components(lib, &n_bytes, &e_bytes)
    } else if jwk.kty() == "AKP" {
        let pub_key = jwk.pub_key()?;
        let pub_bytes = base64url_decode(pub_key, Base64UrlDecodePolicy::IgnorePadding)?;
        match jwk.alg() {
            Some("ML-DSA-44") => PublicKey::from_mldsa44_public_key(lib, &pub_bytes),
            Some("ML-DSA-65") => PublicKey::from_mldsa65_public_key(lib, &pub_bytes),
            Some("ML-DSA-87") => PublicKey::from_mldsa87_public_key(lib, &pub_bytes),
            _ => None,
        }
    } else {
        None
    }
}

/// `VerifyJwt`.
fn verify_jwt<L: SignLibrary>(
    lib: &L,
    jwk: &Jwk,
    header: &Header,
    data: &[u8],
    signature: &[u8],
) -> bool {
    let Some(public_key) = import_public_key(lib, jwk) else {
        return false;
    };

    // `header.GetAlg()` has to name the algorithm implied by the key's
    // `kty`/`crv`, and is checked here rather than taken from `Jwk::GetAlg()`,
    // which a key parsed off the network may omit or disagree with.
    //
    // Follow-up (crbug.com/561405995): drop "EdDSA" once no deployed issuer sends it.
    // RFC 9864 deprecated it in favour of the fully-specified "Ed25519"; it is
    // accepted here only so the browser keeps working with issuers that have not
    // migrated yet. Nothing emits it.
    let kind = if jwk.kty() == "OKP"
        && jwk.crv() == Some("Ed25519")
        && (header.alg() == "Ed25519" || header.alg() == "EdDSA")
    {
        SignatureKind::Ed25519
    } else if jwk.kty() == "EC" && jwk.crv() == Some("P-256") && header.alg() == "ES256" {
        SignatureKind::EcdsaSha256
    } else if jwk.kty() == "RSA" && header.alg() == "RS256" {
        SignatureKind::RsaPkcs1Sha256
    } else if jwk.kty() == "AKP" && jwk.alg() == Some("ML-DSA-44") && header.alg() == "ML-DSA-44" {
        SignatureKind::MlDsa44
    } else if jwk.kty() == "AKP" && jwk.alg() == Some("ML-DSA-65") && header.alg() == "ML-DSA-65" {
        SignatureKind::MlDsa65
    } else if jwk.kty() == "AKP" && jwk.alg() == Some("ML-DSA-87") && header.alg() == "ML-DSA-87" {
        SignatureKind::MlDsa87
    } else {
        return false;
    };

    if kind != SignatureKind::EcdsaSha256 {
        return lib.verify(kind, public_key.key(), data, signature);
    }

    // ES256 JWS signatures use the raw IEEE P1363 format (concatenated r || s),
    // whereas crypto::sign::Verify expects a DER-encoded ECDSA-Sig-Value.
    let Some(der_signature) = convert_ecdsa_raw_signature_to_der(lib, &public_key, signature)
    else {
        return false;
    };
    lib.verify(kind, public_key.key(), data, &der_signature)
}

/// `ExportPublicKey`: the JWK of the public part of `private_key`, or `None`
/// for a key type that has no JWK here.
pub fn export_public_key<L: SignLibrary>(lib: &L, private_key: &PrivateKey<L::Key>) -> Option<Jwk> {
    if private_key.is_ec_p256(lib) {
        export_public_key_es256(lib, private_key)
    } else if private_key.is_rsa(lib) {
        export_public_key_rsa256(lib, private_key)
    } else if private_key.is_ed25519(lib) {
        Some(Jwk::ed25519(&private_key.to_ed25519_public_key(lib)))
    } else if private_key.is_mldsa44(lib) {
        Some(Jwk::mldsa44(&private_key.to_mldsa44_public_key(lib)))
    } else if private_key.is_mldsa65(lib) {
        Some(Jwk::mldsa65(&private_key.to_mldsa65_public_key(lib)))
    } else if private_key.is_mldsa87(lib) {
        Some(Jwk::mldsa87(&private_key.to_mldsa87_public_key(lib)))
    } else {
        None
    }
}

/// `CreateJwtSigner`: a signer for `private_key`, chosen by the key type. A key
/// of another type gets a signer that always returns `None`.
///
/// The signer borrows `lib` for as long as it lives.
pub fn create_jwt_signer<'a, L>(lib: &'a L, private_key: PrivateKey<L::Key>) -> Signer<'a>
where
    L: SignLibrary,
    L::Key: 'a,
{
    if private_key.is_ec_p256(lib) {
        Box::new(move |message| sign_jwt_es256(lib, &private_key, message.as_bytes()))
    } else if private_key.is_rsa(lib) {
        Box::new(move |message| sign_jwt_rs256(lib, &private_key, message.as_bytes()))
    } else if private_key.is_ed25519(lib) {
        Box::new(move |message| sign_jwt_eddsa(lib, &private_key, message.as_bytes()))
    } else if private_key.is_mldsa44(lib) {
        Box::new(move |message| {
            sign_jwt_mldsa(
                lib,
                SignatureKind::MlDsa44,
                &private_key,
                message.as_bytes(),
            )
        })
    } else if private_key.is_mldsa65(lib) {
        Box::new(move |message| {
            sign_jwt_mldsa(
                lib,
                SignatureKind::MlDsa65,
                &private_key,
                message.as_bytes(),
            )
        })
    } else if private_key.is_mldsa87(lib) {
        Box::new(move |message| {
            sign_jwt_mldsa(
                lib,
                SignatureKind::MlDsa87,
                &private_key,
                message.as_bytes(),
            )
        })
    } else {
        Box::new(|_message| None)
    }
}

/// `CreateJwtVerifier`: a verifier for the JWK and header. The verifier takes
/// its own copies of them.
pub fn create_jwt_verifier<'a, L>(lib: &'a L, jwk: &Jwk, header: &Header) -> Verifier<'a>
where
    L: SignLibrary,
    L::Key: 'a,
{
    let jwk = jwk.clone();
    let header = header.clone();
    Box::new(move |data, signature| verify_jwt(lib, &jwk, &header, data.as_bytes(), signature))
}
