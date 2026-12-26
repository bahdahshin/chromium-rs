// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/core/common/style_rule_bloom_filter.h`
//! and `.cc`: a bloom filter over 32-bit hashes, with a reader and a builder.
//!
//! It uses two indices per lookup, from a `u32` hash in which only the first
//! 24 bits are expected to be meaningful (as they come from blink
//! `AtomicString`). The first index is the hash modulo the number of bits. The
//! second mixes the hash with the FNV-1a 32-bit prime.

/// `GetIndices`: the two bit indices of `hash` in a filter with `num_bits`
/// bits, which must not be zero.
fn get_indices(hash: u32, num_bits: usize) -> (usize, usize) {
    let index1 = (hash as usize) % num_bits;
    // 16777619u is the FNV-1a 32-bit prime, used here to generate a second
    // hash. The product fits in 64 bits, since the hash has 32 bits.
    let mixed = (u64::from(hash) * 16_777_619u64) >> 8;
    let index2 = usize::try_from(mixed % (num_bits as u64)).unwrap_or(0);
    (index1, index2)
}

/// `SetBit`.
fn set_bit(bit_index: usize, filter: &mut [u8]) {
    if let Some(byte) = filter.get_mut(bit_index / 8) {
        *byte |= 1u8 << (bit_index % 8);
    }
}

/// `StyleRuleBloomFilter`: the reader, over a byte slice.
#[derive(Clone, Copy, Debug)]
pub struct StyleRuleBloomFilter<'a> {
    data: &'a [u8],
}

impl<'a> StyleRuleBloomFilter<'a> {
    /// Reads the filter in `data`.
    pub fn new(data: &'a [u8]) -> Self {
        Self { data }
    }

    /// Returns true if the bloom filter may contain `hash`. An empty filter
    /// contains everything. The name says "may": the data the filter stands
    /// for may not contain the hash.
    pub fn maybe_contains(&self, hash: u32) -> bool {
        if self.data.is_empty() {
            return true;
        }
        let num_bits = self.data.len() * 8;
        let (bit_index1, bit_index2) = get_indices(hash, num_bits);
        self.has_bit(bit_index1) && self.has_bit(bit_index2)
    }

    /// `HasBit`.
    fn has_bit(&self, bit_index: usize) -> bool {
        self.data
            .get(bit_index / 8)
            .is_some_and(|byte| byte & (1u8 << (bit_index % 8)) != 0)
    }
}

/// `StyleRuleBloomFilterBuilder`: builds the bytes of a filter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StyleRuleBloomFilterBuilder {
    buffer: Vec<u8>,
}

impl StyleRuleBloomFilterBuilder {
    /// Sizes the buffer for `expected_rule_count` rules, with at least 1024
    /// bytes. The size is computed with wrapping arithmetic, as `size_t` is in
    /// C++.
    pub fn new(expected_rule_count: usize) -> Self {
        let filter_size_bytes = expected_rule_count.wrapping_mul(10).wrapping_add(7) / 8;
        Self {
            buffer: vec![0; filter_size_bytes.max(1024)],
        }
    }

    /// Adds `hash` to the bloom filter.
    pub fn set_bits(&mut self, hash: u32) {
        let num_bits = self.buffer.len() * 8;
        let (bit_index1, bit_index2) = get_indices(hash, num_bits);
        set_bit(bit_index1, &mut self.buffer);
        set_bit(bit_index2, &mut self.buffer);
    }

    /// The buffer, which can be written to a flatbuffer or read with a
    /// [`StyleRuleBloomFilter`].
    pub fn buffer(&self) -> &[u8] {
        &self.buffer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Port of `style_rule_bloom_filter_unittest.cc`, except FalsePositiveRate,
    // which needs `GetStyleRuleHash` from `indexed_ruleset.cc`. No crate has
    // that file.

    #[test]
    fn empty_filter() {
        let filter = StyleRuleBloomFilter::new(&[]);
        // An empty filter is true for every hash, so the real list is checked.
        assert!(filter.maybe_contains(123));
        assert!(filter.maybe_contains(456));
    }

    #[test]
    fn set_and_check() {
        let mut builder = StyleRuleBloomFilterBuilder::new(10);
        builder.set_bits(123);
        builder.set_bits(456);

        let filter = StyleRuleBloomFilter::new(builder.buffer());
        assert!(filter.maybe_contains(123));
        assert!(filter.maybe_contains(456));

        // If the hashing algorithm changes this false test may need to be updated.
        assert!(!filter.maybe_contains(789));
    }

    #[test]
    fn builder_sizing() {
        let builder = StyleRuleBloomFilterBuilder::new(100);
        assert_eq!(builder.buffer().len(), 1024);

        let builder2 = StyleRuleBloomFilterBuilder::new(10000);
        assert_eq!(builder2.buffer().len(), 12500);
    }

    #[test]
    fn many_items_no_false_negatives() {
        let mut builder = StyleRuleBloomFilterBuilder::new(1000);
        let mut hashes = Vec::new();
        for i in 0u32..500 {
            hashes.push(i * 100);
            builder.set_bits(i * 100);
        }

        let filter = StyleRuleBloomFilter::new(builder.buffer());
        for hash in hashes {
            assert!(filter.maybe_contains(hash));
        }
    }
}
