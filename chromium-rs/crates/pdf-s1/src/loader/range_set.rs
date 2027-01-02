// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/loader/range_set.{h,cc}`: a set of ranges with the usual set
//! operations. Overlapping and touching ranges are merged.
//!
//! The C++ overloads of `Contains`, `Intersects`, `Union`, `Intersect`,
//! `Subtract` and `Xor` are separate methods here, with a suffix for the
//! argument: `_range` for a `gfx::Range`, `_set` for another `RangeSet`.
//! `Contains(uint32_t)` is `contains_point`.
//!
//! Where C++ passes a set to itself (`Union(*this)`, `Subtract(*this)`,
//! `Xor(*this)`), the Rust caller clones the set first. The result is the same.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::Bound::{Excluded, Unbounded};

use ui_gfx_s1::range::Range;

/// Builds a range from two bounds that fit in 32 bits. The C++ `gfx::Range`
/// holds `uint32_t` bounds, so the bounds here never need more than that.
fn range_of(start: usize, end: usize) -> Range {
    Range::try_new(start, end).unwrap_or_else(Range::invalid_range)
}

/// `FixDirection()`: a reversed range becomes the half-open range over the
/// same indices. The arithmetic wraps at 32 bits, as in the C++.
fn fix_direction(range: &Range) -> Range {
    if !range.is_valid() || !range.is_reversed() {
        return *range;
    }
    // The bounds fit in `u32` because the range is valid.
    let start = (range.end() as u32).wrapping_add(1);
    let end = (range.start() as u32).wrapping_add(1);
    range_of(start as usize, end as usize)
}

/// `ranges_.insert(range)` of a `std::set` ordered by start: if a range with
/// the same start is stored already, the new one is not inserted.
fn insert_unique(ranges: &mut BTreeMap<usize, Range>, range: Range) {
    ranges.entry(range.start()).or_insert(range);
}

/// A set of non-overlapping, non-touching ranges.
///
/// The ranges are stored by their start, as the C++ `std::set` with
/// `range_compare`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RangeSet {
    ranges: BTreeMap<usize, Range>,
}

impl RangeSet {
    /// An empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// `RangeSet(const gfx::Range&)`: a set with one range, or none if the
    /// range is empty.
    pub fn from_range(range: &Range) -> Self {
        let mut set = Self::new();
        set.union_range(range);
        set
    }

    /// The last range whose start is at or before `key`.
    fn pred_at(&self, key: usize) -> Option<Range> {
        self.ranges.range(..=key).next_back().map(|(_, r)| *r)
    }

    /// The start of the first range whose start is after `key`.
    fn first_start_after(&self, key: usize) -> Option<usize> {
        self.ranges
            .range((Excluded(key), Unbounded))
            .next()
            .map(|(k, _)| *k)
    }

    /// The ranges that the C++ loops visit for a range that starts at
    /// `first` and ends at `end_key`. `check` is the start that the C++
    /// compares with the end of the range before it, which is the start of
    /// the range itself in most callers.
    ///
    /// The result holds the ranges whose start is at or before `end_key`,
    /// beginning with the last range that starts at or before `first`, when
    /// it ends at or after `check`.
    fn visited(&self, first: usize, check: usize, end_key: usize) -> Vec<Range> {
        let mut start = match self.pred_at(first) {
            Some(pred) => Some(pred.start()),
            None => self.first_start_after(first),
        };
        if let Some(key) = start {
            if self.ranges.get(&key).is_some_and(|r| r.end() < check) {
                start = self.first_start_after(key);
            }
        }
        let Some(lo) = start else {
            return Vec::new();
        };
        self.ranges
            .range(lo..)
            .take_while(|(key, _)| **key <= end_key)
            .map(|(_, r)| *r)
            .collect()
    }

    /// True if `point` is in one of the ranges. The point `u32::MAX` is never
    /// in a range, because `gfx::Range` is half-open.
    pub fn contains_point(&self, point: u32) -> bool {
        if point == u32::MAX {
            return false;
        }
        self.contains_range(&range_of(point as usize, point as usize + 1))
    }

    /// True if one stored range covers all of `range`. An empty range is
    /// never contained.
    pub fn contains_range(&self, range: &Range) -> bool {
        if range.is_empty() {
            return false;
        }
        let fixed = fix_direction(range);
        match self.pred_at(fixed.start()) {
            Some(pred) => pred.end() >= fixed.end(),
            None => false,
        }
    }

    /// True if every range of `set` is covered by this set.
    pub fn contains_set(&self, set: &RangeSet) -> bool {
        set.ranges().all(|range| self.contains_range(range))
    }

    /// True if `range` shares at least one index with a stored range.
    pub fn intersects_range(&self, range: &Range) -> bool {
        if self.is_empty() || range.is_empty() {
            return false;
        }
        let fixed = fix_direction(range);
        self.visited(fixed.start(), range.start(), fixed.end())
            .iter()
            .any(|it| fixed.end() > it.start() && fixed.start() < it.end())
    }

    /// True if some range of `set` intersects this set.
    pub fn intersects_set(&self, set: &RangeSet) -> bool {
        set.ranges().any(|range| self.intersects_range(range))
    }

    /// Adds `range`, merging it with the stored ranges it touches. An empty
    /// range changes nothing.
    pub fn union_range(&mut self, range: &Range) {
        if range.is_empty() {
            return;
        }
        let fixed = fix_direction(range);
        if self.is_empty() {
            insert_unique(&mut self.ranges, fixed);
            return;
        }
        let found = self.visited(fixed.start(), fixed.start(), fixed.end());
        let (Some(first), Some(last)) = (found.first(), found.last()) else {
            insert_unique(&mut self.ranges, fixed);
            return;
        };
        let new_start = first.start().min(fixed.start());
        let new_end = last.end().max(fixed.end());
        for it in &found {
            self.ranges.remove(&it.start());
        }
        insert_unique(&mut self.ranges, range_of(new_start, new_end));
    }

    /// Adds every range of `set`.
    pub fn union_set(&mut self, set: &RangeSet) {
        for range in set.ranges() {
            self.union_range(range);
        }
    }

    /// Keeps only the indices that are also in `range`.
    pub fn intersect_range(&mut self, range: &Range) {
        self.intersect_set(&RangeSet::from_range(range));
    }

    /// Keeps only the indices that are in both sets.
    pub fn intersect_set(&mut self, set: &RangeSet) {
        if self.is_empty() {
            return;
        }
        let mut new_ranges = BTreeMap::new();
        for range in set.ranges() {
            for it in self.visited(range.start(), range.start(), range.end()) {
                let new_range = range.intersect(&it);
                if !new_range.is_empty() {
                    insert_unique(&mut new_ranges, new_range);
                }
            }
        }
        self.ranges = new_ranges;
    }

    /// Removes the indices of `range`.
    pub fn subtract_range(&mut self, range: &Range) {
        if range.is_empty() || self.is_empty() {
            return;
        }
        let fixed = fix_direction(range);
        let found = self.visited(fixed.start(), fixed.start(), fixed.end());
        if found.is_empty() {
            return;
        }
        let mut new_ranges = Vec::new();
        for it in &found {
            let left = range_of(it.start(), it.end().min(fixed.start()));
            let right = range_of(it.start().max(fixed.end()), it.end());
            if !left.is_empty() && !left.is_reversed() {
                new_ranges.push(left);
            }
            if !right.is_empty() && !right.is_reversed() && right != left {
                new_ranges.push(right);
            }
        }
        for it in &found {
            self.ranges.remove(&it.start());
        }
        for range in new_ranges {
            insert_unique(&mut self.ranges, range);
        }
    }

    /// Removes the indices of every range of `set`.
    pub fn subtract_set(&mut self, set: &RangeSet) {
        for range in set.ranges() {
            self.subtract_range(range);
        }
    }

    /// Flips the membership of the indices of `range`.
    pub fn xor_range(&mut self, range: &Range) {
        self.xor_set(&RangeSet::from_range(range));
    }

    /// Flips the membership of the indices of `set`.
    pub fn xor_set(&mut self, set: &RangeSet) {
        let mut tmp = self.clone();
        tmp.intersect_set(set);
        self.union_set(set);
        self.subtract_set(&tmp);
    }

    /// True if no range is stored.
    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    /// Removes all ranges.
    pub fn clear(&mut self) {
        self.ranges.clear();
    }

    /// The number of stored ranges.
    pub fn size(&self) -> usize {
        self.ranges.len()
    }

    /// The stored ranges, in order of their start.
    pub fn ranges(&self) -> impl Iterator<Item = &Range> {
        self.ranges.values()
    }

    /// The first range, or `None` if the set is empty.
    pub fn first(&self) -> Option<Range> {
        self.ranges.values().next().copied()
    }

    /// The last range, or `None` if the set is empty.
    pub fn last(&self) -> Option<Range> {
        self.ranges.values().next_back().copied()
    }
}

/// `operator<<`, and `ToString()`: `{[start,end)[start,end)}`.
impl fmt::Display for RangeSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{")?;
        for range in self.ranges() {
            write!(f, "[{},{})", range.start(), range.end())?;
        }
        write!(f, "}}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(start: usize, end: usize) -> Range {
        Range::try_new(start, end).expect("test bounds fit in 32 bits")
    }

    #[test]
    fn union() {
        {
            let mut range_set = RangeSet::new();
            assert_eq!("{}", range_set.to_string());
            range_set.union_range(&r(50, 100));
            assert_eq!("{[50,100)}", range_set.to_string());
            range_set.union_range(&r(80, 150));
            assert_eq!("{[50,150)}", range_set.to_string());
            range_set.union_range(&r(0, 70));
            assert_eq!("{[0,150)}", range_set.to_string());
            range_set.union_range(&r(70, 120));
            assert_eq!("{[0,150)}", range_set.to_string());
            range_set.union_range(&r(200, 150));
            assert_eq!("{[0,150)[151,201)}", range_set.to_string());
            range_set.union_range(&r(150, 151));
            assert_eq!("{[0,201)}", range_set.to_string());
            range_set.union_range(&r(0, 300));
            assert_eq!("{[0,300)}", range_set.to_string());
            range_set.union_range(&r(500, 600));
            assert_eq!("{[0,300)[500,600)}", range_set.to_string());
        }
        {
            let mut range_set_1 = RangeSet::new();
            range_set_1.union_range(&r(0, 10));
            range_set_1.union_range(&r(20, 30));
            range_set_1.union_range(&r(40, 50));
            assert_eq!("{[0,10)[20,30)[40,50)}", range_set_1.to_string());
            let copy = range_set_1.clone();
            range_set_1.union_set(&copy);
            assert_eq!("{[0,10)[20,30)[40,50)}", range_set_1.to_string());
            let mut range_set_2 = RangeSet::new();
            range_set_2.union_range(&r(10, 20));
            range_set_2.union_range(&r(30, 40));
            range_set_2.union_range(&r(50, 60));
            assert_eq!("{[10,20)[30,40)[50,60)}", range_set_2.to_string());
            range_set_1.union_set(&range_set_2);
            assert_eq!("{[0,60)}", range_set_1.to_string());
            assert_eq!(RangeSet::from_range(&r(0, 60)), range_set_1);
        }
    }

    fn sample() -> RangeSet {
        let mut range_set = RangeSet::new();
        range_set.union_range(&r(10, 20));
        range_set.union_range(&r(30, 40));
        range_set.union_range(&r(50, 60));
        range_set
    }

    #[test]
    fn contains() {
        let range_set = sample();
        assert!(range_set.contains_set(&range_set));
        {
            assert!(!range_set.contains_point(9));
            assert!(!range_set.contains_point(29));
            assert!(!range_set.contains_point(49));
            assert!(range_set.contains_point(10));
            assert!(range_set.contains_point(30));
            assert!(range_set.contains_point(50));
            assert!(range_set.contains_point(15));
            assert!(range_set.contains_point(35));
            assert!(range_set.contains_point(55));
            assert!(range_set.contains_point(19));
            assert!(range_set.contains_point(39));
            assert!(range_set.contains_point(59));
            assert!(!range_set.contains_point(20));
            assert!(!range_set.contains_point(40));
            assert!(!range_set.contains_point(60));
        }
        {
            assert!(!range_set.contains_range(&r(0, 10)));
            assert!(!range_set.contains_range(&r(20, 30)));
            assert!(!range_set.contains_range(&r(40, 50)));
            assert!(!range_set.contains_range(&r(5, 15)));
            assert!(!range_set.contains_range(&r(25, 35)));
            assert!(!range_set.contains_range(&r(45, 55)));
            assert!(range_set.contains_range(&r(10, 15)));
            assert!(range_set.contains_range(&r(30, 35)));
            assert!(range_set.contains_range(&r(50, 55)));
            assert!(range_set.contains_range(&r(15, 20)));
            assert!(range_set.contains_range(&r(35, 40)));
            assert!(range_set.contains_range(&r(55, 60)));
            assert!(range_set.contains_range(&r(10, 20)));
            assert!(range_set.contains_range(&r(30, 40)));
            assert!(range_set.contains_range(&r(50, 60)));
            assert!(!range_set.contains_range(&r(15, 25)));
            assert!(!range_set.contains_range(&r(35, 45)));
            assert!(!range_set.contains_range(&r(55, 65)));
            assert!(!range_set.contains_range(&r(20, 25)));
            assert!(!range_set.contains_range(&r(40, 45)));
            assert!(!range_set.contains_range(&r(60, 65)));
            assert!(!range_set.contains_range(&r(0, 100)));
        }
        {
            let mut range_set_2 = range_set.clone();
            assert!(range_set_2.contains_set(&range_set));
            range_set_2.union_range(&r(100, 200));
            assert!(range_set_2.contains_set(&range_set));
            assert!(!range_set.contains_set(&range_set_2));
        }
    }

    #[test]
    fn intersects() {
        let range_set = sample();
        assert!(range_set.intersects_set(&range_set));
        {
            assert!(!range_set.intersects_range(&r(0, 10)));
            assert!(!range_set.intersects_range(&r(20, 30)));
            assert!(!range_set.intersects_range(&r(40, 50)));
            assert!(range_set.intersects_range(&r(5, 15)));
            assert!(range_set.intersects_range(&r(25, 35)));
            assert!(range_set.intersects_range(&r(45, 55)));
            assert!(range_set.intersects_range(&r(10, 15)));
            assert!(range_set.intersects_range(&r(30, 35)));
            assert!(range_set.intersects_range(&r(50, 55)));
            assert!(range_set.intersects_range(&r(15, 20)));
            assert!(range_set.intersects_range(&r(35, 40)));
            assert!(range_set.intersects_range(&r(55, 60)));
            assert!(range_set.intersects_range(&r(10, 20)));
            assert!(range_set.intersects_range(&r(30, 40)));
            assert!(range_set.intersects_range(&r(50, 60)));
            assert!(range_set.intersects_range(&r(15, 25)));
            assert!(range_set.intersects_range(&r(35, 45)));
            assert!(range_set.intersects_range(&r(55, 65)));
            assert!(!range_set.intersects_range(&r(20, 25)));
            assert!(!range_set.intersects_range(&r(40, 45)));
            assert!(!range_set.intersects_range(&r(60, 65)));
            assert!(range_set.intersects_range(&r(0, 100)));
        }
        {
            let mut range_set_2 = RangeSet::new();
            range_set_2.union_range(&r(5, 15));
            range_set_2.union_range(&r(25, 35));
            range_set_2.union_range(&r(45, 55));
            assert!(range_set_2.intersects_set(&range_set));
        }
        {
            let mut range_set_2 = RangeSet::new();
            range_set_2.union_range(&r(5, 10));
            range_set_2.union_range(&r(25, 30));
            range_set_2.union_range(&r(45, 50));
            assert!(!range_set_2.intersects_set(&range_set));
        }
    }

    #[test]
    fn intersect() {
        {
            let mut range_set = sample();
            assert_eq!("{[10,20)[30,40)[50,60)}", range_set.to_string());
            let copy = range_set.clone();
            range_set.intersect_set(&copy);
            assert_eq!("{[10,20)[30,40)[50,60)}", range_set.to_string());
            range_set.intersect_range(&r(0, 100));
            assert_eq!("{[10,20)[30,40)[50,60)}", range_set.to_string());
            range_set.intersect_range(&r(0, 55));
            assert_eq!("{[10,20)[30,40)[50,55)}", range_set.to_string());
            range_set.intersect_range(&r(15, 100));
            assert_eq!("{[15,20)[30,40)[50,55)}", range_set.to_string());
            range_set.intersect_range(&r(17, 53));
            assert_eq!("{[17,20)[30,40)[50,53)}", range_set.to_string());
            range_set.intersect_range(&r(19, 45));
            assert_eq!("{[19,20)[30,40)}", range_set.to_string());
            range_set.intersect_range(&r(30, 45));
            assert_eq!("{[30,40)}", range_set.to_string());
            range_set.intersect_range(&r(35, 40));
            assert_eq!("{[35,40)}", range_set.to_string());
            range_set.intersect_range(&r(35, 35));
            assert!(range_set.is_empty());
        }
        {
            let mut range_set = sample();
            let mut range_set_2 = RangeSet::new();
            range_set_2.union_range(&r(12, 17));
            range_set_2.union_range(&r(25, 35));
            range_set_2.union_range(&r(39, 55));
            range_set_2.union_range(&r(59, 100));
            range_set.intersect_set(&range_set_2);
            assert_eq!(
                "{[12,17)[30,35)[39,40)[50,55)[59,60)}",
                range_set.to_string()
            );
        }
    }

    #[test]
    fn subtract() {
        {
            let mut range_set = sample();
            assert_eq!("{[10,20)[30,40)[50,60)}", range_set.to_string());
            range_set.subtract_range(&r(35, 35));
            assert_eq!("{[10,20)[30,40)[50,60)}", range_set.to_string());
            range_set.subtract_range(&r(0, 5));
            assert_eq!("{[10,20)[30,40)[50,60)}", range_set.to_string());
            range_set.subtract_range(&r(70, 80));
            assert_eq!("{[10,20)[30,40)[50,60)}", range_set.to_string());
            range_set.subtract_range(&r(35, 39));
            assert_eq!("{[10,20)[30,35)[39,40)[50,60)}", range_set.to_string());
            range_set.subtract_range(&r(15, 32));
            assert_eq!("{[10,15)[32,35)[39,40)[50,60)}", range_set.to_string());
            range_set.subtract_range(&r(15, 55));
            assert_eq!("{[10,15)[55,60)}", range_set.to_string());
            range_set.subtract_range(&r(0, 100));
            assert_eq!("{}", range_set.to_string());
        }
        {
            let mut range_set = sample();
            let copy = range_set.clone();
            range_set.subtract_set(&copy);
            assert_eq!("{}", range_set.to_string());
        }
        {
            let mut range_set = sample();
            let mut range_set_2 = RangeSet::new();
            range_set_2.union_range(&r(12, 17));
            range_set_2.union_range(&r(25, 35));
            range_set_2.union_range(&r(39, 55));
            range_set_2.union_range(&r(59, 100));
            range_set.subtract_set(&range_set_2);
            assert_eq!("{[10,12)[17,20)[35,39)[55,59)}", range_set.to_string());
        }
    }

    #[test]
    fn xor() {
        {
            let mut range_set = sample();
            let copy = range_set.clone();
            range_set.xor_set(&copy);
            assert_eq!("{}", range_set.to_string());
        }
        {
            let mut range_set = sample();
            let mut range_set_2 = RangeSet::new();
            range_set_2.union_range(&r(12, 17));
            range_set_2.union_range(&r(25, 35));
            range_set_2.union_range(&r(39, 55));
            range_set_2.union_range(&r(59, 100));
            range_set.xor_set(&range_set_2);
            assert_eq!(
                "{[10,12)[17,20)[25,30)[35,39)[40,50)[55,59)[60,100)}",
                range_set.to_string()
            );
        }
    }

    #[test]
    fn operations_on_empty_set() {
        let mut range_set = RangeSet::new();
        range_set.intersect_range(&r(10, 20));
        assert!(!range_set.intersects_range(&r(10, 20)));
        range_set.subtract_range(&r(10, 20));
        range_set.xor_range(&r(30, 40));
        range_set.union_range(&r(10, 20));
        assert_eq!("{[10,20)[30,40)}", range_set.to_string());
    }

    #[test]
    fn contains_maximum_point() {
        let max = u32::MAX;
        let mut range_set = RangeSet::new();
        assert!(!range_set.contains_point(max));
        range_set.union_range(&r(10, 20));
        assert!(!range_set.contains_point(max));
        // gfx::Range is half-open, so no range can contain the maximum point,
        // but asking about it must not overflow.
        range_set.union_range(&r(max as usize - 2, max as usize));
        assert!(range_set.contains_point(max - 2));
        assert!(range_set.contains_point(max - 1));
        assert!(!range_set.contains_point(max));
    }

    #[test]
    fn union_with_offsets_above_int_max() {
        let max = u32::MAX as usize;
        let above_int_max = 1usize << 31;
        let mut range_set = RangeSet::new();
        range_set.union_range(&r(above_int_max, above_int_max + 10));
        range_set.union_range(&r(above_int_max + 5, max));
        assert_eq!(1, range_set.size());
        assert_eq!(Some(r(above_int_max, max)), range_set.first());
    }

    #[test]
    fn fix_direction_turns_reversed_range_around() {
        // A reversed range (5, 3) covers the same indices as (4, 6).
        assert_eq!(r(4, 6), fix_direction(&r(5, 3)));
        assert_eq!(r(0, 10), fix_direction(&r(0, 10)));
        assert_eq!(
            Range::invalid_range(),
            fix_direction(&Range::invalid_range())
        );
    }
}
