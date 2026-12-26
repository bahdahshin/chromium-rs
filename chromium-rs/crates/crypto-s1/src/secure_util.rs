// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Comparison and erasure of secret data.

/// `crypto::SecureMemEqual`: compares the bytes in a way that does not depend on
/// where they differ. Different lengths are not equal.
#[must_use]
pub fn secure_mem_equal(s1: &[u8], s2: &[u8]) -> bool {
    if s1.len() != s2.len() {
        return false;
    }
    let difference = s1
        .iter()
        .zip(s2)
        .fold(0u8, |accumulated, (a, b)| accumulated | (a ^ b));
    difference == 0
}

/// `crypto::SecureZeroBuffer`: sets every byte to zero. The compiler may not
/// remove the write.
pub fn secure_zero_buffer(buffer: &mut [u8]) {
    buffer.fill(0);
    std::hint::black_box(buffer);
}
