// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Key derivation: PBKDF2, scrypt and HKDF.

use crate::hash::{digest_size_for_hash_kind, HashKind};
use crate::primitives::Primitives;
use crate::subtle_passkey::SubtlePassKey;

/// `crypto::kdf::Pbkdf2HmacSha1Params`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pbkdf2HmacSha1Params {
    pub iterations: u32,
}

/// `crypto::kdf::ScryptParams`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScryptParams {
    /// `N` in RFC 7914.
    pub cost: u64,
    /// `r` in RFC 7914.
    pub block_size: u64,
    /// `p` in RFC 7914.
    pub parallelization: u64,
    /// Not in the RFC.
    pub max_memory_bytes: u64,
}

/// `crypto::kdf::Pbkdf2HmacSha1`: fills `result`.
///
/// # Panics
///
/// Panics if the primitive fails.
pub fn pbkdf2_hmac_sha1(
    primitives: &dyn Primitives,
    params: &Pbkdf2HmacSha1Params,
    password: &[u8],
    salt: &[u8],
    result: &mut [u8],
    _passkey: SubtlePassKey,
) {
    let ok = primitives.pbkdf2_hmac_sha1(password, salt, params.iterations, result);
    assert!(ok, "PKCS5_PBKDF2_HMAC_SHA1 failed");
}

/// `crypto::kdf::Scrypt`: fills `result`.
///
/// # Panics
///
/// Panics if the primitive fails, for example if the cost is not valid.
pub fn scrypt(
    primitives: &dyn Primitives,
    params: &ScryptParams,
    password: &[u8],
    salt: &[u8],
    result: &mut [u8],
    _passkey: SubtlePassKey,
) {
    let ok = primitives.scrypt(password, salt, params, result);
    assert!(ok, "EVP_PBE_scrypt failed");
}

/// `crypto::kdf::Hkdf`: fills `out`.
///
/// # Panics
///
/// Panics if `out` is 255 or more times the digest size, or if the primitive
/// fails.
pub fn hkdf(
    primitives: &dyn Primitives,
    kind: HashKind,
    secret: &[u8],
    salt: &[u8],
    info: &[u8],
    out: &mut [u8],
) {
    assert!(out.len() < 255 * digest_size_for_hash_kind(kind));
    let ok = primitives.hkdf(kind, secret, salt, info, out);
    assert!(ok, "HKDF failed");
}

/// `crypto::kdf::Hkdf<N>`: returns `N` bytes.
///
/// # Panics
///
/// As [`hkdf`].
#[must_use]
pub fn hkdf_array<const N: usize>(
    primitives: &dyn Primitives,
    kind: HashKind,
    secret: &[u8],
    salt: &[u8],
    info: &[u8],
) -> [u8; N] {
    let mut out = [0; N];
    hkdf(primitives, kind, secret, salt, info, &mut out);
    out
}
