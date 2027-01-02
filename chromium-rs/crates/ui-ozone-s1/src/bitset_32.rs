// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/velocity_tracker/bitset_32.h`: `BitSet32`, a set of 32 bits.
//! Bit `n` is the bit `0x80000000 >> n`, so bit 0 is the most significant.

use std::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign};

/// A set of the bit indices 0 to 31.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BitSet32 {
    /// The raw bits of the set.
    pub value: u32,
}

/// `popcnt`: the number of set bits of `v`.
fn popcnt(v: u32) -> u32 {
    v.count_ones()
}

/// `clz`: the number of leading zero bits of `v`. It is 32 for 0, as the
/// C++ fallback gives.
fn clz(v: u32) -> u32 {
    v.leading_zeros()
}

/// `ctz`: the number of trailing zero bits of `v`. It is 32 for 0, as the C++
/// fallback gives.
fn ctz(v: u32) -> u32 {
    v.trailing_zeros()
}

impl BitSet32 {
    /// `BitSet32(uint32_t value)`.
    pub const fn new(value: u32) -> Self {
        BitSet32 { value }
    }

    /// `BitSet32::value_for_bit`: the bit mask of index `n`.
    ///
    /// # Panics
    ///
    /// Debug builds panic if `n` is greater than 31 (the C++ `DCHECK_LE`).
    /// In release builds the mask of an index above 31 is 0.
    pub fn value_for_bit(n: u32) -> u32 {
        debug_assert!(n <= 31, "bit index {n} is above 31");
        0x8000_0000u32.checked_shr(n).unwrap_or(0)
    }

    /// `clear`: removes all bits.
    pub fn clear(&mut self) {
        self.value = 0;
    }

    /// `count`: the number of marked bits.
    pub fn count(&self) -> u32 {
        popcnt(self.value)
    }

    /// `is_empty`: true if no bit is marked.
    pub fn is_empty(&self) -> bool {
        self.value == 0
    }

    /// `is_full`: true if every bit is marked.
    pub fn is_full(&self) -> bool {
        self.value == 0xffff_ffff
    }

    /// `has_bit`: true if bit `n` is marked.
    pub fn has_bit(&self, n: u32) -> bool {
        (self.value & Self::value_for_bit(n)) != 0
    }

    /// `mark_bit`: marks bit `n`.
    pub fn mark_bit(&mut self, n: u32) {
        self.value |= Self::value_for_bit(n);
    }

    /// `clear_bit`: clears bit `n`.
    pub fn clear_bit(&mut self, n: u32) {
        self.value &= !Self::value_for_bit(n);
    }

    /// `first_marked_bit`: the index of the first marked bit. The result is
    /// undefined in C++ if no bit is marked; here it is 32.
    pub fn first_marked_bit(&self) -> u32 {
        clz(self.value)
    }

    /// `first_unmarked_bit`: the index of the first unmarked bit. The result is
    /// undefined in C++ if every bit is marked; here it is 32.
    pub fn first_unmarked_bit(&self) -> u32 {
        clz(!self.value)
    }

    /// `last_marked_bit`: the index of the last marked bit. The result is
    /// undefined in C++ if no bit is marked; here it wraps to `u32::MAX`, as
    /// the C++ fallback implementation does.
    pub fn last_marked_bit(&self) -> u32 {
        31u32.wrapping_sub(ctz(self.value))
    }

    /// `clear_first_marked_bit`: clears the first marked bit and returns its
    /// index.
    pub fn clear_first_marked_bit(&mut self) -> u32 {
        let n = self.first_marked_bit();
        self.clear_bit(n);
        n
    }

    /// `mark_first_unmarked_bit`: marks the first unmarked bit and returns its
    /// index.
    pub fn mark_first_unmarked_bit(&mut self) -> u32 {
        let n = self.first_unmarked_bit();
        self.mark_bit(n);
        n
    }

    /// `clear_last_marked_bit`: clears the last marked bit and returns its
    /// index.
    pub fn clear_last_marked_bit(&mut self) -> u32 {
        let n = self.last_marked_bit();
        self.clear_bit(n);
        n
    }

    /// `get_index_of_bit`: the number of marked bits before bit `n`.
    ///
    /// # Panics
    ///
    /// Debug builds panic if `n` is greater than 31 (the C++ `DCHECK_LE`).
    pub fn get_index_of_bit(&self, n: u32) -> u32 {
        debug_assert!(n <= 31, "bit index {n} is above 31");
        let before = !u32::MAX.checked_shr(n).unwrap_or(0);
        popcnt(self.value & before)
    }
}

impl BitAnd for BitSet32 {
    type Output = BitSet32;
    fn bitand(self, other: BitSet32) -> BitSet32 {
        BitSet32::new(self.value & other.value)
    }
}

impl BitAndAssign for BitSet32 {
    fn bitand_assign(&mut self, other: BitSet32) {
        self.value &= other.value;
    }
}

impl BitOr for BitSet32 {
    type Output = BitSet32;
    fn bitor(self, other: BitSet32) -> BitSet32 {
        BitSet32::new(self.value | other.value)
    }
}

impl BitOrAssign for BitSet32 {
    fn bitor_assign(&mut self, other: BitSet32) {
        self.value |= other.value;
    }
}

#[cfg(test)]
mod tests {
    use super::BitSet32;

    #[test]
    fn basic() {
        let mut bits = BitSet32::default();
        // Test the empty set.
        assert_eq!(0, bits.count());
        assert!(bits.is_empty());
        assert!(!bits.is_full());
        assert!(!bits.has_bit(0));
        assert!(!bits.has_bit(31));

        // Mark the first bit.
        bits.mark_bit(0);
        assert_eq!(1, bits.count());
        assert!(!bits.is_empty());
        assert!(!bits.is_full());
        assert!(bits.has_bit(0));
        assert!(!bits.has_bit(31));
        assert_eq!(0, bits.first_marked_bit());
        assert_eq!(0, bits.last_marked_bit());
        assert_eq!(1, bits.first_unmarked_bit());

        // Mark the last bit.
        bits.mark_bit(31);
        assert_eq!(2, bits.count());
        assert!(!bits.is_empty());
        assert!(!bits.is_full());
        assert!(bits.has_bit(0));
        assert!(bits.has_bit(31));
        assert!(!bits.has_bit(15));
        assert_eq!(0, bits.first_marked_bit());
        assert_eq!(31, bits.last_marked_bit());
        assert_eq!(1, bits.first_unmarked_bit());
        assert_eq!(0, bits.get_index_of_bit(0));
        assert_eq!(1, bits.get_index_of_bit(1));
        assert_eq!(1, bits.get_index_of_bit(2));
        assert_eq!(1, bits.get_index_of_bit(31));

        // Clear the first bit.
        bits.clear_first_marked_bit();
        assert_eq!(1, bits.count());
        assert!(!bits.is_empty());
        assert!(!bits.is_full());
        assert!(!bits.has_bit(0));
        assert!(bits.has_bit(31));
        assert_eq!(31, bits.first_marked_bit());
        assert_eq!(31, bits.last_marked_bit());
        assert_eq!(0, bits.first_unmarked_bit());
        assert_eq!(0, bits.get_index_of_bit(0));
        assert_eq!(0, bits.get_index_of_bit(1));
        assert_eq!(0, bits.get_index_of_bit(31));

        // Clear the last bit (the set should be empty).
        bits.clear_last_marked_bit();
        assert_eq!(0, bits.count());
        assert!(bits.is_empty());
        assert!(!bits.is_full());
        assert!(!bits.has_bit(0));
        assert!(!bits.has_bit(31));
        assert_eq!(0, bits.get_index_of_bit(0));
        assert_eq!(0, bits.get_index_of_bit(31));
        assert_eq!(BitSet32::default(), bits);

        // Mark the first unmarked bit (bit 0).
        bits.mark_first_unmarked_bit();
        assert_eq!(1, bits.count());
        assert!(!bits.is_empty());
        assert!(!bits.is_full());
        assert!(bits.has_bit(0));
        assert_eq!(0, bits.first_marked_bit());
        assert_eq!(0, bits.last_marked_bit());
        assert_eq!(1, bits.first_unmarked_bit());

        // Mark the next unmarked bit (bit 1).
        bits.mark_first_unmarked_bit();
        assert_eq!(2, bits.count());
        assert!(!bits.is_empty());
        assert!(!bits.is_full());
        assert!(bits.has_bit(0));
        assert!(bits.has_bit(1));
        assert_eq!(0, bits.first_marked_bit());
        assert_eq!(1, bits.last_marked_bit());
        assert_eq!(2, bits.first_unmarked_bit());
        assert_eq!(0, bits.get_index_of_bit(0));
        assert_eq!(1, bits.get_index_of_bit(1));
        assert_eq!(2, bits.get_index_of_bit(2));
    }

    #[test]
    fn bit_wise_or() {
        let mut b1 = BitSet32::default();
        let mut b2 = BitSet32::default();
        b1.mark_bit(2);
        b2.mark_bit(4);

        let tmp = b1 | b2;
        assert_eq!(tmp.count(), 2);
        assert!(tmp.has_bit(2) && tmp.has_bit(4));

        // Check that the operator is symmetric.
        assert!((b2 | b1) == (b1 | b2));

        b1 |= b2;
        assert_eq!(b1.count(), 2);
        assert!(b1.has_bit(2) && b1.has_bit(4));
        assert!(b2.has_bit(4) && b2.count() == 1);
    }

    #[test]
    fn bit_wise_and_disjoint() {
        let mut b1 = BitSet32::default();
        let mut b2 = BitSet32::default();
        b1.mark_bit(2);
        b1.mark_bit(4);
        b1.mark_bit(6);

        let tmp = b1 & b2;
        assert!(tmp.is_empty());

        // Check that the operator is symmetric.
        assert!((b2 & b1) == (b1 & b2));

        b2 &= b1;
        assert!(b2.is_empty());
        assert_eq!(b1.count(), 3);
        assert!(b1.has_bit(2) && b1.has_bit(4) && b1.has_bit(6));
    }

    #[test]
    fn bit_wise_and_non_disjoint() {
        let mut b1 = BitSet32::default();
        let mut b2 = BitSet32::default();
        b1.mark_bit(2);
        b1.mark_bit(4);
        b1.mark_bit(6);
        b2.mark_bit(3);
        b2.mark_bit(6);
        b2.mark_bit(9);

        let tmp = b1 & b2;
        assert_eq!(tmp.count(), 1);
        assert!(tmp.has_bit(6));

        // Check that the operator is symmetric.
        assert!((b2 & b1) == (b1 & b2));

        b1 &= b2;
        assert_eq!(b1.count(), 1);
        assert_eq!(b2.count(), 3);
        assert!(b2.has_bit(3) && b2.has_bit(6) && b2.has_bit(9));
    }

    #[test]
    fn mark_first_unmarked_bit() {
        let mut b1 = BitSet32::default();
        b1.mark_bit(1);
        b1.mark_first_unmarked_bit();
        assert_eq!(b1.count(), 2);
        assert!(b1.has_bit(0) && b1.has_bit(1));

        b1.mark_first_unmarked_bit();
        assert_eq!(b1.count(), 3);
        assert!(b1.has_bit(0) && b1.has_bit(1) && b1.has_bit(2));
    }

    #[test]
    fn clear_first_marked_bit() {
        let mut b1 = BitSet32::default();
        b1.mark_bit(0);
        b1.mark_bit(10);
        b1.clear_first_marked_bit();
        assert_eq!(b1.count(), 1);
        assert!(b1.has_bit(10));

        b1.mark_bit(30);
        b1.clear_first_marked_bit();
        assert_eq!(b1.count(), 1);
        assert!(b1.has_bit(30));
    }

    #[test]
    fn clear_last_marked_bit() {
        let mut b1 = BitSet32::default();
        b1.mark_bit(10);
        b1.mark_bit(31);
        b1.clear_last_marked_bit();
        assert_eq!(b1.count(), 1);
        assert!(b1.has_bit(10));

        b1.mark_bit(5);
        b1.clear_last_marked_bit();
        assert_eq!(b1.count(), 1);
        assert!(b1.has_bit(5));
    }

    #[test]
    fn fill_and_clear() {
        let mut b1 = BitSet32::default();
        assert!(b1.is_empty());
        for _ in 0..32 {
            b1.mark_first_unmarked_bit();
        }
        assert!(b1.is_full());
        b1.clear();
        assert!(b1.is_empty());
    }

    #[test]
    fn get_index_of_bit() {
        let mut b1 = BitSet32::default();
        b1.mark_bit(11);
        b1.mark_bit(29);
        assert_eq!(b1.get_index_of_bit(11), 0);
        assert_eq!(b1.get_index_of_bit(29), 1);

        b1.mark_first_unmarked_bit();
        assert_eq!(b1.get_index_of_bit(11), 1);
        assert_eq!(b1.get_index_of_bit(29), 2);
    }
}
