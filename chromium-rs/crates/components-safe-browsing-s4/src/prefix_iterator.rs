// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/db/prefix_iterator.{h,cc}`.
//!
//! The prefix iterator steps through a buffer of fixed-size hash prefixes.
//! Each step moves by `size` bytes, so a binary search can run over the
//! packed prefixes.

use std::cmp::Ordering;

/// `PrefixIterator`: a position in a buffer of `size`-byte hash prefixes.
///
/// Equality and ordering compare only the position, as the C++ operators do.
#[derive(Clone, Copy, Debug)]
pub struct PrefixIterator<'a> {
    prefixes: &'a [u8],
    index: usize,
    size: usize,
}

impl<'a> PrefixIterator<'a> {
    /// `PrefixIterator(prefixes, index, size)`.
    pub fn new(prefixes: &'a [u8], index: usize, size: usize) -> Self {
        Self {
            prefixes,
            index,
            size,
        }
    }

    /// `operator*`: the prefix at the current position.
    ///
    /// Returns an empty slice for a position outside the data.
    pub fn value(&self) -> &'a [u8] {
        self.get_piece(self.index)
    }

    /// `operator[](rhs)`: the prefix `rhs` steps from the current position.
    /// A negative `rhs` steps back, as the C++ `int` does.
    pub fn at(&self, rhs: i32) -> &'a [u8] {
        self.get_piece(self.index.wrapping_add_signed(rhs as isize))
    }

    /// `operator+=(int)`.
    pub fn add_assign_int(&mut self, rhs: i32) {
        self.index = self.index.wrapping_add_signed(rhs as isize);
    }

    /// `operator-=(int)`.
    pub fn sub_assign_int(&mut self, rhs: i32) {
        self.index = self.index.wrapping_add_signed(-(rhs as isize));
    }

    /// `operator++`.
    pub fn increment(&mut self) {
        self.index = self.index.wrapping_add(1);
    }

    /// `operator--`.
    pub fn decrement(&mut self) {
        self.index = self.index.wrapping_sub(1);
    }

    /// `operator+(const PrefixIterator&)`. As in C++, this adds the two
    /// positions, not a distance.
    pub fn add_iter(&self, rhs: &Self) -> Self {
        Self::new(self.prefixes, self.index.wrapping_add(rhs.index), self.size)
    }

    /// `operator-(const PrefixIterator&)`: the signed distance in prefixes.
    pub fn diff(&self, rhs: &Self) -> isize {
        self.index.wrapping_sub(rhs.index) as isize
    }

    /// `operator+(int)`.
    pub fn add_int(&self, rhs: i32) -> Self {
        Self::new(
            self.prefixes,
            self.index.wrapping_add_signed(rhs as isize),
            self.size,
        )
    }

    /// `operator-(int)`.
    pub fn sub_int(&self, rhs: i32) -> Self {
        Self::new(
            self.prefixes,
            self.index.wrapping_add_signed(-(rhs as isize)),
            self.size,
        )
    }

    /// The position in prefixes, as `index_`.
    pub fn index(&self) -> usize {
        self.index
    }

    fn get_piece(&self, index: usize) -> &'a [u8] {
        let start = index.saturating_mul(self.size);
        let end = start.saturating_add(self.size).min(self.prefixes.len());
        self.prefixes.get(start..end).unwrap_or(&[])
    }
}

impl PartialEq for PrefixIterator<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index
    }
}

impl PartialOrd for PrefixIterator<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        self.index.partial_cmp(&other.index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_by_prefix_size() {
        let data = b"aaaabbbbcccc";
        let begin = PrefixIterator::new(data, 0, 4);
        let mut it = begin;
        assert_eq!(it.value(), b"aaaa");
        it.increment();
        assert_eq!(it.value(), b"bbbb");
        assert_eq!(it.at(1), b"cccc");
        assert_eq!(it.at(-1), b"aaaa");
        assert_eq!(it.diff(&begin), 1);
        it.decrement();
        assert_eq!(it, begin);
        assert!(begin < it.add_int(1));
        assert!(it.add_int(1) >= it);
    }

    #[test]
    fn compares_position_only() {
        let a = PrefixIterator::new(b"aaaa", 0, 4);
        let b = PrefixIterator::new(b"zzzzzzzz", 0, 8);
        assert_eq!(a, b);
    }

    #[test]
    fn arithmetic_on_position() {
        let data = b"aabbccdd";
        let mut it = PrefixIterator::new(data, 0, 2);
        it.add_assign_int(3);
        assert_eq!(it.value(), b"dd");
        it.sub_assign_int(2);
        assert_eq!(it.value(), b"bb");
        assert_eq!(it.sub_int(1).value(), b"aa");
        assert_eq!(it.add_int(1).value(), b"cc");
        let other = PrefixIterator::new(data, 1, 2);
        assert_eq!(it.add_iter(&other).index(), 2);
    }

    #[test]
    fn out_of_range_reads_are_empty() {
        let data = b"aabb";
        let it = PrefixIterator::new(data, 5, 2);
        assert!(it.value().is_empty());
        let trailing = PrefixIterator::new(b"aabbc", 2, 2);
        assert_eq!(trailing.value(), b"c");
    }
}
