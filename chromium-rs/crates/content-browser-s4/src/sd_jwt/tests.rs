// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `sd_jwt.rs`, ported from `sd_jwt_unittest.cc`.
//!
//! The C++ test of `JwtVerification` uses a real Ed25519 key. Here the signer
//! and the verifier are fakes: the signer returns `Signed(<message>)`, and the
//! verifier accepts exactly that signature for that message.

use chromium_base::strings::{base64url_decode, base64url_encode, Base64UrlDecodePolicy};
use chromium_base::time::Time;
use chromium_base::value::{Dict, JsonOptions, List, Value};

use super::*;

fn parse_json_dict(json: &str) -> Dict {
    match Value::from_json_with(json, JsonOptions::CHROMIUM_EXTENSIONS) {
        Some(Value::Dict(dict)) => dict,
        other => panic!("not a dictionary: {other:?}"),
    }
}

fn parse_json_list(json: &str) -> List {
    match Value::from_json_with(json, JsonOptions::CHROMIUM_EXTENSIONS) {
        Some(Value::List(list)) => list,
        other => panic!("not a list: {other:?}"),
    }
}

fn dict_of(pairs: &[(&str, &str)]) -> Dict {
    pairs
        .iter()
        .map(|(key, value)| (key.to_string(), Value::from(*value)))
        .collect()
}

fn b64(bytes: &str) -> String {
    base64url_encode(bytes.as_bytes(), false)
}

fn name_disclosure() -> Disclosure {
    Disclosure {
        salt: Base64String::new("fake-salt1"),
        name: "name".into(),
        value: "Sam".into(),
    }
}

fn email_disclosure() -> Disclosure {
    Disclosure {
        salt: Base64String::new("fake-salt2"),
        name: "email".into(),
        value: "goto@email.com".into(),
    }
}

/// `TestSigner` of the C++ test.
fn test_signer(message: &str) -> Option<Vec<u8>> {
    Some(format!("Signed({message})").into_bytes())
}

/// `TestSha256` of the C++ test.
fn test_sha256(data: &str) -> Vec<u8> {
    format!("Sha256({data})").into_bytes()
}

/// Returns an SD-JWT with a "name" and an "email" disclosure.
fn create_test_sd_jwt() -> SdJwt {
    SdJwt {
        jwt: Jwt {
            header: JsonString::new("header"),
            payload: JsonString::new("payload"),
            signature: Base64String::new("signature"),
        },
        disclosures: vec![name_disclosure().to_json(), email_disclosure().to_json()],
    }
}

#[test]
fn jwk_parsing() {
    // Example from
    // https://www.ietf.org/archive/id/draft-ietf-oauth-selective-disclosure-jwt-13.html#appendix-A.5
    let json = r#"{
    "kty": "EC",
    "crv": "P-256",
    "x": "b28d4MwZMjw8-00CG4xfnn9SLMVMM19SlqZpVb_uNtQ",
    "y": "Xv5zWwuoaTgdS6hV43yI6gBwTnjukmFQQnJ_kCxzqk8"
  }"#;

    let jwk = Jwk::from_dict(parse_json_dict(json)).expect("valid EC key");

    assert_eq!(jwk.kty(), "EC");
    assert_eq!(jwk.crv(), Some("P-256"));
    assert_eq!(jwk.x(), Some("b28d4MwZMjw8-00CG4xfnn9SLMVMM19SlqZpVb_uNtQ"));
    assert_eq!(jwk.y(), Some("Xv5zWwuoaTgdS6hV43yI6gBwTnjukmFQQnJ_kCxzqk8"));
    assert_eq!(jwk.alg(), None);
    assert_eq!(jwk.d(), None);
}

#[test]
fn jwk_serializing() {
    // Example from
    // https://www.ietf.org/archive/id/draft-ietf-oauth-selective-disclosure-jwt-13.html#appendix-A.5
    let x = base64url_decode(
        "b28d4MwZMjw8-00CG4xfnn9SLMVMM19SlqZpVb_uNtQ",
        Base64UrlDecodePolicy::IgnorePadding,
    )
    .expect("x");
    let y = base64url_decode(
        "Xv5zWwuoaTgdS6hV43yI6gBwTnjukmFQQnJ_kCxzqk8",
        Base64UrlDecodePolicy::IgnorePadding,
    )
    .expect("y");
    let jwk = Jwk::es256(&x, &y);

    let expected = concat!(
        r#"{"alg":"ES256","#,
        r#""crv":"P-256","#,
        r#""kty":"EC","#,
        r#""x":"b28d4MwZMjw8-00CG4xfnn9SLMVMM19SlqZpVb_uNtQ","#,
        r#""y":"Xv5zWwuoaTgdS6hV43yI6gBwTnjukmFQQnJ_kCxzqk8"}"#
    );
    assert_eq!(jwk.serialize(), expected);
}

#[test]
fn jwk_parsing_and_serializing_rs256() {
    let jwk = Jwk::rs256(b"n-value", b"e-value");

    let parsed = Jwk::from_dict(parse_json_dict(&jwk.serialize())).expect("valid RSA key");
    assert_eq!(parsed.kty(), "RSA");
    assert_eq!(parsed.alg(), Some("RS256"));
    assert_eq!(parsed.n(), Some(b64("n-value").as_str()));
    assert_eq!(parsed.e(), Some(b64("e-value").as_str()));
}

#[test]
fn jwk_parsing_and_serializing_eddsa() {
    let jwk = Jwk::ed25519(b"x-value");

    let parsed = Jwk::from_dict(parse_json_dict(&jwk.serialize())).expect("valid OKP key");
    assert_eq!(parsed.kty(), "OKP");
    assert_eq!(parsed.alg(), Some("Ed25519"));
    assert_eq!(parsed.crv(), Some("Ed25519"));
    assert_eq!(parsed.x(), Some(b64("x-value").as_str()));
}

#[test]
fn jwk_parsing_and_serializing_mldsa() {
    type MakeJwk = fn(&[u8]) -> Jwk;
    let cases: [(&str, MakeJwk); 3] = [
        ("ML-DSA-44", Jwk::mldsa44),
        ("ML-DSA-65", Jwk::mldsa65),
        ("ML-DSA-87", Jwk::mldsa87),
    ];
    for (alg, make_jwk) in cases {
        let jwk = make_jwk(b"pub-value");

        let parsed = Jwk::from_dict(parse_json_dict(&jwk.serialize())).expect("valid AKP key");
        assert_eq!(parsed.kty(), "AKP");
        assert_eq!(parsed.alg(), Some(alg));
        assert_eq!(parsed.pub_key(), Some(b64("pub-value").as_str()));
        assert_eq!(parsed, jwk);
    }

    // RFC 9964 Section 3 requires both "alg" and "pub" on AKP JWKs.
    assert!(Jwk::from_dict(parse_json_dict(r#"{"kty": "AKP", "pub": "pub-value"}"#)).is_none());
    assert!(Jwk::from_dict(parse_json_dict(r#"{"kty": "AKP", "alg": "ML-DSA-44"}"#)).is_none());

    // For AKP keys, `alg` is part of the key's identity and affects equality.
    let mldsa44 = Jwk::mldsa44(b"same-pub");
    let mldsa65 = Jwk::mldsa65(b"same-pub");
    assert_ne!(mldsa44, mldsa65);
}

#[test]
fn jwk_equality_ignores_alg_for_classical_keys() {
    let with_alg = Jwk::ed25519(b"x-value");
    let without_alg = Jwk::from_dict(dict_of(&[
        ("kty", "OKP"),
        ("crv", "Ed25519"),
        ("x", &b64("x-value")),
    ]))
    .expect("valid OKP key");

    assert_eq!(with_alg, without_alg);
    // OKP key without `alg` does not emit an empty `alg` field in to_dict().
    assert!(!without_alg.to_dict().contains_key("alg"));
}

#[test]
fn jwk_copy_produces_equal_independent_copy() {
    let original = Jwk::rs256(b"n-value", b"e-value");

    let copy = original.clone();
    assert_eq!(original, copy);
    assert_eq!(original.serialize(), copy.serialize());
}

#[test]
fn jwk_rejects_unknown_or_incomplete_jwk() {
    assert!(Jwk::from_dict(parse_json_dict("{}")).is_none());
    assert!(Jwk::from_dict(parse_json_dict(r#"{"kty": "unknown"}"#)).is_none());
    assert!(Jwk::from_dict(parse_json_dict(r#"{"kty": "EC", "crv": "P-256"}"#)).is_none());
    assert!(Jwk::from_dict(parse_json_dict(r#"{"kty": "RSA", "n": "n"}"#)).is_none());
    assert!(Jwk::from_dict(parse_json_dict(r#"{"kty": "OKP", "crv": "Ed25519"}"#)).is_none());
}

#[test]
fn disclosure_parsing() {
    // Example from
    // https://www.ietf.org/archive/id/draft-ietf-oauth-selective-disclosure-jwt-13.html#section-4.2.1
    let json = r#"["_26bc4LT-ac6q2KI6cBW5es", "family_name", "Möbius"]"#;

    let disclosure = Disclosure::from_list(&parse_json_list(json)).expect("valid disclosure");

    assert_eq!(
        disclosure.salt,
        Base64String::new("_26bc4LT-ac6q2KI6cBW5es")
    );
    assert_eq!(disclosure.name, "family_name");
    assert_eq!(disclosure.value, "Möbius");
}

#[test]
fn disclosure_serialization() {
    // Example from
    // https://www.ietf.org/archive/id/draft-ietf-oauth-selective-disclosure-jwt-13.html#section-4.2.1
    let disclosure = Disclosure {
        salt: Base64String::new("_26bc4LT-ac6q2KI6cBW5es"),
        name: "family_name".into(),
        value: "Möbius".into(),
    };

    let base64 = disclosure.serialize();

    // This value is different from what's in the spec, but that's because
    // our JSON serialization strips whitespaces between array elements
    // which causes the base64 encoding to not match.
    // https://github.com/openid/OpenID4VP/issues/325
    //
    // This base64 value decodes to:
    //
    // (["_26bc4LT-ac6q2KI6cBW5es","family_name","Möbius"])
    let expected = "WyJfMjZiYzRMVC1hYzZxMktJNmNCVzVlcyIsImZhbWlseV9uYW1lIiwiTcO2Yml1cyJd";
    assert_eq!(base64.value(), expected);
}

#[test]
fn jwt_parsing() {
    // Jwt's top level structure is a header/payload/signature tuple
    // separate by ".".
    let jwt = "aGVhZGVy.cGF5bG9hZA.signature";

    let token = Jwt::from_list(&Jwt::parse(jwt).expect("parses")).expect("a JWT");

    assert_eq!(token.header, JsonString::new("header"));
    assert_eq!(token.payload, JsonString::new("payload"));
    assert_eq!(token.signature, Base64String::new("signature"));
}

#[test]
fn jwt_parsing_invalid() {
    assert!(Jwt::parse("").is_none());
    assert!(Jwt::parse("YQ").is_none());
    assert!(Jwt::parse(".").is_none());
    assert!(Jwt::parse("YQ.").is_none());
    assert!(Jwt::parse(".YQ").is_none());
    assert!(Jwt::parse("YWE.").is_none());
    assert!(Jwt::parse(".YWE").is_none());

    assert!(Jwt::parse("..").is_none());
    assert!(Jwt::parse("YQ.YWE.").is_none());
    assert!(Jwt::parse("YQ..YWE").is_none());
    assert!(Jwt::parse(".YQ.YWE").is_none());
}

#[test]
fn jwt_serializing() {
    let token = Jwt {
        header: JsonString::new("header"),
        payload: JsonString::new("payload"),
        signature: Base64String::new("signature"),
    };

    // Jwt's top level structure:
    // Base64UrlEncode(header) . Base64UrlEncode(payload)  . signature
    assert_eq!(token.serialize(), "aGVhZGVy.cGF5bG9hZA.signature");
}

#[test]
fn jwt_verification() {
    // The C++ test signs with an Ed25519 key. Here the signer and the verifier
    // are fakes: the verifier accepts exactly the signature of the message.
    let mut token = Jwt {
        header: JsonString::new(r#"{"alg":"EdDSA","kid":"test_kid","typ":"JWT"}"#),
        payload: JsonString::new(r#"{"iss":"issuer","exp":1234567890}"#),
        ..Jwt::default()
    };

    assert!(token.sign(test_signer));

    assert!(
        token.verify(|message, signature| signature == test_signer(message).unwrap_or_default())
    );

    // A changed payload does not verify with the old signature.
    token.payload = JsonString::new(r#"{"iss":"attacker","exp":1234567890}"#);
    assert!(
        !token.verify(|message, signature| signature == test_signer(message).unwrap_or_default())
    );
}

#[test]
fn header_parsing_and_serializing() {
    let header = Header::new("foo", "bar", None, None);

    assert_eq!(
        header.to_json(),
        JsonString::new(r#"{"alg":"foo","typ":"bar"}"#)
    );
    // The serialization of the header is a base64 encoding of the JSON.
    assert_eq!(
        header.serialize(),
        Base64String::new("eyJhbGciOiJmb28iLCJ0eXAiOiJiYXIifQ")
    );

    // Test that we can go back from base64 to value.
    let parsed =
        Header::from_dict(parse_json_dict(r#"{"alg":"foo","typ":"bar"}"#)).expect("valid header");
    assert_eq!(parsed.alg(), "foo");
    assert_eq!(parsed.typ(), "bar");
    assert_eq!(parsed.kid(), None);
    assert_eq!(parsed.jwk(), None);
}

#[test]
fn header_optional_fields_and_validation() {
    let jwk = Jwk::ed25519(b"x-value");
    let header = Header::new("Ed25519", "evt+jwt", Some("kid-1"), Some(&jwk));

    assert_eq!(header.alg(), "Ed25519");
    assert_eq!(header.typ(), "evt+jwt");
    assert_eq!(header.kid(), Some("kid-1"));
    assert_eq!(header.jwk(), Some(jwk.clone()));

    let serialized = header.to_json();
    let parsed = Header::from_dict(parse_json_dict(serialized.value())).expect("valid header");
    assert_eq!(parsed.alg(), "Ed25519");
    assert_eq!(parsed.typ(), "evt+jwt");
    assert_eq!(parsed.kid(), Some("kid-1"));
    assert_eq!(parsed.jwk(), Some(jwk));

    let copy = parsed.clone();
    assert_eq!(copy.to_json(), parsed.to_json());

    // Header::From requires both `typ` and `alg`.
    assert!(Header::from_dict(parse_json_dict("{}")).is_none());
    assert!(Header::from_dict(parse_json_dict(r#"{"alg": "ES256"}"#)).is_none());
    assert!(Header::from_dict(parse_json_dict(r#"{"typ": "JWT"}"#)).is_none());
}

#[test]
fn payload_parsing_and_serializing() {
    let payload = Payload {
        sub: "foo".into(),
        ..Payload::default()
    };

    assert_eq!(payload.to_json(), JsonString::new(r#"{"sub":"foo"}"#));
    // The serialization of the payload is a base64 encoding of the JSON.
    assert_eq!(payload.serialize(), Base64String::new("eyJzdWIiOiJmb28ifQ"));

    // Test that we can go back from base64 to value.
    let parsed = Payload::from_dict(&parse_json_dict(r#"{"sub":"foo"}"#)).expect("valid payload");
    assert_eq!(parsed.sub, "foo");
}

#[test]
fn jwt_parsing_rfc() {
    // Example from:
    // https://www.ietf.org/archive/id/draft-ietf-oauth-selective-disclosure-jwt-13.html#section-5.1
    let jwt = concat!(
        "eyJhbGciOiAiRVMyNTYiLCAidHlwIjogImV4YW1wbGUrc2Qtand0In0.eyJfc2QiOiBb",
        "IkNyUWU3UzVrcUJBSHQtbk1ZWGdjNmJkdDJTSDVhVFkxc1VfTS1QZ2tqUEkiLCAiSnpZ",
        "akg0c3ZsaUgwUjNQeUVNZmVadTZKdDY5dTVxZWhabzdGN0VQWWxTRSIsICJQb3JGYnBL",
        "dVZ1Nnh5bUphZ3ZrRnNGWEFiUm9jMkpHbEFVQTJCQTRvN2NJIiwgIlRHZjRvTGJnd2Q1",
        "SlFhSHlLVlFaVTlVZEdFMHc1cnREc3JaemZVYW9tTG8iLCAiWFFfM2tQS3QxWHlYN0tB",
        "TmtxVlI2eVoyVmE1TnJQSXZQWWJ5TXZSS0JNTSIsICJYekZyendzY002R242Q0pEYzZ2",
        "Vks4QmtNbmZHOHZPU0tmcFBJWmRBZmRFIiwgImdiT3NJNEVkcTJ4Mkt3LXc1d1BFemFr",
        "b2I5aFYxY1JEMEFUTjNvUUw5Sk0iLCAianN1OXlWdWx3UVFsaEZsTV8zSmx6TWFTRnpn",
        "bGhRRzBEcGZheVF3TFVLNCJdLCAiaXNzIjogImh0dHBzOi8vaXNzdWVyLmV4YW1wbGUu",
        "Y29tIiwgImlhdCI6IDE2ODMwMDAwMDAsICJleHAiOiAxODgzMDAwMDAwLCAic3ViIjog",
        "InVzZXJfNDIiLCAibmF0aW9uYWxpdGllcyI6IFt7Ii4uLiI6ICJwRm5kamtaX1ZDem15",
        "VGE2VWpsWm8zZGgta284YUlLUWM5RGxHemhhVllvIn0sIHsiLi4uIjogIjdDZjZKa1B1",
        "ZHJ5M2xjYndIZ2VaOGtoQXYxVTFPU2xlclAwVmtCSnJXWjAifV0sICJfc2RfYWxnIjog",
        "InNoYS0yNTYiLCAiY25mIjogeyJqd2siOiB7Imt0eSI6ICJFQyIsICJjcnYiOiAiUC0y",
        "NTYiLCAieCI6ICJUQ0FFUjE5WnZ1M09IRjRqNFc0dmZTVm9ISVAxSUxpbERsczd2Q2VH",
        "ZW1jIiwgInkiOiAiWnhqaVdXYlpNUUdIVldLVlE0aGJTSWlyc1ZmdWVjQ0U2dDRqVDlG",
        "MkhaUSJ9fX0.oQ0UNJB1E1agYouB1yfGXfYLyWueHhfMFuicSV-n_GLXHtX0XK99sfDD",
        "ERiWKukCUzadGTT4QbCwXe6JvVmZWw"
    );

    let token = Jwt::from_list(&Jwt::parse(jwt).expect("parses")).expect("a JWT");

    assert_eq!(
        token.header,
        JsonString::new(r#"{"alg": "ES256", "typ": "example+sd-jwt"}"#)
    );
    assert_eq!(
        token.signature,
        Base64String::new(concat!(
            "oQ0UNJB1E1agYouB1yfGXfYLyWueHhfMFuicSV-n_",
            "GLXHtX0XK99sfDDERiWKukCUzadGTT4QbCwXe6JvVmZWw"
        ))
    );

    let expected = concat!(
        r#"{"_sd": ["#,
        r#""CrQe7S5kqBAHt-nMYXgc6bdt2SH5aTY1sU_M-PgkjPI", "#,
        r#""JzYjH4svliH0R3PyEMfeZu6Jt69u5qehZo7F7EPYlSE", "#,
        r#""PorFbpKuVu6xymJagvkFsFXAbRoc2JGlAUA2BA4o7cI", "#,
        r#""TGf4oLbgwd5JQaHyKVQZU9UdGE0w5rtDsrZzfUaomLo", "#,
        r#""XQ_3kPKt1XyX7KANkqVR6yZ2Va5NrPIvPYbyMvRKBMM", "#,
        r#""XzFrzwscM6Gn6CJDc6vVK8BkMnfG8vOSKfpPIZdAfdE", "#,
        r#""gbOsI4Edq2x2Kw-w5wPEzakob9hV1cRD0ATN3oQL9JM", "#,
        r#""jsu9yVulwQQlhFlM_3JlzMaSFzglhQG0DpfayQwLUK4"], "#,
        r#""iss": "https://issuer.example.com", "#,
        r#""iat": 1683000000, "#,
        r#""exp": 1883000000, "#,
        r#""sub": "user_42", "#,
        r#""nationalities": [{"...": "pFndjkZ_VCzmyTa6UjlZo3dh-ko8aIKQc9DlGzhaVYo"}, "#,
        r#"{"...": "7Cf6JkPudry3lcbwHgeZ8khAv1U1OSlerP0VkBJrWZ0"}], "#,
        r#""_sd_alg": "sha-256", "#,
        r#""cnf": {"jwk": {"kty": "EC", "crv": "P-256", "#,
        r#""x": "TCAER19Zvu3OHF4j4W4vfSVoHIP1ILilDls7vCeGemc", "#,
        r#""y": "ZxjiWWbZMQGHVWKVQ4hbSIirsVfuecCE6t4jT9F2HZQ"}}}"#
    );
    assert_eq!(token.payload.value(), expected);

    let header = Header::from_dict(parse_json_dict(token.header.value())).expect("valid header");
    assert_eq!(header.typ(), "example+sd-jwt");
    assert_eq!(header.alg(), "ES256");

    let payload = Payload::from_dict(&parse_json_dict(token.payload.value())).expect("payload");
    assert_eq!(payload.iss, "https://issuer.example.com");
    assert_eq!(payload.sub, "user_42");
    assert_eq!(payload.iat, Some(Time::from_time_t(1683000000)));
    assert_eq!(payload.sd_alg, "sha-256");

    let cnf = payload.cnf.expect("cnf");
    assert_eq!(cnf.jwk.kty(), "EC");
    assert_eq!(cnf.jwk.crv(), Some("P-256"));
    assert_eq!(
        cnf.jwk.x(),
        Some("TCAER19Zvu3OHF4j4W4vfSVoHIP1ILilDls7vCeGemc")
    );
    assert_eq!(
        cnf.jwk.y(),
        Some("ZxjiWWbZMQGHVWKVQ4hbSIirsVfuecCE6t4jT9F2HZQ")
    );
}

#[test]
fn sd_jwt_parsing_and_serializing() {
    // SdJwt's top level structure is a jwt followed by ~ disclosures.
    // https://www.ietf.org/archive/id/draft-ietf-oauth-selective-disclosure-jwt-13.html#section-4
    let jwt = "aGVhZGVy.cGF5bG9hZA.signature~ZGlzY2xvc3VyZTE~ZGlzY2xvc3VyZTI~";

    let mut token = SdJwt::from_list(&SdJwt::parse(jwt).expect("parses")).expect("an SD-JWT");

    assert_eq!(token.jwt.header, JsonString::new("header"));
    assert_eq!(token.jwt.payload, JsonString::new("payload"));
    assert_eq!(token.jwt.signature, Base64String::new("signature"));
    assert_eq!(token.disclosures.len(), 2);
    assert_eq!(token.disclosures[0], JsonString::new("disclosure1"));
    assert_eq!(token.disclosures[1], JsonString::new("disclosure2"));

    // Asserts that we can serialize the token again.
    token.jwt.header = JsonString::new("new-header");
    assert_eq!(
        token.serialize(),
        "bmV3LWhlYWRlcg.cGF5bG9hZA.signature~ZGlzY2xvc3VyZTE~ZGlzY2xvc3VyZTI~"
    );
}

#[test]
fn sd_jwt_parsing_corner_cases() {
    // Valid: no disclosures
    assert!(SdJwt::parse("aGVhZGVy.cGF5bG9hZA.signature~").is_some());

    // Invalid JWT
    assert!(SdJwt::parse("~").is_none());
    assert!(SdJwt::parse(".~").is_none());
    assert!(SdJwt::parse("..~").is_none());
    assert!(SdJwt::parse(".cGF5bG9hZA.signature~").is_none());
    assert!(SdJwt::parse("aGVhZGVy..signature~").is_none());
    assert!(SdJwt::parse("aGVhZGVy.cGF5bG9hZA.~").is_none());
    assert!(SdJwt::parse("aGVhZGVy..signature~").is_none());
    assert!(SdJwt::parse(".cGF5bG9hZA.signature~").is_none());

    // Invalid: needs trailing ~
    assert!(SdJwt::parse("aGVhZGVy.cGF5bG9hZA.signature").is_none());
    assert!(SdJwt::parse("aGVhZGVy.cGF5bG9hZA.signature~ZGlzY2xvc3VyZTE").is_none());
    assert!(
        SdJwt::parse("aGVhZGVy.cGF5bG9hZA.signature~ZGlzY2xvc3VyZTE~ZGlzY2xvc3VyZTI").is_none()
    );
    assert!(SdJwt::parse(
        "aGVhZGVy.cGF5bG9hZA.signature~ZGlzY2xvc3VyZTE~ZGlzY2xvc3VyZTI~ZGlzY2xvc3VyZTM"
    )
    .is_none());

    // Invalid: disclosure can't be empty
    assert!(SdJwt::parse("aGVhZGVy.cGF5bG9hZA.signature~~").is_none());
    assert!(SdJwt::parse("aGVhZGVy.cGF5bG9hZA.signature~ZGlzY2xvc3VyZTE~~").is_none());
    assert!(
        SdJwt::parse("aGVhZGVy.cGF5bG9hZA.signature~ZGlzY2xvc3VyZTE~ZGlzY2xvc3VyZTI~~").is_none()
    );
    assert!(SdJwt::parse("aGVhZGVy.cGF5bG9hZA.signature~~~").is_none());
}

#[test]
fn selective_disclosure() {
    let name = name_disclosure();
    let email = email_disclosure();

    // Only present "name", keep "email" private.
    let presentation = SdJwt::disclose(
        &[
            (email.name.clone(), email.to_json()),
            (name.name.clone(), name.to_json()),
        ],
        &["name".to_string()],
    )
    .expect("name is present");

    // Asserts that we got only 1 disclosure ...
    assert_eq!(presentation.len(), 1);

    // ... and that it was selected correctly:
    assert_eq!(
        presentation[0],
        JsonString::new(r#"["fake-salt1","name","Sam"]"#)
    );
}

#[test]
fn sd_jwt_kb_parsing_and_serializing() {
    // SdJwtKb's top level structure is a jwt followed by ~ disclosures
    // followed by a key binding JWT.
    // https://www.ietf.org/archive/id/draft-ietf-oauth-selective-disclosure-jwt-13.html#name-sd-jwt-and-sd-jwtkb-data-fo
    let bin = "aGVhZGVy.cGF5bG9hZA.iss_signature~ZGlzY2xvc3VyZTE~ZGlzY2xvc3VyZTI~aGVhZGVy.cGF5bG9hZA.kb_signature";

    let mut token = SdJwtKb::parse(bin).expect("parses");

    assert_eq!(token.sd_jwt.jwt.header, JsonString::new("header"));
    assert_eq!(token.sd_jwt.jwt.payload, JsonString::new("payload"));
    assert_eq!(
        token.sd_jwt.jwt.signature,
        Base64String::new("iss_signature")
    );
    assert_eq!(token.sd_jwt.disclosures.len(), 2);
    assert_eq!(token.sd_jwt.disclosures[0], JsonString::new("disclosure1"));
    assert_eq!(token.sd_jwt.disclosures[1], JsonString::new("disclosure2"));
    assert_eq!(token.kb_jwt.header, JsonString::new("header"));
    assert_eq!(token.kb_jwt.payload, JsonString::new("payload"));
    assert_eq!(token.kb_jwt.signature, Base64String::new("kb_signature"));

    // Asserts that we can serialize the token again.
    token.sd_jwt.jwt.header = JsonString::new("new-header");
    assert_eq!(
        token.serialize(),
        "bmV3LWhlYWRlcg.cGF5bG9hZA.iss_signature~ZGlzY2xvc3VyZTE~ZGlzY2xvc3VyZTI~aGVhZGVy.cGF5bG9hZA.kb_signature"
    );
}

#[test]
fn sd_jwt_kb_parsing_corner_cases() {
    assert!(SdJwtKb::parse(
        "aGVhZGVy.cGF5bG9hZA.is~ZGlzY2xvc3VyZTE~ZGlzY2xvc3VyZTI~aGVhZGVy.cGF5bG9hZA.kbs"
    )
    .is_some());

    // No KB JWT.
    assert!(SdJwtKb::parse("aGVhZGVy.cGF5bG9hZA.is~ZGlzY2xvc3VyZTE~ZGlzY2xvc3VyZTI~").is_none());

    // Ends in ~
    assert!(SdJwtKb::parse(
        "aGVhZGVy.cGF5bG9hZA.is~ZGlzY2xvc3VyZTE~ZGlzY2xvc3VyZTI~aGVhZGVy.cGF5bG9hZA.kbs~"
    )
    .is_none());

    // KB JWT missing payload and signature
    assert!(SdJwtKb::parse(
        "aGVhZGVy.cGF5bG9hZA.is~ZGlzY2xvc3VyZTE~ZGlzY2xvc3VyZTI~.cGF5bG9hZA.kbs"
    )
    .is_none());
    // KB JWT with empty header and payload
    assert!(
        SdJwtKb::parse("aGVhZGVy.cGF5bG9hZA.is~ZGlzY2xvc3VyZTE~ZGlzY2xvc3VyZTI~aGVhZGVy..kbs")
            .is_none()
    );
    // KB JWT with empty signature
    assert!(SdJwtKb::parse(
        "aGVhZGVy.cGF5bG9hZA.is~ZGlzY2xvc3VyZTE~ZGlzY2xvc3VyZTI~aGVhZGVy.cGF5bG9hZA."
    )
    .is_none());
    // KB JWT with empty header, payload and signature
    assert!(SdJwtKb::parse("aGVhZGVy.cGF5bG9hZA.is~ZGlzY2xvc3VyZTE~ZGlzY2xvc3VyZTI~..").is_none());
}

#[test]
fn sd_jwt_kb_bind() {
    let name = name_disclosure();
    let email = email_disclosure();

    let disclosures = SdJwt::disclose(
        &[
            (name.name.clone(), name.to_json()),
            (email.name.clone(), email.to_json()),
        ],
        &["name".to_string()],
    )
    .expect("name is present");

    let presentation = SdJwt {
        jwt: Jwt {
            header: JsonString::new("header"),
            payload: JsonString::new("payload"),
            signature: Base64String::new("signature"),
        },
        disclosures,
    };

    let sdjwtkb = SdJwtKb::create(
        &presentation,
        "https://verifier.example",
        "__fake_nonce__",
        Time::from_time_t(1234),
        test_sha256,
        test_signer,
    )
    .expect("creates");

    let kb = sdjwtkb.kb_jwt;

    // Checks KB headers:
    // https://www.ietf.org/archive/id/draft-ietf-oauth-selective-disclosure-jwt-13.html#section-4.3
    let header = Header::from_dict(parse_json_dict(kb.header.value())).expect("valid header");
    // typ MUST be "kb+jwt".
    assert_eq!(header.typ(), "kb+jwt");
    assert_eq!(header.alg(), "ES256");

    let payload = Payload::from_dict(&parse_json_dict(kb.payload.value())).expect("payload");
    // aud is required.
    assert_eq!(payload.aud, "https://verifier.example");
    // nonce is required.
    assert_eq!(payload.nonce, "__fake_nonce__");
    // iat is required.
    assert_eq!(payload.iat, Some(Time::from_time_t(1234)));

    // Checks for how the hash was constructed:
    // https://www.ietf.org/archive/id/draft-ietf-oauth-selective-disclosure-jwt-13.html#section-4.3.1
    assert_eq!(
        payload.sd_hash,
        Base64String::new(concat!(
            "U2hhMjU2KGFHVmhaR1Z5LmNHRjViRzloWkEuc2lnbmF0dXJlfld5Sm1ZV3RsTFh",
            "OaGJIUXhJaXdpYm1GdFpTSXNJbE5oYlNKZH4p"
        ))
    );

    // Checks that the signature was constructed correctly too:
    // https://www.ietf.org/archive/id/draft-ietf-oauth-selective-disclosure-jwt-13.html#section-4.3.1
    //
    // This value is a base64 encode string of the signed header and payload.
    let expected = base64url_encode(
        concat!(
            "Signed(eyJhbGciOiJFUzI1NiIsInR5cCI6ImtiK2p3dCJ9.",
            "eyJhdWQiOiJodHRwczovL3ZlcmlmaWVyLmV4YW1wbGUiLCJpYXQiOjEyMzQsIm5",
            "vbmNlIjoiX19mYWtlX25vbmNlX18iLCJzZF9oYXNoIjoiVTJoaE1qVTJLR0ZIVm",
            "1oYVIxWjVMbU5IUmpWaVJ6bG9Xa0V1YzJsbmJtRjBkWEpsZmxkNVNtMVpWM1JzV",
            "EZoT2FHSklVWGhKYVhkcFltMUdkRnBUU1hOSmJFNW9ZbE5LWkg0cCJ9)"
        )
        .as_bytes(),
        false,
    );
    assert_eq!(kb.signature.value(), expected);
}

#[test]
fn sd_jwt_present() {
    let presented = create_test_sd_jwt()
        .present(
            &["name".to_string()],
            "https://verifier.example",
            "__fake_nonce__",
            Time::from_time_t(1234),
            test_sha256,
            test_signer,
        )
        .expect("name is present");

    // Only the requested disclosure is presented.
    assert_eq!(presented.sd_jwt.disclosures.len(), 1);
    let disclosure =
        Disclosure::from_list(&parse_json_list(presented.sd_jwt.disclosures[0].value()))
            .expect("a disclosure");
    assert_eq!(disclosure.name, "name");

    // The key binding is for the verifier and its nonce.
    let payload =
        Payload::from_dict(&parse_json_dict(presented.kb_jwt.payload.value())).expect("payload");
    assert_eq!(payload.aud, "https://verifier.example");
    assert_eq!(payload.nonce, "__fake_nonce__");
    assert_eq!(payload.iat, Some(Time::from_time_t(1234)));
}

#[test]
fn sd_jwt_present_without_disclosures() {
    let presented = create_test_sd_jwt()
        .present(
            &[],
            "https://verifier.example",
            "__fake_nonce__",
            Time::from_time_t(1234),
            test_sha256,
            test_signer,
        )
        .expect("no fields are needed");
    assert!(presented.sd_jwt.disclosures.is_empty());
}

#[test]
fn sd_jwt_present_fails_on_missing_field() {
    assert!(create_test_sd_jwt()
        .present(
            &["name".to_string(), "picture".to_string()],
            "https://verifier.example",
            "__fake_nonce__",
            Time::from_time_t(1234),
            test_sha256,
            test_signer,
        )
        .is_none());
}
