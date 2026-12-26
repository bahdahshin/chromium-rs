// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/two_qwac.h` and `net/cert/two_qwac.cc`.
//!
//! A TLS Certificate Binding is a JAdES signature (a JWS in compact form) that
//! binds a 2-QWAC certificate to the TLS certificates of a site. This file
//! parses it, checks the header against ETSI TS 119 411-5 Annex B, verifies its
//! signature (RFC 7515 section 5.2) and checks the bound certificate hashes.
//!
//! The cryptography is not in this file. The parts that need a library are
//! traits: [`JwsCrypto`] reads the SubjectPublicKeyInfo, converts an ES256
//! signature and verifies the signature, and [`X509CertFactory`] is
//! `X509Certificate::CreateFromBuffer`. The SHA digests come from the
//! [`Primitives`] that the caller passes to [`TwoQwacCertBinding::binds_tls_cert`].
//!
//! The JSON header is read with `Value::from_json_with` (RFC options), which
//! keeps the last value of a duplicate key, as `JSONReader` does.

use std::sync::Arc;

use chromium_base::strings::{
    base64_decode, base64url_decode, base64url_encode, Base64UrlDecodePolicy,
};
use chromium_base::value::{Dict, JsonOptions, List, Value};
use crypto_obsolete_s1::sign::SignatureKind;
use crypto_s1::hash::{digest_size_for_hash_kind, hash_into, HashKind};
use crypto_s1::primitives::Primitives;
use net_cert_s2::asn1_util::extract_spki_from_der_cert;
use net_ssl_s1::x509_certificate::X509Certificate;

/// `net::JwsSigAlg`: the signature algorithms of the JWS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JwsSigAlg {
    /// RS256: RSA signing using PKCS1-v1.5 with SHA-256.
    RsaPkcs1Sha256,
    /// PS256: RSA PSS signing using SHA-256 and MGF1 with SHA-256.
    RsaPssSha256,
    /// ES256: ECDSA using P-256 and SHA-256.
    EcdsaP256Sha256,
}

/// `net::Jades2QwacHeader`: the parsed JWS header.
#[derive(Clone, Debug)]
pub struct Jades2QwacHeader {
    /// The signature algorithm of the `alg` header parameter. The consumer must
    /// check that it matches the key of the leaf certificate.
    pub sig_alg: JwsSigAlg,
    /// The certificate chain of the `x5c` parameter. The leaf is a 2-QWAC.
    pub two_qwac_cert: Option<Arc<dyn X509Certificate>>,
    /// The hash algorithm of the bound certificates, from `sigD.hashM`.
    pub hash_alg: HashKind,
    /// The hashes of the bound certificates, from `sigD.hashV`. Each is
    /// Digest(base64url(cert)), because that is what the JAdES and 2-QWAC specs
    /// require.
    pub bound_cert_hashes: Vec<Vec<u8>>,
}

/// `X509Certificate::CreateFromBuffer`. The first buffer is the leaf, and the
/// others are the intermediates, as DER bytes. It returns `None` when the
/// certificate does not parse.
pub trait X509CertFactory {
    fn create_from_buffers(
        &self,
        leaf: &[u8],
        intermediates: &[Vec<u8>],
    ) -> Option<Arc<dyn X509Certificate>>;
}

/// The kind of a public key, as far as VerifySignature needs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpkiKeyKind {
    /// `IsEcP256()`.
    EcP256,
    /// `IsRsa()`.
    Rsa,
    /// Any other key, which no JWS algorithm of this port accepts.
    Other,
}

/// The public-key operations of VerifySignature, which the library supplies.
pub trait JwsCrypto {
    /// `crypto::keypair::PublicKey::FromSubjectPublicKeyInfo`, reduced to the
    /// kind of the key. It returns `None` if the SPKI does not parse.
    fn spki_key_kind(&self, spki: &[u8]) -> Option<SpkiKeyKind>;

    /// `crypto::ConvertEcdsaRawSignatureToDer` for a P-256 key. The JWS ES256
    /// signature is the raw R || S, and this gives the DER `ECDSA-Sig-Value`.
    fn ecdsa_p256_raw_to_der(&self, spki: &[u8], raw_signature: &[u8]) -> Option<Vec<u8>>;

    /// `crypto::sign::Verifier`: checks `signature` over `message` with the key
    /// in `spki`, using `kind`. It returns the result of `Finish()`.
    fn verify(&self, kind: SignatureKind, spki: &[u8], message: &[u8], signature: &[u8]) -> bool;
}

/// `net::TwoQwacCertBinding`.
#[derive(Clone, Debug)]
pub struct TwoQwacCertBinding {
    /// The parsed JWS header.
    header: Jades2QwacHeader,
    /// The unparsed JWS header, as the base64url text. It is needed for the
    /// signature.
    header_string: String,
    /// The JWS signature, RFC 7515 section 2.
    signature: Vec<u8>,
}

const ETSI_HASH_OBJECT_ID_BY_URI_HASH: &str = "http://uri.etsi.org/19182/ObjectIdByURIHash";

/// `ParseJades2QwacHeader`. `header_bytes` is the decoded JWS header.
fn parse_jades2_qwac_header(
    header_bytes: &[u8],
    x509: &dyn X509CertFactory,
) -> Result<Jades2QwacHeader, String> {
    // RFC 7515 section 5.2 step 3: the header is a UTF-8 JSON object. The
    // reader with RFC options checks both, and a non-object is an error.
    let header_value = std::str::from_utf8(header_bytes)
        .ok()
        .and_then(|text| Value::from_json_with(text, JsonOptions::default()))
        .ok_or_else(|| "JSON parsing error".to_owned())?;
    let mut header = match header_value {
        Value::Dict(dict) => dict,
        _ => return Err("JSON not a dict".to_owned()),
    };

    // "alg" (Algorithm) parameter - RFC 7515, section 4.1.1. Only the three
    // algorithms of the 2-QWAC spec are supported.
    let sig_alg = match header.get("alg").and_then(Value::as_str) {
        None => return Err("alg missing or not a string".to_owned()),
        Some("RS256") => JwsSigAlg::RsaPkcs1Sha256,
        Some("PS256") => JwsSigAlg::RsaPssSha256,
        Some("ES256") => JwsSigAlg::EcdsaP256Sha256,
        Some(_) => return Err("unsupported alg".to_owned()),
    };
    header.remove("alg");

    // "kid" (Key ID) parameter - RFC 7515, section 4.1.4. The key is found in
    // "x5c", so "kid" is ignored.
    header.remove("kid");

    // "cty" (Content Type) parameter - RFC 7515, section 4.1.10. ETSI TS 119
    // 411-5 V2.1.1 requires the value below.
    match header.get("cty").and_then(Value::as_str) {
        None => return Err("cty missing or not a string".to_owned()),
        Some("TLS-Certificate-Binding-v1") => {}
        Some(_) => return Err("unsupported cty".to_owned()),
    }
    header.remove("cty");

    // "x5t#S256" (RFC 7515 section 4.1.8) is optional and not needed to verify
    // the signature, so it is ignored when it is a string.
    if header.get("x5t#S256").and_then(Value::as_str).is_some() {
        header.remove("x5t#S256");
    }

    // "x5c" (X.509 Certificate Chain) header - RFC 7515 section 4.1.6. Each
    // element is a base64 (not base64url) DER certificate.
    let Some(x5c_list) = header.get("x5c").and_then(Value::as_list) else {
        return Err("x5c missing or not a list".to_owned());
    };
    let mut leaf: Option<Vec<u8>> = None;
    let mut intermediates: Vec<Vec<u8>> = Vec::new();
    for (i, cert_value) in x5c_list.iter().enumerate() {
        let Some(cert_text) = cert_value.as_str() else {
            return Err("x5c element not a string".to_owned());
        };
        let Some(cert_bytes) = base64_decode(cert_text) else {
            return Err("x5c element base64 decode error".to_owned());
        };
        if i == 0 {
            leaf = Some(cert_bytes);
        } else {
            intermediates.push(cert_bytes);
        }
    }
    // A null leaf (an empty list) does not parse, so it is an error here.
    let two_qwac_cert = leaf
        .as_deref()
        .and_then(|leaf| x509.create_from_buffers(leaf, &intermediates))
        .ok_or_else(|| "x5c cert parsing error".to_owned())?;
    header.remove("x5c");

    // "iat" (RFC 7519 NumericDate in ETSI TS 119 182-1 section 5.1.11) is
    // ignored. It is removed only when it is an integer, as `FindInt` is.
    if header.get("iat").and_then(Value::as_int).is_some() {
        header.remove("iat");
    }

    // "exp" is ignored as well. It is removed when it is a number, as
    // `FindDouble` accepts both integers and doubles.
    if header.get("exp").and_then(Value::as_double).is_some() {
        header.remove("exp");
    }

    // "sigD" header - ETSI TS 119 182-1 section 5.2.8, with the additional
    // requirements of ETSI TS 119 411-5 Annex B. It is required.
    let mut sig_d: Dict = match header.remove("sigD") {
        Some(Value::Dict(dict)) => dict,
        _ => return Err("sigD missing or not a dict".to_owned()),
    };

    // The "mId" must be the ETSI object-ID-by-URI-hash mechanism.
    let Some(m_id) = sig_d.get("mId").and_then(Value::as_str) else {
        return Err("sigD: mId missing or not a string".to_owned());
    };
    if m_id != ETSI_HASH_OBJECT_ID_BY_URI_HASH {
        return Err("sigD: invalid mId".to_owned());
    }
    sig_d.remove("mId");

    // "pars" is a list of strings whose count must match "hashV". Its contents
    // are not used.
    let Some(pars) = sig_d.get("pars").and_then(Value::as_list) else {
        return Err("sigD: pars missing or not a list".to_owned());
    };
    let bound_cert_count = pars.len();
    if pars.iter().any(|par| par.as_str().is_none()) {
        return Err("sigD: pars element not a string".to_owned());
    }
    sig_d.remove("pars");

    // "hashM" names the hash of "hashV". Only S256, S384 and S512 are
    // supported.
    let Some(hash_m) = sig_d.get("hashM").and_then(Value::as_str) else {
        return Err("sigD: hashM missing or not a string".to_owned());
    };
    let hash_alg = match hash_m {
        "S256" => HashKind::Sha256,
        "S384" => HashKind::Sha384,
        "S512" => HashKind::Sha512,
        _ => return Err("sigD: unsupported hashM".to_owned()),
    };
    sig_d.remove("hashM");

    // "hashV" holds the base64url digests of the base64url data objects. The
    // "b64" parameter is absent, so the digest is over the encoded object.
    let Some(hash_v) = sig_d.get("hashV").and_then(Value::as_list) else {
        return Err("sigD: hashV missing or not a list".to_owned());
    };
    if hash_v.len() != bound_cert_count {
        return Err("sigD: hashV count doesn't match pars count".to_owned());
    }
    let mut bound_cert_hashes: Vec<Vec<u8>> = Vec::with_capacity(bound_cert_count);
    for hash_value in hash_v {
        let Some(hash_b64url) = hash_value.as_str() else {
            return Err("sigD: hashV element not a string".to_owned());
        };
        // ETSI TS 119 182-1 does not define base64url here. JWS forbids padding,
        // so padding is rejected.
        let Some(hash) = base64url_decode(hash_b64url, Base64UrlDecodePolicy::DisallowPadding)
        else {
            return Err("sigD: hashV element base64 decode error".to_owned());
        };
        bound_cert_hashes.push(hash);
    }
    sig_d.remove("hashV");

    // "ctys" is optional. When present it is a list of strings of the same
    // length as "pars". Its values are not checked further, because neither
    // ETSI document says which content types the data objects have.
    match sig_d.get("ctys") {
        Some(Value::List(ctys)) => {
            if ctys.len() != bound_cert_count {
                return Err("sigD: ctys count doesn't match pars count".to_owned());
            }
            if ctys.iter().any(|cty| cty.as_str().is_none()) {
                return Err("sigD: ctys element not a string".to_owned());
            }
        }
        // A "ctys" of another type is an error, as in C++.
        Some(_) => return Err("sigD: ctys not a list".to_owned()),
        None => {}
    }
    sig_d.remove("ctys");

    // "sigD" has no other members.
    if !sig_d.is_empty() {
        return Err("sigD has unexpected members".to_owned());
    }

    // "crit" (ETSI TS 119 182-1 section 5.1.9): when present, it must be a list
    // of exactly one element, which is "sigD".
    if let Some(crit_value) = header.get("crit") {
        let Value::List(crit_list) = crit_value else {
            return Err("crit not a list".to_owned());
        };
        if !(crit_list.len() == 1 && list_contains_string(crit_list, "sigD")) {
            return Err("crit contains non sigD element(s)".to_owned());
        }
    }
    header.remove("crit");

    // RFC 7515 section 5.2 step 5: the header must contain no other members.
    if !header.is_empty() {
        return Err("header has unexpected members".to_owned());
    }

    Ok(Jades2QwacHeader {
        sig_alg,
        two_qwac_cert: Some(two_qwac_cert),
        hash_alg,
        bound_cert_hashes,
    })
}

/// `base::ListValue::contains` for a string: true if an element is that string.
fn list_contains_string(list: &List, text: &str) -> bool {
    list.iter().any(|value| value.as_str() == Some(text))
}

impl TwoQwacCertBinding {
    /// Makes a binding from its parts, `TwoQwacCertBinding(header, header_string,
    /// signature)`.
    pub fn new(header: Jades2QwacHeader, header_string: String, signature: Vec<u8>) -> Self {
        Self {
            header,
            header_string,
            signature,
        }
    }

    /// Parses a TLS Certificate Binding that holds a 2-QWAC chain. It also
    /// performs steps 1 to 7 of RFC 7515 section 5.2. The error is a message.
    pub fn parse(jws: &str, x509: &dyn X509CertFactory) -> Result<TwoQwacCertBinding, String> {
        // ETSI TS 119 411-5 Annex B: the JAdES signature uses JWS Compact
        // Serialization (RFC 7515 section 7.1): three components separated by
        // '.'.
        let jws_components: Vec<&str> = jws.split('.').collect();
        let [header_b64, payload_b64, signature_b64] = jws_components.as_slice() else {
            return Err("wrong number of components".to_owned());
        };
        let (header_b64, payload_b64, signature_b64) = (*header_b64, *payload_b64, *signature_b64);

        // RFC 7515 step 2: base64url-decode the protected header, with no
        // padding.
        let header_bytes = base64url_decode(header_b64, Base64UrlDecodePolicy::DisallowPadding)
            .ok_or_else(|| "base64 decoding header error".to_owned())?;

        // RFC 7515 step 7: base64url-decode the signature, with no padding.
        let signature = base64url_decode(signature_b64, Base64UrlDecodePolicy::DisallowPadding)
            .ok_or_else(|| "base64 decoding signature error".to_owned())?;

        // Steps 3 to 5.
        let header = parse_jades2_qwac_header(&header_bytes, x509)
            .map_err(|error| format!("header parsing error: {error}"))?;

        // The "sigD" parameter is for detached payloads (ETSI TS 119 182-1
        // section 5.2.8), so the payload must be empty (RFC 7515 Appendix F).
        // Step 6: an empty encoded payload is the only valid one.
        if !payload_b64.is_empty() {
            return Err("payload is non-empty".to_owned());
        }

        Ok(TwoQwacCertBinding::new(
            header,
            header_b64.to_owned(),
            signature,
        ))
    }

    /// The parsed JWS header.
    pub fn header(&self) -> &Jades2QwacHeader {
        &self.header
    }

    /// The unparsed JWS header, as the base64url text.
    pub fn header_string(&self) -> &str {
        &self.header_string
    }

    /// Verifies the signature of the binding, steps 8 to 10 of RFC 7515 section
    /// 5.2. The signing key is the leaf certificate of the header.
    ///
    /// ETSI EN 319 102-1 does not say how to validate a JAdES signature, so the
    /// RFC 7515 process is used. Only that process is implemented here.
    pub fn verify_signature(&self, crypto: &dyn JwsCrypto) -> bool {
        let Some(cert) = self.header.two_qwac_cert.as_ref() else {
            return false;
        };
        let Some(spki) = extract_spki_from_der_cert(cert.cert_buffer().bytes()) else {
            return false;
        };
        let Some(key_kind) = crypto.spki_key_kind(spki) else {
            return false;
        };

        // The kind of key must match the algorithm of the "alg" parameter. This
        // is the requirement of ETSI TS 119 411-5 Annex B.
        let (kind, signature) = match self.header.sig_alg {
            JwsSigAlg::EcdsaP256Sha256 => {
                if key_kind != SpkiKeyKind::EcP256 {
                    return false;
                }
                // A JWS ES256 signature is the raw R || S (RFC 7518 section
                // 3.4). The verifier takes the DER form.
                let Some(der_signature) = crypto.ecdsa_p256_raw_to_der(spki, &self.signature)
                else {
                    return false;
                };
                (SignatureKind::EcdsaSha256, der_signature)
            }
            JwsSigAlg::RsaPkcs1Sha256 => {
                if key_kind != SpkiKeyKind::Rsa {
                    return false;
                }
                (SignatureKind::RsaPkcs1Sha256, self.signature.clone())
            }
            JwsSigAlg::RsaPssSha256 => {
                if key_kind != SpkiKeyKind::Rsa {
                    return false;
                }
                (SignatureKind::RsaPssSha256, self.signature.clone())
            }
        };

        // Step 8: the signing input is ASCII(BASE64URL(header) || '.' ||
        // BASE64URL(payload)), and the payload is empty.
        let mut signing_input = Vec::with_capacity(self.header_string.len() + 1);
        signing_input.extend_from_slice(self.header_string.as_bytes());
        signing_input.push(b'.');

        crypto.verify(kind, spki, &signing_input, &signature)
    }

    /// Returns true if the binding covers the TLS certificate `tls_cert_der`.
    /// This is step 6 of ETSI TS 119 411-5 clause 6.2.2. The bound hash is
    /// Digest(base64url(cert)), which is computed with `primitives`.
    pub fn binds_tls_cert(&self, primitives: &dyn Primitives, tls_cert_der: &[u8]) -> bool {
        let encoded = base64url_encode(tls_cert_der, false);
        let mut tls_cert_hash = vec![0u8; digest_size_for_hash_kind(self.header.hash_alg)];
        hash_into(
            primitives,
            self.header.hash_alg,
            encoded.as_bytes(),
            &mut tls_cert_hash,
        );
        self.header.bound_cert_hashes.contains(&tls_cert_hash)
    }
}

#[cfg(test)]
mod tests;
