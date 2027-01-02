// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/accessibility/ax_bitset.h`.
//!
//! `AXBitset` keeps, for up to 32 enum values, whether each value is set and
//! what its bit is. The C++ casts the enum to `uint32_t` and back. Here the
//! enum implements [`BitsetEnum`] for that.

use std::marker::PhantomData;

/// An enum that `AXBitset` can hold. Each value is a bit index below 32.
pub trait BitsetEnum: Copy {
    /// `static_cast<uint32_t>(enum_value)`.
    fn to_bit_index(self) -> u32;
    /// `static_cast<T>(index)`. Called only with indexes of set bits.
    fn from_bit_index(index: u32) -> Self;
}

/// `AXBitset<T>`: a set of `T` values, each either set to true or to false, or
/// not set at all.
pub struct AXBitset<T> {
    set_bits: u32,
    values: u32,
    _marker: PhantomData<T>,
}

impl<T> AXBitset<T> {
    /// `AXBitset(initial_set_bits, initial_values)`.
    pub fn new(initial_set_bits: u32, initial_values: u32) -> Self {
        Self {
            set_bits: initial_set_bits,
            values: initial_values,
            _marker: PhantomData,
        }
    }

    /// `GetSetBits()`: the bit mask of the values that are set.
    pub fn get_set_bits(&self) -> u32 {
        self.set_bits
    }

    /// `GetValues()`: the bit mask of the values.
    pub fn get_values(&self) -> u32 {
        self.values
    }
}

impl<T: BitsetEnum> AXBitset<T> {
    /// The bit of `enum_value`. The C++ computes `1u << index` and does not
    /// check the index. Here an index of 32 or more panics in debug builds.
    fn mask(enum_value: T) -> u32 {
        1u32 << enum_value.to_bit_index()
    }

    /// `Get(enum_value)`: the value, or `None` if the value is not set.
    pub fn get(&self, enum_value: T) -> Option<bool> {
        let mask = Self::mask(enum_value);
        if self.set_bits & mask != 0 {
            Some(self.values & mask != 0)
        } else {
            None
        }
    }

    /// `Set(enum_value, bool_value)`.
    pub fn set(&mut self, enum_value: T, bool_value: bool) {
        let mask = Self::mask(enum_value);
        self.set_bits |= mask;
        if bool_value {
            self.values |= mask;
        } else {
            self.values &= !mask;
        }
    }

    /// `Unset(enum_value)`: clears the set bit. The value bit is kept, as in
    /// the C++.
    pub fn unset(&mut self, enum_value: T) {
        let mask = Self::mask(enum_value);
        self.set_bits &= !mask;
    }

    /// `ForEach(function)`: calls `function` for each set value, in increasing
    /// bit order.
    pub fn for_each(&self, mut function: impl FnMut(T, bool)) {
        let mut remainder = self.set_bits;
        while remainder != 0 {
            let index = remainder.trailing_zeros();
            let attribute = T::from_bit_index(index);
            let mask = 1u32 << index;
            function(attribute, self.values & mask != 0);
            remainder &= remainder - 1;
        }
    }

    /// `Append(other)`: copies each value that `other` sets over this one.
    pub fn append(&mut self, other: &AXBitset<T>) {
        self.values &= !other.set_bits;
        self.values |= other.values & other.set_bits;
        self.set_bits |= other.set_bits;
    }

    /// `Size()`: the number of values that are set.
    pub fn size(&self) -> usize {
        self.set_bits.count_ones() as usize
    }
}

impl<T> Default for AXBitset<T> {
    fn default() -> Self {
        Self::new(0, 0)
    }
}

impl<T> Clone for AXBitset<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for AXBitset<T> {}

impl<T> PartialEq for AXBitset<T> {
    /// `operator==`: the same set bits, and the same values for the bits that
    /// are set.
    fn eq(&self, other: &Self) -> bool {
        if self.set_bits != other.set_bits {
            return false;
        }
        (self.values & self.set_bits) == (other.values & self.set_bits)
    }
}

impl<T> Eq for AXBitset<T> {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    // The enum of the C++ test. Its values fit in one byte (kMaxValue <= 31).
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    enum TestEnum {
        Val0 = 0,
        Val1 = 1,
        Val2 = 2,
        Val3 = 3,
        Val31 = 31,
    }

    const K_MIN_VALUE: TestEnum = TestEnum::Val0;
    const K_MAX_VALUE: TestEnum = TestEnum::Val31;

    impl BitsetEnum for TestEnum {
        fn to_bit_index(self) -> u32 {
            self as u32
        }

        fn from_bit_index(index: u32) -> Self {
            match index {
                0 => TestEnum::Val0,
                1 => TestEnum::Val1,
                2 => TestEnum::Val2,
                3 => TestEnum::Val3,
                31 => TestEnum::Val31,
                _ => panic!("no TestEnum value has bit index {index}"),
            }
        }
    }

    #[test]
    fn test_enum() {
        let mut map: AXBitset<TestEnum> = AXBitset::default();
        assert_eq!(map.get(K_MIN_VALUE), None);
        map.set(K_MIN_VALUE, true);
        assert_eq!(map.get(K_MIN_VALUE), Some(true));
        map.set(K_MIN_VALUE, false);
        assert_eq!(map.get(K_MIN_VALUE), Some(false));
        map.unset(K_MIN_VALUE);
        assert_eq!(map.get(K_MIN_VALUE), None);

        assert_eq!(map.get(TestEnum::Val2), None);
        map.set(TestEnum::Val2, true);
        assert_eq!(map.get(TestEnum::Val2), Some(true));
        map.set(TestEnum::Val2, false);
        assert_eq!(map.get(TestEnum::Val2), Some(false));
        map.unset(TestEnum::Val2);
        assert_eq!(map.get(TestEnum::Val2), None);

        assert_eq!(map.get(TestEnum::Val31), None);
        map.set(TestEnum::Val31, true);
        assert_eq!(map.get(TestEnum::Val31), Some(true));
        map.set(TestEnum::Val31, false);
        assert_eq!(map.get(TestEnum::Val31), Some(false));
        map.unset(TestEnum::Val31);
        assert_eq!(map.get(TestEnum::Val31), None);

        map.set(K_MIN_VALUE, true);
        map.set(TestEnum::Val2, true);
        map.set(TestEnum::Val31, true);
        assert_eq!(map.get(K_MIN_VALUE), Some(true));
        assert_eq!(map.get(TestEnum::Val2), Some(true));
        assert_eq!(map.get(TestEnum::Val31), Some(true));
        map.set(TestEnum::Val31, false);
        assert_eq!(map.get(TestEnum::Val31), Some(false));
        map.unset(K_MIN_VALUE);
        assert_eq!(map.get(K_MIN_VALUE), None);
        assert_eq!(map.get(TestEnum::Val2), Some(true));
    }

    #[test]
    fn for_each() {
        let mut map: AXBitset<TestEnum> = AXBitset::default();
        map.set(K_MIN_VALUE, true);
        map.set(TestEnum::Val2, false);
        map.set(K_MAX_VALUE, true);

        let mut collected = BTreeMap::new();
        map.for_each(|attr, value| {
            collected.insert(attr, value);
        });
        let expected = BTreeMap::from([
            (K_MIN_VALUE, true),
            (TestEnum::Val2, false),
            (K_MAX_VALUE, true),
        ]);
        assert_eq!(expected, collected);
    }

    #[test]
    fn size() {
        let mut map: AXBitset<TestEnum> = AXBitset::default();
        assert_eq!(map.size(), 0);
        map.set(K_MIN_VALUE, true);
        map.set(TestEnum::Val31, false);
        assert_eq!(map.size(), 2);
        // Re-setting an existing attribute.
        map.set(K_MIN_VALUE, false);
        assert_eq!(map.size(), 2);
        // Unset an existing attribute.
        map.unset(TestEnum::Val31);
        assert_eq!(map.size(), 1);
    }

    #[test]
    fn append() {
        let mut set_a: AXBitset<TestEnum> = AXBitset::default();
        let mut set_b: AXBitset<TestEnum> = AXBitset::default();
        set_a.set(TestEnum::Val0, true);
        set_a.set(TestEnum::Val1, true);
        set_a.set(TestEnum::Val2, false);
        set_b.set(TestEnum::Val1, false);
        set_b.set(TestEnum::Val2, true);
        set_b.set(TestEnum::Val3, true);
        set_b.set(TestEnum::Val31, false);

        set_a.append(&set_b);
        assert_eq!(set_a.get(TestEnum::Val0), Some(true)); // No change.
        assert_eq!(set_a.get(TestEnum::Val1), Some(false)); // Overridden.
        assert_eq!(set_a.get(TestEnum::Val2), Some(true)); // Overridden.
        assert_eq!(set_a.get(TestEnum::Val3), Some(true)); // New value.
        assert_eq!(set_a.get(TestEnum::Val31), Some(false)); // New value.
    }
}
