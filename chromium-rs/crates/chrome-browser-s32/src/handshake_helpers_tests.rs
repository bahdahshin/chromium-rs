// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`crate::handshake_helpers`], ported from
//! `handshake_helpers_unittest.cc`. The AES-GCM is a fake: it accepts exactly
//! the key, nonce and additional data that sealed the message.

use third_party_api::crypto::SecureRandom;

use crate::aes_gcm_authentication_message::{AesGcmAuthenticationMessage, V1Message, Version};
use crate::handshake_helpers::{
    build_handshake_message, map_handshake_status_to_error_code, verify_handshake_message,
    Aes256Gcm, DeviceRole, VerifyHandshakeMessageStatus,
};

/// Arbitrary string to use as the connection's authentication token.
const AUTH_TOKEN: &[u8] = b"auth_token";

/// Another auth token that does not match `AUTH_TOKEN`.
const AUTH_TOKEN_2: &[u8] = b"auth_token_2";

/// 32 random bytes to use as the shared secret.
const SHARED_SECRET: [u8; 32] = [
    0x54, 0xbd, 0x40, 0xcf, 0x8a, 0x7c, 0x2f, 0x6a, 0xca, 0x15, 0x59, 0xcf, 0xf3, 0xeb, 0x31, 0x08,
    0x90, 0x73, 0xef, 0xda, 0x87, 0xd4, 0x23, 0xc0, 0x55, 0xd5, 0x83, 0x5b, 0x04, 0x28, 0x49, 0xf2,
];

/// Another shared secret that does not match `SHARED_SECRET`.
const SHARED_SECRET_2: [u8; 32] = [
    0x00, 0xbd, 0x40, 0xcf, 0x8a, 0x7c, 0x2f, 0x6a, 0xca, 0x15, 0x59, 0xcf, 0xf3, 0xeb, 0x31, 0x08,
    0x90, 0x73, 0xef, 0xda, 0x87, 0xd4, 0x23, 0xc0, 0x55, 0xd5, 0x83, 0x5b, 0x04, 0x28, 0x49, 0xf2,
];

/// 12 random bytes to use as the nonce.
const NONCE: [u8; 12] = [
    0x60, 0x3e, 0x87, 0x69, 0xa3, 0x55, 0xd3, 0x49, 0xbd, 0x0a, 0x63, 0xed,
];

/// Some nonsense data that shouldn't parse to anything.
const BAD_DATA: [u8; 3] = [0x01, 0x02, 0x03];

/// A fake AES-256-GCM. The tag is a 16-byte hash of the key, the nonce, the
/// additional data and the ciphertext, so `open` fails for any other key,
/// nonce or additional data, and for changed bytes. It is not a cipher.
struct FakeAes256Gcm;

/// FNV-1a of `parts`, with `seed` as the start value.
fn fnv1a(seed: u64, parts: &[&[u8]]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325 ^ seed;
    for part in parts {
        for &byte in *part {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        // A separator, so that the parts cannot move into each other.
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// The tag of the fake: 16 bytes.
fn fake_tag(key: &[u8; 32], nonce: &[u8; 12], additional_data: &[u8], body: &[u8]) -> [u8; 16] {
    let parts: [&[u8]; 4] = [key, nonce, additional_data, body];
    let mut tag = [0u8; 16];
    tag[..8].copy_from_slice(&fnv1a(1, &parts).to_le_bytes());
    tag[8..].copy_from_slice(&fnv1a(2, &parts).to_le_bytes());
    tag
}

/// The key stream of the fake, one byte at a time.
fn fake_stream(key: &[u8; 32], nonce: &[u8; 12], len: usize) -> Vec<u8> {
    (0..len)
        .map(|i| fnv1a(3, &[key, nonce, &(i as u64).to_le_bytes()]).to_le_bytes()[0])
        .collect()
}

impl Aes256Gcm for FakeAes256Gcm {
    fn seal(
        &self,
        key: &[u8; 32],
        nonce: &[u8; 12],
        plaintext: &[u8],
        additional_data: &[u8],
    ) -> Vec<u8> {
        let stream = fake_stream(key, nonce, plaintext.len());
        let mut body: Vec<u8> = plaintext.iter().zip(stream).map(|(p, s)| p ^ s).collect();
        let tag = fake_tag(key, nonce, additional_data, &body);
        body.extend_from_slice(&tag);
        body
    }

    fn open(
        &self,
        key: &[u8; 32],
        nonce: &[u8; 12],
        ciphertext: &[u8],
        additional_data: &[u8],
    ) -> Option<Vec<u8>> {
        let split = ciphertext.len().checked_sub(16)?;
        let (body, tag) = ciphertext.split_at(split);
        if tag != fake_tag(key, nonce, additional_data, body) {
            return None;
        }
        let stream = fake_stream(key, nonce, body.len());
        Some(body.iter().zip(stream).map(|(c, s)| c ^ s).collect())
    }
}

/// A random source that must not be used: the tests give every nonce.
struct UnusedRandom;

impl SecureRandom for UnusedRandom {
    fn fill(&self, _out: &mut [u8]) {
        panic!("the tests always give the nonce");
    }
}

/// `BuildRawAuthMessage`. The payload is the plaintext, encrypted with the
/// shared secret and the nonce of the tests. The v1 message is always set, as
/// `mutable_v1()` does in the C++.
fn build_raw_auth_message(
    version: Option<Version>,
    payload: Option<Vec<u8>>,
    nonce: Option<Vec<u8>>,
) -> Vec<u8> {
    let mut v1 = V1Message::default();
    if let Some(payload) = payload {
        v1.payload = Some(FakeAes256Gcm.seal(&SHARED_SECRET, &NONCE, &payload, &[]));
    }
    v1.nonce = nonce;
    AesGcmAuthenticationMessage {
        version,
        v1: Some(v1),
    }
    .serialize()
}

/// `BuildRawAuthPayload`.
fn build_raw_auth_payload(role: Option<i32>, auth_string: Option<&[u8]>) -> Vec<u8> {
    crate::aes_gcm_authentication_message::AuthenticationPayload {
        role,
        auth_string: auth_string.map(<[u8]>::to_vec),
    }
    .serialize()
}

struct VerifyHandshakeMessageTestCase {
    name: &'static str,
    handshake_message: Vec<u8>,
    expected_status: VerifyHandshakeMessageStatus,
}

fn get_verify_handshake_message_test_cases() -> Vec<VerifyHandshakeMessageTestCase> {
    use VerifyHandshakeMessageStatus as Status;
    let source = DeviceRole::Source as i32;
    vec![
        VerifyHandshakeMessageTestCase {
            name: "Success",
            handshake_message: build_handshake_message(
                &FakeAes256Gcm,
                &UnusedRandom,
                AUTH_TOKEN,
                &SHARED_SECRET,
                Some(NONCE),
                DeviceRole::Source,
            ),
            expected_status: Status::Success,
        },
        VerifyHandshakeMessageTestCase {
            name: "TargetRole",
            handshake_message: build_handshake_message(
                &FakeAes256Gcm,
                &UnusedRandom,
                AUTH_TOKEN,
                &SHARED_SECRET,
                Some(NONCE),
                DeviceRole::Target,
            ),
            expected_status: Status::UnexpectedAuthPayloadRole,
        },
        VerifyHandshakeMessageTestCase {
            name: "BadSecret",
            handshake_message: build_handshake_message(
                &FakeAes256Gcm,
                &UnusedRandom,
                AUTH_TOKEN,
                &SHARED_SECRET_2,
                Some(NONCE),
                DeviceRole::Source,
            ),
            expected_status: Status::FailedToDecryptAuthPayload,
        },
        VerifyHandshakeMessageTestCase {
            name: "BadAuthToken",
            handshake_message: build_handshake_message(
                &FakeAes256Gcm,
                &UnusedRandom,
                AUTH_TOKEN_2,
                &SHARED_SECRET,
                Some(NONCE),
                DeviceRole::Source,
            ),
            expected_status: Status::UnexpectedAuthPayloadAuthToken,
        },
        VerifyHandshakeMessageTestCase {
            name: "UnparsableAuthMessage",
            handshake_message: BAD_DATA.to_vec(),
            expected_status: Status::FailedToParse,
        },
        VerifyHandshakeMessageTestCase {
            name: "UnknownVersion",
            handshake_message: build_raw_auth_message(
                Some(Version::UnknownVersion),
                Some(build_raw_auth_payload(Some(source), Some(AUTH_TOKEN))),
                Some(NONCE.to_vec()),
            ),
            expected_status: Status::FailedToParse,
        },
        VerifyHandshakeMessageTestCase {
            name: "MissingVersion",
            handshake_message: build_raw_auth_message(
                None,
                Some(build_raw_auth_payload(Some(source), Some(AUTH_TOKEN))),
                Some(NONCE.to_vec()),
            ),
            expected_status: Status::FailedToParse,
        },
        VerifyHandshakeMessageTestCase {
            name: "UnparsablePayload",
            handshake_message: build_raw_auth_message(
                Some(Version::V1),
                Some(BAD_DATA.to_vec()),
                Some(NONCE.to_vec()),
            ),
            expected_status: Status::FailedToParseAuthPayload,
        },
        VerifyHandshakeMessageTestCase {
            name: "MissingPayload",
            handshake_message: build_raw_auth_message(
                Some(Version::V1),
                None,
                Some(NONCE.to_vec()),
            ),
            expected_status: Status::FailedToParse,
        },
        VerifyHandshakeMessageTestCase {
            name: "BadNonce",
            handshake_message: build_raw_auth_message(
                Some(Version::V1),
                Some(build_raw_auth_payload(Some(source), Some(AUTH_TOKEN))),
                Some(BAD_DATA.to_vec()),
            ),
            expected_status: Status::FailedToParse,
        },
        VerifyHandshakeMessageTestCase {
            name: "MissingNonce",
            handshake_message: build_raw_auth_message(
                Some(Version::V1),
                Some(build_raw_auth_payload(Some(source), Some(AUTH_TOKEN))),
                None,
            ),
            expected_status: Status::FailedToParse,
        },
        VerifyHandshakeMessageTestCase {
            name: "BadRole",
            handshake_message: build_raw_auth_message(
                Some(Version::V1),
                Some(build_raw_auth_payload(Some(3), Some(AUTH_TOKEN))),
                Some(NONCE.to_vec()),
            ),
            expected_status: Status::UnexpectedAuthPayloadRole,
        },
        VerifyHandshakeMessageTestCase {
            name: "MissingRole",
            handshake_message: build_raw_auth_message(
                Some(Version::V1),
                Some(build_raw_auth_payload(None, Some(AUTH_TOKEN))),
                Some(NONCE.to_vec()),
            ),
            expected_status: Status::FailedToParseAuthPayload,
        },
        VerifyHandshakeMessageTestCase {
            name: "MissingAuthString",
            handshake_message: build_raw_auth_message(
                Some(Version::V1),
                Some(build_raw_auth_payload(Some(source), None)),
                Some(NONCE.to_vec()),
            ),
            expected_status: Status::FailedToParseAuthPayload,
        },
    ]
}

#[test]
fn handshake_helpers_test_verify_handshake_message() {
    for test_case in get_verify_handshake_message_test_cases() {
        let status = verify_handshake_message(
            &FakeAes256Gcm,
            &test_case.handshake_message,
            AUTH_TOKEN,
            &SHARED_SECRET,
            DeviceRole::Source,
        );
        assert_eq!(
            test_case.expected_status, status,
            "Testcase {} failed",
            test_case.name
        );
        assert_eq!(
            map_handshake_status_to_error_code(test_case.expected_status),
            map_handshake_status_to_error_code(status),
            "Testcase {} failed",
            test_case.name
        );
    }
}

#[test]
fn fake_aes_refuses_other_nonces_and_changed_bytes() {
    let sealed = FakeAes256Gcm.seal(&SHARED_SECRET, &NONCE, b"payload", &[]);
    assert_eq!(
        FakeAes256Gcm.open(&SHARED_SECRET, &NONCE, &sealed, &[]),
        Some(b"payload".to_vec())
    );
    let mut other_nonce = NONCE;
    other_nonce[0] ^= 1;
    assert_eq!(
        FakeAes256Gcm.open(&SHARED_SECRET, &other_nonce, &sealed, &[]),
        None
    );
    assert_eq!(
        FakeAes256Gcm.open(&SHARED_SECRET, &NONCE, &sealed, b"ad"),
        None
    );
    let mut changed = sealed.clone();
    changed[0] ^= 1;
    assert_eq!(
        FakeAes256Gcm.open(&SHARED_SECRET, &NONCE, &changed, &[]),
        None
    );
}
