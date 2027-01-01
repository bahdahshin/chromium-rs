// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The test of `content/browser/webid/delegation/http_message_signature_unittest.cc`,
//! with the fake library of the `jwt_signer` tests in place of BoringSSL.

use super::{create_message_signature_headers, MessageSignatureLibrary};
use crate::jwt_signer::test_library::{FakeKey, FakeLibrary};
use chromium_base::strings::base64_encode;
use chromium_base::time::Time;
use crypto_s1::reference::{digest, Alg};
use crypto_s2::keypair::PrivateKey;
use url_parse_s1::gurl;

impl MessageSignatureLibrary for FakeLibrary {
    fn sha256(&self, data: &[u8]) -> [u8; 32] {
        let digest = digest(Alg::Sha256, data);
        let mut out = [0u8; 32];
        for (slot, byte) in out.iter_mut().zip(digest) {
            *slot = byte;
        }
        out
    }

    fn now(&self) -> Time {
        Time::from_time_t(1_700_000_000)
    }
}

#[test]
fn creates_signature_headers() {
    let lib = FakeLibrary;
    let endpoint = gurl("https://issuer.example/issue");
    let post_data = r#"{"format":"hvt+jwt"}"#;
    let private_key: PrivateKey<FakeKey> = PrivateKey::generate_ec_p256(&lib);

    let headers =
        create_message_signature_headers(&lib, &endpoint, post_data.as_bytes(), &private_key);

    // The content digest is the SHA-256 of the body.
    let content_digest = headers.get_header(b"Content-Digest");
    let expected_digest = format!(
        "sha-256=:{}:",
        base64_encode(&digest(Alg::Sha256, post_data.as_bytes()))
    );
    assert_eq!(content_digest.as_deref(), Some(expected_digest.as_bytes()));

    // The signature key carries the public key with the `hwk` scheme, and its
    // fully specified algorithm.
    let signature_key = headers.get_header(b"Signature-Key");
    let signature_key = String::from_utf8(signature_key.unwrap_or_default());
    let Ok(signature_key) = signature_key else {
        panic!("Signature-Key is not text");
    };
    assert!(signature_key.starts_with("sig=hwk;"));
    assert!(signature_key.contains(r#"alg="ES256""#));
    assert!(!signature_key.contains("d="));

    // The signature covers the method, the authority, the path, the content
    // digest, and the signature key.
    let signature_input = headers.get_header(b"Signature-Input");
    let signature_input = String::from_utf8(signature_input.unwrap_or_default());
    let Ok(signature_input) = signature_input else {
        panic!("Signature-Input is not text");
    };
    assert!(signature_input.starts_with(
        r#"sig=("@method" "@authority" "@path" "content-digest" "signature-key");created="#
    ));

    let signature = headers.get_header(b"Signature");
    let signature = String::from_utf8(signature.unwrap_or_default());
    let Ok(signature) = signature else {
        panic!("Signature is not text");
    };
    assert!(signature.starts_with("sig=:"));
}
