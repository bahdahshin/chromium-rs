// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/webid/delegation/http_message_signature.h` and `.cc`: the
//! headers that sign a POST request with HTTP Message Signatures (RFC 9421),
//! with the `hwk` scheme of the signature key.
//!
//! The C++ calls `crypto::hash::Sha256`, `base::Time::Now()` and the signer of
//! `jwt_signer`. The first two are the calls of [`MessageSignatureLibrary`],
//! which the caller supplies. The signer is [`SignLibrary`] from `jwt_signer`.

use crate::jwt_signer::{create_jwt_signer, export_public_key, SignLibrary};
use chromium_base::time::Time;
use chromium_base::value::Value;
use crypto_s2::keypair::PrivateKey;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_http_s1::structured_headers::{
    serialize_dictionary, serialize_list, BareItem, Dictionary, InnerList, ParameterizedItem,
    ParameterizedMember,
};
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

#[cfg(test)]
mod tests;

/// The calls of the library that this file makes besides the signer.
pub trait MessageSignatureLibrary: SignLibrary {
    /// `crypto::hash::Sha256`: the digest of `data`.
    fn sha256(&self, data: &[u8]) -> [u8; 32];

    /// `base::Time::Now()`.
    fn now(&self) -> Time;
}

/// `CreateContentDigestHeader`: the `Content-Digest` value of `post_data`.
///
/// # Panics
///
/// Panics if the dictionary does not serialize (`CHECK` in C++).
fn create_content_digest_header<L: MessageSignatureLibrary>(lib: &L, post_data: &[u8]) -> String {
    let digest = lib.sha256(post_data);
    let dict = Dictionary {
        members: vec![(
            "sha-256".to_string(),
            ParameterizedMember::Item(ParameterizedItem {
                item: BareItem::ByteSequence(digest.to_vec()),
                params: Vec::new(),
            }),
        )],
    };
    let value = serialize_dictionary(&dict);
    assert!(value.is_some(), "CHECK failed: content digest");
    value.unwrap_or_default()
}

/// `SerializeSigDictionary`: the dictionary with the one member `sig`.
///
/// # Panics
///
/// Panics if the dictionary does not serialize (`CHECK` in C++).
fn serialize_sig_dictionary(member: ParameterizedMember) -> String {
    let dict = Dictionary {
        members: vec![("sig".to_string(), member)],
    };
    let value = serialize_dictionary(&dict);
    assert!(value.is_some(), "CHECK failed: signature dictionary");
    value.unwrap_or_default()
}

/// `CreateMessageSignatureKey`: the `Signature-Key` value, with the `hwk` scheme
/// and the public key of `private_key`, less its private parameters.
///
/// # Panics
///
/// Panics if the key has no fully specified `alg`, or if the key cannot be
/// exported (`CHECK` in C++).
fn create_message_signature_key<L: SignLibrary>(
    lib: &L,
    private_key: &PrivateKey<L::Key>,
) -> String {
    let Some(jwk) = export_public_key(lib, private_key) else {
        panic!("CHECK failed: public key");
    };
    // draft-hardt-httpbis-signature-key-08 Section 3.4 requires `alg` to be
    // present and fully specified: the verifier takes the algorithm from it
    // rather than deriving it from `kty` and `crv`. `ExportPublicKey()` populates
    // it, so the whole JWK is emitted verbatim here, less the private parameter.
    assert!(
        jwk.alg().is_some_and(|alg| !alg.is_empty()),
        "CHECK failed: missing alg for the hwk scheme"
    );
    let mut params = Vec::new();
    for (key, value) in jwk.to_dict() {
        if key == "d" || key == "priv" {
            continue;
        }
        if let Value::String(text) = value {
            params.push((key, BareItem::String(text)));
        }
    }
    serialize_sig_dictionary(ParameterizedMember::Item(ParameterizedItem {
        item: BareItem::Token("hwk".to_string()),
        params,
    }))
}

/// `CreateMessageSignatureParams`: the inner list of the covered components, with
/// the `created` time.
fn create_message_signature_params(created_time: Time) -> ParameterizedMember {
    let items = [
        "@method",
        "@authority",
        "@path",
        "content-digest",
        "signature-key",
    ]
    .into_iter()
    .map(|name| ParameterizedItem {
        item: BareItem::String(name.to_string()),
        params: Vec::new(),
    })
    .collect();
    ParameterizedMember::InnerList(InnerList {
        items,
        params: vec![(
            "created".to_string(),
            BareItem::Integer(created_time.to_time_t()),
        )],
    })
}

/// `CreateMessageSignature`: the `Signature` value over the signature base.
///
/// Returns `None` if the signer refuses, or if the signature base is not UTF-8.
/// The base holds the canonical host, port and path of the URL, and serialized
/// structured fields, which are all ASCII.
///
/// # Panics
///
/// Panics if a covered component is not a string, or if the signature does not
/// serialize (`CHECK` in C++).
fn create_message_signature<L: SignLibrary>(
    lib: &L,
    url: &GURL,
    content_digest_val: &str,
    signature_key_val: &str,
    signature_params: &ParameterizedMember,
    private_key: &PrivateKey<L::Key>,
) -> Option<String> {
    let mut authority = url.host().to_vec();
    // RFC 9421 Section 2.2.3 specifies that the @authority component must be
    // normalized and therefore that the port MUST be omitted if it is the default
    // port for the scheme.
    let deps = Url::default();
    if url.has_port() && url.effective_int_port(&deps) != deps.default_port_for_scheme(url.scheme())
    {
        authority.push(b':');
        authority.extend_from_slice(url.port());
    }

    let Some(inner_list) = signature_params.get_if_inner_list() else {
        panic!("CHECK failed: inner list");
    };

    // We should include the cookie header, but it is not available at this point
    // in time.
    // https://github.com/dickhardt/email-verification/issues/11
    let mut signature_base: Vec<u8> = Vec::new();
    for param in &inner_list.items {
        let BareItem::String(component_name) = &param.item else {
            panic!("CHECK failed: component name");
        };
        let component_value: Vec<u8> = match component_name.as_str() {
            "@method" => b"POST".to_vec(),
            "@authority" => authority.clone(),
            "@path" => url.path().to_vec(),
            "content-digest" => content_digest_val.as_bytes().to_vec(),
            "signature-key" => signature_key_val.as_bytes().to_vec(),
            _ => unreachable!("NOTREACHED in C++: unknown component"),
        };
        signature_base.extend_from_slice(format!("\"{component_name}\": ").as_bytes());
        signature_base.extend_from_slice(&component_value);
        signature_base.push(b'\n');
    }

    let serialized_params = serialize_list(&vec![signature_params.clone()]);
    assert!(
        serialized_params.is_some(),
        "CHECK failed: signature params"
    );
    // Note that per the spec, the signature-params line does not include a
    // trailing newline:
    // https://datatracker.ietf.org/doc/html/rfc9421#create-sig-input
    signature_base.extend_from_slice(
        format!(
            "\"@signature-params\": {}",
            serialized_params.unwrap_or_default()
        )
        .as_bytes(),
    );

    let base_text = std::str::from_utf8(&signature_base).ok()?;
    let signature = create_jwt_signer(lib, private_key.clone())(base_text)?;

    let value = serialize_sig_dictionary(ParameterizedMember::Item(ParameterizedItem {
        item: BareItem::ByteSequence(signature),
        params: Vec::new(),
    }));
    Some(value)
}

/// `CreateMessageSignatureHeaders`: the headers that sign a POST request to
/// `url` with the body `post_data`: `Content-Digest`, `Signature-Key`,
/// `Signature-Input` and `Signature`.
///
/// # Panics
///
/// Panics where the C++ `CHECK`s: a key that cannot be exported, a key without
/// an `alg`, and a serialization or signature that fails.
pub fn create_message_signature_headers<L: MessageSignatureLibrary>(
    lib: &L,
    url: &GURL,
    post_data: &[u8],
    private_key: &PrivateKey<L::Key>,
) -> HttpRequestHeaders {
    let created_time = lib.now();

    let content_digest_val = create_content_digest_header(lib, post_data);
    let signature_key_val = create_message_signature_key(lib, private_key);
    let signature_params = create_message_signature_params(created_time);
    let signature_input_val = serialize_sig_dictionary(signature_params.clone());
    let signature_val = create_message_signature(
        lib,
        url,
        &content_digest_val,
        &signature_key_val,
        &signature_params,
        private_key,
    );
    assert!(signature_val.is_some(), "CHECK failed: signature value");
    let signature_val = signature_val.unwrap_or_default();

    let mut extra_headers = HttpRequestHeaders::new();
    extra_headers.set_header(b"Content-Digest", content_digest_val.as_bytes());
    extra_headers.set_header(b"Signature-Key", signature_key_val.as_bytes());
    extra_headers.set_header(b"Signature-Input", signature_input_val.as_bytes());
    extra_headers.set_header(b"Signature", signature_val.as_bytes());
    extra_headers
}
