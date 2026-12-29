// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! AES-CBC with PKCS#7 padding.

use crate::openssl_util::OpenSSLErrStackTracer;
use crate::primitives::Primitives;

/// The AES block size, which is also the IV size.
pub const BLOCK_SIZE: usize = 16;

/// `crypto::aes_cbc::Encrypt`.
///
/// # Panics
///
/// Panics if the key is not 16 or 32 bytes.
#[must_use]
pub fn encrypt(
    primitives: &dyn Primitives,
    key: &[u8],
    iv: &[u8; BLOCK_SIZE],
    plaintext: &[u8],
) -> Vec<u8> {
    assert!(
        key.len() == 16 || key.len() == 32,
        "AES key must be 16 or 32 bytes"
    );
    let _err_tracer = OpenSSLErrStackTracer::new(primitives);
    primitives.aes_cbc_encrypt(key, iv, plaintext)
}

/// `crypto::aes_cbc::Decrypt`. Returns `None` if the padding is not valid.
///
/// # Panics
///
/// Panics if the key is not 16 or 32 bytes.
#[must_use]
pub fn decrypt(
    primitives: &dyn Primitives,
    key: &[u8],
    iv: &[u8; BLOCK_SIZE],
    ciphertext: &[u8],
) -> Option<Vec<u8>> {
    assert!(
        key.len() == 16 || key.len() == 32,
        "AES key must be 16 or 32 bytes"
    );
    let _err_tracer = OpenSSLErrStackTracer::new(primitives);
    primitives.aes_cbc_decrypt(key, iv, ciphertext)
}
