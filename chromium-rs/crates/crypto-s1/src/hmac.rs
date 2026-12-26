// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! HMAC with SHA-2, one-shot and incremental.

use crate::hash::{digest_size_for_hash_kind, HashKind, SHA256_SIZE, SHA512_SIZE};
use crate::primitives::{HmacState, Primitives};
use crate::secure_util::secure_mem_equal;

/// `crypto::hmac::Sign`: writes the MAC to `hmac`.
///
/// # Panics
///
/// Panics if `hmac` does not have the digest size of `kind`.
pub fn sign(primitives: &dyn Primitives, kind: HashKind, key: &[u8], data: &[u8], hmac: &mut [u8]) {
    assert_eq!(hmac.len(), digest_size_for_hash_kind(kind));
    let mut state = primitives.hmac_start(kind, key);
    state.update(data);
    let result = state.finish();
    for (out, value) in hmac.iter_mut().zip(result) {
        *out = value;
    }
}

/// `crypto::hmac::Verify`: true if `hmac` is the MAC of `data` under `key`.
///
/// # Panics
///
/// Panics if `hmac` does not have the digest size of `kind`.
#[must_use]
pub fn verify(
    primitives: &dyn Primitives,
    kind: HashKind,
    key: &[u8],
    data: &[u8],
    hmac: &[u8],
) -> bool {
    assert_eq!(hmac.len(), digest_size_for_hash_kind(kind));
    let mut computed = vec![0; digest_size_for_hash_kind(kind)];
    sign(primitives, kind, key, data, &mut computed);
    secure_mem_equal(&computed, hmac)
}

/// `crypto::hmac::SignSha256`.
pub fn sign_sha256(primitives: &dyn Primitives, key: &[u8], data: &[u8]) -> [u8; SHA256_SIZE] {
    let mut result = [0; SHA256_SIZE];
    sign(primitives, HashKind::Sha256, key, data, &mut result);
    result
}

/// `crypto::hmac::SignSha512`.
pub fn sign_sha512(primitives: &dyn Primitives, key: &[u8], data: &[u8]) -> [u8; SHA512_SIZE] {
    let mut result = [0; SHA512_SIZE];
    sign(primitives, HashKind::Sha512, key, data, &mut result);
    result
}

/// `crypto::hmac::VerifySha256`.
#[must_use]
pub fn verify_sha256(
    primitives: &dyn Primitives,
    key: &[u8],
    data: &[u8],
    hmac: &[u8; SHA256_SIZE],
) -> bool {
    verify(primitives, HashKind::Sha256, key, data, hmac)
}

/// `crypto::hmac::VerifySha512`.
#[must_use]
pub fn verify_sha512(
    primitives: &dyn Primitives,
    key: &[u8],
    data: &[u8],
    hmac: &[u8; SHA512_SIZE],
) -> bool {
    verify(primitives, HashKind::Sha512, key, data, hmac)
}

/// `crypto::hmac::HmacSigner`: a MAC that takes its input in pieces.
pub struct HmacSigner {
    kind: HashKind,
    finished: bool,
    state: Box<dyn HmacState>,
}

impl HmacSigner {
    pub fn new(primitives: &dyn Primitives, kind: HashKind, key: &[u8]) -> Self {
        Self {
            kind,
            finished: false,
            state: primitives.hmac_start(kind, key),
        }
    }

    /// # Panics
    ///
    /// Panics if called after `finish`.
    pub fn update(&mut self, data: &[u8]) {
        assert!(!self.finished);
        self.state.update(data);
    }

    /// Writes the MAC to `result` and ends the MAC.
    ///
    /// # Panics
    ///
    /// Panics if called twice, or if `result` does not have the digest size.
    pub fn finish_into(&mut self, result: &mut [u8]) {
        assert!(!self.finished);
        self.finished = true;
        // The C++ code writes the MAC before it checks the size. This writes
        // after the check.
        assert_eq!(result.len(), digest_size_for_hash_kind(self.kind));
        let mac = self.state.finish();
        for (out, value) in result.iter_mut().zip(mac) {
            *out = value;
        }
    }

    /// Ends the MAC and returns it.
    ///
    /// # Panics
    ///
    /// Panics if called twice.
    pub fn finish(&mut self) -> Vec<u8> {
        let mut result = vec![0; digest_size_for_hash_kind(self.kind)];
        self.finish_into(&mut result);
        result
    }
}

/// `crypto::hmac::HmacVerifier`: checks a MAC that is given in pieces.
pub struct HmacVerifier {
    signer: HmacSigner,
}

impl HmacVerifier {
    pub fn new(primitives: &dyn Primitives, kind: HashKind, key: &[u8]) -> Self {
        Self {
            signer: HmacSigner::new(primitives, kind, key),
        }
    }

    pub fn update(&mut self, data: &[u8]) {
        self.signer.update(data);
    }

    /// True if the MAC of the data is `expected_signature`.
    #[must_use]
    pub fn finish(&mut self, expected_signature: &[u8]) -> bool {
        let result = self.signer.finish();
        secure_mem_equal(&result, expected_signature)
    }
}
