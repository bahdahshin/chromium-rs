// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/ranges.h` and `ranges.cc`.
//!
//! `Ranges` holds an ordered list of disjoint `[start, end)` intervals. The
//! canonical use is the list of buffered bytes or times of a `<video>` tag.
//!
//! The C++ template takes any endpoint type. Here `T` must be `Copy` and
//! `PartialOrd`, which `i64`, `f64` and `chromium_base::time::TimeDelta` are.

/// Returns `a` if `a` is at least `b`, else `b`. The same as `std::max`, which
/// returns the second argument when the two are equal.
fn max_of<T: Copy + PartialOrd>(a: T, b: T) -> T {
    if a < b {
        b
    } else {
        a
    }
}

/// Returns the smaller of `a` and `b`. The same as `std::min`, which returns
/// the first argument when the two are equal.
fn min_of<T: Copy + PartialOrd>(a: T, b: T) -> T {
    if b < a {
        b
    } else {
        a
    }
}

/// `Ranges<T>`: an ordered list of disjoint `[start, end)` ranges, with
/// overlapping and touching ranges coalesced.
#[derive(Clone, Debug, PartialEq)]
pub struct Ranges<T> {
    /// Disjoint, in increasing order of start.
    ranges: Vec<(T, T)>,
}

impl<T> Default for Ranges<T> {
    /// An empty list of ranges.
    fn default() -> Self {
        Self { ranges: Vec::new() }
    }
}

impl<T: Copy + PartialOrd> Ranges<T> {
    /// Adds `[start, end)`, coalescing overlaps as appropriate. Returns the
    /// number of stored ranges, after coalescing.
    ///
    /// An empty range (`start == end`) is ignored. `start` must be less than
    /// `end` otherwise, which is checked in debug builds only (C++ `DCHECK_LT`).
    pub fn add(&mut self, start: T, end: T) -> usize {
        if start == end {
            // Nothing to be done with empty ranges.
            return self.ranges.len();
        }

        debug_assert!(start < end);
        // Walk along the array of ranges until `start` is no longer larger
        // than the current interval's end.
        let mut i = 0;
        while i < self.ranges.len() && self.ranges[i].1 < start {
            i += 1;
        }

        // Now we know `start` belongs in the i'th slot. If i is the end of the
        // range, append the new range and done.
        if i == self.ranges.len() {
            self.ranges.push((start, end));
            return self.ranges.len();
        }

        // If `end` is less than the i'th start, then [start, end) is a new
        // (non-overlapping) i'th entry pushing everyone else back, and done.
        if end < self.ranges[i].0 {
            self.ranges.insert(i, (start, end));
            return self.ranges.len();
        }

        // Easy cases done. Getting here means there is overlap between
        // [start, end) and the existing ranges.

        // Now: start <= i.second && i.first <= end
        if start < self.ranges[i].0 {
            self.ranges[i].0 = start;
        }
        if self.ranges[i].1 < end {
            self.ranges[i].1 = end;
        }

        // Now: [start, end) is contained in the i'th range, and we'd be done,
        // except for the fact that the newly-extended i'th range might now
        // overlap subsequent ranges. Merge until discontinuities appear. There
        // is no need to test or merge previous ranges, since needing that would
        // mean the original loop went too far.
        while i + 1 < self.ranges.len() && self.ranges[i + 1].0 <= self.ranges[i].1 {
            let next_end = self.ranges[i + 1].1;
            self.ranges[i].1 = max_of(self.ranges[i].1, next_end);
            self.ranges.remove(i + 1);
        }

        self.ranges.len()
    }

    /// The number of disjoint ranges.
    pub fn size(&self) -> usize {
        self.ranges.len()
    }

    /// The start of the `i`'th range (0-based), or `None` if there is no such
    /// range. The C++ code does not check `i`.
    pub fn start(&self, i: usize) -> Option<T> {
        self.ranges.get(i).map(|range| range.0)
    }

    /// The end of the `i`'th range (0-based), or `None` if there is no such
    /// range. The C++ code does not check `i`.
    pub fn end(&self, i: usize) -> Option<T> {
        self.ranges.get(i).map(|range| range.1)
    }

    /// The last range, or `None` if there are no ranges. The C++ code does not
    /// check for an empty list.
    pub fn back(&self) -> Option<&(T, T)> {
        self.ranges.last()
    }

    /// Returns true if `entry` is within `[start, end)` of the `i`'th range.
    /// If there is no such range, the result is false. The C++ code reads
    /// past the end of the list here.
    pub fn contains(&self, i: usize, entry: T) -> bool {
        match self.ranges.get(i) {
            Some(&(start, end)) => start <= entry && end > entry,
            None => false,
        }
    }

    /// Returns true if there are no ranges. The same as `size() == 0`.
    pub fn is_empty(&self) -> bool {
        self.size() == 0
    }

    /// Clears all ranges.
    pub fn clear(&mut self) {
        self.ranges.clear();
    }

    /// Computes the intersection between this list and `other`.
    pub fn intersection_with(&self, other: &Ranges<T>) -> Ranges<T> {
        let mut result = Ranges::default();

        let mut i = 0;
        let mut j = 0;

        while i < self.size() && j < other.size() {
            // The indices are below `size()`, so the lookups are in range.
            let (start_i, end_i) = self.ranges[i];
            let (start_j, end_j) = other.ranges[j];
            let max_start = max_of(start_i, start_j);
            let min_end = min_of(end_i, end_j);

            // Add an intersection range to the result if the ranges overlap.
            if max_start < min_end {
                result.add(max_start, min_end);
            }

            if end_i < end_j {
                i += 1;
            } else {
                j += 1;
            }
        }

        result
    }
}

// The tests are in `ranges_tests.rs`.
#[cfg(test)]
#[path = "ranges_tests.rs"]
mod tests;
