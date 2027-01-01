// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/ukm/bitset.h` and `components/ukm/bitset.cc`.

/// A custom bitset used to keep track of web feature usage across sources in
/// UKM. The bits are stored from right to left: index 0 is the least
/// significant bit of the last byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BitSet {
    set_size: usize,
    bitset: Vec<u8>,
}

impl BitSet {
    /// Creates an empty BitSet with the given `set_size`.
    ///
    /// # Panics
    ///
    /// Panics if `set_size` is 0 (`CHECK_GT(set_size_, 0U)`).
    pub fn new(set_size: usize) -> Self {
        assert!(set_size > 0, "BitSet size must be positive");
        Self {
            set_size,
            bitset: vec![0; 1 + (set_size - 1) / 8],
        }
    }

    /// Recreates a serialized bitset from `data`. The data is copied to the
    /// end of the internal storage, so leading zero bytes may be omitted.
    ///
    /// # Panics
    ///
    /// Panics if `set_size` is 0, or if `data` is longer than the storage of
    /// a bitset of `set_size` (`base::span::last` CHECK).
    pub fn new_from_serialized(set_size: usize, data: &[u8]) -> Self {
        let mut bitset = Self::new(set_size);
        let len = bitset.bitset.len();
        assert!(data.len() <= len, "serialized data longer than the bitset");
        let start = len - data.len();
        if let Some(dest) = bitset.bitset.get_mut(start..) {
            dest.copy_from_slice(data);
        }
        bitset
    }

    /// Adds the given `index` to the bitset.
    ///
    /// # Panics
    ///
    /// Panics if `index` is not less than `set_size` (`CHECK_LT`).
    pub fn add(&mut self, index: usize) {
        assert!(index < self.set_size, "BitSet index out of range");
        let internal_index = self.to_internal_index(index);
        let bitmask = Self::to_bitmask(index);
        if let Some(byte) = self.bitset.get_mut(internal_index) {
            *byte |= bitmask;
        }
    }

    /// Returns whether the given `index` is present in the bitset.
    ///
    /// # Panics
    ///
    /// Panics if `index` is not less than `set_size` (`CHECK_LT`).
    pub fn contains(&self, index: usize) -> bool {
        assert!(index < self.set_size, "BitSet index out of range");
        let internal_index = self.to_internal_index(index);
        let bitmask = Self::to_bitmask(index);
        self.bitset
            .get(internal_index)
            .is_some_and(|byte| byte & bitmask != 0)
    }

    /// Serializes the bitset. Leading zero bytes are omitted. The result can
    /// be passed to [`BitSet::new_from_serialized`].
    pub fn serialize(&self) -> Vec<u8> {
        let offset = self
            .bitset
            .iter()
            .position(|&byte| byte != 0)
            .unwrap_or(self.bitset.len());
        self.bitset.get(offset..).unwrap_or(&[]).to_vec()
    }

    /// Returns the size of the bitset.
    pub fn set_size(&self) -> usize {
        self.set_size
    }

    /// Returns which element `index` maps to in `bitset`.
    fn to_internal_index(&self, index: usize) -> usize {
        // The bitset is stored from right to left: index 0 maps to the least
        // significant bit of the last element.
        self.bitset.len() - 1 - index / 8
    }

    /// Returns which bit `index` maps to within its element.
    fn to_bitmask(index: usize) -> u8 {
        1 << (index % 8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bit_set() {
        const BIT_SET_SIZE: usize = 32;

        // Create a bitset and verify that it is initially empty.
        let mut bitset1 = BitSet::new(BIT_SET_SIZE);
        for i in 0..BIT_SET_SIZE {
            assert!(!bitset1.contains(i));
        }
        assert!(bitset1.serialize().is_empty());

        // Add some elements to the bitset, and verify they can be looked up.
        bitset1.add(0);
        bitset1.add(14);
        for i in 0..BIT_SET_SIZE {
            assert_eq!(bitset1.contains(i), i == 0 || i == 14);
        }

        // Serialize the bitset. The trailing zeros should be optimized away,
        // and the resulting output should fit in 2 bytes (0b01000000 and
        // 0b00000001).
        let serialized = bitset1.serialize();
        assert_eq!(serialized.len(), 2);
        assert_eq!(serialized[0], 0b0100_0000);
        assert_eq!(serialized[1], 0b0000_0001);

        // Create a new bitset using the serialized data and verify that it
        // contains the same data.
        let mut bitset2 = BitSet::new_from_serialized(BIT_SET_SIZE, &serialized);
        for i in 0..BIT_SET_SIZE {
            assert_eq!(bitset1.contains(i), bitset2.contains(i));
        }

        // Do some last few checks for good measure.
        bitset2.add(31);
        // Adding the same element a second time should have no impact.
        bitset2.add(31);
        for i in 0..BIT_SET_SIZE {
            assert_eq!(bitset2.contains(i), i == 0 || i == 14 || i == 31);
        }
        let serialized = bitset2.serialize();
        assert_eq!(serialized.len(), 4);
        assert_eq!(serialized[0], 0b1000_0000);
        assert_eq!(serialized[1], 0b0000_0000);
        assert_eq!(serialized[2], 0b0100_0000);
        assert_eq!(serialized[3], 0b0000_0001);
    }

    #[test]
    fn set_size_is_kept() {
        assert_eq!(BitSet::new(9).set_size(), 9);
    }

    #[test]
    #[should_panic]
    fn zero_size_panics() {
        let _ = BitSet::new(0);
    }

    #[test]
    fn serialized_data_with_bytes_that_are_not_utf8_is_kept() {
        let data = [0xFF, 0x80, 0xC3];
        let bitset = BitSet::new_from_serialized(24, &data);
        assert_eq!(bitset.serialize(), data.to_vec());
        assert!(bitset.contains(23));
    }
}
