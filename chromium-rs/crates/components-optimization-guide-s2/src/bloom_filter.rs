// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/filters/bloom_filter.h` and
//! `bloom_filter.cc`.
//!
//! The MurmurHash3 x64 128-bit function is written here, in
//! [`murmur_hash3_x64_128`]. Its output decides which bits a string sets, and
//! the server relies on it, so it must not change.

/// `ByteVector`: a vector of bytes.
pub type ByteVector = Vec<u8>;

/// `BloomFilter` keeps track of a set of strings. The implementation matches
/// the data and details that the server provides in the OptimizationGuide
/// hints.proto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BloomFilter {
    /// Number of bits to set for each added string.
    num_hash_functions: u32,
    /// Number of bits in the filter.
    num_bits: u32,
    /// Byte data for the filter.
    bytes: ByteVector,
}

/// `MurmurHash3_x64_128`, keeping the first 64 bits of the result, as
/// `MurmurHash3` in bloom_filter.cc does.
fn murmur_hash3(data: &[u8], seed: u32) -> u64 {
    murmur_hash3_x64_128(data, seed)[0]
}

fn fmix64(mut k: u64) -> u64 {
    k ^= k >> 33;
    k = k.wrapping_mul(0xff51_afd7_ed55_8ccd);
    k ^= k >> 33;
    k = k.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    k ^= k >> 33;
    k
}

/// Reads up to 8 bytes as a little-endian integer. Missing bytes are zero.
fn read_u64_le(bytes: &[u8]) -> u64 {
    let mut buf = [0u8; 8];
    for (dst, src) in buf.iter_mut().zip(bytes) {
        *dst = *src;
    }
    u64::from_le_bytes(buf)
}

/// The reference MurmurHash3_x64_128 (Austin Appleby, public domain). Returns
/// the two 64-bit halves in the order of the reference output.
fn murmur_hash3_x64_128(data: &[u8], seed: u32) -> [u64; 2] {
    const C1: u64 = 0x87c3_7b91_1142_53d5;
    const C2: u64 = 0x4cf5_ad43_2745_937f;

    let mut h1 = u64::from(seed);
    let mut h2 = u64::from(seed);

    let mut blocks = data.chunks_exact(16);
    for block in &mut blocks {
        let (lo, hi) = block.split_at(8);
        let mut k1 = read_u64_le(lo);
        let mut k2 = read_u64_le(hi);

        k1 = k1.wrapping_mul(C1).rotate_left(31).wrapping_mul(C2);
        h1 ^= k1;
        h1 = h1.rotate_left(27).wrapping_add(h2);
        h1 = h1.wrapping_mul(5).wrapping_add(0x52dc_e729);

        k2 = k2.wrapping_mul(C2).rotate_left(33).wrapping_mul(C1);
        h2 ^= k2;
        h2 = h2.rotate_left(31).wrapping_add(h1);
        h2 = h2.wrapping_mul(5).wrapping_add(0x3849_5ab5);
    }

    let tail = blocks.remainder();
    let mut k1: u64 = 0;
    let mut k2: u64 = 0;
    if tail.len() > 8 {
        for (j, byte) in tail.iter().enumerate().skip(8) {
            k2 ^= u64::from(*byte) << (8 * (j - 8));
        }
        k2 = k2.wrapping_mul(C2).rotate_left(33).wrapping_mul(C1);
        h2 ^= k2;
    }
    if !tail.is_empty() {
        for (j, byte) in tail.iter().take(8).enumerate() {
            k1 ^= u64::from(*byte) << (8 * j);
        }
        k1 = k1.wrapping_mul(C1).rotate_left(31).wrapping_mul(C2);
        h1 ^= k1;
    }

    let len = data.len() as u64;
    h1 ^= len;
    h2 ^= len;
    h1 = h1.wrapping_add(h2);
    h2 = h2.wrapping_add(h1);
    h1 = fmix64(h1);
    h2 = fmix64(h2);
    h1 = h1.wrapping_add(h2);
    h2 = h2.wrapping_add(h1);
    [h1, h2]
}

impl BloomFilter {
    /// Constructs a Bloom filter of `num_bits` size with zeroed data, using
    /// `num_hash_functions` per entry.
    pub fn new(num_hash_functions: u32, num_bits: u32) -> Self {
        let size = (num_bits.wrapping_add(7) / 8) as usize;
        Self::with_filter_data(num_hash_functions, num_bits, &vec![0u8; size])
    }

    /// Constructs a Bloom filter of `num_bits` size with its data taken from
    /// `filter_data`, using `num_hash_functions` per entry.
    ///
    /// # Panics
    ///
    /// Panics if `filter_data` has fewer than `num_bits` bits. This is the C++
    /// `CHECK_GE`.
    pub fn with_filter_data(num_hash_functions: u32, num_bits: u32, filter_data: &[u8]) -> Self {
        assert!(
            (filter_data.len() as u64) * 8 >= u64::from(num_bits),
            "filter data is smaller than num_bits"
        );
        Self {
            num_hash_functions,
            num_bits,
            bytes: filter_data.to_vec(),
        }
    }

    /// Returns whether this Bloom filter contains `s`.
    ///
    /// With `num_bits` of 0 the C++ divides by zero. Here no bit is checked,
    /// so the result is `false`.
    pub fn contains(&self, s: &[u8]) -> bool {
        for i in 0..self.num_hash_functions {
            let Some(n) = self.bit_index(s, i) else {
                return false;
            };
            let byte_index = (n / 8) as usize;
            let bit_index = n % 8;
            match self.bytes.get(byte_index) {
                Some(byte) if byte & (1u8 << bit_index) != 0 => {}
                _ => return false,
            }
        }
        true
    }

    /// Adds `s` to this Bloom filter. With `num_bits` of 0 nothing is set.
    pub fn add(&mut self, s: &[u8]) {
        for i in 0..self.num_hash_functions {
            let Some(n) = self.bit_index(s, i) else {
                return;
            };
            let byte_index = (n / 8) as usize;
            let bit_index = n % 8;
            if let Some(byte) = self.bytes.get_mut(byte_index) {
                *byte |= 1u8 << bit_index;
            }
        }
    }

    /// The bit that hash function `i` maps `s` to. `None` if `num_bits` is 0.
    fn bit_index(&self, s: &[u8], i: u32) -> Option<u64> {
        let modulus = u64::from(self.num_bits);
        if modulus == 0 {
            return None;
        }
        Some(murmur_hash3(s, i) % modulus)
    }

    /// `bytes()`: the bit array data of this Bloom filter.
    pub fn bytes(&self) -> &ByteVector {
        &self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count_bits(vector: &ByteVector) -> u32 {
        vector.iter().map(|byte| byte.count_ones()).sum()
    }

    #[test]
    fn single_hash() {
        let mut filter = BloomFilter::new(1, 16);
        assert_eq!(2, filter.bytes().len());
        assert_eq!(0, count_bits(filter.bytes()));

        assert!(!filter.contains(b"Alfa"));
        assert!(!filter.contains(b"Bravo"));
        assert!(!filter.contains(b"Charlie"));

        filter.add(b"Alfa");
        assert_eq!(1, count_bits(filter.bytes()));
        assert!(filter.contains(b"Alfa"));
        assert!(!filter.contains(b"Bravo"));
        assert!(!filter.contains(b"Charlie"));

        filter.add(b"Bravo");
        filter.add(b"Chuck");
        assert_eq!(3, count_bits(filter.bytes()));
        assert!(filter.contains(b"Alfa"));
        assert!(filter.contains(b"Bravo"));
        assert!(!filter.contains(b"Charlie"));
    }

    #[test]
    fn false_positives_with_single_bit_filter_collisions() {
        let mut filter = BloomFilter::new(1, 1);
        assert_eq!(1, filter.bytes().len());

        assert!(!filter.contains(b"Alfa"));
        assert!(!filter.contains(b"Bravo"));
        assert!(!filter.contains(b"Charlie"));

        filter.add(b"Alfa");
        assert!(filter.contains(b"Alfa"));
        assert!(filter.contains(b"Bravo"));
        assert!(filter.contains(b"Charlie"));
    }

    #[test]
    fn multi_hash() {
        // Provide zeroed filter data.
        let data = vec![0u8; 10];
        let mut filter = BloomFilter::with_filter_data(3, 75, &data);
        assert_eq!(10, filter.bytes().len());
        assert_eq!(0, count_bits(filter.bytes()));

        assert!(!filter.contains(b"Alfa"));
        assert!(!filter.contains(b"Bravo"));
        assert!(!filter.contains(b"Charlie"));

        filter.add(b"Alfa");
        assert_eq!(3, count_bits(filter.bytes()));
        assert!(filter.contains(b"Alfa"));
        assert!(!filter.contains(b"Bravo"));
        assert!(!filter.contains(b"Charlie"));

        filter.add(b"Bravo");
        filter.add(b"Chuck");
        assert_eq!(9, count_bits(filter.bytes()));
        assert!(filter.contains(b"Alfa"));
        assert!(filter.contains(b"Bravo"));
        assert!(!filter.contains(b"Charlie"));
    }

    #[test]
    fn everything_matches() {
        // Provide filter data with all bits set on.
        let data = vec![0xffu8; 1024];
        let filter = BloomFilter::with_filter_data(7, 8191, &data);

        assert!(filter.contains(b"Alfa"));
        assert!(filter.contains(b"Bravo"));
        assert!(filter.contains(b"Charlie"));
        assert!(filter.contains(b"Delta"));
        assert!(filter.contains(b"Echo"));
    }

    #[test]
    #[should_panic(expected = "filter data is smaller than num_bits")]
    fn byte_vector_too_small() {
        let data = vec![0xffu8; 1023];
        let _ = BloomFilter::with_filter_data(7, 8191, &data);
    }

    #[test]
    fn murmur_hash3_empty_input_is_zero() {
        assert_eq!([0, 0], murmur_hash3_x64_128(b"", 0));
    }
}
