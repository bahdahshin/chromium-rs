// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/auth_util.{h,cc}`.

use crypto_s1::primitives::Primitives;

/// The length in bytes of a shared secret hash.
pub const SHARED_SECRET_HASH_LENGTH: usize = 32;

/// Computes the hash of a shared secret with the tag as key: HMAC-SHA256 with
/// `tag` as the key and `shared_secret` as the message. `primitives` is the
/// HMAC implementation, which is a trait because BoringSSL is not ported.
///
/// The C++ returns a `std::string` of raw bytes, so the result is a `Vec<u8>`.
pub fn get_shared_secret_hash(
    primitives: &dyn Primitives,
    tag: &str,
    shared_secret: &str,
) -> Vec<u8> {
    // The hash is used as a key derivation function, so the tag is the key.
    crypto_s1::hmac::sign_sha256(primitives, tag.as_bytes(), shared_secret.as_bytes()).to_vec()
}
