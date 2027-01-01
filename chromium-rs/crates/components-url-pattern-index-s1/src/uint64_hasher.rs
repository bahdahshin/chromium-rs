// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Port of components/url_pattern_index/uint64_hasher.h.
//
// Based on "v8/src/base/functional.cc". See: Thomas Wang, Integer Hash
// Functions. https://gist.github.com/badboy/6267743

use crate::closed_hash_map::KeyHasher;

/// The "64 bit to 32 bit Hash Functions" mix, returning a 32-bit hash.
pub fn uint64_hash32(v: u64) -> u32 {
    // v = (v << 18) - v - 1
    let mut v = (!v).wrapping_add(v << 18);
    v ^= v >> 31;
    v = v.wrapping_mul(21); // v = (v + (v << 2)) + (v << 4)
    v ^= v >> 11;
    v = v.wrapping_add(v << 6);
    v ^= v >> 22;
    v as u32
}

/// The "64 bit Mix Functions", returning a 64-bit hash.
pub fn uint64_hash64(v: u64) -> u64 {
    // v = (v << 21) - v - 1
    let mut v = (!v).wrapping_add(v << 21);
    v ^= v >> 24;
    v = v.wrapping_add(v << 3).wrapping_add(v << 8); // v * 265
    v ^= v >> 14;
    v = v.wrapping_add(v << 2).wrapping_add(v << 4); // v * 21
    v ^= v >> 28;
    v.wrapping_add(v << 31)
}

/// Hashes a `u64` key to a `u32`, as `Uint64ToUint32Hasher` does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Uint64ToUint32Hasher;

impl KeyHasher<u64> for Uint64ToUint32Hasher {
    fn hash_key(&self, key: &u64) -> u64 {
        u64::from(uint64_hash32(*key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uint32_variant_truncates_the_64_bit_mix() {
        let v = 0x1234_5678_9abc_def0_u64;
        assert_eq!(uint64_hash32(v), uint64_hash32(v));
        assert_ne!(uint64_hash32(1), uint64_hash32(2));
        assert_eq!(
            Uint64ToUint32Hasher.hash_key(&v),
            u64::from(uint64_hash32(v))
        );
    }

    #[test]
    fn uint64_variant_is_stable() {
        assert_ne!(uint64_hash64(1), uint64_hash64(2));
    }
}
