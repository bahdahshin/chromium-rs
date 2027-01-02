// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `colocation_proof_builder`. The C++ tests sign with an ECDSA P-256
//! key. Here `FakeKeyPair` signs with HMAC-SHA-256 over the data. It accepts
//! exactly one signature for one key and data, which is what the tests need.
//! It is not an ECDSA signature.

use chromium_proto::wire::Message;
use crypto_s1::reference::{hmac, Alg};
use crypto_s1::secure_util::secure_mem_equal;

use super::*;
use crate::colocation_proto::{Any, ChromeColocationProof};

const FIXED_TIMESTAMP_SECONDS: i64 = 1_790_000_000;
const SIGNATURE: [u8; 4] = [0xde, 0xad, 0xbe, 0xef];

/// The stand-in for the ECDSA key pair of the C++ tests.
struct FakeKeyPair {
    secret: Vec<u8>,
}

impl FakeKeyPair {
    fn generate() -> Self {
        Self {
            secret: b"fake co-location key".to_vec(),
        }
    }

    fn sign(&self, data: &[u8]) -> Vec<u8> {
        hmac(Alg::Sha256, &self.secret, data)
    }

    fn verify(&self, data: &[u8], signature: &[u8]) -> bool {
        secure_mem_equal(signature, &self.sign(data))
    }
}

/// `UnpackProofFromAny`.
fn unpack_proof_from_any(serialized_any: &[u8]) -> ChromeColocationProof {
    let any = Any::decode_partial(serialized_any).expect("valid Any");
    ChromeColocationProof::decode_partial(&any.value).expect("valid proof")
}

#[test]
fn payload_encodes_label_and_big_endian_seconds() {
    // Spell out the 27-byte ASCII label followed by the 8-byte big-endian
    // representation of 0x0102030405060708, so that any change of the label fails
    // this test.
    let expected: [u8; 35] = [
        b'C', b'h', b'r', b'o', b'm', b'e', b' ', b'c', b'o', b'-', b'l', b'o', b'c', b'a', b't',
        b'i', b'o', b'n', b' ', b'p', b'r', b'o', b'o', b'f', b' ', b'v', b'1', 0x01, 0x02, 0x03,
        0x04, 0x05, 0x06, 0x07, 0x08,
    ];
    assert_eq!(colocation_proof_payload(0x0102030405060708), expected);
}

#[test]
fn payload_encodes_zero_seconds() {
    let payload = colocation_proof_payload(0);
    assert_eq!(&payload[COLOCATION_PROOF_LABEL_SIZE..], &[0u8; 8]);
}

#[test]
fn payload_encodes_negative_seconds() {
    let payload = colocation_proof_payload(-1);
    assert_eq!(&payload[COLOCATION_PROOF_LABEL_SIZE..], &[0xffu8; 8]);
}

#[test]
fn serialize_colocation_proof_as_any_sets_type_url() {
    let serialized = serialize_colocation_proof_as_any(&SIGNATURE, FIXED_TIMESTAMP_SECONDS);
    let any = Any::decode_partial(&serialized).expect("valid Any");
    assert_eq!(
        any.type_url,
        "type.googleapis.com/browser_actuator.ChromeColocationProof"
    );
}

#[test]
fn serialize_colocation_proof_as_any_stores_signature() {
    let proof = unpack_proof_from_any(&serialize_colocation_proof_as_any(
        &SIGNATURE,
        FIXED_TIMESTAMP_SECONDS,
    ));
    assert_eq!(proof.signature, SIGNATURE);
}

#[test]
fn serialize_colocation_proof_as_any_stores_timestamp() {
    let proof = unpack_proof_from_any(&serialize_colocation_proof_as_any(
        &SIGNATURE,
        FIXED_TIMESTAMP_SECONDS,
    ));
    assert_eq!(proof.timestamp_seconds, FIXED_TIMESTAMP_SECONDS);
}

#[test]
fn signature_verifies_over_labeled_payload() {
    let key_pair = FakeKeyPair::generate();
    let signature = key_pair.sign(&colocation_proof_payload(FIXED_TIMESTAMP_SECONDS));
    let proof = unpack_proof_from_any(&serialize_colocation_proof_as_any(
        &signature,
        FIXED_TIMESTAMP_SECONDS,
    ));
    assert!(key_pair.verify(
        &colocation_proof_payload(proof.timestamp_seconds),
        &proof.signature
    ));
}

#[test]
fn signature_over_labeled_payload_fails_against_bare_timestamp() {
    let key_pair = FakeKeyPair::generate();
    let signature = key_pair.sign(&colocation_proof_payload(FIXED_TIMESTAMP_SECONDS));
    assert!(!key_pair.verify(&FIXED_TIMESTAMP_SECONDS.to_be_bytes(), &signature));
}

#[test]
fn signature_over_labeled_payload_fails_against_different_seconds() {
    let key_pair = FakeKeyPair::generate();
    let signature = key_pair.sign(&colocation_proof_payload(FIXED_TIMESTAMP_SECONDS));
    assert!(!key_pair.verify(
        &colocation_proof_payload(FIXED_TIMESTAMP_SECONDS + 1),
        &signature
    ));
}
