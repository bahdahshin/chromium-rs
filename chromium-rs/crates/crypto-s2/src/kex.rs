// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `crypto/kex.h` and `crypto/kex.cc`: key agreement with ECDH and X25519.

use crate::check_bool;
use crate::keypair::{KeyLibrary, PrivateKey, PublicKey};

/// `DeriveSharedECDHSecret`. The caller checks the curves.
///
/// # Panics
///
/// Panics if the library cannot compute the secret, or if the length of `out`
/// does not match what it writes.
fn derive_shared_ecdh_secret<L: KeyLibrary>(
    lib: &L,
    theirs: &PublicKey<L::Key>,
    ours: &PrivateKey<L::Key>,
    out: &mut [u8],
) {
    check_bool(lib.ecdh(ours.key(), theirs.key(), out), "ECDH_compute_key");
}

/// `crypto::kex::EcdhP256`. Writes the 32-byte shared secret to `out`.
///
/// # Panics
///
/// Panics if either key is not P-256.
pub fn ecdh_p256<L: KeyLibrary>(
    lib: &L,
    theirs: &PublicKey<L::Key>,
    ours: &PrivateKey<L::Key>,
    out: &mut [u8; 32],
) {
    assert!(theirs.is_ec_p256(lib), "CHECK(theirs.IsEcP256()) failed");
    assert!(ours.is_ec_p256(lib), "CHECK(ours.IsEcP256()) failed");
    derive_shared_ecdh_secret(lib, theirs, ours, out);
}

/// `crypto::kex::EcdhP384`. Writes the 48-byte shared secret to `out`.
///
/// # Panics
///
/// Panics if either key is not P-384.
pub fn ecdh_p384<L: KeyLibrary>(
    lib: &L,
    theirs: &PublicKey<L::Key>,
    ours: &PrivateKey<L::Key>,
    out: &mut [u8; 48],
) {
    assert!(theirs.is_ec_p384(lib), "CHECK(theirs.IsEcP384()) failed");
    assert!(ours.is_ec_p384(lib), "CHECK(ours.IsEcP384()) failed");
    derive_shared_ecdh_secret(lib, theirs, ours, out);
}

/// `crypto::kex::X25519`. Returns false for a low-order point.
///
/// # Panics
///
/// Panics if either key is not X25519.
#[must_use]
pub fn x25519<L: KeyLibrary>(
    lib: &L,
    theirs: &PublicKey<L::Key>,
    ours: &PrivateKey<L::Key>,
    out: &mut [u8; 32],
) -> bool {
    assert!(theirs.is_x25519(lib), "CHECK(theirs.IsX25519()) failed");
    assert!(ours.is_x25519(lib), "CHECK(ours.IsX25519()) failed");
    let their_raw = theirs.to_x25519_public_key(lib);
    let our_raw = ours.to_x25519_private_key(lib);
    lib.x25519(out, &our_raw, &their_raw)
}
