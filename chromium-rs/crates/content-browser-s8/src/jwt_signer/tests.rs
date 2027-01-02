// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `content/browser/webid/delegation/jwt_signer_unittest.cc`, with
//! the fake library of [`super::test_library`] in place of BoringSSL. The
//! expected results are those of the C++ tests.

use super::test_library::{FakeKey, FakeLibrary};
use super::{create_jwt_signer, create_jwt_verifier, export_public_key, SignLibrary};
use chromium_base::strings::{base64url_decode, base64url_encode, Base64UrlDecodePolicy};
use chromium_base::time::Time;
use content_browser_s4::sd_jwt::{
    Base64String, ConfirmationKey, Disclosure, Header, JsonString, Jwk, Jwt, Payload, SdJwt,
    SdJwtKb,
};
use crypto_obsolete_s1::sign::SignatureKind;
use crypto_s1::reference::{digest, Alg};
use crypto_s2::ecdsa_utils::convert_ecdsa_raw_signature_to_der;
use crypto_s2::keypair::{PrivateKey, PublicKey};
use third_party_api::crypto::SecureRandom;

/// `TestSha256`.
fn test_sha256(data: &str) -> Vec<u8> {
    digest(Alg::Sha256, data.as_bytes())
}

/// A random source for the salts of the tests: it fills with a counting pattern.
struct TestRandom;

impl SecureRandom for TestRandom {
    fn fill(&self, out: &mut [u8]) {
        for (index, byte) in out.iter_mut().enumerate() {
            *byte = u8::try_from(index % 256).unwrap_or(0);
        }
    }
}

/// `VerifyEs256`: the raw signature, converted to DER, is valid for `message`
/// under the public key of `public_key` (an SPKI).
fn verify_es256(lib: &FakeLibrary, public_key: &[u8], signature: &[u8], message: &str) {
    let pub_key = PublicKey::from_subject_public_key_info(lib, public_key);
    assert!(pub_key.is_some());
    let pub_key = pub_key.expect("public key");
    let der_signature = convert_ecdsa_raw_signature_to_der(lib, &pub_key, signature);
    assert!(der_signature.is_some());
    let der_signature = der_signature.expect("der signature");
    assert!(lib.verify(
        SignatureKind::EcdsaSha256,
        pub_key.key(),
        message.as_bytes(),
        &der_signature
    ));
}

/// `VerifyRs256`.
fn verify_rs256(lib: &FakeLibrary, public_key: &[u8], signature: &[u8], message: &str) {
    let pub_key = PublicKey::from_subject_public_key_info(lib, public_key);
    assert!(pub_key.is_some());
    let pub_key = pub_key.expect("public key");
    assert!(lib.verify(
        SignatureKind::RsaPkcs1Sha256,
        pub_key.key(),
        message.as_bytes(),
        signature
    ));
}

/// `VerifyEdDsa`.
fn verify_eddsa(
    lib: &FakeLibrary,
    public_key: &PublicKey<FakeKey>,
    signature: &[u8],
    message: &str,
) {
    assert!(lib.verify(
        SignatureKind::Ed25519,
        public_key.key(),
        message.as_bytes(),
        signature
    ));
}

/// Signs `message` with `private_key` through [`create_jwt_signer`].
fn sign_with(
    lib: &FakeLibrary,
    private_key: PrivateKey<FakeKey>,
    message: &str,
) -> Option<Vec<u8>> {
    create_jwt_signer(lib, private_key)(message)
}

/// The JWK of `private_key`, or a failed test.
fn jwk_of(lib: &FakeLibrary, private_key: &PrivateKey<FakeKey>) -> Jwk {
    let jwk = export_public_key(lib, private_key);
    assert!(jwk.is_some());
    jwk.expect("jwk")
}

#[test]
fn jwt_signer() {
    let lib = FakeLibrary;
    let private_key = PrivateKey::generate_ec_p256(&lib);
    let public_key = private_key.to_subject_public_key_info(&lib);

    let message = "hello wold";
    let signature = sign_with(&lib, private_key, message);
    assert!(signature.is_some());

    verify_es256(&lib, &public_key, &signature.expect("signature"), message);
}

#[test]
fn jwt_signer_rs256() {
    let lib = FakeLibrary;
    let private_key = PrivateKey::generate_rsa_2048(&lib);
    let public_key = private_key.to_subject_public_key_info(&lib);

    let message = "hello wold";
    let signature = sign_with(&lib, private_key, message);
    assert!(signature.is_some());

    verify_rs256(&lib, &public_key, &signature.expect("signature"), message);
}

#[test]
fn export_public_key_rs256() {
    let lib = FakeLibrary;
    let private_key = PrivateKey::generate_rsa_2048(&lib);
    let jwk = jwk_of(&lib, &private_key);
    assert_eq!(jwk.kty(), "RSA");
    assert_eq!(jwk.alg(), Some("RS256"));
    assert_eq!(jwk.crv(), None);
    assert!(jwk.n().is_some_and(|n| !n.is_empty()));
    assert!(jwk.e().is_some_and(|e| !e.is_empty()));
}

#[test]
fn create_jwt() {
    let lib = FakeLibrary;
    let private_key = PrivateKey::generate_ec_p256(&lib);
    let public_key = private_key.to_subject_public_key_info(&lib);

    let header = Header::new("ES256", "jwt", None, None);

    let payload = Payload {
        iss: "https://issuer.example".to_string(),
        sub: "goto@google.com".to_string(),
        ..Default::default()
    };

    let mut issued = Jwt {
        header: JsonString::new(header.serialize().value()),
        payload: JsonString::new(payload.serialize().value()),
        signature: Base64String::new(""),
    };

    let success = issued.sign(create_jwt_signer(&lib, private_key));
    assert!(success);

    let signature = base64url_decode(
        issued.signature.value(),
        Base64UrlDecodePolicy::IgnorePadding,
    );
    assert!(signature.is_some());
    let signature = signature.expect("signature");

    let message = format!(
        "{}.{}",
        base64url_encode(issued.header.value().as_bytes(), false),
        base64url_encode(issued.payload.value().as_bytes(), false)
    );
    verify_es256(&lib, &public_key, &signature, &message);
}

#[test]
fn export_public_key_ec256() {
    let lib = FakeLibrary;
    let private_key = PrivateKey::generate_ec_p256(&lib);
    let jwk = jwk_of(&lib, &private_key);
    assert_eq!(jwk.kty(), "EC");
    assert_eq!(jwk.alg(), Some("ES256"));
    assert_eq!(jwk.crv(), Some("P-256"));
    assert!(jwk.x().is_some_and(|x| !x.is_empty()));
    assert!(jwk.y().is_some_and(|y| !y.is_empty()));
}

/// `sha256` of the test, as a hasher for the disclosures.
fn hasher(text: &str) -> Vec<u8> {
    test_sha256(text)
}

#[test]
fn create_sd_jwt_kb() {
    let lib = FakeLibrary;
    let holder_private_key = PrivateKey::generate_ec_p256(&lib);
    let jwk = jwk_of(&lib, &holder_private_key);

    let issuer_private_key = PrivateKey::generate_ec_p256(&lib);

    let header = Header::new("ES256", "jwt", None, None);

    let mut payload = Payload {
        iss: "https://issuer.example".to_string(),
        ..Default::default()
    };

    let name = Disclosure {
        salt: Disclosure::create_salt(&TestRandom),
        name: "name".to_string(),
        value: "Sam".to_string(),
    };

    payload.sd = vec![name.digest(hasher)];

    payload.cnf = Some(ConfirmationKey::new(jwk));

    let issuer_json = export_public_key(&lib, &issuer_private_key);
    assert!(issuer_json.is_some());
    assert!(!issuer_json.expect("issuer jwk").serialize().is_empty());

    let mut issued = Jwt {
        header: JsonString::new(header.serialize().value()),
        payload: JsonString::new(payload.serialize().value()),
        signature: Base64String::new(""),
    };
    let success = issued.sign(create_jwt_signer(&lib, issuer_private_key));
    assert!(success);

    let presentation = SdJwt::disclose(
        &[(name.name.clone(), JsonString::new(name.serialize().value()))],
        &["name".to_string()],
    );
    assert!(presentation.is_some());

    let sd_jwt = SdJwt {
        jwt: issued,
        disclosures: presentation.expect("presentation"),
    };

    let sd_jwt_kb = SdJwtKb::create(
        &sd_jwt,
        "https://verifier.example",
        "__fake_nonce__",
        Time::from_time_t(1234),
        hasher,
        create_jwt_signer(&lib, holder_private_key),
    );

    assert!(sd_jwt_kb.is_some());
}

#[test]
fn invalid_key_type() {
    let lib = FakeLibrary;
    // Create a key that is not the supported EC, RSA or ED methods.
    let private_key = PrivateKey::generate_ec_p384(&lib);

    // Test CreateJwtSigner with an EcP384 key type.
    let signature = sign_with(&lib, private_key.clone(), "message");
    assert!(signature.is_none());

    // Test ExportPublicKey with an EcP384 key type.
    let jwk = export_public_key(&lib, &private_key);
    assert!(jwk.is_none());
}

#[test]
fn sign_with_ed25519_and_export_public_key() {
    let lib = FakeLibrary;
    let private_key = PrivateKey::generate_ed25519(&lib);

    // Test CreateJwtSigner with an Ed25519 key type.
    let signature = sign_with(&lib, private_key.clone(), "message");
    assert!(signature.is_some());

    // Test ExportPublicKey with an Ed25519 key type.
    let jwk = export_public_key(&lib, &private_key);
    assert!(jwk.is_some());
}

#[test]
fn mismatched_key_types() {
    let lib = FakeLibrary;
    // Test SignJwtRs256 with an EC key.
    let ec_private_key = PrivateKey::generate_ec_p256(&lib);
    let rs256_signature = sign_with(&lib, ec_private_key, "message");
    assert!(rs256_signature.is_some());

    // Test SignJwtEs256 with an RSA key.
    let rsa_private_key = PrivateKey::generate_rsa_2048(&lib);
    let es256_signature = sign_with(&lib, rsa_private_key, "message");
    assert!(es256_signature.is_some());
}

#[test]
fn jwt_signer_eddsa() {
    let lib = FakeLibrary;
    let private_key = PrivateKey::generate_ed25519(&lib);
    let public_key_raw = private_key.to_ed25519_public_key(&lib);
    let public_key = PublicKey::from_ed25519_public_key(&lib, &public_key_raw);

    let message = "hello wold";
    let signature = sign_with(&lib, private_key, message);
    assert!(signature.is_some());

    verify_eddsa(&lib, &public_key, &signature.expect("signature"), message);
}

#[test]
fn jwt_verifier_eddsa() {
    let lib = FakeLibrary;
    let private_key = PrivateKey::generate_ed25519(&lib);
    let jwk = jwk_of(&lib, &private_key);

    let message = "hello world";
    let signature = sign_with(&lib, private_key, message);
    assert!(signature.is_some());
    let signature = signature.expect("signature");

    let header = Header::new("EdDSA", "jwt", None, None);
    let verifier = create_jwt_verifier(&lib, &jwk, &header);
    assert!(verifier(message, &signature));
}

#[test]
fn jwt_verifier_es256() {
    let lib = FakeLibrary;
    let private_key = PrivateKey::generate_ec_p256(&lib);
    let jwk = jwk_of(&lib, &private_key);

    let message = "hello world";
    let signature = sign_with(&lib, private_key, message);
    assert!(signature.is_some());
    let signature = signature.expect("signature");

    let header = Header::new("ES256", "jwt", None, None);
    let verifier = create_jwt_verifier(&lib, &jwk, &header);
    assert!(verifier(message, &signature));
}

#[test]
fn jwt_verifier_rs256() {
    let lib = FakeLibrary;
    let private_key = PrivateKey::generate_rsa_2048(&lib);
    let jwk = jwk_of(&lib, &private_key);

    let message = "hello world";
    let signature = sign_with(&lib, private_key, message);
    assert!(signature.is_some());
    let signature = signature.expect("signature");

    let header = Header::new("RS256", "jwt", None, None);
    let verifier = create_jwt_verifier(&lib, &jwk, &header);
    assert!(verifier(message, &signature));
}

#[test]
fn jwt_verification_unsupported() {
    let lib = FakeLibrary;
    let jwk = jwk_of(&lib, &PrivateKey::generate_ed25519(&lib));

    let token = Jwt {
        header: JsonString::new("header"),
        payload: JsonString::new("payload"),
        signature: Base64String::new("signature"),
    };

    let header = Header::new("unknown", "jwt", None, None);
    let verifier = create_jwt_verifier(&lib, &jwk, &header);
    assert!(!token.verify(verifier));
}

#[test]
fn export_public_key_eddsa() {
    let lib = FakeLibrary;
    let private_key = PrivateKey::generate_ed25519(&lib);
    let jwk = jwk_of(&lib, &private_key);

    assert_eq!(jwk.kty(), "OKP");
    assert_eq!(jwk.crv(), Some("Ed25519"));
    // Fully specified per RFC 9864, not the deprecated polymorphic "EdDSA".
    // Callers emit this verbatim into Signature-Key and the KB-JWT header.
    assert_eq!(jwk.alg(), Some("Ed25519"));
    assert!(jwk.x().is_some_and(|x| !x.is_empty()));

    let public_key_raw = private_key.to_ed25519_public_key(&lib);
    let expected_x = base64url_encode(&public_key_raw, false);
    assert_eq!(jwk.x(), Some(expected_x.as_str()));
}

// RFC 9864 deprecated the polymorphic "EdDSA" identifier. Ed25519 signatures
// have to verify under either spelling while issuers migrate.
#[test]
fn jwt_verifier_fully_specified_ed25519() {
    let lib = FakeLibrary;
    let private_key = PrivateKey::generate_ed25519(&lib);
    let jwk = jwk_of(&lib, &private_key);

    let message = "hello world";
    let signature = sign_with(&lib, private_key, message);
    assert!(signature.is_some());
    let signature = signature.expect("signature");

    let header = Header::new("Ed25519", "jwt", None, None);
    let verifier = create_jwt_verifier(&lib, &jwk, &header);
    assert!(verifier(message, &signature));
}

// Every key this module produces carries a fully-specified `alg` ready to be
// emitted verbatim, so callers never have to derive one.
#[test]
fn exported_keys_carry_fully_specified_alg() {
    let lib = FakeLibrary;
    let ed25519 = jwk_of(&lib, &PrivateKey::generate_ed25519(&lib));
    assert_eq!(ed25519.alg(), Some("Ed25519"));

    let p256 = jwk_of(&lib, &PrivateKey::generate_ec_p256(&lib));
    assert_eq!(p256.alg(), Some("ES256"));

    let rsa = jwk_of(&lib, &PrivateKey::generate_rsa_2048(&lib));
    assert_eq!(rsa.alg(), Some("RS256"));

    let mldsa44 = jwk_of(&lib, &PrivateKey::generate_mldsa44(&lib));
    assert_eq!(mldsa44.alg(), Some("ML-DSA-44"));

    let mldsa65 = jwk_of(&lib, &PrivateKey::generate_mldsa65(&lib));
    assert_eq!(mldsa65.alg(), Some("ML-DSA-65"));

    let mldsa87 = jwk_of(&lib, &PrivateKey::generate_mldsa87(&lib));
    assert_eq!(mldsa87.alg(), Some("ML-DSA-87"));

    // None of them is the polymorphic identifier RFC 9864 deprecated.
    for jwk in [&ed25519, &p256, &rsa, &mldsa44, &mldsa65, &mldsa87] {
        assert_ne!(jwk.alg(), Some("EdDSA"));
    }
}

/// One row of [`jwt_verifier_enforces_alg_matches_key`].
struct AlgCase {
    name: &'static str,
    private_key: PrivateKey<FakeKey>,
    accepted: &'static [&'static str],
    rejected: &'static [&'static str],
}

// Each case signs correctly and only varies the header's `alg`, so a rejection
// can only come from the alg/key consistency check rather than from a bad
// signature.
#[test]
fn jwt_verifier_enforces_alg_matches_key() {
    let lib = FakeLibrary;
    let message = "hello world";

    let cases = [
        // "EdDSA" is deprecated by RFC 9864 but still accepted on input.
        AlgCase {
            name: "Ed25519",
            private_key: PrivateKey::generate_ed25519(&lib),
            accepted: &["Ed25519", "EdDSA"],
            rejected: &["", "ES256", "RS256", "ML-DSA-44", "none"],
        },
        // The polymorphic identifier is only ever an alias for Ed25519 here, so
        // it must not be accepted for other key types.
        AlgCase {
            name: "ES256",
            private_key: PrivateKey::generate_ec_p256(&lib),
            accepted: &["ES256"],
            rejected: &["", "Ed25519", "EdDSA", "RS256", "ML-DSA-44"],
        },
        AlgCase {
            name: "RS256",
            private_key: PrivateKey::generate_rsa_2048(&lib),
            accepted: &["RS256"],
            rejected: &["", "Ed25519", "EdDSA", "ES256", "ML-DSA-44"],
        },
        AlgCase {
            name: "ML-DSA-44",
            private_key: PrivateKey::generate_mldsa44(&lib),
            accepted: &["ML-DSA-44"],
            rejected: &["", "Ed25519", "ES256", "RS256", "ML-DSA-65", "ML-DSA-87"],
        },
        AlgCase {
            name: "ML-DSA-65",
            private_key: PrivateKey::generate_mldsa65(&lib),
            accepted: &["ML-DSA-65"],
            rejected: &["", "Ed25519", "ES256", "RS256", "ML-DSA-44", "ML-DSA-87"],
        },
        AlgCase {
            name: "ML-DSA-87",
            private_key: PrivateKey::generate_mldsa87(&lib),
            accepted: &["ML-DSA-87"],
            rejected: &["", "Ed25519", "ES256", "RS256", "ML-DSA-44", "ML-DSA-65"],
        },
    ];

    for test_case in cases {
        let jwk = jwk_of(&lib, &test_case.private_key);
        let signature = sign_with(&lib, test_case.private_key, message);
        assert!(signature.is_some(), "{}", test_case.name);
        let signature = signature.expect("signature");

        for alg in test_case.accepted {
            let header = Header::new(alg, "jwt", None, None);
            assert!(
                create_jwt_verifier(&lib, &jwk, &header)(message, &signature),
                "{} accepts {alg}",
                test_case.name
            );
        }

        for alg in test_case.rejected {
            let header = Header::new(alg, "jwt", None, None);
            assert!(
                !create_jwt_verifier(&lib, &jwk, &header)(message, &signature),
                "{} rejects {alg}",
                test_case.name
            );
        }
    }
}

/// The checks of one ML-DSA parameter set in `ExportSignAndVerifyMldsa`.
fn check_mldsa(
    lib: &FakeLibrary,
    alg: &str,
    kind: SignatureKind,
    private_key: PrivateKey<FakeKey>,
    raw_public: &[u8],
    make_jwk: fn(&[u8]) -> Jwk,
) {
    let message = "hello world";

    let jwk = jwk_of(lib, &private_key);
    assert_eq!(jwk.kty(), "AKP");
    assert_eq!(jwk.alg(), Some(alg));
    let expected_pub = base64url_encode(raw_public, false);
    assert_eq!(jwk.pub_key(), Some(expected_pub.as_str()));

    let public_key = PublicKey::from_private_key(lib, &private_key);
    let signature = sign_with(lib, private_key, message);
    assert!(signature.is_some());
    let signature = signature.expect("signature");
    assert!(lib.verify(kind, public_key.key(), message.as_bytes(), &signature));

    let header = Header::new(alg, "jwt", None, None);
    assert!(create_jwt_verifier(lib, &jwk, &header)(message, &signature));

    // Corrupting the signature or key material must fail verification.
    let mut bad_signature = signature.clone();
    if let Some(first) = bad_signature.first_mut() {
        *first ^= 0xff;
    }
    assert!(!create_jwt_verifier(lib, &jwk, &header)(
        message,
        &bad_signature
    ));

    let truncated_jwk = make_jwk(b"AAA");
    assert!(!create_jwt_verifier(lib, &truncated_jwk, &header)(
        message, &signature
    ));
}

#[test]
fn export_sign_and_verify_mldsa() {
    let lib = FakeLibrary;

    let key_44 = PrivateKey::generate_mldsa44(&lib);
    let raw_44 = key_44.to_mldsa44_public_key(&lib);
    check_mldsa(
        &lib,
        "ML-DSA-44",
        SignatureKind::MlDsa44,
        key_44,
        &raw_44,
        Jwk::mldsa44,
    );

    let key_65 = PrivateKey::generate_mldsa65(&lib);
    let raw_65 = key_65.to_mldsa65_public_key(&lib);
    check_mldsa(
        &lib,
        "ML-DSA-65",
        SignatureKind::MlDsa65,
        key_65,
        &raw_65,
        Jwk::mldsa65,
    );

    let key_87 = PrivateKey::generate_mldsa87(&lib);
    let raw_87 = key_87.to_mldsa87_public_key(&lib);
    check_mldsa(
        &lib,
        "ML-DSA-87",
        SignatureKind::MlDsa87,
        key_87,
        &raw_87,
        Jwk::mldsa87,
    );
}

#[test]
fn jwt_verifier_es256_rejects_malformed_raw_signatures() {
    let lib = FakeLibrary;
    let private_key = PrivateKey::generate_ec_p256(&lib);
    let jwk = jwk_of(&lib, &private_key);

    let message = "hello world";
    let header = Header::new("ES256", "jwt", None, None);

    // Wrong lengths (must be 64-byte raw r || s).
    assert!(!create_jwt_verifier(&lib, &jwk, &header)(message, &[]));
    assert!(!create_jwt_verifier(&lib, &jwk, &header)(
        message,
        &[0x01; 63]
    ));
    assert!(!create_jwt_verifier(&lib, &jwk, &header)(
        message,
        &[0x01; 65]
    ));

    // DER-encoded signature (instead of JWS raw P1363 format) must be rejected.
    let der_sig = lib.sign(
        SignatureKind::EcdsaSha256,
        private_key.key(),
        message.as_bytes(),
    );
    assert!(!create_jwt_verifier(&lib, &jwk, &header)(message, &der_sig));
}
