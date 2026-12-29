// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/client_update_protocol/cup.{h,cc}`: the client side of
//! the Client Update Protocol's signed request and response (CUP2KEY).
//!
//! The C++ `crypto::keypair::PublicKey` is parsed through the
//! [`crypto_s2::keypair::KeyLibrary`] trait, which the caller supplies, and
//! the ML-DSA-44 signature check (`crypto::sign::Verify`) is the trait
//! [`MlDsa44Verifier`]. SHA-256 and the random bytes come from the traits of
//! `crypto-s1` and `third-party-api`. The crate implements none of them.

use chromium_base::strings::{base64url_encode, hex_decode, hex_encode};
use crypto_s1::hash::{sha256, HashKind, Hasher};
use crypto_s1::primitives::Primitives;
use crypto_s1::random::rand_bytes;
use crypto_s2::keypair::{KeyLibrary, PublicKey};
use third_party_api::crypto::SecureRandom;

/// `crypto::sign::Verify(SignatureKind::MLDSA_44, public_key, message, signature)`.
///
/// `public_key` is the raw ML-DSA-44 public key (RFC 9881), as
/// `PublicKey::ToMldsa44PublicKey` returns it. Returns true if `signature` is a
/// valid signature of `message`.
pub trait MlDsa44Verifier {
    /// Verifies `signature` over `message` with `public_key`.
    fn verify(&self, public_key: &[u8], message: &[u8], signature: &[u8]) -> bool;
}

/// The signature size of ML-DSA-44 in bytes. The C++ constant is
/// `kMldsa44SignatureSize`.
const MLDSA44_SIGNATURE_SIZE: usize = 2420;

/// `crypto::hash::kSha256Size`.
const SHA256_SIZE: usize = 32;

/// `GetPublicKeyFromSPKI`: parses the DER SubjectPublicKeyInfo of an ML-DSA-44
/// public key, and returns its raw form.
///
/// # Panics
///
/// Panics if `spki` is not a public key or not an ML-DSA-44 key, as the C++
/// `CHECK`s do.
fn get_public_key_from_spki<K: Clone, L: KeyLibrary<Key = K>>(lib: &L, spki: &[u8]) -> Vec<u8> {
    let public_key =
        PublicKey::from_subject_public_key_info(lib, spki).expect("CHECK(public_key) failed");
    assert!(
        public_key.is_mldsa44(lib),
        "CHECK(public_key->IsMldsa44()) failed"
    );
    public_key.to_mldsa44_public_key(lib)
}

/// `GetKeyIdForVersion`: the key id that the server uses for `version`.
fn get_key_id_for_version(version: i32) -> String {
    format!("ML-DSA-44-{version}")
}

/// `Cup::ParseETagHeader`: splits an ETag of the form `"S:H"` (or `W/"S:H"`)
/// into the signature and the observed request hash. Returns `None` if the
/// value is not well formed.
fn parse_etag_header(etag_header_value_in: &str) -> Option<(Vec<u8>, Vec<u8>)> {
    // Remove the weak prefix, then the quotes at both ends.
    let mut etag_header_value = etag_header_value_in;
    if let Some(rest) = etag_header_value.strip_prefix("W/") {
        etag_header_value = rest;
    }
    if let Some(inner) = etag_header_value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
    {
        etag_header_value = inner;
    }

    let delim_pos = etag_header_value.find(':')?;
    if delim_pos == 0 || delim_pos == etag_header_value.len() - 1 {
        return None;
    }
    let sig_hex = etag_header_value.get(..delim_pos)?;
    let hash_hex = etag_header_value.get(delim_pos + 1..)?;

    let signature = hex_decode(sig_hex)?;
    // A valid ML-DSA-44 signature is exactly 2,420 bytes.
    if signature.len() != MLDSA44_SIGNATURE_SIZE {
        return None;
    }
    // The hash must be exactly 32 bytes: no more, no less.
    let request_hash = hex_decode(hash_hex)?;
    if request_hash.len() != SHA256_SIZE {
        return None;
    }
    Some((signature, request_hash))
}

/// `client_update_protocol::Cup`: the state of one signed ping. A ping in
/// flight needs its own `Cup`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cup {
    /// The server keeps several signing keys, so the version is sent with the
    /// request, to select the key that signed the response.
    key_version: i32,
    /// The raw ML-DSA-44 public key that verifies the response signatures.
    public_key: Vec<u8>,
    /// The SHA-256 hash of the request body. It is set by each
    /// `prepare_request_parameters` call and checked by `validate_response`.
    request_hash: [u8; SHA256_SIZE],
    /// The query string with the key version and nonce. It is set by each
    /// `prepare_request_parameters` call and checked by `validate_response`.
    request_query_cup2key: String,
}

impl Cup {
    /// `Cup(int key_version, base::span<const uint8_t> spki)`.
    ///
    /// `spki` is the DER SubjectPublicKeyInfo of an ML-DSA-44 public key.
    ///
    /// # Panics
    ///
    /// Panics if `spki` is not a public key, if it is not an ML-DSA-44 key, or
    /// if `key_version` is not positive, as the C++ `CHECK`s do. The key is
    /// parsed before the version is checked, as in the C++.
    pub fn new<K: Clone, L: KeyLibrary<Key = K>>(key_version: i32, spki: &[u8], lib: &L) -> Cup {
        let public_key = get_public_key_from_spki(lib, spki);
        assert!(key_version > 0, "CHECK_GT(key_version, 0) failed");
        Cup::from_mldsa44_raw_public_key(key_version, public_key)
    }

    /// The constructor from the raw ML-DSA-44 public key that `new` derives
    /// from the SubjectPublicKeyInfo. It is the same state.
    ///
    /// `key_version` must be positive, as in `new`.
    ///
    /// # Panics
    ///
    /// Panics if `key_version` is not positive.
    pub(crate) fn from_mldsa44_raw_public_key(key_version: i32, public_key: Vec<u8>) -> Cup {
        assert!(key_version > 0, "CHECK_GT(key_version, 0) failed");
        Cup {
            key_version,
            public_key,
            request_hash: [0; SHA256_SIZE],
            request_query_cup2key: String::new(),
        }
    }

    /// `PrepareRequestParameters`: generates the freshness and authentication
    /// data for an outgoing ping. `request_body` is the body in UTF-8. Returns
    /// the query parameters to append to the URL.
    ///
    /// This stores state that `validate_response` uses.
    pub fn prepare_request_parameters(
        &mut self,
        primitives: &dyn Primitives,
        rng: &dyn SecureRandom,
        request_body: &str,
    ) -> String {
        // A random 256-bit nonce, for freshness. The server treats the nonce as
        // an opaque string, so base64url is used as it is more compact than hex.
        let mut nonce = [0u8; 32];
        rand_bytes(rng, &mut nonce);
        let nonce_b64 = base64url_encode(&nonce, false);

        self.request_query_cup2key =
            format!("{}:{}", get_key_id_for_version(self.key_version), nonce_b64);
        self.request_hash = sha256(primitives, request_body.as_bytes());

        format!(
            "cup2key={}&cup2hreq={}",
            self.request_query_cup2key,
            hex_encode(&self.request_hash).to_ascii_lowercase()
        )
    }

    /// `ValidateResponse`: validates a response to a ping prepared with
    /// `prepare_request_parameters`. `response_body` is the body exactly as it
    /// was received: the signature covers its bytes, so it is not decoded. The
    /// `server_etag` is the ETag of the response, `"S:H"`, where S is the
    /// signature and H the hash of the request that the server observed.
    ///
    /// Returns true if the response is valid and the observed request hash is
    /// the hash that was sent.
    ///
    /// # Panics
    ///
    /// Panics if `prepare_request_parameters` was not called first, as the C++
    /// `CHECK` does.
    pub fn validate_response(
        &self,
        primitives: &dyn Primitives,
        verifier: &dyn MlDsa44Verifier,
        response_body: &[u8],
        server_etag: &str,
    ) -> bool {
        assert!(
            !self.request_query_cup2key.is_empty(),
            "CHECK(!request_query_cup2key_.empty()) failed"
        );

        if response_body.is_empty() || server_etag.is_empty() {
            return false;
        }

        // The signature, and the hash of the request that the server observed.
        let Some((signature, observed_request_hash)) = parse_etag_header(server_etag) else {
            return false;
        };

        // The server's observed request hash must be the original request hash.
        // This is a quick rejection; the signature check is authoritative, but
        // slower.
        if observed_request_hash != self.request_hash {
            return false;
        }

        // The buffer that the server signed is
        //   hash( hash(request) | hash(response) | cup2key_query_string ).
        // The client builds it from the request hash it sent, not from the
        // observed one.
        let mut hasher = Hasher::new(primitives, HashKind::Sha256);
        hasher.update(&self.request_hash);
        hasher.update(&sha256(primitives, response_body));
        hasher.update(self.request_query_cup2key.as_bytes());
        let mut inner_hash = [0u8; SHA256_SIZE];
        hasher.finish(&mut inner_hash);

        // The signature is taken over the hash of the buffer.
        verifier.verify(&self.public_key, &inner_hash, &signature)
    }

    /// `OverrideNonceForTesting`: sets the key version and the nonce that a
    /// unit test's signature was made with. The nonce is written in decimal,
    /// while `prepare_request_parameters` uses base64url of 256 bits.
    ///
    /// # Panics
    ///
    /// Panics if `prepare_request_parameters` was not called first, as the C++
    /// `CHECK` does.
    pub fn override_nonce_for_testing(&mut self, key_version: i32, nonce: u32) {
        assert!(
            !self.request_query_cup2key.is_empty(),
            "CHECK(!request_query_cup2key_.empty()) failed"
        );
        self.request_query_cup2key = format!("{}:{}", get_key_id_for_version(key_version), nonce);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;
    use std::cell::{Cell, RefCell};

    /// A random source that counts up, so that each nonce is different.
    struct CountingRandom {
        next: Cell<u8>,
    }

    impl SecureRandom for CountingRandom {
        fn fill(&self, out: &mut [u8]) {
            for byte in out.iter_mut() {
                let value = self.next.get();
                *byte = value;
                self.next.set(value.wrapping_add(1));
            }
        }
    }

    /// One call of `verify`: the public key, the message and the signature.
    type VerifyCall = (Vec<u8>, Vec<u8>, Vec<u8>);

    /// A verifier that accepts every signature, and records what it was asked.
    #[derive(Default)]
    struct RecordingVerifier {
        /// The public key, the message and the signature of each call.
        calls: RefCell<Vec<VerifyCall>>,
    }

    impl MlDsa44Verifier for RecordingVerifier {
        fn verify(&self, public_key: &[u8], message: &[u8], signature: &[u8]) -> bool {
            self.calls.borrow_mut().push((
                public_key.to_vec(),
                message.to_vec(),
                signature.to_vec(),
            ));
            true
        }
    }

    fn new_cup() -> Cup {
        Cup::from_mldsa44_raw_public_key(16, vec![0x5a; 1312])
    }

    fn hex_lower(bytes: &[u8]) -> String {
        hex_encode(bytes).to_ascii_lowercase()
    }

    fn etag(signature_len: usize, hash_hex: &str) -> String {
        format!("\"{}:{}\"", "ab".repeat(signature_len), hash_hex)
    }

    #[test]
    fn prepare_request_parameters_has_key_id_nonce_and_request_hash() {
        let primitives = ReferencePrimitives;
        let rng = CountingRandom { next: Cell::new(0) };
        let mut cup = new_cup();
        let request = "TestSequenceForCupMldsa44UnitTest";

        let mut queries = Vec::new();
        for _ in 0..3 {
            let query = cup.prepare_request_parameters(&primitives, &rng, request);
            assert!(!queries.contains(&query));
            assert!(query.starts_with("cup2key=ML-DSA-44-16:"));
            assert!(query.ends_with(
                "&cup2hreq=6cc674cc7d21d2eb7aac815fcf2814a793bac092f326f0a65cff0b539269099e"
            ));
            let nonce_b64 = query
                .strip_prefix("cup2key=ML-DSA-44-16:")
                .and_then(|rest| rest.split('&').next())
                .expect("nonce");
            let nonce = chromium_base::strings::base64url_decode(
                nonce_b64,
                chromium_base::strings::Base64UrlDecodePolicy::DisallowPadding,
            )
            .expect("base64url nonce");
            assert_eq!(nonce.len(), 32);
            queries.push(query);
        }
    }

    #[test]
    fn well_formed_etag_reaches_the_verifier_with_the_assembled_message() {
        let primitives = ReferencePrimitives;
        let rng = CountingRandom { next: Cell::new(7) };
        let verifier = RecordingVerifier::default();
        let mut cup = new_cup();
        let query = cup.prepare_request_parameters(&primitives, &rng, "Request_A");
        let cup2key = query
            .strip_prefix("cup2key=")
            .and_then(|rest| rest.split('&').next())
            .expect("cup2key")
            .to_string();

        let request_hash = sha256(&primitives, b"Request_A");
        let response_hash = sha256(&primitives, b"Response_A");
        let mut message = Vec::new();
        message.extend_from_slice(&request_hash);
        message.extend_from_slice(&response_hash);
        message.extend_from_slice(cup2key.as_bytes());
        let inner_hash = sha256(&primitives, &message);

        let signature = vec![0x11; MLDSA44_SIGNATURE_SIZE];
        let etag = format!(
            "W/\"{}:{}\"",
            hex_lower(&signature),
            hex_lower(&request_hash)
        );
        assert!(cup.validate_response(&primitives, &verifier, b"Response_A", &etag));

        let calls = verifier.calls.borrow();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, vec![0x5a; 1312]);
        assert_eq!(calls[0].1, inner_hash.to_vec());
        assert_eq!(calls[0].2, signature);
    }

    #[test]
    fn malformed_etags_are_rejected_before_the_signature_check() {
        let primitives = ReferencePrimitives;
        let rng = CountingRandom { next: Cell::new(0) };
        let verifier = RecordingVerifier::default();
        let mut cup = new_cup();
        cup.prepare_request_parameters(&primitives, &rng, "Request_A");
        let good_hash = hex_lower(&sha256(&primitives, b"Request_A"));
        let check = |etag: &str| cup.validate_response(&primitives, &verifier, b"Response_A", etag);

        // Empty values.
        assert!(!check(""));
        assert!(!check(":"));
        // Empty signature or empty hash.
        assert!(!check(&format!(":{good_hash}")));
        assert!(!check(&format!("{}:", "ab".repeat(MLDSA44_SIGNATURE_SIZE))));
        // Non-hex content, in the hash and in the signature.
        assert!(!check(&etag(MLDSA44_SIGNATURE_SIZE, "zz")));
        assert!(!check(&format!(
            "__{}:{good_hash}",
            "ab".repeat(MLDSA44_SIGNATURE_SIZE - 1)
        )));
        // An odd-length component.
        assert!(!check(&format!("{}:{good_hash}", "a".repeat(9))));
        // A hash that is not 32 bytes.
        assert!(!check(&format!(
            "{}:{}",
            "ab".repeat(MLDSA44_SIGNATURE_SIZE),
            &good_hash[..good_hash.len() - 2]
        )));
        assert!(!check(&format!(
            "{}:{good_hash}ff",
            "ab".repeat(MLDSA44_SIGNATURE_SIZE)
        )));
        // A signature that is not 2,420 bytes.
        assert!(!check(&format!("{}:{good_hash}", "ab".repeat(2419))));
        assert!(!check(&format!("{}:{good_hash}", "ab".repeat(2421))));
        // The verifier was never reached.
        assert!(verifier.calls.borrow().is_empty());
    }

    #[test]
    fn observed_request_hash_must_match_the_sent_hash() {
        let primitives = ReferencePrimitives;
        let rng = CountingRandom { next: Cell::new(0) };
        let verifier = RecordingVerifier::default();
        let mut cup = new_cup();
        cup.prepare_request_parameters(&primitives, &rng, "Request_A");
        let other_hash = hex_lower(&sha256(&primitives, b"Request_B"));
        let etag = format!("\"{}:{}\"", "ab".repeat(MLDSA44_SIGNATURE_SIZE), other_hash);
        assert!(!cup.validate_response(&primitives, &verifier, b"Response_A", &etag));
        assert!(verifier.calls.borrow().is_empty());
    }

    #[test]
    fn empty_response_is_rejected() {
        let primitives = ReferencePrimitives;
        let rng = CountingRandom { next: Cell::new(0) };
        let verifier = RecordingVerifier::default();
        let mut cup = new_cup();
        cup.prepare_request_parameters(&primitives, &rng, "Request_A");
        let good_hash = hex_lower(&sha256(&primitives, b"Request_A"));
        let etag = format!("{}:{good_hash}", "ab".repeat(MLDSA44_SIGNATURE_SIZE));
        assert!(!cup.validate_response(&primitives, &verifier, b"", &etag));
        assert!(verifier.calls.borrow().is_empty());
    }

    #[test]
    fn override_nonce_writes_it_in_decimal() {
        let primitives = ReferencePrimitives;
        let rng = CountingRandom { next: Cell::new(0) };
        let mut cup = new_cup();
        cup.prepare_request_parameters(&primitives, &rng, "Request_A");
        cup.override_nonce_for_testing(3, 42);
        let verifier = RecordingVerifier::default();
        let request_hash = sha256(&primitives, b"Request_A");
        let response_hash = sha256(&primitives, b"Response_A");
        let mut message = Vec::new();
        message.extend_from_slice(&request_hash);
        message.extend_from_slice(&response_hash);
        message.extend_from_slice(b"ML-DSA-44-3:42");
        let etag = format!(
            "\"{}:{}\"",
            "ab".repeat(MLDSA44_SIGNATURE_SIZE),
            hex_lower(&request_hash)
        );
        assert!(cup.validate_response(&primitives, &verifier, b"Response_A", &etag));
        assert_eq!(
            verifier.calls.borrow()[0].1,
            sha256(&primitives, &message).to_vec()
        );
    }

    #[test]
    #[should_panic(expected = "CHECK(!request_query_cup2key_.empty()) failed")]
    fn validate_before_prepare_panics() {
        let verifier = RecordingVerifier::default();
        let cup = new_cup();
        let _ = cup.validate_response(&ReferencePrimitives, &verifier, b"Response_A", "x:y");
    }

    #[test]
    #[should_panic(expected = "CHECK_GT(key_version, 0) failed")]
    fn key_version_must_be_positive() {
        let _ = Cup::from_mldsa44_raw_public_key(0, vec![0; 1312]);
    }

    /// A stand-in for ML-DSA-44 signing, which the tree has no implementation
    /// of: the signature of `message` is its SHA-256 in the first 32 bytes of a
    /// 2,420-byte signature. Only the assembled message and the comparison are
    /// checked by the test below, not the strength of the signature.
    fn fake_signature(primitives: &dyn Primitives, message: &[u8]) -> Vec<u8> {
        let mut signature = vec![0u8; MLDSA44_SIGNATURE_SIZE];
        signature[..SHA256_SIZE].copy_from_slice(&sha256(primitives, message));
        signature
    }

    /// A verifier that accepts exactly the signatures of `fake_signature`.
    struct FakeSignatureVerifier;

    impl MlDsa44Verifier for FakeSignatureVerifier {
        fn verify(&self, _public_key: &[u8], message: &[u8], signature: &[u8]) -> bool {
            signature == fake_signature(&ReferencePrimitives, message).as_slice()
        }
    }

    /// `ValidateResponse_TestSigning`: the signature is checked over the
    /// assembled message, which holds the response, the request and the nonce.
    /// Each failure case of the C++ test changes one of them.
    #[test]
    fn signed_response_is_accepted_only_when_the_signed_message_matches() {
        let primitives = ReferencePrimitives;
        let rng = CountingRandom { next: Cell::new(0) };
        let verifier = FakeSignatureVerifier;
        let mut cup = new_cup();
        let query = cup.prepare_request_parameters(&primitives, &rng, "Request_A");
        let cup2key = query
            .strip_prefix("cup2key=")
            .and_then(|rest| rest.split('&').next())
            .expect("cup2key")
            .to_string();

        // The signature that the server makes over the assembled message.
        let signature_for = |request: &str, response: &str, cup2key: &str| -> Vec<u8> {
            let mut message = Vec::new();
            message.extend_from_slice(&sha256(&primitives, request.as_bytes()));
            message.extend_from_slice(&sha256(&primitives, response.as_bytes()));
            message.extend_from_slice(cup2key.as_bytes());
            let inner_hash = sha256(&primitives, &message);
            fake_signature(&primitives, &inner_hash)
        };
        // The ETag: the signature, and the hash of the request that was observed.
        let etag = |signature: &[u8], observed_request: &str| {
            format!(
                "\"{}:{}\"",
                hex_lower(signature),
                hex_lower(&sha256(&primitives, observed_request.as_bytes()))
            )
        };

        let signature_a = signature_for("Request_A", "Response_A", &cup2key);
        // Valid case.
        assert!(cup.validate_response(
            &primitives,
            &verifier,
            b"Response_A",
            &etag(&signature_a, "Request_A")
        ));
        // Response modified.
        assert!(!cup.validate_response(
            &primitives,
            &verifier,
            b"Response_B",
            &etag(&signature_a, "Request_A")
        ));
        // Request modified: the observed hash is not the hash that was sent.
        assert!(!cup.validate_response(
            &primitives,
            &verifier,
            b"Response_A",
            &etag(&signature_a, "Request_B")
        ));
        // A signature over another request, with its own hash in the ETag.
        let signature_b = signature_for("Request_B", "Response_A", &cup2key);
        assert!(!cup.validate_response(
            &primitives,
            &verifier,
            b"Response_A",
            &etag(&signature_b, "Request_B")
        ));
        // Wrong nonce: the signature was made over a different query string.
        let key_id = &cup2key[..cup2key.find(':').expect("colon") + 1];
        let wrong_cup2key = format!("{key_id}{}", "0".repeat(64));
        let signature_wrong_nonce = signature_for("Request_A", "Response_A", &wrong_cup2key);
        assert!(!cup.validate_response(
            &primitives,
            &verifier,
            b"Response_A",
            &etag(&signature_wrong_nonce, "Request_A")
        ));
    }

    /// The response body is signed as the bytes that the server sent. A body
    /// that is not UTF-8 is hashed as it is, not as its lossy UTF-8 form.
    #[test]
    fn response_body_is_hashed_as_received() {
        let primitives = ReferencePrimitives;
        let rng = CountingRandom { next: Cell::new(0) };
        let verifier = FakeSignatureVerifier;
        let mut cup = new_cup();
        let query = cup.prepare_request_parameters(&primitives, &rng, "Request_A");
        let cup2key = query
            .strip_prefix("cup2key=")
            .and_then(|rest| rest.split('&').next())
            .expect("cup2key")
            .to_string();

        let body: [u8; 4] = [0xff, 0xfe, 0x00, 0x41];
        let mut message = Vec::new();
        message.extend_from_slice(&sha256(&primitives, b"Request_A"));
        message.extend_from_slice(&sha256(&primitives, &body));
        message.extend_from_slice(cup2key.as_bytes());
        let signature = fake_signature(&primitives, &sha256(&primitives, &message));
        let etag = format!(
            "\"{}:{}\"",
            hex_lower(&signature),
            hex_lower(&sha256(&primitives, b"Request_A"))
        );

        assert!(cup.validate_response(&primitives, &verifier, &body, &etag));
        let lossy = String::from_utf8_lossy(&body);
        assert!(!cup.validate_response(&primitives, &verifier, lossy.as_bytes(), &etag));
    }
}
