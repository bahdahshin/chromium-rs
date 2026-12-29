// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A range of indices, with a start and an end. The end may be before the
//! start, which makes the range reversed.
//!
//! The C++ stores the bounds as `uint32_t` and CHECKs on conversion. This
//! port returns `Option` or `bool` where the C++ CHECK would fail, because
//! panics are not allowed in this crate.

use std::fmt;

/// A range of indices, stored as `u32` bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Range {
    // The C++ uses uint32_t because the struct is sent over IPC, which can
    // span 32 and 64 bit processes.
    start_: u32,
    end_: u32,
}

impl Default for Range {
    /// Creates an empty range {0,0}.
    fn default() -> Self {
        Self { start_: 0, end_: 0 }
    }
}

impl Range {
    /// Creates a range with a start and an end. Returns `None` if either does
    /// not fit in 32 bits, where the C++ CHECK fails.
    pub fn try_new(start: usize, end: usize) -> Option<Self> {
        Some(Self {
            start_: u32::try_from(start).ok()?,
            end_: u32::try_from(end).ok()?,
        })
    }

    /// Creates an empty range at `position`. Returns `None` if it does not fit
    /// in 32 bits.
    pub fn at_position(position: usize) -> Option<Self> {
        Self::try_new(position, position)
    }

    /// Creates a range from two bounds that already fit in 32 bits.
    fn from_bounds(start: u32, end: u32) -> Self {
        Self {
            start_: start,
            end_: end,
        }
    }

    /// A range that is invalid, {UINT32_MAX, UINT32_MAX}.
    pub fn invalid_range() -> Self {
        Self::from_bounds(u32::MAX, u32::MAX)
    }

    /// True unless this range is `invalid_range()`. Do not call `start` or
    /// `end` on an invalid range.
    pub fn is_valid(&self) -> bool {
        !(self.start_ == u32::MAX && self.end_ == u32::MAX)
    }

    /// Makes the direction of this range match `other`, reversing it if
    /// needed.
    pub fn match_direction(&mut self, other: &Self) -> &mut Self {
        if self.is_reversed() != other.is_reversed() {
            std::mem::swap(&mut self.start_, &mut self.end_);
        }
        self
    }

    pub fn start(&self) -> usize {
        self.start_ as usize
    }

    /// Sets the start. Returns `false` and leaves the range unchanged if the
    /// value does not fit in 32 bits, where the C++ CHECK fails.
    pub fn set_start(&mut self, start: usize) -> bool {
        match u32::try_from(start) {
            Ok(value) => {
                self.start_ = value;
                true
            }
            Err(_) => false,
        }
    }

    pub fn end(&self) -> usize {
        self.end_ as usize
    }

    /// Sets the end. Returns `false` and leaves the range unchanged if the
    /// value does not fit in 32 bits, where the C++ CHECK fails.
    pub fn set_end(&mut self, end: usize) -> bool {
        match u32::try_from(end) {
            Ok(value) => {
                self.end_ = value;
                true
            }
            Err(_) => false,
        }
    }

    /// The absolute value of the length.
    pub fn length(&self) -> usize {
        self.get_max() - self.get_min()
    }

    pub fn is_reversed(&self) -> bool {
        self.start_ > self.end_
    }

    pub fn is_empty(&self) -> bool {
        self.start_ == self.end_
    }

    pub fn get_min(&self) -> usize {
        if self.start_ < self.end_ {
            self.start_ as usize
        } else {
            self.end_ as usize
        }
    }

    pub fn get_max(&self) -> usize {
        if self.start_ > self.end_ {
            self.start_ as usize
        } else {
            self.end_ as usize
        }
    }

    /// True if both ranges have the same minimum and maximum.
    pub fn equals_ignoring_direction(&self, other: &Self) -> bool {
        self.get_min() == other.get_min() && self.get_max() == other.get_max()
    }

    /// True if this range intersects `range`.
    pub fn intersects(&self, range: &Self) -> bool {
        self.intersect(range).is_valid()
    }

    /// True if this range contains `range`.
    pub fn contains(&self, range: &Self) -> bool {
        range.is_bounded_by(self)
            // A non-empty range doesn't contain the range [max, max).
            && (range.get_max() != self.get_max() || range.is_empty() == self.is_empty())
    }

    /// True if this range is inside `range`. An invalid range is never
    /// bounded.
    pub fn is_bounded_by(&self, range: &Self) -> bool {
        self.is_valid()
            && range.is_valid()
            && self.get_min() >= range.get_min()
            && self.get_max() <= range.get_max()
    }

    /// The intersection of this range with `range`, or `invalid_range()` if
    /// they do not intersect. The result is never reversed.
    #[must_use]
    pub fn intersect(&self, range: &Self) -> Self {
        let min = self.get_min().max(range.get_min());
        let max = self.get_max().min(range.get_max());
        if min < max || self.contains(range) || range.contains(self) {
            // Both bounds come from ranges that fit in 32 bits.
            Self::from_bounds(min as u32, max as u32)
        } else {
            Self::invalid_range()
        }
    }

    /// The indices of the range as `int`s, in order. A reversed range gives
    /// its indices from high to low. Returns `None` where the C++ CHECK fails
    /// because the maximum does not fit in `int`.
    pub fn to_int_vector(&self) -> Option<Vec<i32>> {
        let max = i32::try_from(self.get_max()).ok()?;
        let min = i32::try_from(self.get_min()).ok()?;
        let reversed = self.is_reversed();
        // The length is at most `max`, which fits in `i32`.
        Some(
            (0..self.length())
                .map(|offset| {
                    let offset = offset as i32;
                    if reversed {
                        max - 1 - offset
                    } else {
                        min + offset
                    }
                })
                .collect(),
        )
    }
}

impl fmt::Display for Range {
    /// Formats as `{start,end}`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{{},{}}}", self.start(), self.end())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(start: usize, end: usize) -> Range {
        Range::try_new(start, end).expect("test bounds fit in 32 bits")
    }

    fn check_contains_and_intersects(r1: Range, r2: Range, r3: Range) {
        assert!(r1.intersects(&r1));
        assert!(r1.contains(&r1));
        assert_eq!(r(10, 12), r1.intersect(&r1));
        assert!(!r1.intersects(&r2));
        assert!(!r1.contains(&r2));
        assert!(r1.intersect(&r2).is_empty());
        assert!(!r2.intersects(&r1));
        assert!(!r2.contains(&r1));
        assert!(r2.intersect(&r1).is_empty());
        assert!(r1.intersects(&r3));
        assert!(r3.intersects(&r1));
        assert!(r3.contains(&r1));
        assert!(!r1.contains(&r3));
        assert_eq!(r(10, 12), r1.intersect(&r3));
        assert_eq!(r(10, 12), r3.intersect(&r1));
        assert!(r2.intersects(&r3));
        assert!(r3.intersects(&r2));
        assert!(!r3.contains(&r2));
        assert!(!r2.contains(&r3));
        assert_eq!(r(5, 8), r2.intersect(&r3));
        assert_eq!(r(5, 8), r3.intersect(&r2));
    }

    #[test]
    fn empty_init() {
        let r0 = Range::default();
        assert_eq!(0, r0.start());
        assert_eq!(0, r0.end());
        assert_eq!(0, r0.length());
        assert!(!r0.is_reversed());
        assert!(r0.is_empty());
        assert!(r0.is_valid());
        assert_eq!(0, r0.get_min());
        assert_eq!(0, r0.get_max());
    }

    #[test]
    fn start_end_init() {
        let r0 = r(10, 15);
        assert_eq!(10, r0.start());
        assert_eq!(15, r0.end());
        assert_eq!(5, r0.length());
        assert!(!r0.is_reversed());
        assert!(!r0.is_empty());
        assert!(r0.is_valid());
        assert_eq!(10, r0.get_min());
        assert_eq!(15, r0.get_max());
    }

    #[test]
    fn start_end_reversed_init() {
        let r0 = r(10, 5);
        assert_eq!(10, r0.start());
        assert_eq!(5, r0.end());
        assert_eq!(5, r0.length());
        assert!(r0.is_reversed());
        assert!(!r0.is_empty());
        assert!(r0.is_valid());
        assert_eq!(5, r0.get_min());
        assert_eq!(10, r0.get_max());
    }

    #[test]
    fn position_init() {
        let r0 = Range::at_position(12).expect("fits");
        assert_eq!(12, r0.start());
        assert_eq!(12, r0.end());
        assert_eq!(0, r0.length());
        assert!(!r0.is_reversed());
        assert!(r0.is_empty());
        assert!(r0.is_valid());
        assert_eq!(12, r0.get_min());
        assert_eq!(12, r0.get_max());
    }

    #[test]
    fn construction_out_of_range_is_none() {
        assert_eq!(None, Range::try_new(u32::MAX as usize + 1, 0));
        assert_eq!(None, Range::at_position(u32::MAX as usize + 1));
        let mut r0 = Range::default();
        assert!(!r0.set_start(u32::MAX as usize + 1));
        assert!(!r0.set_end(u32::MAX as usize + 1));
        assert_eq!(Range::default(), r0);
    }

    #[test]
    fn invalid_range() {
        let r0 = Range::invalid_range();
        assert_eq!(0, r0.length());
        assert_eq!(r0.start(), r0.end());
        assert_eq!(r0.get_max(), r0.get_min());
        assert!(!r0.is_reversed());
        assert!(r0.is_empty());
        assert!(!r0.is_valid());
        assert_eq!(r0, Range::invalid_range());
        assert!(r0.equals_ignoring_direction(&Range::invalid_range()));
    }

    #[test]
    fn equality() {
        let r1 = r(10, 4);
        let r2 = r(10, 4);
        let r3 = r(10, 2);
        assert_eq!(r1, r2);
        assert_ne!(r1, r3);
        assert_ne!(r2, r3);
        let r4 = r(11, 4);
        assert_ne!(r1, r4);
        assert_ne!(r2, r4);
        assert_ne!(r3, r4);
        let r5 = r(12, 5);
        assert_ne!(r1, r5);
        assert_ne!(r2, r5);
        assert_ne!(r3, r5);
    }

    #[test]
    fn equals_ignoring_direction() {
        let r1 = r(10, 5);
        let r2 = r(5, 10);
        assert!(r1.equals_ignoring_direction(&r2));
    }

    #[test]
    fn set_start() {
        let mut r0 = r(10, 20);
        assert_eq!(10, r0.start());
        assert_eq!(10, r0.length());
        assert!(r0.set_start(42));
        assert_eq!(42, r0.start());
        assert_eq!(20, r0.end());
        assert_eq!(22, r0.length());
        assert!(r0.is_reversed());
    }

    #[test]
    fn set_end() {
        let mut r0 = r(10, 13);
        assert_eq!(10, r0.start());
        assert_eq!(3, r0.length());
        assert!(r0.set_end(20));
        assert_eq!(10, r0.start());
        assert_eq!(20, r0.end());
        assert_eq!(10, r0.length());
    }

    #[test]
    fn set_start_and_end() {
        let mut r0 = Range::default();
        r0.set_end(5);
        r0.set_start(1);
        assert_eq!(1, r0.start());
        assert_eq!(5, r0.end());
        assert_eq!(4, r0.length());
        assert_eq!(1, r0.get_min());
        assert_eq!(5, r0.get_max());
    }

    #[test]
    fn reversed_range() {
        let r0 = r(10, 5);
        assert_eq!(10, r0.start());
        assert_eq!(5, r0.end());
        assert_eq!(5, r0.length());
        assert!(r0.is_reversed());
        assert!(r0.is_valid());
        assert_eq!(5, r0.get_min());
        assert_eq!(10, r0.get_max());
    }

    #[test]
    fn set_reversed_range() {
        let mut r0 = r(10, 20);
        r0.set_start(25);
        assert_eq!(25, r0.start());
        assert_eq!(20, r0.end());
        assert_eq!(5, r0.length());
        assert!(r0.is_reversed());
        assert!(r0.is_valid());
        r0.set_end(21);
        assert_eq!(25, r0.start());
        assert_eq!(21, r0.end());
        assert_eq!(4, r0.length());
        assert!(r0.is_valid());
        assert_eq!(21, r0.get_min());
        assert_eq!(25, r0.get_max());
    }

    #[test]
    fn match_direction() {
        let mut r0 = r(20, 10);
        assert!(r0.is_reversed());
        assert_eq!(20, r0.start());
        assert_eq!(10, r0.end());
        assert_eq!(10, r0.length());
        assert!(r0.is_valid());
        r0.match_direction(&r(10, 20));
        assert!(!r0.is_reversed());
        assert_eq!(10, r0.start());
        assert_eq!(20, r0.end());
        assert_eq!(10, r0.length());
        assert!(r0.is_valid());
    }

    #[test]
    fn contain_and_intersect() {
        // Contain and intersect.
        check_contains_and_intersects(r(10, 12), r(1, 8), r(5, 12));
        // Contain and intersect, reversed.
        check_contains_and_intersects(r(12, 10), r(8, 1), r(12, 5));
        // Invalid range tests.
        let r1 = r(10, 12);
        let r2 = r(8, 1);
        let invalid = r1.intersect(&r2);
        assert!(!invalid.is_valid());
        assert!(!invalid.contains(&invalid));
        assert!(!invalid.contains(&r1));
        assert!(!invalid.intersects(&invalid));
        assert!(!invalid.intersects(&r1));
        assert!(!r1.contains(&invalid));
        assert!(!r1.intersects(&invalid));
    }

    #[test]
    fn range_operations() {
        let invalid_range = Range::invalid_range();
        let ranges = [
            r(0, 0),
            r(0, 1),
            r(0, 2),
            r(1, 0),
            r(1, 1),
            r(1, 2),
            r(2, 0),
            r(2, 1),
            r(2, 2),
        ];
        // Valid behavior over the same range.
        for range in ranges {
            assert!(range.contains(&range));
            assert!(range.intersects(&range));
        }
        // Valid behavior with an invalid range.
        for range in ranges {
            assert!(!invalid_range.contains(&range));
            assert!(!invalid_range.intersects(&range));
            assert!(!range.contains(&invalid_range));
            assert!(!range.intersects(&invalid_range));
        }
        assert!(!invalid_range.contains(&invalid_range));
        assert!(!invalid_range.intersects(&invalid_range));
        // Contains and Intersects are consistent.
        for range1 in ranges {
            for range2 in ranges {
                if range1.contains(&range2) {
                    assert!(range1.intersects(&range2));
                    assert_eq!(
                        range2.contains(&range1),
                        range1.equals_ignoring_direction(&range2)
                    );
                }
                assert_eq!(range2.intersects(&range1), range1.intersects(&range2));
                assert_eq!(
                    range1.intersect(&range2) != invalid_range,
                    range1.intersects(&range2)
                );
            }
        }
        // Ranges behave the same no matter the direction.
        for range1 in ranges {
            for range2 in ranges {
                let flipped = r(range2.get_max(), range2.get_min());
                assert_eq!(range1.contains(&range2), range1.contains(&flipped));
                assert_eq!(range1.intersects(&range2), range1.intersects(&flipped));
            }
        }
    }

    #[test]
    fn contains_and_intersects() {
        let r1 = r(0, 0);
        let r2 = r(0, 1);
        let r3 = r(1, 2);
        let r4 = r(1, 0);
        let r5 = r(2, 1);
        let r6 = r(0, 2);
        let r7 = r(2, 0);
        let r8 = r(1, 1);
        // Contains handles the open range.
        assert!(r2.contains(&r1));
        assert!(r4.contains(&r1));
        assert!(r3.contains(&r5));
        assert!(r5.contains(&r3));
        // Larger ranges contain smaller ranges.
        for small in [r1, r2, r3, r4, r5] {
            assert!(r6.contains(&small));
            assert!(r7.contains(&small));
        }
        // Intersects handles the open range.
        assert!(r2.intersects(&r1));
        assert!(r4.intersects(&r1));
        // Larger ranges intersect smaller ranges.
        for small in [r1, r2, r3, r4, r5] {
            assert!(r6.intersects(&small));
            assert!(r7.intersects(&small));
        }
        // Adjacent ranges don't overlap.
        assert!(!r2.intersects(&r3));
        assert!(!r5.intersects(&r4));
        // Empty ranges.
        assert!(!r1.contains(&r8));
        assert!(!r2.contains(&r8));
        assert!(r3.contains(&r8));
        assert!(r8.contains(&r8));
        assert!(!r1.intersects(&r8));
        assert!(!r2.intersects(&r8));
        assert!(r3.intersects(&r8));
        assert!(r8.intersects(&r8));
    }

    #[test]
    fn intersect() {
        assert_eq!(r(0, 1).intersect(&r(0, 1)), r(0, 1));
        assert_eq!(r(0, 1).intersect(&r(0, 0)), r(0, 0));
        assert_eq!(r(0, 0).intersect(&r(1, 0)), r(0, 0));
        assert_eq!(r(0, 4).intersect(&r(2, 3)), r(2, 3));
        assert_eq!(r(0, 4).intersect(&r(2, 7)), r(2, 4));
        assert_eq!(r(0, 4).intersect(&r(3, 4)), r(3, 4));
        assert_eq!(r(0, 1).intersect(&r(1, 1)), Range::invalid_range());
        assert_eq!(r(1, 1).intersect(&r(1, 0)), Range::invalid_range());
        assert_eq!(r(0, 1).intersect(&r(1, 2)), Range::invalid_range());
        assert_eq!(r(0, 1).intersect(&r(2, 1)), Range::invalid_range());
        assert_eq!(r(2, 1).intersect(&r(1, 0)), Range::invalid_range());
    }

    #[test]
    fn is_bounded_by() {
        let r1 = r(0, 0);
        let r2 = r(0, 1);
        assert!(r1.is_bounded_by(&r1));
        assert!(!r2.is_bounded_by(&r1));
        let r3 = r(0, 2);
        let r4 = r(2, 2);
        assert!(r4.is_bounded_by(&r3));
        assert!(!r3.is_bounded_by(&r4));
    }

    #[test]
    fn to_string_formats_bounds() {
        let mut range = r(4, 7);
        assert_eq!("{4,7}", range.to_string());
        range = Range::invalid_range();
        assert_eq!(
            format!("{{{},{}}}", range.start(), range.end()),
            range.to_string()
        );
    }

    #[test]
    fn to_int_vector() {
        let range = r(4, 7);
        assert_eq!(Some(vec![4, 5, 6]), range.to_int_vector());
        let reverse_range = r(5, 2);
        assert_eq!(Some(vec![4, 3, 2]), reverse_range.to_int_vector());
        assert_eq!(Some(Vec::new()), r(3, 3).to_int_vector());
        // The maximum must fit in int.
        let big = r(0, i32::MAX as usize + 1);
        assert_eq!(None, big.to_int_vector());
    }
}
