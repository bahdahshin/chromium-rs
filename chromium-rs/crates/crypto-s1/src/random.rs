// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Random bytes from the caller's secure random source.

use third_party_api::crypto::SecureRandom;

/// `crypto::RandBytes`.
pub fn rand_bytes(rng: &dyn SecureRandom, bytes: &mut [u8]) {
    rng.fill(bytes);
}

/// `crypto::RandBytesAsVector`.
#[must_use]
pub fn rand_bytes_as_vector(rng: &dyn SecureRandom, length: usize) -> Vec<u8> {
    let mut result = vec![0; length];
    rand_bytes(rng, &mut result);
    result
}

/// `crypto::RandBytesAsArray`.
#[must_use]
pub fn rand_bytes_as_array<const N: usize>(rng: &dyn SecureRandom) -> [u8; N] {
    let mut result = [0; N];
    rand_bytes(rng, &mut result);
    result
}
