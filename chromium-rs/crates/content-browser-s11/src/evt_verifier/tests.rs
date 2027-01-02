// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/webid/delegation/evt_verifier_unittest.cc`.

use super::test_library::{FakeKey, FakeLibrary};
use super::*;
use chromium_base::strings::base64url_encode;
use chromium_base::time::{TestClock, Time, TimeDelta};
use chromium_base::value::{Dict, List, Value};
use content_browser_s4::sd_jwt::{Base64String, ConfirmationKey, Header, Jwk, Jwt, Payload, SdJwt};
use content_browser_s8::jwt_signer::{create_jwt_signer, export_public_key};
use crypto_s2::keypair::PrivateKey;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// Makes a key of one algorithm with the fake library.
type Generator = fn(&FakeLibrary) -> PrivateKey<FakeKey>;

fn generate_ed25519(lib: &FakeLibrary) -> PrivateKey<FakeKey> {
    PrivateKey::generate_ed25519(lib)
}

fn generate_mldsa44(lib: &FakeLibrary) -> PrivateKey<FakeKey> {
    PrivateKey::generate_mldsa44(lib)
}

fn generate_mldsa65(lib: &FakeLibrary) -> PrivateKey<FakeKey> {
    PrivateKey::generate_mldsa65(lib)
}

fn generate_mldsa87(lib: &FakeLibrary) -> PrivateKey<FakeKey> {
    PrivateKey::generate_mldsa87(lib)
}

/// The libraries and the clock of the tests.
struct Env {
    lib: FakeLibrary,
    urls: Url<'static>,
    clock: TestClock,
}

impl Env {
    fn new() -> Self {
        Self {
            lib: FakeLibrary,
            urls: Url::default(),
            clock: TestClock::default(),
        }
    }

    fn now(&self) -> Time {
        self.clock.now()
    }

    /// The origin of `url`, as `url::Origin::Create(GURL(url))`.
    fn origin(&self, url: &str) -> Origin {
        Origin::create(&self.urls, &GURL::from_bytes(&self.urls, url.as_bytes()))
    }
}

struct TokenContext {
    full_token: String,
    issuer_origin: Origin,
    jwks: Dict,
    rp_origin: Origin,
    email: String,
    nonce: String,
    browser_jwk: Jwk,
}

struct TokenOptions {
    evt_typ: String,
    evt_alg: String,
    evt_kid: Option<String>,
    evt_iss: String,
    evt_email: String,
    evt_iat: Time,

    kb_typ: String,
    kb_alg: String,
    kb_aud: String,
    kb_nonce: String,
    kb_iat: Time,

    expected_issuer: String,
    expected_email: String,
    expected_nonce: String,
    expected_rp: String,

    generate_issuer_key: Generator,
    generate_browser_key: Generator,
}

impl TokenOptions {
    fn new(now: Time) -> Self {
        Self {
            evt_typ: "evt+jwt".to_string(),
            evt_alg: "EdDSA".to_string(),
            evt_kid: Some("valid_kid".to_string()),
            evt_iss: "https://issuer.example.com".to_string(),
            evt_email: "test@example.com".to_string(),
            evt_iat: now,

            kb_typ: "kb+jwt".to_string(),
            kb_alg: "EdDSA".to_string(),
            kb_aud: "https://rp.example.com".to_string(),
            kb_nonce: "test_nonce".to_string(),
            kb_iat: now,

            expected_issuer: "https://issuer.example.com".to_string(),
            expected_email: "test@example.com".to_string(),
            expected_nonce: "test_nonce".to_string(),
            expected_rp: "https://rp.example.com".to_string(),

            generate_issuer_key: generate_ed25519,
            generate_browser_key: generate_ed25519,
        }
    }
}

/// Builds a token as `CreateTokenContext` does.
fn create_token_context(env: &Env, options: &TokenOptions) -> TokenContext {
    let lib = &env.lib;

    // 1. Keys.
    let issuer_key = (options.generate_issuer_key)(lib);
    let browser_key = (options.generate_browser_key)(lib);

    // 2. The JWKS of the issuer.
    let mut key_dict = export_public_key(lib, &issuer_key)
        .expect("an issuer key can be exported")
        .to_dict();
    key_dict.insert("kid".to_string(), Value::from("valid_kid"));
    let mut jwks = Dict::new();
    let keys: List = vec![Value::Dict(key_dict)];
    jwks.insert("keys".to_string(), Value::List(keys));

    // 3. The browser key of the cnf claim.
    let browser_jwk = export_public_key(lib, &browser_key).expect("a browser key can be exported");

    // 4. The EVT, signed by the issuer.
    let header = Header::new(
        &options.evt_alg,
        &options.evt_typ,
        options.evt_kid.as_deref(),
        None,
    );
    let payload = Payload {
        iss: options.evt_iss.clone(),
        email: options.evt_email.clone(),
        email_verified: true,
        iat: Some(options.evt_iat),
        cnf: Some(ConfirmationKey::new(browser_jwk.clone())),
        ..Payload::default()
    };
    let mut issued_jwt = Jwt {
        header: header.to_json(),
        payload: payload.to_json(),
        ..Jwt::default()
    };
    assert!(issued_jwt.sign(create_jwt_signer(lib, issuer_key)));
    let token = SdJwt {
        jwt: issued_jwt,
        disclosures: Vec::new(),
    };
    let evt_string = token.serialize();

    // 5. The KB-JWT, signed by the browser key.
    let kb_header = Header::new(&options.kb_alg, &options.kb_typ, None, None);
    let kb_payload = Payload {
        aud: options.kb_aud.clone(),
        nonce: options.kb_nonce.clone(),
        iat: Some(options.kb_iat),
        sd_hash: Base64String::new(base64url_encode(&lib.sha256(evt_string.as_bytes()), false)),
        ..Payload::default()
    };
    let mut kb_jwt = Jwt {
        header: kb_header.to_json(),
        payload: kb_payload.to_json(),
        ..Jwt::default()
    };
    assert!(kb_jwt.sign(create_jwt_signer(lib, browser_key)));

    TokenContext {
        full_token: format!("{}{}", evt_string, kb_jwt.serialize()),
        issuer_origin: env.origin(&options.expected_issuer),
        jwks,
        rp_origin: env.origin(&options.expected_rp),
        email: options.expected_email.clone(),
        nonce: options.expected_nonce.clone(),
        browser_jwk,
    }
}

/// Verifies `ctx.full_token` with the holder key `holder`.
fn verify_with_holder(env: &Env, ctx: &TokenContext, holder: &Jwk) -> EvtVerifierResult {
    let deps = EvtVerifierDeps {
        lib: &env.lib,
        urls: &env.urls,
        clock: &env.clock,
    };
    let expected = EvtExpectations {
        issuer: &ctx.issuer_origin,
        issuer_pub_keys: &ctx.jwks,
        audience: &ctx.rp_origin,
        email: &ctx.email,
        nonce: &ctx.nonce,
        holder_pub_key: holder,
    };
    EvtVerifier::verify(&deps, &ctx.full_token, &expected)
}

/// Verifies `ctx.full_token` with the holder key of the context.
fn verify(env: &Env, ctx: &TokenContext) -> EvtVerifierResult {
    verify_with_holder(env, ctx, &ctx.browser_jwk)
}

/// Adds a fresh Ed25519 key to the front of `keys`, with `kid` if given.
fn prepend_key(lib: &FakeLibrary, keys: &mut List, kid: Option<&str>) {
    let key = PrivateKey::generate_ed25519(lib);
    let mut key_dict = export_public_key(lib, &key)
        .expect("an issuer key can be exported")
        .to_dict();
    if let Some(kid) = kid {
        key_dict.insert("kid".to_string(), Value::from(kid));
    }
    keys.insert(0, Value::Dict(key_dict));
}

/// The `keys` list of a JWKS.
fn keys_mut(jwks: &mut Dict) -> &mut List {
    match jwks.get_mut("keys") {
        Some(Value::List(keys)) => keys,
        _ => panic!("the JWKS has a keys list"),
    }
}

#[test]
fn successful_verification() {
    let env = Env::new();
    let ctx = create_token_context(&env, &TokenOptions::new(env.now()));
    assert_eq!(verify(&env, &ctx), EvtVerifierResult::Verified);
}

// RFC 9864 deprecated the polymorphic "EdDSA" identifier, and the Email
// Verification Protocol requires the fully-specified "Ed25519" instead. Both
// spellings have to verify while issuers migrate, on the EVT header, the
// KB-JWT header and the echoed `cnf.jwk`.
#[test]
fn fully_specified_ed25519_alg_accepted() {
    let env = Env::new();
    let mut options = TokenOptions::new(env.now());
    options.evt_alg = "Ed25519".to_string();
    options.kb_alg = "Ed25519".to_string();
    let ctx = create_token_context(&env, &options);
    assert_eq!(verify(&env, &ctx), EvtVerifierResult::Verified);
}

#[test]
fn mldsa_verification() {
    let cases: [(&str, Generator); 3] = [
        ("ML-DSA-44", generate_mldsa44),
        ("ML-DSA-65", generate_mldsa65),
        ("ML-DSA-87", generate_mldsa87),
    ];

    for (alg, generate) in cases {
        let env = Env::new();
        let mut options = TokenOptions::new(env.now());
        options.evt_alg = alg.to_string();
        options.kb_alg = alg.to_string();
        options.generate_issuer_key = generate;
        options.generate_browser_key = generate;
        let ctx = create_token_context(&env, &options);
        assert_eq!(verify(&env, &ctx), EvtVerifierResult::Verified, "{alg}");

        // A different valid ML-DSA key of the same algorithm as the expected
        // holder key must fail the `cnf.jwk` comparison.
        let other_browser_key = generate(&env.lib);
        let other_browser_jwk =
            export_public_key(&env.lib, &other_browser_key).expect("a key can be exported");
        assert_eq!(
            verify_with_holder(&env, &ctx, &other_browser_jwk),
            EvtVerifierResult::SdJwtInvalidHolderKey,
            "{alg}"
        );
    }
}

// An issuer part-way through migrating can mix the two spellings; neither
// combination should fail.
#[test]
fn mixed_ed25519_alg_spellings_accepted() {
    let env = Env::new();
    let mut options = TokenOptions::new(env.now());
    options.evt_alg = "Ed25519".to_string();
    options.kb_alg = "EdDSA".to_string();
    let ctx = create_token_context(&env, &options);
    assert_eq!(verify(&env, &ctx), EvtVerifierResult::Verified);
}

#[test]
fn unsupported_evt_alg_rejected() {
    // "none" and the symmetric MAC identifiers are forbidden outright, and
    // Ed448 is permitted by the spec but unsupported here. An absent `alg` is
    // rejected too: it is REQUIRED in the header.
    for alg in ["", "none", "HS256", "Ed448"] {
        let env = Env::new();
        let mut options = TokenOptions::new(env.now());
        options.evt_alg = alg.to_string();
        let ctx = create_token_context(&env, &options);
        assert_eq!(
            verify(&env, &ctx),
            EvtVerifierResult::SdJwtUnsupportedHeaderAlg,
            "{alg:?}"
        );
    }
}

#[test]
fn case_mismatched_email_rejected() {
    let env = Env::new();
    let mut options = TokenOptions::new(env.now());
    options.evt_email = "TeSt@ExAmPlE.CoM".to_string();
    options.expected_email = "test@example.com".to_string();
    let ctx = create_token_context(&env, &options);
    assert_eq!(verify(&env, &ctx), EvtVerifierResult::SdJwtInvalidEmail);
}

#[test]
fn expired_evt_rejected() {
    let env = Env::new();
    let mut options = TokenOptions::new(env.now());
    options.evt_iat = env.now() - TimeDelta::from_minutes(6);
    let ctx = create_token_context(&env, &options);
    assert_ne!(verify(&env, &ctx), EvtVerifierResult::Verified);
}

#[test]
fn expired_kb_rejected() {
    let env = Env::new();
    let mut options = TokenOptions::new(env.now());
    options.kb_iat = env.now() - TimeDelta::from_minutes(6);
    let ctx = create_token_context(&env, &options);
    assert_ne!(verify(&env, &ctx), EvtVerifierResult::Verified);
}

#[test]
fn mismatched_issuer_rejected() {
    let env = Env::new();
    let mut options = TokenOptions::new(env.now());
    options.expected_issuer = "https://mismatched.example.com".to_string();
    let ctx = create_token_context(&env, &options);
    assert_ne!(verify(&env, &ctx), EvtVerifierResult::Verified);
}

#[test]
fn verification_fallback_when_kid_missing() {
    let env = Env::new();
    let mut options = TokenOptions::new(env.now());
    options.evt_kid = None;
    let mut ctx = create_token_context(&env, &options);

    // An unmatching key in front of the valid one: the fallback goes on to
    // the next key.
    prepend_key(&env.lib, keys_mut(&mut ctx.jwks), Some("unmatching_kid"));

    assert_eq!(verify(&env, &ctx), EvtVerifierResult::Verified);
}

#[test]
fn verification_fallback_when_kid_empty() {
    let env = Env::new();
    let mut options = TokenOptions::new(env.now());
    options.evt_kid = Some(String::new());
    let mut ctx = create_token_context(&env, &options);

    prepend_key(&env.lib, keys_mut(&mut ctx.jwks), Some("unmatching_kid"));

    assert_eq!(verify(&env, &ctx), EvtVerifierResult::Verified);
}

#[test]
fn verification_fallback_when_both_header_and_jwks_have_no_kid() {
    let env = Env::new();
    let mut options = TokenOptions::new(env.now());
    options.evt_kid = None;
    let mut ctx = create_token_context(&env, &options);

    // Remove "kid" from the valid JWKS key.
    let keys = keys_mut(&mut ctx.jwks);
    let valid_key = keys
        .first_mut()
        .and_then(Value::as_dict_mut)
        .expect("the JWKS has the valid key");
    valid_key.remove("kid");

    // An unmatching key without kid in front of it.
    prepend_key(&env.lib, keys, None);

    assert_eq!(verify(&env, &ctx), EvtVerifierResult::Verified);
}

#[test]
fn mismatched_kid_in_token_rejected() {
    let env = Env::new();
    let mut options = TokenOptions::new(env.now());
    options.evt_kid = Some("nonexistent_kid".to_string());
    let ctx = create_token_context(&env, &options);
    assert_eq!(verify(&env, &ctx), EvtVerifierResult::SdJwtSignatureFailed);
}

#[test]
fn verification_with_matching_kid_in_multi_key_jwks() {
    let env = Env::new();
    let mut options = TokenOptions::new(env.now());
    options.evt_kid = Some("valid_kid".to_string());
    let mut ctx = create_token_context(&env, &options);

    // A key with another kid in front: the verifier skips it by kid.
    prepend_key(&env.lib, keys_mut(&mut ctx.jwks), Some("other_kid"));

    assert_eq!(verify(&env, &ctx), EvtVerifierResult::Verified);
}

#[test]
fn no_fallback_when_kid_specified() {
    let env = Env::new();
    let mut options = TokenOptions::new(env.now());
    options.evt_kid = Some("target_kid".to_string());
    let mut ctx = create_token_context(&env, &options);

    // A key whose kid matches the token's "target_kid" does not verify the
    // token, and the verifier must not fall back to "valid_kid".
    prepend_key(&env.lib, keys_mut(&mut ctx.jwks), Some("target_kid"));

    assert_eq!(verify(&env, &ctx), EvtVerifierResult::SdJwtSignatureFailed);
}

#[test]
fn token_specifies_kid_jwks_omits_kid_rejected() {
    let env = Env::new();
    let mut options = TokenOptions::new(env.now());
    options.evt_kid = Some("valid_kid".to_string());
    let mut ctx = create_token_context(&env, &options);

    // Remove "kid" from the valid JWKS key.
    let keys = keys_mut(&mut ctx.jwks);
    let valid_key = keys
        .first_mut()
        .and_then(Value::as_dict_mut)
        .expect("the JWKS has the valid key");
    valid_key.remove("kid");

    // An unmatching key without kid.
    prepend_key(&env.lib, keys, None);

    assert_eq!(verify(&env, &ctx), EvtVerifierResult::SdJwtSignatureFailed);
}

#[test]
fn invalid_typ_rejected() {
    let env = Env::new();
    let mut options = TokenOptions::new(env.now());
    options.evt_typ = "invalid+typ".to_string();
    let ctx = create_token_context(&env, &options);
    assert_eq!(verify(&env, &ctx), EvtVerifierResult::SdJwtInvalidTyp);
}

#[test]
fn invalid_issuer_in_token_rejected() {
    let invalid_issuers = [
        "issuer.example.com",               // missing scheme
        "http://issuer.example.com",        // non-https scheme
        "https://issuer.example.com/path",  // contains path
        "https://issuer.example.com?query", // contains query
        "https://issuer.example.com:90",    // port mismatch
        "https://issuer.example.com:443",   // explicit default port (non-canonical)
        "https://other.example.com",        // mismatched issuer
        "invalid_url",                      // malformed
    ];

    for invalid_iss in invalid_issuers {
        let env = Env::new();
        let mut options = TokenOptions::new(env.now());
        options.evt_iss = invalid_iss.to_string();
        let ctx = create_token_context(&env, &options);
        assert_eq!(
            verify(&env, &ctx),
            EvtVerifierResult::SdJwtInvalidIssuer,
            "{invalid_iss}"
        );
    }
}
