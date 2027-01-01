// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/gcm_driver/crypto/gcm_message_cryptographer_unittest.cc`.
//!
//! The ciphertexts of the tests come from the C++ vectors, so AES-128-GCM and
//! P-256 ECDH must be real. They are the references of [`super::test_support`].
//! The C++ random salts come from `crypto::RandBytes`. Here they come from the
//! per-process random state of the standard library, which only has to differ
//! between calls.

mod test_data;

use super::test_support::{p256_ecdh_shared_secret, ReferenceAes128Gcm};
use super::{Direction, GcmMessageCryptographer, MessageKeys, Version};
use crate::message_payload_parser::MessagePayloadParser;
use chromium_base::strings::{base64url_decode, base64url_encode, Base64UrlDecodePolicy};
use crypto_s1::reference::ReferencePrimitives;
use std::hash::{BuildHasher, Hasher};
use std::sync::OnceLock;
use test_data::*;

/// Example plaintext data to use in the tests.
const EXAMPLE_PLAINTEXT: &str = "Example plaintext";

/// Expected size of the salt, and of the authentication secret.
const SALT_SIZE: usize = 16;
const AUTH_SECRET_SIZE: usize = 16;

/// Test vectors with reference input for draft-ietf-webpush-encryption. An
/// entry with no output is one that must fail to decrypt.
struct TestVector {
    input: &'static str,
    ecdh_shared_secret: &'static [u8],
    auth_secret: &'static [u8],
    salt: &'static [u8],
    record_size: usize,
    output: Option<&'static str>,
}

/// The shared secret of the common keys, computed once: P-256 ECDH of the
/// recipient's private key and the sender's public key.
fn common_shared_secret() -> &'static [u8] {
    static SECRET: OnceLock<Vec<u8>> = OnceLock::new();
    SECRET.get_or_init(|| {
        p256_ecdh_shared_secret(COMMON_RECIPIENT_PRIVATE_KEY, COMMON_SENDER_PUBLIC_KEY)
            .expect("ECDH of the common keys")
    })
}

/// The keys of the fixture of the C++ tests, with the given secret and salt.
fn common_keys<'a>(
    ecdh_shared_secret: &'a [u8],
    auth_secret: &'a [u8],
    salt: &'a [u8],
) -> MessageKeys<'a> {
    MessageKeys {
        recipient_public_key: COMMON_RECIPIENT_PUBLIC_KEY,
        sender_public_key: COMMON_SENDER_PUBLIC_KEY,
        ecdh_shared_secret,
        auth_secret,
        salt,
    }
}

/// `GenerateRandomSalt`: a salt of 16 bytes that differs between calls.
fn generate_random_bytes(length: usize) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(length + 8);
    let mut counter = 0usize;
    while bytes.len() < length {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_usize(counter);
        bytes.extend_from_slice(&hasher.finish().to_le_bytes());
        counter += 1;
    }
    bytes.truncate(length);
    bytes
}

fn generate_random_salt() -> Vec<u8> {
    generate_random_bytes(SALT_SIZE)
}

fn decode(text: &str) -> Vec<u8> {
    base64url_decode(text, Base64UrlDecodePolicy::IgnorePadding).expect("valid base64url")
}

fn encode(bytes: &[u8]) -> String {
    base64url_encode(bytes, false)
}

/// `ComputeSharedSecret`: the ECDH secret of a base64url private key and a
/// base64url public key.
fn compute_shared_secret(encoded_private_key: &str, encoded_public_key: &str) -> Vec<u8> {
    let private_key = decode(encoded_private_key);
    let public_key = decode(encoded_public_key);
    p256_ecdh_shared_secret(&private_key, &public_key).expect("ECDH")
}

fn round_trip(version: Version) {
    let primitives = ReferencePrimitives;
    let aead = ReferenceAes128Gcm;
    let cryptographer = GcmMessageCryptographer::new(version, &primitives, &aead);
    let salt = generate_random_salt();
    let shared = common_shared_secret();
    let keys = common_keys(shared, COMMON_AUTH_SECRET, &salt);

    let (record_size, ciphertext) = cryptographer
        .encrypt(&keys, EXAMPLE_PLAINTEXT.as_bytes())
        .expect("encrypt");

    assert!(record_size > ciphertext.len() - 16);
    assert!(!ciphertext.is_empty());

    let plaintext = cryptographer
        .decrypt(&keys, &ciphertext, record_size)
        .expect("decrypt");
    assert_eq!(EXAMPLE_PLAINTEXT.as_bytes(), plaintext);
}

#[test]
fn round_trip_draft03() {
    round_trip(Version::Draft03);
}

#[test]
fn round_trip_draft08() {
    round_trip(Version::Draft08);
}

fn round_trip_empty_message(version: Version) {
    let primitives = ReferencePrimitives;
    let aead = ReferenceAes128Gcm;
    let cryptographer = GcmMessageCryptographer::new(version, &primitives, &aead);
    let salt = generate_random_salt();
    let shared = common_shared_secret();
    let keys = common_keys(shared, COMMON_AUTH_SECRET, &salt);
    let message: &[u8] = &[];

    let (record_size, ciphertext) = cryptographer.encrypt(&keys, message).expect("encrypt");

    assert!(record_size > ciphertext.len() - 16);
    assert!(!ciphertext.is_empty());

    let plaintext = cryptographer
        .decrypt(&keys, &ciphertext, record_size)
        .expect("decrypt");
    assert_eq!(message, plaintext);
}

#[test]
fn round_trip_empty_message_draft03() {
    round_trip_empty_message(Version::Draft03);
}

#[test]
fn round_trip_empty_message_draft08() {
    round_trip_empty_message(Version::Draft08);
}

fn invalid_record_size(version: Version) {
    let primitives = ReferencePrimitives;
    let aead = ReferenceAes128Gcm;
    let cryptographer = GcmMessageCryptographer::new(version, &primitives, &aead);
    let salt = generate_random_salt();
    let shared = common_shared_secret();
    let keys = common_keys(shared, COMMON_AUTH_SECRET, &salt);

    let (record_size, ciphertext) = cryptographer
        .encrypt(&keys, EXAMPLE_PLAINTEXT.as_bytes())
        .expect("encrypt");

    assert!(record_size > ciphertext.len() - 16);

    // A record size of zero is refused.
    assert!(cryptographer.decrypt(&keys, &ciphertext, 0).is_none());

    // A record that is one byte too small for the ciphertext is refused.
    assert!(cryptographer
        .decrypt(&keys, &ciphertext, ciphertext.len() - 17)
        .is_none());

    // The smallest record that holds the ciphertext is accepted.
    assert!(cryptographer
        .decrypt(&keys, &ciphertext, ciphertext.len() - 16)
        .is_some());
}

#[test]
fn invalid_record_size_draft03() {
    invalid_record_size(Version::Draft03);
}

#[test]
fn invalid_record_size_draft08() {
    invalid_record_size(Version::Draft08);
}

fn invalid_record_padding(version: Version) {
    let primitives = ReferencePrimitives;
    let aead = ReferenceAes128Gcm;
    let cryptographer = GcmMessageCryptographer::new(version, &primitives, &aead);
    let shared = common_shared_secret();

    let mut message: Vec<u8> = Vec::new();
    match version {
        Version::Draft03 => {
            message.push(0x00); // The padding length octets.
            message.push(0x01);
            message.push(0x00); // The padding octet.
            message.extend_from_slice(EXAMPLE_PLAINTEXT.as_bytes());
        }
        Version::Draft08 => {
            message.extend_from_slice(EXAMPLE_PLAINTEXT.as_bytes());
            message.push(0x02); // The padding delimiter octet.
            message.push(0x00); // The padding octet.
        }
    }

    let salt = generate_random_salt();
    let auth_secret = COMMON_AUTH_SECRET;
    let recipient = COMMON_RECIPIENT_PUBLIC_KEY;
    let sender = COMMON_SENDER_PUBLIC_KEY;

    let prk = cryptographer.encryption_scheme.derive_pseudo_random_key(
        &primitives,
        recipient,
        sender,
        shared,
        auth_secret,
    );
    let content_encryption_key =
        cryptographer.derive_content_encryption_key(recipient, sender, &prk, &salt);
    let nonce = cryptographer.derive_nonce(recipient, sender, &prk, &salt);
    let keys = common_keys(shared, auth_secret, &salt);

    assert!(message.len() > 2);
    let record_size = message.len() + 1;

    let ciphertext = cryptographer
        .transform_record(
            Direction::Encrypt,
            &message,
            &content_encryption_key,
            &nonce,
        )
        .expect("encrypt");
    let plaintext = cryptographer
        .decrypt(&keys, &ciphertext, record_size)
        .expect("decrypt");

    // Decrypt removes the padding.
    assert_eq!(EXAMPLE_PLAINTEXT.as_bytes(), plaintext);

    // Now run the same steps again, with invalid padding length indicators.
    // Only applicable to draft-ietf-webpush-encryption-03.
    if version == Version::Draft03 {
        // Padding that will spill over into the payload.
        message[1] = 4;
        let ciphertext = cryptographer
            .transform_record(
                Direction::Encrypt,
                &message,
                &content_encryption_key,
                &nonce,
            )
            .expect("encrypt");
        assert!(cryptographer
            .decrypt(&keys, &ciphertext, record_size)
            .is_none());

        // More padding octets than the length of the message.
        message[1] = 64;
        let ciphertext = cryptographer
            .transform_record(
                Direction::Encrypt,
                &message,
                &content_encryption_key,
                &nonce,
            )
            .expect("encrypt");
        assert!(cryptographer
            .decrypt(&keys, &ciphertext, record_size)
            .is_none());

        // Correct the message to be valid again. (A single byte of padding.)
        message[1] = 1;
    }

    // Run tests for a missing delimiter in the record. Only applicable to
    // draft-ietf-webpush-encryption-08.
    if version == Version::Draft08 {
        let index = message.len() - 2;
        message[index] = 0x00;
        let ciphertext = cryptographer
            .transform_record(
                Direction::Encrypt,
                &message,
                &content_encryption_key,
                &nonce,
            )
            .expect("encrypt");
        assert!(cryptographer
            .decrypt(&keys, &ciphertext, record_size)
            .is_none());

        // Correct the message to be valid again. (Proper padding delimiter.)
        message[index] = 0x02;
    }

    // Finally make sure that all padding bytes must be zero. The position of
    // the padding byte depends on the version.
    match version {
        Version::Draft03 => message[2] = 0x13,
        Version::Draft08 => {
            let last = message.len() - 1;
            message[last] = 0x13;
        }
    }

    let ciphertext = cryptographer
        .transform_record(
            Direction::Encrypt,
            &message,
            &content_encryption_key,
            &nonce,
        )
        .expect("encrypt");
    assert!(cryptographer
        .decrypt(&keys, &ciphertext, record_size)
        .is_none());
}

#[test]
fn invalid_record_padding_draft03() {
    invalid_record_padding(Version::Draft03);
}

#[test]
fn invalid_record_padding_draft08() {
    invalid_record_padding(Version::Draft08);
}

/// A record containing only zero bytes has no padding delimiter. Decryption
/// used to scan the entire record looking for the delimiter and then try to
/// remove more bytes than the record contains. Only applicable to
/// draft-ietf-webpush-encryption-08.
fn record_without_padding_delimiter(version: Version) {
    if version != Version::Draft08 {
        return;
    }
    let primitives = ReferencePrimitives;
    let aead = ReferenceAes128Gcm;
    let cryptographer = GcmMessageCryptographer::new(version, &primitives, &aead);
    let shared = common_shared_secret();

    let salt = generate_random_salt();
    let auth_secret = COMMON_AUTH_SECRET;
    let recipient = COMMON_RECIPIENT_PUBLIC_KEY;
    let sender = COMMON_SENDER_PUBLIC_KEY;

    let prk = cryptographer.encryption_scheme.derive_pseudo_random_key(
        &primitives,
        recipient,
        sender,
        shared,
        auth_secret,
    );
    let content_encryption_key =
        cryptographer.derive_content_encryption_key(recipient, sender, &prk, &salt);
    let nonce = cryptographer.derive_nonce(recipient, sender, &prk, &salt);
    let keys = common_keys(shared, auth_secret, &salt);

    // An all-zero record the same size as a normal draft-08 record (plaintext
    // plus padding delimiter octet plus one padding octet).
    let all_zero_message = vec![0u8; EXAMPLE_PLAINTEXT.len() + 2];
    let record_size = all_zero_message.len() + 1;

    let ciphertext = cryptographer
        .transform_record(
            Direction::Encrypt,
            &all_zero_message,
            &content_encryption_key,
            &nonce,
        )
        .expect("encrypt");

    assert!(cryptographer
        .decrypt(&keys, &ciphertext, record_size)
        .is_none());
}

#[test]
fn record_without_padding_delimiter_draft03() {
    record_without_padding_delimiter(Version::Draft03);
}

#[test]
fn record_without_padding_delimiter_draft08() {
    record_without_padding_delimiter(Version::Draft08);
}

fn auth_secret_affects_prk(version: Version) {
    let primitives = ReferencePrimitives;
    let aead = ReferenceAes128Gcm;
    let cryptographer = GcmMessageCryptographer::new(version, &primitives, &aead);
    let shared = common_shared_secret();
    let recipient = COMMON_RECIPIENT_PUBLIC_KEY;
    let sender = COMMON_SENDER_PUBLIC_KEY;

    let first_auth_secret = generate_random_bytes(AUTH_SECRET_SIZE);
    let second_auth_secret = generate_random_bytes(AUTH_SECRET_SIZE);

    assert_ne!(
        cryptographer.encryption_scheme.derive_pseudo_random_key(
            &primitives,
            recipient,
            sender,
            shared,
            &first_auth_secret,
        ),
        cryptographer.encryption_scheme.derive_pseudo_random_key(
            &primitives,
            recipient,
            sender,
            shared,
            &second_auth_secret,
        )
    );

    let salt = generate_random_salt();

    // Verify that the IKM actually gets used by the transformations.
    let first_keys = common_keys(shared, &first_auth_secret, &salt);
    let second_keys = common_keys(shared, &second_auth_secret, &salt);
    let (first_record_size, first_ciphertext) = cryptographer
        .encrypt(&first_keys, EXAMPLE_PLAINTEXT.as_bytes())
        .expect("encrypt");
    let (second_record_size, second_ciphertext) = cryptographer
        .encrypt(&second_keys, EXAMPLE_PLAINTEXT.as_bytes())
        .expect("encrypt");

    // If the ciphertexts differ despite the same key and salt, it got used.
    assert_ne!(first_ciphertext, second_ciphertext);
    assert_eq!(first_record_size, second_record_size);

    // The different ciphertexts must also translate back to the plaintext.
    let first_plaintext = cryptographer
        .decrypt(&first_keys, &first_ciphertext, first_record_size)
        .expect("decrypt");
    let second_plaintext = cryptographer
        .decrypt(&second_keys, &second_ciphertext, second_record_size)
        .expect("decrypt");

    assert_eq!(EXAMPLE_PLAINTEXT.as_bytes(), first_plaintext);
    assert_eq!(EXAMPLE_PLAINTEXT.as_bytes(), second_plaintext);
}

#[test]
fn auth_secret_affects_prk_draft03() {
    auth_secret_affects_prk(Version::Draft03);
}

#[test]
fn auth_secret_affects_prk_draft08() {
    auth_secret_affects_prk(Version::Draft08);
}

fn encryption_vectors(version: Version, vectors: &[TestVector]) {
    let primitives = ReferencePrimitives;
    let aead = ReferenceAes128Gcm;
    let cryptographer = GcmMessageCryptographer::new(version, &primitives, &aead);

    for vector in vectors {
        let keys = MessageKeys {
            recipient_public_key: COMMON_RECIPIENT_PUBLIC_KEY,
            sender_public_key: COMMON_SENDER_PUBLIC_KEY,
            ecdh_shared_secret: vector.ecdh_shared_secret,
            auth_secret: vector.auth_secret,
            salt: vector.salt,
        };
        let (record_size, ciphertext) = cryptographer
            .encrypt(&keys, vector.input.as_bytes())
            .expect("encrypt");

        assert_eq!(vector.record_size, record_size);
        assert_eq!(vector.output, Some(encode(&ciphertext).as_str()));
    }
}

fn decryption_vectors(version: Version, vectors: &[TestVector]) {
    let primitives = ReferencePrimitives;
    let aead = ReferenceAes128Gcm;
    let cryptographer = GcmMessageCryptographer::new(version, &primitives, &aead);

    for vector in vectors {
        let input = decode(vector.input);
        let keys = MessageKeys {
            recipient_public_key: COMMON_RECIPIENT_PUBLIC_KEY,
            sender_public_key: COMMON_SENDER_PUBLIC_KEY,
            ecdh_shared_secret: vector.ecdh_shared_secret,
            auth_secret: vector.auth_secret,
            salt: vector.salt,
        };
        let result = cryptographer.decrypt(&keys, &input, vector.record_size);

        match vector.output {
            None => assert!(result.is_none()),
            Some(expected) => assert_eq!(Some(expected.as_bytes().to_vec()), result),
        }
    }
}

#[test]
fn encryption_vectors_draft03() {
    encryption_vectors(Version::Draft03, ENCRYPTION_VECTORS_DRAFT03);
}

#[test]
fn decryption_vectors_draft03() {
    decryption_vectors(Version::Draft03, DECRYPTION_VECTORS_DRAFT03);
}

#[test]
fn encryption_vectors_draft08() {
    encryption_vectors(Version::Draft08, ENCRYPTION_VECTORS_DRAFT08);
}

#[test]
fn decryption_vectors_draft08() {
    decryption_vectors(Version::Draft08, DECRYPTION_VECTORS_DRAFT08);
}

/// Reference test for the Version::DRAFT_03 implementation.
#[test]
fn reference_draft03() {
    let sender_shared_secret =
        compute_shared_secret(DRAFT03_SENDER_PRIVATE, DRAFT03_RECIPIENT_PUBLIC_KEY);
    let receiver_shared_secret =
        compute_shared_secret(DRAFT03_RECIPIENT_PRIVATE, DRAFT03_SENDER_PUBLIC_KEY);

    assert!(!sender_shared_secret.is_empty());
    assert_eq!(sender_shared_secret, receiver_shared_secret);

    let recipient_public_key = decode(DRAFT03_RECIPIENT_PUBLIC_KEY);
    let sender_public_key = decode(DRAFT03_SENDER_PUBLIC_KEY);
    let auth_secret = decode(DRAFT03_AUTH_SECRET);
    let salt = decode(DRAFT03_SALT);

    let primitives = ReferencePrimitives;
    let aead = ReferenceAes128Gcm;
    let cryptographer = GcmMessageCryptographer::new(Version::Draft03, &primitives, &aead);
    let keys = MessageKeys {
        recipient_public_key: &recipient_public_key,
        sender_public_key: &sender_public_key,
        ecdh_shared_secret: &sender_shared_secret,
        auth_secret: &auth_secret,
        salt: &salt,
    };

    // Encrypting the message gives the expected ciphertext.
    let (record_size, ciphertext) = cryptographer
        .encrypt(&keys, DRAFT03_PLAINTEXT.as_bytes())
        .expect("encrypt");
    assert_eq!(DRAFT03_CIPHERTEXT, encode(&ciphertext));

    // And decrypting it yields the plaintext again.
    let plaintext = cryptographer
        .decrypt(&keys, &ciphertext, record_size)
        .expect("decrypt");
    assert_eq!(DRAFT03_PLAINTEXT.as_bytes(), plaintext);
}

/// Reference test for the Version::DRAFT_08 implementation.
#[test]
fn reference_draft08() {
    let message = decode(DRAFT08_REFERENCE_MESSAGE);
    let parser = MessagePayloadParser::new(&message);
    assert!(parser.is_valid());

    let salt = parser.salt();
    let record_size = usize::try_from(parser.record_size()).expect("record size");
    let sender_public_key = parser.public_key();
    let ciphertext = parser.ciphertext();

    // The shared secret of the sender's key, which comes from the header of
    // the message, and of the recipient's key.
    let sender_shared_secret =
        compute_shared_secret(DRAFT08_SENDER_PRIVATE, DRAFT08_RECIPIENT_PUBLIC_KEY);
    let recipient_private_key = decode(DRAFT08_RECIPIENT_PRIVATE);
    let receiver_shared_secret =
        p256_ecdh_shared_secret(&recipient_private_key, sender_public_key).expect("ECDH");

    assert!(!sender_shared_secret.is_empty());
    assert_eq!(sender_shared_secret, receiver_shared_secret);

    let recipient_public_key = decode(DRAFT08_RECIPIENT_PUBLIC_KEY);
    let auth_secret = decode(DRAFT08_AUTH_SECRET);

    // Decrypt the message with the version of the draft, then encrypt it again
    // to check that the result matches.
    let primitives = ReferencePrimitives;
    let aead = ReferenceAes128Gcm;
    let cryptographer = GcmMessageCryptographer::new(Version::Draft08, &primitives, &aead);
    let keys = MessageKeys {
        recipient_public_key: &recipient_public_key,
        sender_public_key,
        ecdh_shared_secret: &sender_shared_secret,
        auth_secret: &auth_secret,
        salt,
    };

    let plaintext = cryptographer
        .decrypt(&keys, ciphertext, record_size)
        .expect("decrypt");
    assert_eq!(DRAFT08_PLAINTEXT.as_bytes(), plaintext);

    let (record_size2, ciphertext2) = cryptographer
        .encrypt(&keys, DRAFT08_PLAINTEXT.as_bytes())
        .expect("encrypt");

    assert!(record_size2 >= record_size);
    assert_eq!(ciphertext2, ciphertext);
}
