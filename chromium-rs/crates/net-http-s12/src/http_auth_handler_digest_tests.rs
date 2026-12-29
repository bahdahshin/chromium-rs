// Copyright 2011 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `http_auth_handler_digest`, ported from
//! `net/http/http_auth_handler_digest_unittest.cc`.
//!
//! MD5 is not in the ported crates as a reference implementation, so the tests
//! use [`Md5Reference`], a straightforward MD5 of RFC 1321, which is checked
//! against the RFC's test vectors below. SHA-256 is the crypto-s1 reference.

use std::rc::Rc;

use crypto_s1::primitives::HashState;
use crypto_s1::reference::ReferencePrimitives;
use net_base_s4::auth::AuthCredentials;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s4::http_request_info::HttpRequestInfo;
use net_http_s7::http_auth::auth::{AuthorizationResult, Target};
use net_http_s7::http_auth_challenge_tokenizer::HttpAuthChallengeTokenizer;
use net_http_s7::http_auth_handler::HttpAuthHandler;
use net_http_s7::http_auth_handler_factory::HttpAuthHandlerFactory;
use net_ssl_s1::ssl_info::SSLInfo;
use third_party_api::crypto::SecureRandom;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::scheme_host_port::SchemeHostPort;

use super::{
    Algorithm, DigestPrimitives, Factory, FixedNonceGenerator, HttpAuthHandlerDigest,
    NonceGenerator, QualityOfProtection,
};

/// The MD5 of RFC 1321, as a hash state that collects its input and computes
/// the digest at the end.
struct Md5Reference {
    data: Vec<u8>,
}

impl HashState for Md5Reference {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }

    fn finish(&mut self) -> Vec<u8> {
        md5(&self.data).to_vec()
    }

    fn digest_size(&self) -> usize {
        16
    }

    fn clone_state(&self) -> Box<dyn HashState> {
        Box::new(Md5Reference {
            data: self.data.clone(),
        })
    }
}

fn md5(message: &[u8]) -> [u8; 16] {
    const S: [u32; 16] = [7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22];
    const S2: [u32; 16] = [5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20];
    const S3: [u32; 16] = [4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23];
    const S4: [u32; 16] = [6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21];
    let shifts = |i: usize| -> u32 {
        match i / 16 {
            0 => S[i % 16],
            1 => S2[i % 16],
            2 => S3[i % 16],
            _ => S4[i % 16],
        }
    };
    // K[i] = floor(|sin(i + 1)| * 2^32), as RFC 1321 defines it.
    let k: Vec<u32> = (0..64)
        .map(|i| (((i + 1) as f64).sin().abs() * 4_294_967_296.0) as u32)
        .collect();

    let mut a0: u32 = 0x6745_2301;
    let mut b0: u32 = 0xefcd_ab89;
    let mut c0: u32 = 0x98ba_dcfe;
    let mut d0: u32 = 0x1032_5476;

    let mut padded = message.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    let bit_len = (message.len() as u64).wrapping_mul(8);
    padded.extend_from_slice(&bit_len.to_le_bytes());

    for chunk in padded.chunks_exact(64) {
        let m: Vec<u32> = chunk
            .chunks_exact(4)
            .map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
            .collect();
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for (i, &ki) in k.iter().enumerate() {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(ki).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(shifts(i)));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

/// The hashes of the tests: [`Md5Reference`] and the crypto-s1 SHA-256.
struct TestPrimitives;

impl DigestPrimitives for TestPrimitives {
    fn md5_start(&self) -> Box<dyn HashState> {
        Box::new(Md5Reference { data: Vec::new() })
    }

    fn sha256_start(&self) -> Box<dyn HashState> {
        use crypto_s1::hash::HashKind;
        use crypto_s1::primitives::Primitives;
        ReferencePrimitives.hash_start(HashKind::Sha256)
    }
}

/// A random source for the factory. The tests never draw from it, since they
/// fix the client nonce.
struct TestRandom;

impl SecureRandom for TestRandom {
    fn fill(&self, out: &mut [u8]) {
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = i as u8;
        }
    }
}

fn test_factory() -> Factory {
    Factory::new(Rc::new(TestPrimitives), Rc::new(TestRandom))
}

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn credentials(username: &str, password: &str) -> AuthCredentials {
    AuthCredentials::from_parts(&utf16(username), &utf16(password))
}

fn gurl(spec: &str) -> GURL {
    GURL::from_bytes(&Url::default(), spec.as_bytes())
}

/// Makes a handler for `challenge` with the state the factory would give it.
fn make_handler<'a>(
    challenge: &[u8],
    target: Target,
    scheme_host_port: &SchemeHostPort,
    nonce_count: i32,
    nonce_generator: Rc<dyn NonceGenerator>,
    net_log: &NetLogWithSource<'a>,
) -> Option<HttpAuthHandlerDigest<'a>> {
    let mut handler =
        HttpAuthHandlerDigest::new(nonce_count, nonce_generator, Rc::new(TestPrimitives));
    let mut tokenizer = HttpAuthChallengeTokenizer::new(challenge);
    let ok = handler.init_from_challenge(
        &mut tokenizer,
        target,
        &SSLInfo::default(),
        &NetworkAnonymizationKey::default(),
        scheme_host_port,
        net_log,
    );
    ok.then_some(handler)
}

/// `RespondToChallenge`: creates a handler through the factory, and generates
/// the token for a request. Returns the token, or `None` when it fails.
fn respond_to_challenge(
    target: Target,
    proxy_name: &str,
    request_url: &str,
    challenge: &str,
) -> Option<String> {
    let origin = if target == Target::Server {
        request_url
    } else {
        proxy_name
    };
    let scheme_host_port = SchemeHostPort::from_gurl(&Url::default(), &gurl(origin));
    let mut factory = test_factory();
    factory.set_nonce_generator(Rc::new(FixedNonceGenerator::new("client_nonce")));
    let net_log = NetLogWithSource::default();
    let mut handler = factory
        .create_auth_handler_from_string(
            challenge.as_bytes(),
            target,
            &SSLInfo::default(),
            &NetworkAnonymizationKey::default(),
            &scheme_host_port,
            &net_log,
            None,
        )
        .ok()??;

    let request = HttpRequestInfo {
        url: gurl(request_url),
        ..Default::default()
    };
    let mut token = String::new();
    let rv = handler.generate_auth_token(
        Some(&credentials("foo", "bar")),
        &request,
        Box::new(|_: i32| {}),
        &mut token,
    );
    if rv != net_base_s2::net_error_list::OK {
        return None;
    }
    Some(token)
}

const SIMPLE_CHALLENGE: &str = "Digest realm=\"Oblivion\", nonce=\"nonce-value\"";

/// One row of the ParseChallenge table.
struct ParseCase {
    challenge: &'static [u8],
    parsed_success: bool,
    parsed_realm: &'static str,
    parsed_nonce: &'static str,
    parsed_domain: &'static str,
    parsed_opaque: &'static str,
    parsed_stale: bool,
    parsed_algorithm: Algorithm,
    parsed_qop: QualityOfProtection,
}

#[allow(clippy::too_many_arguments)]
const fn case(
    challenge: &'static [u8],
    parsed_success: bool,
    parsed_realm: &'static str,
    parsed_nonce: &'static str,
    parsed_domain: &'static str,
    parsed_opaque: &'static str,
    parsed_algorithm: Algorithm,
    parsed_qop: QualityOfProtection,
) -> ParseCase {
    ParseCase {
        challenge,
        parsed_success,
        parsed_realm,
        parsed_nonce,
        parsed_domain,
        parsed_opaque,
        parsed_stale: false,
        parsed_algorithm,
        parsed_qop,
    }
}

#[test]
fn parse_challenge() {
    use Algorithm::{Md5, Md5Sess, Sha256, Sha256Sess, Unspecified};
    use QualityOfProtection::{Auth, Unspecified as QopUnspecified};
    let tests = [
        // Check that a minimal challenge works correctly.
        case(
            b"Digest nonce=\"xyz\", realm=\"Thunder Bluff\"",
            true,
            "Thunder Bluff",
            "xyz",
            "",
            "",
            Unspecified,
            QopUnspecified,
        ),
        // Realm does not need to be quoted, even though RFC2617 requires it.
        case(
            b"Digest nonce=\"xyz\", realm=ThunderBluff",
            true,
            "ThunderBluff",
            "xyz",
            "",
            "",
            Unspecified,
            QopUnspecified,
        ),
        // We allow the realm to be omitted, and will default it to empty string.
        case(
            b"Digest nonce=\"xyz\"",
            true,
            "",
            "xyz",
            "",
            "",
            Unspecified,
            QopUnspecified,
        ),
        // Try with realm set to empty string.
        case(
            b"Digest realm=\"\", nonce=\"xyz\"",
            true,
            "",
            "xyz",
            "",
            "",
            Unspecified,
            QopUnspecified,
        ),
        // Handle ISO-8859-1 character as part of the realm. The realm is converted
        // to UTF-8. However, the credentials will still use the original encoding.
        case(
            b"Digest nonce=\"xyz\", realm=\"foo-\xE5\"",
            true,
            "foo-\u{e5}",
            "xyz",
            "",
            "",
            Unspecified,
            QopUnspecified,
        ),
        // At a minimum, a nonce must be provided.
        case(
            b"Digest realm=\"Thunder Bluff\"",
            false,
            "",
            "",
            "",
            "",
            Unspecified,
            QopUnspecified,
        ),
        // The nonce does not need to be quoted, even though RFC2617 requires it.
        case(
            b"Digest nonce=xyz, realm=\"Thunder Bluff\"",
            true,
            "Thunder Bluff",
            "xyz",
            "",
            "",
            Unspecified,
            QopUnspecified,
        ),
        // Unknown authentication parameters are ignored.
        case(
            b"Digest nonce=\"xyz\", realm=\"Thunder Bluff\", foo=\"bar\"",
            true,
            "Thunder Bluff",
            "xyz",
            "",
            "",
            Unspecified,
            QopUnspecified,
        ),
        // Check that when algorithm has an unsupported value, parsing fails.
        case(
            b"Digest nonce=\"xyz\", algorithm=\"awezum\", realm=\"Thunder\"",
            false,
            // The remaining values don't matter (but some have been set already).
            "",
            "xyz",
            "",
            "",
            Unspecified,
            QopUnspecified,
        ),
        // Check that algorithm's value is case insensitive, and that MD5 is a
        // supported algorithm.
        case(
            b"Digest nonce=\"xyz\", algorithm=\"mD5\", realm=\"Oblivion\"",
            true,
            "Oblivion",
            "xyz",
            "",
            "",
            Md5,
            QopUnspecified,
        ),
        // Check that md5-sess is a supported algorithm.
        case(
            b"Digest nonce=\"xyz\", algorithm=\"md5-sess\", realm=\"Oblivion\"",
            true,
            "Oblivion",
            "xyz",
            "",
            "",
            Md5Sess,
            QopUnspecified,
        ),
        // Check that that SHA-256 is a supported algorithm.
        case(
            b"Digest nonce=\"xyz\", algorithm=SHA-256, realm=\"Oblivion\"",
            true,
            "Oblivion",
            "xyz",
            "",
            "",
            Sha256,
            QopUnspecified,
        ),
        // Check that that SHA-256-sess is a supported algorithm.
        case(
            b"Digest nonce=\"xyz\", algorithm=SHA-256-sess, realm=\"Oblivion\"",
            true,
            "Oblivion",
            "xyz",
            "",
            "",
            Sha256Sess,
            QopUnspecified,
        ),
        // Check that md5-sess is a supported algorithm.
        case(
            b"Digest nonce=\"xyz\", algorithm=\"md5-sess\", realm=\"Oblivion\"",
            true,
            "Oblivion",
            "xyz",
            "",
            "",
            Md5Sess,
            QopUnspecified,
        ),
        // Check that qop's value is case insensitive, and that auth is known.
        case(
            b"Digest nonce=\"xyz\", realm=\"Oblivion\", qop=\"aUth\"",
            true,
            "Oblivion",
            "xyz",
            "",
            "",
            Unspecified,
            Auth,
        ),
        // auth-int is not handled, but will fall back to default qop.
        case(
            b"Digest nonce=\"xyz\", realm=\"Oblivion\", qop=\"auth-int\"",
            true,
            "Oblivion",
            "xyz",
            "",
            "",
            Unspecified,
            QopUnspecified,
        ),
        // Unknown qop values are ignored.
        case(
            b"Digest nonce=\"xyz\", realm=\"Oblivion\", qop=\"auth,foo\"",
            true,
            "Oblivion",
            "xyz",
            "",
            "",
            Unspecified,
            Auth,
        ),
        // If auth-int is included with auth, then use auth.
        case(
            b"Digest nonce=\"xyz\", realm=\"Oblivion\", qop=\"auth,auth-int\"",
            true,
            "Oblivion",
            "xyz",
            "",
            "",
            Unspecified,
            Auth,
        ),
        // Opaque parameter parsing should work correctly.
        case(
            b"Digest nonce=\"xyz\", realm=\"Thunder Bluff\", opaque=\"foobar\"",
            true,
            "Thunder Bluff",
            "xyz",
            "",
            "foobar",
            Unspecified,
            QopUnspecified,
        ),
        // Opaque parameters do not need to be quoted, even though RFC2617 seems
        // to require it.
        case(
            b"Digest nonce=\"xyz\", realm=\"Thunder Bluff\", opaque=foobar",
            true,
            "Thunder Bluff",
            "xyz",
            "",
            "foobar",
            Unspecified,
            QopUnspecified,
        ),
        // Domain can be parsed.
        case(
            b"Digest nonce=\"xyz\", realm=\"Thunder Bluff\", \
              domain=\"http://intranet.example.com/protection\"",
            true,
            "Thunder Bluff",
            "xyz",
            "http://intranet.example.com/protection",
            "",
            Unspecified,
            QopUnspecified,
        ),
        // Multiple domains can be parsed.
        case(
            b"Digest nonce=\"xyz\", realm=\"Thunder Bluff\", \
              domain=\"http://intranet.example.com/protection http://www.google.com\"",
            true,
            "Thunder Bluff",
            "xyz",
            "http://intranet.example.com/protection http://www.google.com",
            "",
            Unspecified,
            QopUnspecified,
        ),
        // If a non-Digest scheme is somehow passed in, it should be rejected.
        case(
            b"Basic realm=\"foo\"",
            false,
            "",
            "",
            "",
            "",
            Unspecified,
            QopUnspecified,
        ),
    ];

    let scheme_host_port =
        SchemeHostPort::from_gurl(&Url::default(), &gurl("http://www.example.com"));
    let net_log = NetLogWithSource::default();
    for test in &tests {
        let handler = make_handler(
            test.challenge,
            Target::Server,
            &scheme_host_port,
            1,
            Rc::new(FixedNonceGenerator::new("client_nonce")),
            &net_log,
        );
        let Some(handler) = handler else {
            assert!(!test.parsed_success, "{:?}", test.challenge);
            continue;
        };
        assert!(test.parsed_success, "{:?}", test.challenge);
        assert_eq!(
            test.parsed_realm.as_bytes(),
            handler.state().realm.as_bytes()
        );
        assert_eq!(test.parsed_nonce.as_bytes(), handler.nonce.as_slice());
        assert_eq!(test.parsed_domain.as_bytes(), handler.domain.as_slice());
        assert_eq!(test.parsed_opaque.as_bytes(), handler.opaque.as_slice());
        assert_eq!(test.parsed_stale, handler.stale);
        assert_eq!(test.parsed_algorithm, handler.algorithm);
        assert_eq!(test.parsed_qop, handler.qop);
        assert!(handler.encrypts_identity());
        assert!(!handler.is_connection_based());
        assert!(handler.needs_identity());
        assert!(!handler.allows_default_credentials());
    }
}

/// One row of the AssembleCredentials table.
struct AssembleCase {
    req_method: &'static str,
    req_path: &'static str,
    challenge: &'static str,
    username: &'static str,
    password: &'static str,
    cnonce: &'static str,
    nonce_count: i32,
    expected_creds: &'static str,
}

#[test]
fn assemble_credentials() {
    let tests = [
        // MD5 (default) with username/password
        AssembleCase {
            req_method: "GET",
            req_path: "/test/drealm1",
            challenge: "Digest realm=\"DRealm1\", \
                nonce=\"claGgoRXBAA=7583377687842fdb7b56ba0555d175baa0b800e3\", \
                qop=\"auth\"",
            username: "foo",
            password: "bar",
            cnonce: "082c875dcb2ca740",
            nonce_count: 1,
            expected_creds: "Digest username=\"foo\", realm=\"DRealm1\", \
                nonce=\"claGgoRXBAA=7583377687842fdb7b56ba0555d175baa0b800e3\", \
                uri=\"/test/drealm1\", \
                response=\"bcfaa62f1186a31ff1b474a19a17cf57\", \
                qop=auth, nc=00000001, cnonce=\"082c875dcb2ca740\"",
        },
        // MD5 with username but empty password. username has space in it.
        AssembleCase {
            req_method: "GET",
            req_path: "/test/drealm1/",
            challenge: "Digest realm=\"DRealm1\", \
                nonce=\"Ure30oRXBAA=7eca98bbf521ac6642820b11b86bd2d9ed7edc70\", \
                algorithm=MD5, qop=\"auth\"",
            username: "foo bar",
            password: "",
            cnonce: "082c875dcb2ca740",
            nonce_count: 1,
            expected_creds: "Digest username=\"foo bar\", realm=\"DRealm1\", \
                nonce=\"Ure30oRXBAA=7eca98bbf521ac6642820b11b86bd2d9ed7edc70\", \
                uri=\"/test/drealm1/\", algorithm=MD5, \
                response=\"93c9c6d5930af3b0eb26c745e02b04a0\", \
                qop=auth, nc=00000001, cnonce=\"082c875dcb2ca740\"",
        },
        // MD5 with no username.
        AssembleCase {
            req_method: "GET",
            req_path: "/test/drealm1/",
            challenge: "Digest realm=\"DRealm1\", \
                nonce=\"7thGplhaBAA=41fb92453c49799cf353c8cd0aabee02d61a98a8\", \
                algorithm=MD5, qop=\"auth\"",
            username: "",
            password: "pass",
            cnonce: "6509bc74daed8263",
            nonce_count: 1,
            expected_creds: "Digest username=\"\", realm=\"DRealm1\", \
                nonce=\"7thGplhaBAA=41fb92453c49799cf353c8cd0aabee02d61a98a8\", \
                uri=\"/test/drealm1/\", algorithm=MD5, \
                response=\"bc597110f41a62d07f8b70b6977fcb61\", \
                qop=auth, nc=00000001, cnonce=\"6509bc74daed8263\"",
        },
        // MD5 with no username and no password.
        AssembleCase {
            req_method: "GET",
            req_path: "/test/drealm1/",
            challenge: "Digest realm=\"DRealm1\", \
                nonce=\"s3MzvFhaBAA=4c520af5acd9d8d7ae26947529d18c8eae1e98f4\", \
                algorithm=MD5, qop=\"auth\"",
            username: "",
            password: "",
            cnonce: "1522e61005789929",
            nonce_count: 1,
            expected_creds: "Digest username=\"\", realm=\"DRealm1\", \
                nonce=\"s3MzvFhaBAA=4c520af5acd9d8d7ae26947529d18c8eae1e98f4\", \
                uri=\"/test/drealm1/\", algorithm=MD5, \
                response=\"22cfa2b30cb500a9591c6d55ec5590a8\", \
                qop=auth, nc=00000001, cnonce=\"1522e61005789929\"",
        },
        // No algorithm, and no qop.
        AssembleCase {
            req_method: "GET",
            req_path: "/",
            challenge: "Digest realm=\"Oblivion\", nonce=\"nonce-value\"",
            username: "FooBar",
            password: "pass",
            cnonce: "",
            nonce_count: 1,
            expected_creds: "Digest username=\"FooBar\", realm=\"Oblivion\", \
                nonce=\"nonce-value\", uri=\"/\", \
                response=\"f72ff54ebde2f928860f806ec04acd1b\"",
        },
        // MD5-sess
        AssembleCase {
            req_method: "GET",
            req_path: "/",
            challenge: "Digest realm=\"Baztastic\", nonce=\"AAAAAAAA\", \
                algorithm=\"md5-sess\", qop=auth",
            username: "USER",
            password: "123",
            cnonce: "15c07961ed8575c4",
            nonce_count: 1,
            expected_creds: "Digest username=\"USER\", realm=\"Baztastic\", \
                nonce=\"AAAAAAAA\", uri=\"/\", algorithm=MD5-sess, \
                response=\"cbc1139821ee7192069580570c541a03\", \
                qop=auth, nc=00000001, cnonce=\"15c07961ed8575c4\"",
        },
        // RFC MD5 (https://www.rfc-editor.org/rfc/rfc7616#section-3.9.1)
        AssembleCase {
            req_method: "GET",
            req_path: "/dir/index.html",
            challenge: "Digest realm=\"http-auth@example.org\", \
                qop=\"auth, auth-int\", \
                algorithm=MD5, \
                nonce=\"7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v\",\
                opaque=\"FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS\"",
            username: "Mufasa",
            password: "Circle of Life",
            cnonce: "f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ",
            nonce_count: 1,
            expected_creds: "Digest username=\"Mufasa\", realm=\"http-auth@example.org\", \
                nonce=\"7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v\", \
                uri=\"/dir/index.html\", algorithm=MD5, \
                response=\"8ca523f5e9506fed4657c9700eebdbec\", \
                opaque=\"FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS\", \
                qop=auth, nc=00000001, \
                cnonce=\"f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ\"",
        },
        // RFC SHA-256 (https://www.rfc-editor.org/rfc/rfc7616#section-3.9.1)
        AssembleCase {
            req_method: "GET",
            req_path: "/dir/index.html",
            challenge: "Digest realm=\"http-auth@example.org\", \
                qop=\"auth, auth-int\", \
                algorithm=SHA-256, \
                nonce=\"7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v\",\
                opaque=\"FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS\"",
            username: "Mufasa",
            password: "Circle of Life",
            cnonce: "f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ",
            nonce_count: 1,
            expected_creds: "Digest username=\"Mufasa\", realm=\"http-auth@example.org\", \
                nonce=\"7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v\", \
                uri=\"/dir/index.html\", algorithm=SHA-256, \
                response=\"753927fa0e85d155564e2e272a28d1802ca10daf4496794697cf8db5856cb6c1\", \
                opaque=\"FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS\", \
                qop=auth, nc=00000001, \
                cnonce=\"f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ\"",
        },
        // RFC SHA-256 and userhash
        AssembleCase {
            req_method: "GET",
            req_path: "/doe.json",
            challenge: "Digest realm=\"api@example.org\", \
                qop=\"auth\", \
                algorithm=SHA-256, \
                nonce=\"5TsQWLVdgBdmrQ0XsxbDODV+57QdFR34I9HAbC/RVvkK\", \
                opaque=\"HRPCssKJSGjCrkzDg8OhwpzCiGPChXYjwrI2QmXDnsOS\", \
                charset=UTF-8, userhash=true",
            username: "J\u{e4}s\u{f8}n Doe",
            password: "Secret, or not?",
            cnonce: "NTg6RKcb9boFIAS3KrFK9BGeh+iDa/sm6jUMp2wds69v",
            nonce_count: 0x123,
            expected_creds: "Digest username=\"5a1a8a47df5c298551b9b42ba9b05835174a5bd7d511ff7fe9191d8e946fc4e7\", \
                realm=\"api@example.org\", \
                nonce=\"5TsQWLVdgBdmrQ0XsxbDODV+57QdFR34I9HAbC/RVvkK\", \
                uri=\"/doe.json\", algorithm=SHA-256, \
                response=\"61baba8a218e4b207f158ed9b9b3a95ed940c1872ef3ff4522eb10110720a145\", \
                opaque=\"HRPCssKJSGjCrkzDg8OhwpzCiGPChXYjwrI2QmXDnsOS\", \
                qop=auth, nc=00000123, \
                cnonce=\"NTg6RKcb9boFIAS3KrFK9BGeh+iDa/sm6jUMp2wds69v\", \
                userhash=true",
        },
    ];

    let scheme_host_port =
        SchemeHostPort::from_gurl(&Url::default(), &gurl("http://www.example.com"));
    let net_log = NetLogWithSource::default();
    for test in &tests {
        let handler = make_handler(
            test.challenge.as_bytes(),
            Target::Server,
            &scheme_host_port,
            1,
            Rc::new(FixedNonceGenerator::new("client_nonce")),
            &net_log,
        )
        .expect("the challenge parses");
        let creds = handler.assemble_credentials(
            test.req_method.as_bytes(),
            test.req_path.as_bytes(),
            &credentials(test.username, test.password),
            test.cnonce.as_bytes(),
            test.nonce_count,
        );
        assert_eq!(test.expected_creds.as_bytes(), creds.as_slice());
    }
}

#[test]
fn handle_another_challenge() {
    let default_challenge = "Digest realm=\"Oblivion\", nonce=\"nonce-value\"";
    let scheme_host_port =
        SchemeHostPort::from_gurl(&Url::default(), &gurl("http://intranet.google.com"));
    let net_log = NetLogWithSource::default();
    let mut handler = make_handler(
        default_challenge.as_bytes(),
        Target::Server,
        &scheme_host_port,
        1,
        Rc::new(FixedNonceGenerator::new("client_nonce")),
        &net_log,
    )
    .expect("the challenge parses");

    let mut tok_default = HttpAuthChallengeTokenizer::new(default_challenge.as_bytes());
    assert_eq!(
        AuthorizationResult::Reject,
        handler.handle_another_challenge(&mut tok_default)
    );

    let stale_challenge = format!("{default_challenge}, stale=true");
    let mut tok_stale = HttpAuthChallengeTokenizer::new(stale_challenge.as_bytes());
    assert_eq!(
        AuthorizationResult::Stale,
        handler.handle_another_challenge(&mut tok_stale)
    );

    let stale_false_challenge = format!("{default_challenge}, stale=false");
    let mut tok_stale_false = HttpAuthChallengeTokenizer::new(stale_false_challenge.as_bytes());
    assert_eq!(
        AuthorizationResult::Reject,
        handler.handle_another_challenge(&mut tok_stale_false)
    );

    let realm_change_challenge = "Digest realm=\"SomethingElse\", nonce=\"nonce-value2\"";
    let mut tok_realm_change = HttpAuthChallengeTokenizer::new(realm_change_challenge.as_bytes());
    assert_eq!(
        AuthorizationResult::DifferentRealm,
        handler.handle_another_challenge(&mut tok_realm_change)
    );
}

#[test]
fn respond_to_server_challenge() {
    let token = respond_to_challenge(
        Target::Server,
        "",
        "http://www.example.com/path/to/resource",
        SIMPLE_CHALLENGE,
    );
    assert_eq!(
        Some(
            "Digest username=\"foo\", realm=\"Oblivion\", \
             nonce=\"nonce-value\", uri=\"/path/to/resource\", \
             response=\"6779f90bd0d658f937c1af967614fe84\""
                .to_string()
        ),
        token
    );
}

#[test]
fn respond_to_https_server_challenge() {
    let token = respond_to_challenge(
        Target::Server,
        "",
        "https://www.example.com/path/to/resource",
        SIMPLE_CHALLENGE,
    );
    assert_eq!(
        Some(
            "Digest username=\"foo\", realm=\"Oblivion\", \
             nonce=\"nonce-value\", uri=\"/path/to/resource\", \
             response=\"6779f90bd0d658f937c1af967614fe84\""
                .to_string()
        ),
        token
    );
}

#[test]
fn respond_to_proxy_challenge() {
    let token = respond_to_challenge(
        Target::Proxy,
        "http://proxy.intranet.corp.com:3128",
        "http://www.example.com/path/to/resource",
        SIMPLE_CHALLENGE,
    );
    assert_eq!(
        Some(
            "Digest username=\"foo\", realm=\"Oblivion\", \
             nonce=\"nonce-value\", uri=\"/path/to/resource\", \
             response=\"6779f90bd0d658f937c1af967614fe84\""
                .to_string()
        ),
        token
    );
}

#[test]
fn respond_to_proxy_challenge_https() {
    let token = respond_to_challenge(
        Target::Proxy,
        "http://proxy.intranet.corp.com:3128",
        "https://www.example.com/path/to/resource",
        SIMPLE_CHALLENGE,
    );
    assert_eq!(
        Some(
            "Digest username=\"foo\", realm=\"Oblivion\", \
             nonce=\"nonce-value\", uri=\"www.example.com:443\", \
             response=\"3270da8467afbe9ddf2334a48d46e9b9\""
                .to_string()
        ),
        token
    );
}

#[test]
fn respond_to_proxy_challenge_ws() {
    let token = respond_to_challenge(
        Target::Proxy,
        "http://proxy.intranet.corp.com:3128",
        "ws://www.example.com/echo",
        SIMPLE_CHALLENGE,
    );
    assert_eq!(
        Some(
            "Digest username=\"foo\", realm=\"Oblivion\", \
             nonce=\"nonce-value\", uri=\"www.example.com:80\", \
             response=\"aa1df184f68d5b6ab9d9aa4f88e41b4c\""
                .to_string()
        ),
        token
    );
}

#[test]
fn respond_to_proxy_challenge_wss() {
    let token = respond_to_challenge(
        Target::Proxy,
        "http://proxy.intranet.corp.com:3128",
        "wss://www.example.com/echo",
        SIMPLE_CHALLENGE,
    );
    assert_eq!(
        Some(
            "Digest username=\"foo\", realm=\"Oblivion\", \
             nonce=\"nonce-value\", uri=\"www.example.com:443\", \
             response=\"3270da8467afbe9ddf2334a48d46e9b9\""
                .to_string()
        ),
        token
    );
}

#[test]
fn respond_to_challenge_auth_qop() {
    let token = respond_to_challenge(
        Target::Server,
        "",
        "http://www.example.com/path/to/resource",
        "Digest realm=\"Oblivion\", nonce=\"nonce-value\", qop=\"auth\"",
    );
    assert_eq!(
        Some(
            "Digest username=\"foo\", realm=\"Oblivion\", \
             nonce=\"nonce-value\", uri=\"/path/to/resource\", \
             response=\"5b1459beda5cee30d6ff9e970a69c0ea\", \
             qop=auth, nc=00000001, cnonce=\"client_nonce\""
                .to_string()
        ),
        token
    );
}

#[test]
fn respond_to_challenge_opaque() {
    let token = respond_to_challenge(
        Target::Server,
        "",
        "http://www.example.com/path/to/resource",
        "Digest realm=\"Oblivion\", nonce=\"nonce-value\", \
         qop=\"auth\", opaque=\"opaque text\"",
    );
    assert_eq!(
        Some(
            "Digest username=\"foo\", realm=\"Oblivion\", \
             nonce=\"nonce-value\", uri=\"/path/to/resource\", \
             response=\"5b1459beda5cee30d6ff9e970a69c0ea\", \
             opaque=\"opaque text\", \
             qop=auth, nc=00000001, cnonce=\"client_nonce\""
                .to_string()
        ),
        token
    );
}

/// `DigestAuthDoesNotCrash`: the body of the fuzz test. The challenge and the
/// follow-up challenge must not make the handler panic.
fn digest_auth_does_not_crash(challenge_suffix: &str, followup_suffix: &str) {
    let challenge = format!("Digest {challenge_suffix}");
    let scheme_host_port = SchemeHostPort::from_gurl(&Url::default(), &gurl("https://foo.test/"));
    let factory = test_factory();
    let net_log = NetLogWithSource::default();
    let created = factory.create_auth_handler_from_string(
        challenge.as_bytes(),
        Target::Server,
        &SSLInfo::default(),
        &NetworkAnonymizationKey::default(),
        &scheme_host_port,
        &net_log,
        None,
    );
    let Ok(Some(mut handler)) = created else {
        return;
    };
    let followup = format!("Digest {followup_suffix}");
    let mut tokenizer = HttpAuthChallengeTokenizer::new(followup.as_bytes());
    handler.handle_another_challenge(&mut tokenizer);
}

#[test]
fn digest_auth_does_not_crash_on_inputs() {
    for (challenge, followup) in [
        ("nonce=\"xyz\"", "realm=\"a\", stale=true"),
        ("nonce=\"xyz\", algorithm=\"\", qop=\",,\"", "stale=\"\""),
        ("realm=\"a\", nonce=\"\\\"\"", "realm=\"b\""),
        ("nonce=\"x\", userhash=true, algorithm=SHA-256-sess", "x=y"),
    ] {
        digest_auth_does_not_crash(challenge, followup);
    }
}

#[test]
fn factory_rejects_a_challenge_without_nonce() {
    let factory = test_factory();
    let scheme_host_port =
        SchemeHostPort::from_gurl(&Url::default(), &gurl("http://www.example.com"));
    let net_log = NetLogWithSource::default();
    let created = factory.create_auth_handler_from_string(
        b"Digest realm=\"Thunder Bluff\"",
        Target::Server,
        &SSLInfo::default(),
        &NetworkAnonymizationKey::default(),
        &scheme_host_port,
        &net_log,
        None,
    );
    assert_eq!(
        Err(net_base_s2::net_error_list::ERR_INVALID_RESPONSE),
        created.map(|_| ())
    );
}

#[test]
fn md5_matches_rfc_1321_vectors() {
    let hex = |bytes: [u8; 16]| -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() };
    assert_eq!("d41d8cd98f00b204e9800998ecf8427e", hex(md5(b"")));
    assert_eq!("0cc175b9c0f1b6a831c399e269772661", hex(md5(b"a")));
    assert_eq!("900150983cd24fb0d6963f7d28e17f72", hex(md5(b"abc")));
    assert_eq!(
        "f96b697d7cb7938d525a2f31aaf161d0",
        hex(md5(b"message digest"))
    );
    assert_eq!(
        "57edf4a22be3c955ac49da2e2107b67a",
        hex(md5(
            b"12345678901234567890123456789012345678901234567890123456789012345678901234567890"
        ))
    );
}
