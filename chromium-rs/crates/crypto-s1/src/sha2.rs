// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! SHA-256 with the older `crypto::SHA256Hash` interface.

use crate::hash::HashKind;
use crate::primitives::Primitives;

/// The size of a SHA-256 hash in bytes.
pub const SHA256_LENGTH: usize = 32;

/// `crypto::SHA256Hash`.
#[must_use]
pub fn sha256_hash(primitives: &dyn Primitives, input: &[u8]) -> [u8; SHA256_LENGTH] {
    let mut digest = [0; SHA256_LENGTH];
    crate::hash::hash_into(primitives, HashKind::Sha256, input, &mut digest);
    digest
}

/// `crypto::SHA256HashString`. The C++ result is a `std::string` of the 32 raw
/// digest bytes. These bytes are not UTF-8, so the result is a `Vec<u8>`.
#[must_use]
pub fn sha256_hash_string(primitives: &dyn Primitives, text: &[u8]) -> Vec<u8> {
    sha256_hash(primitives, text).to_vec()
}
