// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `cenc_decryptor.rs`, ported from `cenc_decryptor_unittest.cc`.
//!
//! The C++ test encrypts with `crypto::aes_ctr::Encrypt`. Here the encryption
//! uses `ReferencePrimitives` of `crypto-s1`, which is a test-only
//! implementation of the primitives.

use super::*;
use chromium_base::time::TimeDelta;
use crypto_s1::reference::ReferencePrimitives;
use media_base_s5::decrypt_config::DecryptConfig;

// Keys and IVs have to be 128 bits.
const KEY: [u8; 16] = [
    0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f, 0x10, 0x11, 0x12, 0x13,
];
const IV: [u8; 16] = [
    0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

const ONE_BLOCK: &[u8] = b"abcdefghijklmnop";
const PARTIAL_BLOCK: &[u8] = b"abcdef";

/// `Combine`: concatenates `inputs`.
fn combine(inputs: &[&[u8]]) -> Vec<u8> {
    let mut result = Vec::new();
    for input in inputs {
        result.extend_from_slice(input);
    }
    result
}

/// `Repeat`: `count` copies of `input`.
fn repeat(input: &[u8], count: usize) -> Vec<u8> {
    let mut result = Vec::new();
    for _ in 0..count {
        result.extend_from_slice(input);
    }
    result
}

/// `AES-CTR` encryption with the test key and the test IV.
fn encrypt(data: &[u8]) -> Vec<u8> {
    aes_ctr::encrypt_to_vec(&ReferencePrimitives, &KEY, &IV, data)
}

/// `CreateEncryptedBuffer`: a buffer with the CENC config `iv` and `subsamples`.
fn create_encrypted_buffer(
    data: &[u8],
    iv: &[u8],
    subsample_entries: &[SubsampleEntry],
) -> DecoderBuffer {
    assert!(!data.is_empty());
    assert!(!iv.is_empty());

    let mut encrypted_buffer = DecoderBuffer::copy_from(data);
    // Key_ID is never used.
    encrypted_buffer.set_decrypt_config(Some(Box::new(DecryptConfig::create_cenc_config(
        b"key_id",
        iv,
        subsample_entries,
    ))));
    encrypted_buffer
}

/// The bytes of a buffer, as `base::span(*buffer)` gives them.
fn bytes(buffer: &DecoderBuffer) -> &[u8] {
    buffer.subspan(0, buffer.size())
}

fn entry(clear_bytes: u32, cypher_bytes: u32) -> SubsampleEntry {
    SubsampleEntry {
        clear_bytes,
        cypher_bytes,
    }
}

#[test]
fn one_block() {
    let encrypted_block = encrypt(ONE_BLOCK);

    // Only 1 subsample, all encrypted data.
    let subsamples = vec![entry(0, encrypted_block.len() as u32)];

    let encrypted_buffer = create_encrypted_buffer(&encrypted_block, &IV, &subsamples);
    let decrypted_buffer =
        decrypt_cenc_buffer(&ReferencePrimitives, &encrypted_buffer, &KEY).unwrap();
    assert_eq!(ONE_BLOCK, bytes(&decrypted_buffer));
}

#[test]
fn extra_data() {
    let encrypted_block = encrypt(ONE_BLOCK);

    for use_subsamples in [false, true] {
        let mut subsamples = Vec::new();
        if use_subsamples {
            // Only 1 subsample, all encrypted data.
            subsamples.push(entry(0, encrypted_block.len() as u32));
        }

        let mut encrypted_buffer = create_encrypted_buffer(&encrypted_block, &IV, &subsamples);
        encrypted_buffer.set_timestamp(TimeDelta::from_days(2));
        encrypted_buffer.set_duration(TimeDelta::from_minutes(5));
        encrypted_buffer.set_is_key_frame(true);
        {
            let side_data = encrypted_buffer.writable_side_data();
            side_data.alpha_data = encrypted_block.clone();
            side_data.discard_padding = (TimeDelta::from_millis(2), TimeDelta::from_millis(3));
        }

        let decrypted_buffer =
            decrypt_cenc_buffer(&ReferencePrimitives, &encrypted_buffer, &KEY).unwrap();
        assert_eq!(ONE_BLOCK, bytes(&decrypted_buffer));
        assert!(decrypted_buffer.decrypt_config().is_none());
        assert_eq!(encrypted_buffer.timestamp(), decrypted_buffer.timestamp());
        assert_eq!(encrypted_buffer.duration(), decrypted_buffer.duration());
        assert_eq!(
            encrypted_buffer.end_of_stream(),
            decrypted_buffer.end_of_stream()
        );
        assert_eq!(
            encrypted_buffer.is_key_frame(),
            decrypted_buffer.is_key_frame()
        );
        let enc_side = encrypted_buffer
            .side_data()
            .expect("the encrypted buffer has side data");
        let dec_side = decrypted_buffer
            .side_data()
            .expect("the decrypted buffer has side data");
        assert!(!std::ptr::eq(enc_side, dec_side));
        assert!(enc_side.matches(dec_side));
        assert_eq!(encrypted_block, bytes(&encrypted_buffer));
        assert!(encrypted_buffer.decrypt_config().is_some());
    }
}

#[test]
fn no_subsamples() {
    let encrypted_block = encrypt(ONE_BLOCK);

    // No subsamples specified.
    let subsamples = Vec::new();

    let encrypted_buffer = create_encrypted_buffer(&encrypted_block, &IV, &subsamples);
    let decrypted_buffer =
        decrypt_cenc_buffer(&ReferencePrimitives, &encrypted_buffer, &KEY).unwrap();
    assert_eq!(ONE_BLOCK, bytes(&decrypted_buffer));
}

#[test]
fn bad_subsamples() {
    let encrypted_block = encrypt(ONE_BLOCK);

    // Subsample size > data size.
    let subsamples = vec![entry(0, encrypted_block.len() as u32 + 1)];

    let encrypted_buffer = create_encrypted_buffer(&encrypted_block, &IV, &subsamples);
    let decrypted_buffer = decrypt_cenc_buffer(&ReferencePrimitives, &encrypted_buffer, &KEY);
    assert!(decrypted_buffer.is_none());
}

#[test]
fn invalid_iv() {
    let encrypted_block = encrypt(ONE_BLOCK);

    let subsamples = vec![entry(0, encrypted_block.len() as u32)];

    // Use an invalid IV for decryption. Call should succeed, but return
    // something other than the original data.
    let bad_iv = [b'a'; 16];
    let encrypted_buffer = create_encrypted_buffer(&encrypted_block, &bad_iv, &subsamples);
    let decrypted_buffer =
        decrypt_cenc_buffer(&ReferencePrimitives, &encrypted_buffer, &KEY).unwrap();
    assert_ne!(ONE_BLOCK, bytes(&decrypted_buffer));
}

#[test]
fn invalid_key() {
    let bad_key = [b'b'; 16];
    let encrypted_block = encrypt(ONE_BLOCK);

    let subsamples = vec![entry(0, encrypted_block.len() as u32)];

    // Use a different key for decryption. Call should succeed, but return
    // something other than the original data.
    let encrypted_buffer = create_encrypted_buffer(&encrypted_block, &IV, &subsamples);
    let decrypted_buffer =
        decrypt_cenc_buffer(&ReferencePrimitives, &encrypted_buffer, &bad_key).unwrap();
    assert_ne!(ONE_BLOCK, bytes(&decrypted_buffer));
}

#[test]
fn partial_block() {
    let encrypted_block = encrypt(PARTIAL_BLOCK);

    // Only 1 subsample, all encrypted data.
    let subsamples = vec![entry(0, encrypted_block.len() as u32)];

    let encrypted_buffer = create_encrypted_buffer(&encrypted_block, &IV, &subsamples);
    let decrypted_buffer =
        decrypt_cenc_buffer(&ReferencePrimitives, &encrypted_buffer, &KEY).unwrap();
    assert_eq!(PARTIAL_BLOCK, bytes(&decrypted_buffer));
}

#[test]
fn multiple_subsamples() {
    // Encrypt 3 copies of ONE_BLOCK together.
    let plaintext = repeat(ONE_BLOCK, 3);
    let encrypted_block = encrypt(&plaintext);

    // Treat as 3 subsamples.
    let n = ONE_BLOCK.len() as u32;
    let subsamples = vec![entry(0, n), entry(0, n), entry(0, n)];

    let encrypted_buffer = create_encrypted_buffer(&encrypted_block, &IV, &subsamples);
    let decrypted_buffer =
        decrypt_cenc_buffer(&ReferencePrimitives, &encrypted_buffer, &KEY).unwrap();
    assert_eq!(plaintext, bytes(&decrypted_buffer));
}

#[test]
fn multiple_subsamples_with_clear_bytes() {
    // Create a buffer that looks like:
    // subsamples: |    subsample#1    |     subsample#2     | subsample#3 |
    //             | clear | encrypted |  clear  | encrypted |    clear    |
    // source:     |  one  | partial*  | partial |   one*    |   partial   |
    // where * means the source is encrypted
    let encrypted_block = encrypt(&combine(&[PARTIAL_BLOCK, ONE_BLOCK]));
    let (encrypted_partial_block, encrypted_one_block) =
        encrypted_block.split_at(PARTIAL_BLOCK.len());

    let input_data = combine(&[
        ONE_BLOCK,
        encrypted_partial_block,
        PARTIAL_BLOCK,
        encrypted_one_block,
        PARTIAL_BLOCK,
    ]);
    let expected_result = combine(&[
        ONE_BLOCK,
        PARTIAL_BLOCK,
        PARTIAL_BLOCK,
        ONE_BLOCK,
        PARTIAL_BLOCK,
    ]);
    let subsamples = vec![
        entry(ONE_BLOCK.len() as u32, PARTIAL_BLOCK.len() as u32),
        entry(PARTIAL_BLOCK.len() as u32, ONE_BLOCK.len() as u32),
        entry(PARTIAL_BLOCK.len() as u32, 0),
    ];

    let encrypted_buffer = create_encrypted_buffer(&input_data, &IV, &subsamples);
    let decrypted_buffer =
        decrypt_cenc_buffer(&ReferencePrimitives, &encrypted_buffer, &KEY).unwrap();
    assert_eq!(expected_result, bytes(&decrypted_buffer));
}
