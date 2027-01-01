// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/platform/web_time_range.h`.
//!
//! The methods `IntersectWith`, `UnionWith`, `Add`, `Contain`, `Nearest` and
//! `Invert` of `WebTimeRanges` are declared in the header and defined in
//! `third_party/blink/renderer/platform/exported/web_time_range.cc`. That file
//! is also in slice `third-party-blink-s7`; its functions are here too, in the
//! same `impl`.

/// A range of time, from `start` up to but not including `end`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WebTimeRange {
    pub start: f64,
    pub end: f64,
}

impl Default for WebTimeRange {
    /// `WebTimeRange() : start(0), end(0)`.
    fn default() -> Self {
        Self::new(0.0, 0.0)
    }
}

impl WebTimeRange {
    /// `WebTimeRange(double s, double e)`.
    pub fn new(start: f64, end: f64) -> Self {
        Self { start, end }
    }

    /// Whether `point` is in the range. The end is not in it.
    pub fn is_point_in_range(&self, point: f64) -> bool {
        self.start <= point && point < self.end
    }

    /// Whether the two ranges overlap, by one of their ends being in the other.
    pub fn is_overlapping_range(&self, range: &WebTimeRange) -> bool {
        self.is_point_in_range(range.start)
            || self.is_point_in_range(range.end)
            || range.is_point_in_range(self.start)
    }

    /// Whether the two ranges touch, so that one ends where the other starts.
    pub fn is_contiguous_with_range(&self, range: &WebTimeRange) -> bool {
        range.start == self.end || range.end == self.start
    }

    /// The smallest range that holds both ranges. `std::min` and `std::max` are
    /// used as in C++: a NaN is not replaced.
    pub fn union_with_overlapping_or_contiguous_range(&self, range: &WebTimeRange) -> WebTimeRange {
        let start = if range.start < self.start {
            range.start
        } else {
            self.start
        };
        let end = if self.end < range.end {
            range.end
        } else {
            self.end
        };
        WebTimeRange { start, end }
    }

    /// Whether this range ends at or before the start of `range`.
    pub fn is_before_range(&self, range: &WebTimeRange) -> bool {
        range.start >= self.end
    }
}

/// A list of `WebTimeRange`, kept sorted by the caller.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WebTimeRanges {
    data: Vec<WebTimeRange>,
}

impl WebTimeRanges {
    /// `WebTimeRanges()`: no range.
    pub fn new() -> Self {
        Self::default()
    }

    /// `explicit WebTimeRanges(size_t size)`: `size` ranges, each `(0, 0)`.
    pub fn with_size(size: usize) -> Self {
        Self {
            data: vec![WebTimeRange::default(); size],
        }
    }

    /// `WebTimeRanges(double start, double end)`: one range.
    pub fn from_range(start: f64, end: f64) -> Self {
        Self {
            data: vec![WebTimeRange::new(start, end)],
        }
    }

    /// The number of ranges.
    pub fn size(&self) -> usize {
        self.data.len()
    }

    /// Whether there is no range.
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// The ranges, in order.
    pub fn iter(&self) -> std::slice::Iter<'_, WebTimeRange> {
        self.data.iter()
    }

    /// `operator[](size_t) const`. Returns `None` when `i` is out of range,
    /// where C++ has no check.
    pub fn get(&self, i: usize) -> Option<&WebTimeRange> {
        self.data.get(i)
    }

    /// `operator[](size_t)`, which is only for Blink (`INSIDE_BLINK`). Returns
    /// `None` when `i` is out of range.
    pub fn get_mut(&mut self, i: usize) -> Option<&mut WebTimeRange> {
        self.data.get_mut(i)
    }

    /// `front()`. `None` when there is no range.
    pub fn front(&self) -> Option<&WebTimeRange> {
        self.data.first()
    }

    /// `back()`. `None` when there is no range.
    pub fn back(&self) -> Option<&WebTimeRange> {
        self.data.last()
    }

    /// `clear()`.
    pub fn clear(&mut self) {
        self.data.clear();
    }
}

impl<'a> IntoIterator for &'a WebTimeRanges {
    type Item = &'a WebTimeRange;
    type IntoIter = std::slice::Iter<'a, WebTimeRange>;

    fn into_iter(self) -> Self::IntoIter {
        self.data.iter()
    }
}

impl WebTimeRanges {
    /// `WebTimeRanges::Add(double start, double end)`. Merges the range with the
    /// ranges it overlaps or touches, and inserts it in place otherwise.
    pub fn add(&mut self, start: f64, end: f64) {
        debug_assert!(start <= end);
        let mut added_range = WebTimeRange::new(start, end);
        // For each present range check if we need to merge with the added range,
        // or insert it in place, when it is completely before a range and not
        // overlapping or contiguous with it.
        let mut overlapping_arc_index: usize = 0;
        while overlapping_arc_index < self.data.len() {
            let current = self.data[overlapping_arc_index];
            if added_range.is_overlapping_range(&current)
                || added_range.is_contiguous_with_range(&current)
            {
                // Merge the added range and that range. The index stays the same,
                // since the next range has moved into its place.
                added_range = added_range.union_with_overlapping_or_contiguous_range(&current);
                self.data.remove(overlapping_arc_index);
                continue;
            }
            if overlapping_arc_index == 0 {
                if let Some(first) = self.data.first() {
                    if added_range.is_before_range(first) {
                        // Completely before the first range, and not contiguous nor
                        // overlapping: it is inserted here.
                        break;
                    }
                }
            } else if let (Some(previous), Some(next)) = (
                self.data.get(overlapping_arc_index - 1),
                self.data.get(overlapping_arc_index),
            ) {
                if previous.is_before_range(&added_range) && added_range.is_before_range(next) {
                    // Exactly after the previous range and before the current one,
                    // overlapping neither. Insert here.
                    break;
                }
            }
            overlapping_arc_index += 1;
        }
        // Now that the range overlaps no other range, it is inserted.
        self.data.insert(overlapping_arc_index, added_range);
    }

    /// `WebTimeRanges::Contain(double time)`: whether a range contains `time`.
    pub fn contain(&self, time: f64) -> bool {
        self.data
            .iter()
            .any(|range| time >= range.start && time <= range.end)
    }

    /// `WebTimeRanges::Invert()`: the ranges that are not in this list, from minus
    /// infinity to plus infinity.
    pub fn invert(&mut self) {
        let mut inverted = WebTimeRanges::new();
        let pos_inf = f64::INFINITY;
        let neg_inf = f64::NEG_INFINITY;
        match (self.data.first(), self.data.last()) {
            (Some(first), Some(last)) => {
                let start = first.start;
                let end = last.end;
                if start != neg_inf {
                    inverted.add(neg_inf, start);
                }
                for pair in self.data.windows(2) {
                    inverted.add(pair[0].end, pair[1].start);
                }
                if end != pos_inf {
                    inverted.add(end, pos_inf);
                }
            }
            _ => inverted.add(neg_inf, pos_inf),
        }
        self.data = inverted.data;
    }

    /// `WebTimeRanges::IntersectWith(const WebTimeRanges& other)`: keeps the
    /// times that are in both lists.
    pub fn intersect_with(&mut self, other: &WebTimeRanges) {
        let mut inverted_other = other.clone();
        inverted_other.invert();
        self.invert();
        self.union_with(&inverted_other);
        self.invert();
    }

    /// `WebTimeRanges::UnionWith(const WebTimeRanges& other)`: adds every range of
    /// `other`.
    pub fn union_with(&mut self, other: &WebTimeRanges) {
        for range in &other.data {
            self.add(range.start, range.end);
        }
    }

    /// `WebTimeRanges::Nearest(new_playback_position, current_playback_position)`.
    /// Returns the position itself when it is in a range, or else the end of the
    /// range that is nearest to it. Ties go to the end that is nearest to the
    /// current position.
    pub fn nearest(&self, new_playback_position: f64, current_playback_position: f64) -> f64 {
        let mut best_match = 0.0;
        let mut best_delta = f64::INFINITY;
        for range in &self.data {
            let start_time = range.start;
            let end_time = range.end;
            if new_playback_position >= start_time && new_playback_position <= end_time {
                return new_playback_position;
            }
            let (delta, match_time) = if new_playback_position < start_time {
                (start_time - new_playback_position, start_time)
            } else {
                (new_playback_position - end_time, end_time)
            };
            if delta < best_delta
                || (delta == best_delta
                    && (current_playback_position - match_time).abs()
                        < (current_playback_position - best_match).abs())
            {
                best_delta = delta;
                best_match = match_time;
            }
        }
        best_match
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn point_is_in_range_up_to_the_end() {
        let range = WebTimeRange::new(1.0, 2.0);
        assert!(range.is_point_in_range(1.0));
        assert!(range.is_point_in_range(1.5));
        assert!(!range.is_point_in_range(2.0));
        assert!(!range.is_point_in_range(0.5));
    }

    #[test]
    fn overlap_and_contiguity() {
        let a = WebTimeRange::new(1.0, 3.0);
        assert!(a.is_overlapping_range(&WebTimeRange::new(2.0, 4.0)));
        assert!(a.is_overlapping_range(&WebTimeRange::new(0.0, 2.0)));
        assert!(a.is_overlapping_range(&WebTimeRange::new(0.0, 5.0)));
        assert!(!a.is_overlapping_range(&WebTimeRange::new(3.0, 4.0)));
        assert!(a.is_contiguous_with_range(&WebTimeRange::new(3.0, 4.0)));
        assert!(a.is_contiguous_with_range(&WebTimeRange::new(0.0, 1.0)));
        assert!(!a.is_contiguous_with_range(&WebTimeRange::new(4.0, 5.0)));
    }

    #[test]
    fn union_and_before() {
        let a = WebTimeRange::new(1.0, 3.0);
        let union = a.union_with_overlapping_or_contiguous_range(&WebTimeRange::new(2.0, 5.0));
        assert_eq!(union, WebTimeRange::new(1.0, 5.0));
        assert!(a.is_before_range(&WebTimeRange::new(3.0, 4.0)));
        assert!(!a.is_before_range(&WebTimeRange::new(2.0, 4.0)));
    }

    #[test]
    fn union_keeps_nan_like_std_min_and_max() {
        let a = WebTimeRange::new(1.0, 3.0);
        let union = a.union_with_overlapping_or_contiguous_range(&WebTimeRange::new(f64::NAN, 2.0));
        // std::min(1.0, NaN) is 1.0 because NaN < 1.0 is false.
        assert_eq!(union.start, 1.0);
        assert_eq!(union.end, 3.0);
    }

    #[test]
    fn default_range_is_zero() {
        assert_eq!(WebTimeRange::default(), WebTimeRange::new(0.0, 0.0));
    }

    #[test]
    fn ranges_constructors_and_accessors() {
        let empty = WebTimeRanges::new();
        assert!(empty.is_empty());
        assert_eq!(empty.size(), 0);
        assert!(empty.front().is_none());
        assert!(empty.back().is_none());

        let sized = WebTimeRanges::with_size(2);
        assert_eq!(sized.size(), 2);
        assert_eq!(sized.get(1), Some(&WebTimeRange::default()));
        assert_eq!(sized.get(2), None);

        let mut one = WebTimeRanges::from_range(1.0, 2.0);
        assert_eq!(one.front(), Some(&WebTimeRange::new(1.0, 2.0)));
        assert_eq!(one.back(), Some(&WebTimeRange::new(1.0, 2.0)));
        if let Some(range) = one.get_mut(0) {
            range.end = 4.0;
        }
        assert_eq!(one.get(0), Some(&WebTimeRange::new(1.0, 4.0)));

        let mut seen = 0;
        for range in &one {
            assert_eq!(range.start, 1.0);
            seen += 1;
        }
        assert_eq!(seen, 1);

        one.clear();
        assert!(one.is_empty());
    }
}

#[cfg(test)]
mod exported_tests {
    use super::*;

    fn ranges(pairs: &[(f64, f64)]) -> WebTimeRanges {
        let mut list = WebTimeRanges::new();
        for &(start, end) in pairs {
            list.add(start, end);
        }
        list
    }

    fn pairs(list: &WebTimeRanges) -> Vec<(f64, f64)> {
        list.iter().map(|range| (range.start, range.end)).collect()
    }

    #[test]
    fn add_keeps_the_ranges_sorted_and_merges_touching_ones() {
        let list = ranges(&[(5.0, 6.0), (1.0, 2.0), (2.0, 3.0), (10.0, 11.0), (0.5, 1.5)]);
        assert_eq!(pairs(&list), vec![(0.5, 3.0), (5.0, 6.0), (10.0, 11.0)]);
    }

    #[test]
    fn add_merges_a_range_that_covers_several() {
        let mut list = ranges(&[(1.0, 2.0), (3.0, 4.0), (5.0, 6.0)]);
        list.add(0.0, 10.0);
        assert_eq!(pairs(&list), vec![(0.0, 10.0)]);
    }

    #[test]
    fn contain_checks_both_ends() {
        let list = ranges(&[(1.0, 2.0), (3.0, 4.0)]);
        assert!(list.contain(1.0));
        assert!(list.contain(2.0));
        assert!(!list.contain(2.5));
        assert!(!list.contain(0.0));
    }

    #[test]
    fn invert_of_nothing_is_everything() {
        let mut list = WebTimeRanges::new();
        list.invert();
        assert_eq!(pairs(&list), vec![(f64::NEG_INFINITY, f64::INFINITY)]);
    }

    #[test]
    fn invert_gives_the_gaps() {
        let mut list = ranges(&[(1.0, 2.0), (3.0, 4.0)]);
        list.invert();
        assert_eq!(
            pairs(&list),
            vec![(f64::NEG_INFINITY, 1.0), (2.0, 3.0), (4.0, f64::INFINITY)]
        );
    }

    #[test]
    fn intersect_keeps_the_common_times() {
        let mut list = ranges(&[(0.0, 5.0)]);
        let other = ranges(&[(3.0, 8.0)]);
        list.intersect_with(&other);
        assert_eq!(pairs(&list), vec![(3.0, 5.0)]);
    }

    #[test]
    fn union_adds_every_range() {
        let mut list = ranges(&[(0.0, 1.0)]);
        list.union_with(&ranges(&[(5.0, 6.0), (0.5, 2.0)]));
        assert_eq!(pairs(&list), vec![(0.0, 2.0), (5.0, 6.0)]);
    }

    #[test]
    fn nearest_is_the_position_inside_a_range() {
        let list = ranges(&[(1.0, 2.0), (5.0, 6.0)]);
        assert_eq!(list.nearest(1.5, 0.0), 1.5);
    }

    #[test]
    fn nearest_is_the_closest_end_otherwise() {
        let list = ranges(&[(1.0, 2.0), (5.0, 6.0)]);
        assert_eq!(list.nearest(3.0, 0.0), 2.0);
        assert_eq!(list.nearest(4.5, 0.0), 5.0);
        // A tie goes to the end nearest to the current position.
        assert_eq!(list.nearest(3.5, 6.0), 5.0);
        assert_eq!(list.nearest(3.5, 0.0), 2.0);
    }

    #[test]
    fn nearest_of_nothing_is_zero() {
        assert_eq!(WebTimeRanges::new().nearest(3.0, 1.0), 0.0);
    }
}
