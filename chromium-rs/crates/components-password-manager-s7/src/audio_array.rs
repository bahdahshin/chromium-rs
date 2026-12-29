// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `third_party/blink/renderer/platform/audio/audio_array.h`.
//!
//! The C++ array is a zeroed, 32-byte aligned buffer from the PartitionAlloc
//! "Buffer" partition. Here it is a `Vec<T>`: the memory is zeroed, the length
//! limit is the same, and an allocation that fails is reported by
//! `try_allocate` instead of aborting. The alignment is not modelled, since
//! safe Rust code does not depend on it.

/// `blink::AudioArray<T>`.
#[derive(Debug, Default)]
pub struct AudioArray<T> {
    allocation: Vec<T>,
}

impl<T: Default + Clone> AudioArray<T> {
    /// `AudioArray(size_t n)`.
    ///
    /// # Panics
    ///
    /// Panics when the allocation fails, like `CHECK(TryAllocate(n))`.
    pub fn new(n: usize) -> Self {
        let mut array = Self::default();
        array.allocate(n);
        array
    }

    /// `Allocate(size_t n)`: replaces the contents. Data is not copied from an
    /// earlier allocation.
    ///
    /// # Panics
    ///
    /// Panics when the allocation fails, like `CHECK(TryAllocate(n))`.
    pub fn allocate(&mut self, n: usize) {
        assert!(self.try_allocate(n), "AudioArray allocation failed");
    }

    /// `TryAllocate(size_t n)`. Returns false when `n` is too large for the
    /// `unsigned` limit, or when the memory cannot be reserved.
    pub fn try_allocate(&mut self, n: usize) -> bool {
        // The C++ limit: the size must fit in `unsigned` after multiplying by
        // sizeof(T), since `ZeroRange()` and `copyToRange()` use `unsigned`.
        if n > (u32::MAX as usize) / std::mem::size_of::<T>().max(1) {
            return false;
        }
        self.allocation = Vec::new();
        if n == 0 {
            return true;
        }
        let mut values: Vec<T> = Vec::new();
        if values.try_reserve_exact(n).is_err() {
            return false;
        }
        values.resize(n, T::default());
        self.allocation = values;
        true
    }

    /// `as_span()`. `Data()` is not ported: the slice is the pointer.
    pub fn as_span(&self) -> &[T] {
        &self.allocation
    }

    /// `as_span()` for a mutable array.
    pub fn as_span_mut(&mut self) -> &mut [T] {
        &mut self.allocation
    }

    /// `size()`. The length always fits in `uint32_t`, since `try_allocate`
    /// refuses larger sizes.
    pub fn size(&self) -> u32 {
        // The limit in try_allocate keeps the length within u32.
        u32::try_from(self.allocation.len()).unwrap_or(u32::MAX)
    }

    /// `at(size_t i)`, read access.
    ///
    /// # Panics
    ///
    /// Panics when `i` is out of range (`SECURITY_DCHECK(i < size())`).
    pub fn at(&self, i: usize) -> &T {
        &self.allocation[i]
    }

    /// `at(size_t i)`, write access.
    ///
    /// # Panics
    ///
    /// Panics when `i` is out of range (`SECURITY_DCHECK(i < size())`).
    pub fn at_mut(&mut self, i: usize) -> &mut T {
        &mut self.allocation[i]
    }

    /// `Zero()`: sets every element to the default value.
    pub fn zero(&mut self) {
        self.allocation.fill(T::default());
    }

    /// `ZeroRange(unsigned start, unsigned end)`. Does nothing when the range
    /// is not inside the array (the C++ `DCHECK` fails and returns).
    pub fn zero_range(&mut self, start: u32, end: u32) {
        let (start, end) = (start as usize, end as usize);
        if start > end || end > self.allocation.len() {
            debug_assert!(false, "ZeroRange: range is not inside the array");
            return;
        }
        self.allocation[start..end].fill(T::default());
    }
}

impl<T> std::ops::Index<usize> for AudioArray<T> {
    type Output = T;

    fn index(&self, i: usize) -> &T {
        &self.allocation[i]
    }
}

impl<T> std::ops::IndexMut<usize> for AudioArray<T> {
    fn index_mut(&mut self, i: usize) -> &mut T {
        &mut self.allocation[i]
    }
}

/// `blink::AudioFloatArray`.
pub type AudioFloatArray = AudioArray<f32>;

/// `blink::AudioDoubleArray`.
pub type AudioDoubleArray = AudioArray<f64>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_array_is_zeroed() {
        let array = AudioFloatArray::new(5);
        assert_eq!(array.size(), 5);
        assert!(array.as_span().iter().all(|v| *v == 0.0));
    }

    #[test]
    fn default_array_is_empty() {
        let array = AudioFloatArray::default();
        assert_eq!(array.size(), 0);
        assert!(array.as_span().is_empty());
    }

    #[test]
    fn allocate_discards_contents() {
        let mut array = AudioDoubleArray::new(3);
        array[1] = 2.5;
        array.allocate(4);
        assert_eq!(array.size(), 4);
        assert_eq!(*array.at(1), 0.0);
    }

    #[test]
    fn try_allocate_refuses_sizes_above_unsigned_limit() {
        let mut array = AudioFloatArray::default();
        let too_big = (u32::MAX as usize) / std::mem::size_of::<f32>() + 1;
        assert!(!array.try_allocate(too_big));
        assert_eq!(array.size(), 0);
    }

    #[test]
    fn zero_range_clears_only_the_range() {
        let mut array = AudioFloatArray::new(4);
        for i in 0..4 {
            array[i] = 1.0;
        }
        array.zero_range(1, 3);
        assert_eq!(array.as_span(), &[1.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn zero_clears_everything() {
        let mut array = AudioFloatArray::new(2);
        array[0] = 3.0;
        array[1] = 4.0;
        array.zero();
        assert_eq!(array.as_span(), &[0.0, 0.0]);
    }
}
