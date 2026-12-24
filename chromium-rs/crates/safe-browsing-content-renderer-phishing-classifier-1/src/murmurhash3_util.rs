// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! 32-bit MurmurHash3, as used by the phishing classifier for feature hashing.
//!
//! This is a non-cryptographic hash. It is used only to map strings to
//! numbers, so it does not need a security review or a trait.

/// Multiplier applied to each 4-byte block before the rotation.
const C1: u32 = 0xcc9e_2d51;
/// Multiplier applied to each block after the rotation.
const C2: u32 = 0x1b87_3593;

/// Reads up to four bytes as a little-endian `u32`.
///
/// Bytes beyond the end of a short slice are treated as zero. This matches the
/// C++ tail handling, which ORs in only the bytes that exist and leaves the
/// rest of `k1` as zero.
fn little_endian_u32(bytes: &[u8]) -> u32 {
    bytes
        .iter()
        .rev()
        .fold(0u32, |acc, &byte| (acc << 8) | u32::from(byte))
}

/// Final avalanche step. It mixes the high bits of `h` into the low bits.
fn fmix32(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    h
}

/// Runs the 32-bit MurmurHash3 function on `data` and returns the hash.
///
/// The input is raw bytes, as `std::string` is in C++. Matches
/// `MurmurHash3String` in `murmurhash3_util.cc`, which calls
/// `MurmurHash3_x86_32` from smhasher.
pub fn murmurhash3_string(data: &[u8], seed: u32) -> u32 {
    let mut h1 = seed;

    let mut blocks = data.chunks_exact(4);
    for block in &mut blocks {
        let mut k1 = little_endian_u32(block);
        k1 = k1.wrapping_mul(C1);
        k1 = k1.rotate_left(15);
        k1 = k1.wrapping_mul(C2);

        h1 ^= k1;
        h1 = h1.rotate_left(13);
        h1 = h1.wrapping_mul(5).wrapping_add(0xe654_6b64);
    }

    // The tail is 0 to 3 bytes. With no tail bytes, the C++ switch does
    // nothing, so the tail mixing is skipped entirely.
    let tail = blocks.remainder();
    if !tail.is_empty() {
        let mut k1 = little_endian_u32(tail);
        k1 = k1.wrapping_mul(C1);
        k1 = k1.rotate_left(15);
        k1 = k1.wrapping_mul(C2);
        h1 ^= k1;
    }

    // The C++ length is an `int`. The cast truncates the same way for inputs
    // of 4 GiB or more.
    h1 ^= data.len() as u32;
    fmix32(h1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn murmurhash3_string_matches_cpp() {
        assert_eq!(murmurhash3_string(b"abcd", 1234), 893017187);
        assert_eq!(murmurhash3_string(b"abcde", 56789), 3322282861);
    }
}
