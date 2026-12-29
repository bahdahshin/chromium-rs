// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! AES-CTR with a 128-bit counter.
//!
//! The C++ functions accept the same buffer as input and output. Here the input
//! and output are separate slices, which Rust requires. A caller that wants to
//! encrypt in place copies the input first.

use crate::primitives::Primitives;

/// The counter size, which is the AES block size.
pub const COUNTER_SIZE: usize = 16;

/// Shared by `Encrypt` and `Decrypt`, since CTR mode is its own inverse.
///
/// # Panics
///
/// Panics if the buffers differ in length, or if the key size is not supported.
fn do_ctr(
    primitives: &dyn Primitives,
    key: &[u8],
    counter: &[u8; COUNTER_SIZE],
    input: &[u8],
    output: &mut [u8],
) {
    assert_eq!(input.len(), output.len());
    assert!(
        primitives.aes_ctr(key, counter, input, output),
        "AES_set_encrypt_key failed"
    );
}

/// `crypto::aes_ctr::Encrypt` into `output`.
///
/// # Panics
///
/// As [`do_ctr`].
pub fn encrypt(
    primitives: &dyn Primitives,
    key: &[u8],
    counter: &[u8; COUNTER_SIZE],
    input: &[u8],
    output: &mut [u8],
) {
    do_ctr(primitives, key, counter, input, output);
}

/// `crypto::aes_ctr::Decrypt` into `output`.
///
/// # Panics
///
/// As [`do_ctr`].
pub fn decrypt(
    primitives: &dyn Primitives,
    key: &[u8],
    counter: &[u8; COUNTER_SIZE],
    input: &[u8],
    output: &mut [u8],
) {
    do_ctr(primitives, key, counter, input, output);
}

/// `crypto::aes_ctr::Encrypt` that returns the output.
///
/// # Panics
///
/// As [`do_ctr`].
#[must_use]
pub fn encrypt_to_vec(
    primitives: &dyn Primitives,
    key: &[u8],
    counter: &[u8; COUNTER_SIZE],
    input: &[u8],
) -> Vec<u8> {
    let mut output = vec![0; input.len()];
    encrypt(primitives, key, counter, input, &mut output);
    output
}

/// `crypto::aes_ctr::Decrypt` that returns the output.
///
/// # Panics
///
/// As [`do_ctr`].
#[must_use]
pub fn decrypt_to_vec(
    primitives: &dyn Primitives,
    key: &[u8],
    counter: &[u8; COUNTER_SIZE],
    input: &[u8],
) -> Vec<u8> {
    let mut output = vec![0; input.len()];
    decrypt(primitives, key, counter, input, &mut output);
    output
}
