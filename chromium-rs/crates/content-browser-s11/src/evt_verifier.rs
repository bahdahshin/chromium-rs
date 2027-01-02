// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/webid/delegation/evt_verifier.{h,cc}`: the checks
//! of an Email Verification Token (EVT) and its Key Binding JWT (KB-JWT).
//!
//! The C++ calls `crypto::sign::Verify` and `crypto::hash::Sha256` directly.
//! Here the signature checks go through [`content_browser_s8::jwt_signer`],
//! which takes a [`SignLibrary`], and the hash is the [`EvtLibrary`] method
//! `sha256`. The URL parser is the `UrlFunctions` of the caller, and the clock
//! is the `Clock` of the caller, in place of `base::Time::Now()`.

use chromium_base::strings::base64url_encode;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use content_browser_s4::sd_jwt::{Header, Jwk, Jwt, Payload, SdJwt, SdJwtKb};
use content_browser_s8::jwt_signer::{create_jwt_verifier, SignLibrary};
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

#[cfg(test)]
mod test_library;
#[cfg(test)]
mod tests;

/// The library calls of this file, besides the signature calls of
/// [`SignLibrary`].
pub trait EvtLibrary: SignLibrary {
    /// `crypto::hash::Sha256`: the 32-byte digest of `data`.
    fn sha256(&self, data: &[u8]) -> [u8; 32];
}

/// The outcome of [`EvtVerifier::verify`], as `EvtVerifier::Result` in the C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvtVerifierResult {
    Verified,
    InvalidSdJwtKb,
    SdJwtUnsupportedHeaderAlg,
    SdJwtInvalidTyp,
    SdJwtMissingIss,
    SdJwtMissingIat,
    SdJwtMissingCnf,
    SdJwtMissingEmail,
    SdJwtInvalidIssuedAt,
    SdJwtInvalidIssuer,
    SdJwtJwksMissingKeys,
    SdJwtSignatureFailed,
    SdJwtInvalidEmailVerified,
    SdJwtInvalidEmail,
    SdJwtInvalidHolderKey,
    KbInvalidTyp,
    KbMissingAud,
    KbMissingNonce,
    KbMissingIat,
    KbMissingSdHash,
    KbInvalidIssuedAt,
    KbInvalidAudience,
    KbInvalidNonce,
    KbInvalidSdHash,
    KbMissingCnf,
    KbSignatureFailed,
}

/// The libraries and the clock that [`EvtVerifier::verify`] uses.
pub struct EvtVerifierDeps<'a, L, U> {
    /// The signature and hash library.
    pub lib: &'a L,
    /// The URL parser, for the issuer URL.
    pub urls: &'a U,
    /// The current time (`base::Time::Now()` in the C++).
    pub clock: &'a dyn Clock,
}

/// The values that a token must match. They are the arguments of the C++
/// `EvtVerifier::Verify` after the token.
pub struct EvtExpectations<'a> {
    /// The expected issuer origin.
    pub issuer: &'a Origin,
    /// The parsed JWKS response, a dictionary with a `keys` list.
    pub issuer_pub_keys: &'a Dict,
    /// The expected audience (RP origin).
    pub audience: &'a Origin,
    /// The expected email address.
    pub email: &'a str,
    /// The expected session nonce.
    pub nonce: &'a str,
    /// The browser's public key that the EVT binds in `cnf.jwk`.
    pub holder_pub_key: &'a Jwk,
}

/// Verifies EVT and KB-JWT tokens.
pub struct EvtVerifier(());

/// Reads `text` as a JSON dictionary, as `base::JSONReader::ReadDict` with
/// `JSON_PARSE_RFC`. Returns `None` if the text is not a dictionary.
fn read_dict(text: &str) -> Option<Dict> {
    match Value::from_json(text)? {
        Value::Dict(dict) => Some(dict),
        _ => None,
    }
}

/// Whether `issued_at` is within one minute after `now` and five minutes
/// before it.
fn is_issued_at_valid(issued_at: Time, now: Time) -> bool {
    !(issued_at > now + TimeDelta::from_minutes(1) || issued_at < now - TimeDelta::from_minutes(5))
}

/// The checks of the EVT part.
fn verify_evt<L, U>(
    deps: &EvtVerifierDeps<'_, L, U>,
    sd_jwt: &SdJwt,
    header: &Header,
    payload: &Payload,
    expected: &EvtExpectations<'_>,
) -> Result<(), EvtVerifierResult>
where
    L: EvtLibrary,
    U: UrlFunctions,
{
    if header.typ() != "evt+jwt" {
        return Err(EvtVerifierResult::SdJwtInvalidTyp);
    }

    // RFC 9864 deprecated "EdDSA" in favour of "Ed25519". The EVP spec
    // requires "Ed25519", and "EdDSA" is accepted while issuers migrate.
    // Classical algorithms are accepted next to the ML-DSA ones.
    if !matches!(
        header.alg(),
        "Ed25519" | "EdDSA" | "RS256" | "ES256" | "ML-DSA-44" | "ML-DSA-65" | "ML-DSA-87"
    ) {
        return Err(EvtVerifierResult::SdJwtUnsupportedHeaderAlg);
    }

    if payload.iss.is_empty() {
        return Err(EvtVerifierResult::SdJwtMissingIss);
    }
    let Some(issued_at) = payload.iat else {
        return Err(EvtVerifierResult::SdJwtMissingIat);
    };
    let Some(cnf) = payload.cnf.as_ref() else {
        return Err(EvtVerifierResult::SdJwtMissingCnf);
    };
    if payload.email.is_empty() {
        return Err(EvtVerifierResult::SdJwtMissingEmail);
    }

    if !is_issued_at_valid(issued_at, deps.clock.now()) {
        return Err(EvtVerifierResult::SdJwtInvalidIssuedAt);
    }

    let iss_url = GURL::from_bytes(deps.urls, payload.iss.as_bytes());
    let iss_origin = Origin::create(deps.urls, &iss_url);
    if iss_origin.opaque()
        || iss_origin.scheme() != b"https".as_slice()
        || iss_origin.serialize() != payload.iss.as_bytes()
        || payload.iss.as_bytes() != expected.issuer.serialize().as_slice()
    {
        return Err(EvtVerifierResult::SdJwtInvalidIssuer);
    }

    let Some(keys) = expected
        .issuer_pub_keys
        .get("keys")
        .and_then(Value::as_list)
    else {
        return Err(EvtVerifierResult::SdJwtJwksMissingKeys);
    };

    let mut verified = false;
    for key_value in keys {
        let Some(key_dict) = key_value.as_dict() else {
            continue;
        };

        let key_id = key_dict.get("kid").and_then(Value::as_str);
        if let Some(header_kid) = header.kid() {
            if !header_kid.is_empty() && key_id != Some(header_kid) {
                continue;
            }
        }

        if let Some(jwk) = Jwk::from_dict(key_dict.clone()) {
            let verifier = create_jwt_verifier(deps.lib, &jwk, header);
            if sd_jwt.jwt.verify(verifier) {
                verified = true;
                break;
            }
        }
    }

    if !verified {
        return Err(EvtVerifierResult::SdJwtSignatureFailed);
    }

    if !payload.email_verified {
        return Err(EvtVerifierResult::SdJwtInvalidEmailVerified);
    }

    if payload.email != expected.email {
        return Err(EvtVerifierResult::SdJwtInvalidEmail);
    }

    if *expected.holder_pub_key != cnf.jwk {
        return Err(EvtVerifierResult::SdJwtInvalidHolderKey);
    }

    Ok(())
}

/// The checks of the KB-JWT part.
fn verify_kb<L, U>(
    deps: &EvtVerifierDeps<'_, L, U>,
    kb_jwt: &Jwt,
    kb_header: &Header,
    kb_payload: &Payload,
    evt_payload: &Payload,
    evt_string: &str,
    expected: &EvtExpectations<'_>,
) -> Result<(), EvtVerifierResult>
where
    L: EvtLibrary,
    U: UrlFunctions,
{
    if kb_header.typ() != "kb+jwt" {
        return Err(EvtVerifierResult::KbInvalidTyp);
    }

    if kb_payload.aud.is_empty() {
        return Err(EvtVerifierResult::KbMissingAud);
    }
    if kb_payload.nonce.is_empty() {
        return Err(EvtVerifierResult::KbMissingNonce);
    }
    let Some(issued_at) = kb_payload.iat else {
        return Err(EvtVerifierResult::KbMissingIat);
    };
    if kb_payload.sd_hash.value().is_empty() {
        return Err(EvtVerifierResult::KbMissingSdHash);
    }

    if !is_issued_at_valid(issued_at, deps.clock.now()) {
        return Err(EvtVerifierResult::KbInvalidIssuedAt);
    }

    // The audience must be the RP origin.
    if kb_payload.aud.as_bytes() != expected.audience.serialize().as_slice() {
        return Err(EvtVerifierResult::KbInvalidAudience);
    }

    // The nonce must be the one of the RP session.
    if kb_payload.nonce != expected.nonce {
        return Err(EvtVerifierResult::KbInvalidNonce);
    }

    // sd_hash is the SHA-256 of the EVT, base64url without padding.
    let computed_hash = deps.lib.sha256(evt_string.as_bytes());
    let computed_hash_b64 = base64url_encode(&computed_hash, false);
    if kb_payload.sd_hash.value() != computed_hash_b64 {
        return Err(EvtVerifierResult::KbInvalidSdHash);
    }

    let Some(cnf) = evt_payload.cnf.as_ref() else {
        return Err(EvtVerifierResult::KbMissingCnf);
    };

    // The KB-JWT is signed with the key of the EVT's cnf.jwk.
    let verifier = create_jwt_verifier(deps.lib, &cnf.jwk, kb_header);
    if !kb_jwt.verify(verifier) {
        return Err(EvtVerifierResult::KbSignatureFailed);
    }

    Ok(())
}

impl EvtVerifier {
    /// Verifies the serialized combined token `token` (the EVT and the KB-JWT).
    pub fn verify<L, U>(
        deps: &EvtVerifierDeps<'_, L, U>,
        token: &str,
        expected: &EvtExpectations<'_>,
    ) -> EvtVerifierResult
    where
        L: EvtLibrary,
        U: UrlFunctions,
    {
        let Some(sd_jwt_kb) = SdJwtKb::parse(token) else {
            return EvtVerifierResult::InvalidSdJwtKb;
        };

        let (Some(header_dict), Some(payload_dict), Some(kb_header_dict), Some(kb_payload_dict)) = (
            read_dict(sd_jwt_kb.sd_jwt.jwt.header.value()),
            read_dict(sd_jwt_kb.sd_jwt.jwt.payload.value()),
            read_dict(sd_jwt_kb.kb_jwt.header.value()),
            read_dict(sd_jwt_kb.kb_jwt.payload.value()),
        ) else {
            return EvtVerifierResult::InvalidSdJwtKb;
        };

        let (Some(header), Some(payload), Some(kb_header), Some(kb_payload)) = (
            Header::from_dict(header_dict),
            Payload::from_dict(&payload_dict),
            Header::from_dict(kb_header_dict),
            Payload::from_dict(&kb_payload_dict),
        ) else {
            return EvtVerifierResult::InvalidSdJwtKb;
        };

        // 1. The EVT part.
        if let Err(error) = verify_evt(deps, &sd_jwt_kb.sd_jwt, &header, &payload, expected) {
            return error;
        }

        // 2. The KB part.
        let evt_string = sd_jwt_kb.sd_jwt.serialize();
        if let Err(error) = verify_kb(
            deps,
            &sd_jwt_kb.kb_jwt,
            &kb_header,
            &kb_payload,
            &payload,
            &evt_string,
            expected,
        ) {
            return error;
        }

        EvtVerifierResult::Verified
    }
}
