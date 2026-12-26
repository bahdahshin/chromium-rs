// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! Port of `components/variations/variations_murmur_hash.{h,cc}`: the hash
//! utilities of `NormalizedMurmurHashEntropyProvider`.
//!
//! The C++ class is `variations::internal::VariationsMurmurHash`. Its static
//! methods are free functions here.

const C1: u32 = 0xcc9e_2d51;
const C2: u32 = 0x1b87_3593;

/// Prepares data to be hashed by [`hash`]: aligns and zero-pads to a multiple
/// of 4 bytes, and produces the same `u32` values regardless of platform
/// endianness. ("abcd" always becomes 0x64636261). Any padding appears in the
/// more-significant bytes of the last `u32`.
pub fn string_to_le32(data: &[u8]) -> Vec<u32> {
    let data_size = data.len();
    let full_words = data_size / 4;
    // Include any partial word at the end of the `data` buffer.
    let total_words = data_size.div_ceil(4);

    let mut words = vec![0u32; total_words];
    // Copy the words that are fully present in the `data` buffer.
    for (word, chunk) in words.iter_mut().zip(data.chunks_exact(4)) {
        *word = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
    }
    // Copy the last partial word from the end of the `data` buffer, padding the
    // tail (MSBs) with 0.
    if total_words > full_words {
        let mut bytes = [0u8; 4];
        if let Some(tail) = data.get(full_words * 4..) {
            for (dst, src) in bytes.iter_mut().zip(tail) {
                *dst = *src;
            }
        }
        if let Some(word) = words.get_mut(full_words) {
            *word = u32::from_le_bytes(bytes);
        }
    }
    words
}

/// Hashes the first `length` bytes of `data`, which are `u32` values as
/// produced by [`string_to_le32`]. `Hash` is a reimplementation of
/// MurmurHash3_x86_32 with seed 0. `length` mustn't exceed `data.len() * 4`.
/// Words that are missing from `data` read as 0.
///
/// If `length % 4 != 0`, the less-significant bytes of the last `u32` are
/// consumed first.
pub fn hash(data: &[u32], length: usize) -> u32 {
    debug_assert!(length <= data.len().saturating_mul(4));
    let mut h1: u32 = 0;

    // body
    let num_full_blocks = length / 4;
    for i in 0..num_full_blocks {
        let mut k1 = data.get(i).copied().unwrap_or(0);
        k1 = k1.wrapping_mul(C1);
        k1 = rotate_left(k1, 15);
        k1 = k1.wrapping_mul(C2);
        h1 ^= k1;
        h1 = rotate_left(h1, 13);
        h1 = h1.wrapping_mul(5).wrapping_add(0xe654_6b64);
    }

    // tail
    let mut k1: u32 = 0;
    let rem = length & 3;
    if rem != 0 {
        let last = data.get(num_full_blocks).copied().unwrap_or(0);
        // A switch with fall-through: 3 takes all three masks, 2 the two low
        // ones, and 1 the lowest.
        if rem >= 3 {
            k1 |= last & 0x00FF_0000;
        }
        if rem >= 2 {
            k1 |= last & 0x0000_FF00;
        }
        k1 |= last & 0x0000_00FF;
    }
    k1 = k1.wrapping_mul(C1);
    k1 = rotate_left(k1, 15);
    k1 = k1.wrapping_mul(C2);
    h1 ^= k1;

    // finalization
    h1 ^= length as u32;
    final_mix(h1)
}

/// A version of [`hash`] that is specialized for exactly 2 bytes of data and
/// allows a nonzero seed.
pub fn hash16(seed: u32, data: u16) -> u32 {
    let mut h1 = seed;
    let mut k1 = u32::from(data);

    // tail
    k1 = k1.wrapping_mul(C1);
    k1 = rotate_left(k1, 15);
    k1 = k1.wrapping_mul(C2);
    h1 ^= k1;

    // finalization
    h1 ^= 2;
    final_mix(h1)
}

/// `RotateLeft`.
fn rotate_left(x: u32, n: u32) -> u32 {
    x.rotate_left(n)
}

fn final_mix(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reference MurmurHash3_x86_32 over bytes, for the tests. It takes the
    /// seed, as the C++ reference does.
    fn murmur3_x86_32(data: &[u8], seed: u32) -> u32 {
        let mut h1 = seed;
        let mut chunks = data.chunks_exact(4);
        for chunk in &mut chunks {
            let mut k1 = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            k1 = k1.wrapping_mul(C1);
            k1 = k1.rotate_left(15);
            k1 = k1.wrapping_mul(C2);
            h1 ^= k1;
            h1 = h1.rotate_left(13);
            h1 = h1.wrapping_mul(5).wrapping_add(0xe654_6b64);
        }
        let tail = chunks.remainder();
        let mut k1 = 0u32;
        if tail.len() >= 3 {
            k1 ^= u32::from(tail[2]) << 16;
        }
        if tail.len() >= 2 {
            k1 ^= u32::from(tail[1]) << 8;
        }
        if let Some(&byte) = tail.first() {
            k1 ^= u32::from(byte);
            k1 = k1.wrapping_mul(C1);
            k1 = k1.rotate_left(15);
            k1 = k1.wrapping_mul(C2);
            h1 ^= k1;
        }
        h1 ^= data.len() as u32;
        final_mix(h1)
    }

    fn le_bytes(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    #[test]
    fn string_to_le32() {
        assert_eq!(Vec::<u32>::new(), super::string_to_le32(b""));
        assert_eq!(vec![0x0000_0061], super::string_to_le32(b"a"));
        assert_eq!(vec![0x0000_6261], super::string_to_le32(b"ab"));
        assert_eq!(vec![0x0063_6261], super::string_to_le32(b"abc"));
        assert_eq!(vec![0x6463_6261], super::string_to_le32(b"abcd"));
        assert_eq!(
            vec![0x6463_6261, 0x0000_0065],
            super::string_to_le32(b"abcde")
        );
        assert_eq!(
            vec![0x6463_6261, 0x0000_6665],
            super::string_to_le32(b"abcdef")
        );
    }

    #[test]
    fn hash() {
        // Random bytes generated manually and hard-coded for reproducibility.
        let data: [u32; 10] = [
            2_704_264_845,
            2_929_902_289,
            1_679_431_515,
            1_427_187_834,
            1_300_338_468,
            576_307_953,
            1_209_988_079,
            1_918_627_109,
            3_926_412_991,
            74_087_765,
        ];
        let bytes = le_bytes(&data);
        // Compare every prefix of the data, from empty to all of it.
        for size in 0..=data.len() * 4 {
            let expected = murmur3_x86_32(&bytes[..size], 0);
            assert_eq!(expected, super::hash(&data, size), "size={size}");
        }
    }

    #[test]
    fn hash16() {
        // Likely edge case values.
        let max32 = u32::MAX;
        let seeds = [
            0,
            max32 / 2 - 1,
            max32 - 2,
            1,
            max32 / 2,
            max32 - 1,
            2,
            max32 / 2 + 1,
            max32,
        ];
        let max16 = u16::MAX;
        let data = [
            0,
            max16 / 2 - 1,
            max16 - 2,
            1,
            max16 / 2,
            max16 - 1,
            2,
            max16 / 2 + 1,
            max16,
        ];
        for seed in seeds {
            for datum in data {
                let expected = murmur3_x86_32(&datum.to_le_bytes(), seed);
                assert_eq!(
                    expected,
                    super::hash16(seed, datum),
                    "seed={seed}, datum={datum}"
                );
            }
        }
    }
}
