// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/browser_actuator/colocation/colocation_proof_builder.{h,cc}`.

use chromium_proto::wire::Message;

use crate::colocation_proto::{Any, ChromeColocationProof};

/// `kColocationProofLabel`. The label is never transmitted: the signer and the
/// verifier both have it.
pub const COLOCATION_PROOF_LABEL: &str = "Chrome co-location proof v1";

/// `kColocationProofLabelSize`: 27 bytes.
pub const COLOCATION_PROOF_LABEL_SIZE: usize = COLOCATION_PROOF_LABEL.len();

/// `kColocationProofPayloadSize`: the label and an `int64`, 35 bytes.
pub const COLOCATION_PROOF_PAYLOAD_SIZE: usize = COLOCATION_PROOF_LABEL_SIZE + 8;

/// `ColocationProofPayload`: the label, then `seconds` as 8 big-endian bytes.
/// This is the data that the signature covers.
pub fn colocation_proof_payload(seconds: i64) -> [u8; COLOCATION_PROOF_PAYLOAD_SIZE] {
    let mut payload = [0u8; COLOCATION_PROOF_PAYLOAD_SIZE];
    payload[..COLOCATION_PROOF_LABEL_SIZE].copy_from_slice(COLOCATION_PROOF_LABEL.as_bytes());
    payload[COLOCATION_PROOF_LABEL_SIZE..].copy_from_slice(&seconds.to_be_bytes());
    payload
}

/// `SerializeColocationProofAsAny`: a serialized `google.protobuf.Any` that holds
/// a `ChromeColocationProof` with `signature` and `seconds`.
pub fn serialize_colocation_proof_as_any(signature: &[u8], seconds: i64) -> Vec<u8> {
    let mut proof = ChromeColocationProof::default();
    proof.signature = signature.to_vec();
    proof.timestamp_seconds = seconds;
    let mut any = Any::default();
    any.type_url = "type.googleapis.com/browser_actuator.ChromeColocationProof".to_string();
    any.value = proof.encode();
    any.encode()
}

#[cfg(test)]
#[path = "colocation_proof_builder_tests.rs"]
mod tests;
