// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base/hash/hash.h`: combining integers.
//!
//! Release builds of C++ give the same numbers on 64-bit systems. Builds with
//! `DCHECK` mix in a value that differs in each run, so never store a hash.

/// `base::HashInts` for types of up to 32 bits.
pub const fn hash_ints32(value1: u32, value2: u32) -> u64 {
    (value1 as u64) << 32 | value2 as u64
}

/// `base::HashInts` when one type has 64 bits.
pub const fn hash_ints64(value1: u64, value2: u64) -> u64 {
    const fn part(value: u64, random: u64) -> u64 {
        // Both factors have 32 bits, so the product fits.
        (value & 0xffff_ffff) * random
    }
    part(value1, 842_304_669)
        .wrapping_add(part(value1 >> 32, 619_063_811))
        .wrapping_add(part(value2, 937_041_849))
        .wrapping_add(part(value2 >> 32, 3_309_708_029))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_matters() {
        assert_eq!(0x0000_0001_0000_0002, hash_ints32(1, 2));
        assert_eq!(842_304_669 + 2 * 937_041_849, hash_ints64(1, 2));
        assert_ne!(hash_ints64(1, 2), hash_ints64(2, 1));
        assert_eq!(619_063_811, hash_ints64(1 << 32, 0));
    }
}
