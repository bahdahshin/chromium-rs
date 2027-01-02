// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/exported/web_time_range.cc`.
//!
//! The header `third_party/blink/public/platform/web_time_range.h` is ported in
//! `third-party-blink-s6`, with `WebTimeRange` and `WebTimeRanges`. The methods
//! of `WebTimeRanges` that change or read the list are defined here, as the
//! trait [`WebTimeRangesOps`]. That crate keeps the list private and has no way
//! to insert or remove, so the list is rebuilt as a `Vec` and written back with
//! `with_size` and `get_mut`. The result is the same list.

use third_party_blink_s6::web_time_range::{WebTimeRange, WebTimeRanges};

/// The methods of `WebTimeRanges` defined in `web_time_range.cc`.
pub trait WebTimeRangesOps {
    /// `Add(double start, double end)`: adds `[start, end)`, merging it with
    /// the ranges that overlap it or touch it. `start <= end` is checked in
    /// debug builds only (`DCHECK_LE`).
    fn add(&mut self, start: f64, end: f64);

    /// `Contain(double time)`: whether `time` is in one of the ranges. The end
    /// of a range is included here, unlike in `WebTimeRange::IsPointInRange`.
    fn contain(&self, time: f64) -> bool;

    /// `Invert()`: replaces the ranges with the gaps between them, from minus to
    /// plus infinity. An empty list becomes one range from minus to plus
    /// infinity.
    fn invert(&mut self);

    /// `IntersectWith(const WebTimeRanges& other)`.
    fn intersect_with(&mut self, other: &WebTimeRanges);

    /// `UnionWith(const WebTimeRanges& other)`: adds each range of `other`.
    fn union_with(&mut self, other: &WebTimeRanges);

    /// `Nearest(double new_playback_position, double current_playback_position)`.
    /// Returns the position in the ranges that is closest to
    /// `new_playback_position`, or `0` when there is no range.
    fn nearest(&self, new_playback_position: f64, current_playback_position: f64) -> f64;
}

/// The list of ranges as a `Vec`, in order.
fn to_vec(ranges: &WebTimeRanges) -> Vec<WebTimeRange> {
    ranges.iter().copied().collect()
}

/// A `WebTimeRanges` with the same ranges as `data`, in order.
fn from_vec(data: &[WebTimeRange]) -> WebTimeRanges {
    let mut ranges = WebTimeRanges::with_size(data.len());
    for (i, range) in data.iter().enumerate() {
        if let Some(slot) = ranges.get_mut(i) {
            *slot = *range;
        }
    }
    ranges
}

/// `WebTimeRanges::Add` on a `Vec`. The index is an unsigned integer in C++,
/// and `idx--` after an erase wraps around. The `wrapping` operations below do
/// the same, and the `++` of the loop brings the index back.
fn add_to_vec(data: &mut Vec<WebTimeRange>, start: f64, end: f64) {
    debug_assert!(start <= end);
    let mut added = WebTimeRange::new(start, end);
    let mut idx: usize = 0;

    // For each present range, merge with the added range if they overlap or
    // touch, or stop when the added range fits in place between two ranges.
    while idx < data.len() {
        let current = match data.get(idx) {
            Some(range) => *range,
            None => break,
        };
        if added.is_overlapping_range(&current) || added.is_contiguous_with_range(&current) {
            added = added.union_with_overlapping_or_contiguous_range(&current);
            data.remove(idx);
            idx = idx.wrapping_sub(1);
        } else if idx == 0 {
            // First index: the added range is completely before the first one,
            // and not contiguous, nor overlapping.
            if let Some(first) = data.first() {
                if added.is_before_range(first) {
                    break;
                }
            }
        } else {
            let previous = data.get(idx - 1).copied();
            if let Some(previous) = previous {
                // The added range is after the previous one and before the
                // current one, without overlapping either.
                if previous.is_before_range(&added) && added.is_before_range(&current) {
                    break;
                }
            }
        }
        idx = idx.wrapping_add(1);
    }

    // Now that the added range overlaps no range, insert it.
    data.insert(idx.min(data.len()), added);
}

/// `WebTimeRanges::Invert` on a `Vec`.
fn invert_vec(data: &[WebTimeRange]) -> Vec<WebTimeRange> {
    let mut inverted = Vec::new();
    let pos_inf = f64::INFINITY;
    let neg_inf = f64::NEG_INFINITY;

    match (data.first(), data.last()) {
        (Some(first), Some(last)) => {
            let start = first.start;
            if start != neg_inf {
                add_to_vec(&mut inverted, neg_inf, start);
            }
            for pair in data.windows(2) {
                if let [curr, next] = pair {
                    add_to_vec(&mut inverted, curr.end, next.start);
                }
            }
            let end = last.end;
            if end != pos_inf {
                add_to_vec(&mut inverted, end, pos_inf);
            }
        }
        _ => add_to_vec(&mut inverted, neg_inf, pos_inf),
    }
    inverted
}

impl WebTimeRangesOps for WebTimeRanges {
    fn add(&mut self, start: f64, end: f64) {
        let mut data = to_vec(self);
        add_to_vec(&mut data, start, end);
        *self = from_vec(&data);
    }

    fn contain(&self, time: f64) -> bool {
        self.iter()
            .any(|range| time >= range.start && time <= range.end)
    }

    fn invert(&mut self) {
        let inverted = invert_vec(&to_vec(self));
        *self = from_vec(&inverted);
    }

    fn intersect_with(&mut self, other: &WebTimeRanges) {
        let mut inverted_other = other.clone();
        inverted_other.invert();

        self.invert();
        self.union_with(&inverted_other);
        self.invert();
    }

    fn union_with(&mut self, other: &WebTimeRanges) {
        for range in other.iter() {
            self.add(range.start, range.end);
        }
    }

    fn nearest(&self, new_playback_position: f64, current_playback_position: f64) -> f64 {
        let mut best_match = 0.0;
        let mut best_delta = f64::INFINITY;
        for range in self.iter() {
            let start_time = range.start;
            let end_time = range.end;
            if new_playback_position >= start_time && new_playback_position <= end_time {
                return new_playback_position;
            }

            let (delta, matched) = if new_playback_position < start_time {
                (start_time - new_playback_position, start_time)
            } else {
                (new_playback_position - end_time, end_time)
            };

            if delta < best_delta
                || (delta == best_delta
                    && (current_playback_position - matched).abs()
                        < (current_playback_position - best_match).abs())
            {
                best_delta = delta;
                best_match = matched;
            }
        }
        best_match
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranges(values: &[(f64, f64)]) -> WebTimeRanges {
        let mut out = WebTimeRanges::new();
        for &(start, end) in values {
            out.add(start, end);
        }
        out
    }

    fn pairs(ranges: &WebTimeRanges) -> Vec<(f64, f64)> {
        ranges.iter().map(|r| (r.start, r.end)).collect()
    }

    #[test]
    fn add_keeps_disjoint_ranges_in_order() {
        let mut r = ranges(&[(1.0, 2.0)]);
        r.add(3.0, 4.0);
        assert_eq!(pairs(&r), vec![(1.0, 2.0), (3.0, 4.0)]);
    }

    #[test]
    fn add_merges_touching_ranges() {
        let mut r = ranges(&[(1.0, 2.0)]);
        r.add(0.0, 1.0);
        assert_eq!(pairs(&r), vec![(0.0, 2.0)]);
    }

    #[test]
    fn add_inserts_between_two_ranges() {
        let mut r = ranges(&[(0.0, 1.0), (5.0, 6.0)]);
        r.add(2.0, 3.0);
        assert_eq!(pairs(&r), vec![(0.0, 1.0), (2.0, 3.0), (5.0, 6.0)]);
    }

    #[test]
    fn add_merges_across_several_ranges() {
        let mut r = ranges(&[(0.0, 1.0), (2.0, 3.0), (5.0, 6.0)]);
        r.add(0.5, 5.5);
        assert_eq!(pairs(&r), vec![(0.0, 6.0)]);
    }

    #[test]
    fn contain_includes_the_end() {
        let r = ranges(&[(1.0, 2.0)]);
        assert!(r.contain(1.0));
        assert!(r.contain(2.0));
        assert!(!r.contain(0.5));
        assert!(!r.contain(2.5));
    }

    #[test]
    fn invert_of_empty_is_everything() {
        let mut r = WebTimeRanges::new();
        r.invert();
        assert_eq!(pairs(&r), vec![(f64::NEG_INFINITY, f64::INFINITY)]);
    }

    #[test]
    fn invert_gives_the_gaps() {
        let mut r = ranges(&[(1.0, 2.0), (3.0, 4.0)]);
        r.invert();
        assert_eq!(
            pairs(&r),
            vec![(f64::NEG_INFINITY, 1.0), (2.0, 3.0), (4.0, f64::INFINITY)]
        );
    }

    #[test]
    fn union_with_adds_each_range() {
        let mut r = ranges(&[(0.0, 1.0)]);
        let other = ranges(&[(1.0, 2.0), (4.0, 5.0)]);
        r.union_with(&other);
        assert_eq!(pairs(&r), vec![(0.0, 2.0), (4.0, 5.0)]);
    }

    #[test]
    fn intersect_with_keeps_the_common_part() {
        let mut r = ranges(&[(1.0, 5.0)]);
        let other = ranges(&[(3.0, 8.0)]);
        r.intersect_with(&other);
        assert_eq!(pairs(&r), vec![(3.0, 5.0)]);
    }

    #[test]
    fn nearest_inside_a_range_is_the_position() {
        let r = ranges(&[(1.0, 2.0)]);
        assert_eq!(r.nearest(1.5, 0.0), 1.5);
    }

    #[test]
    fn nearest_without_ranges_is_zero() {
        let r = WebTimeRanges::new();
        assert_eq!(r.nearest(3.0, 3.0), 0.0);
    }

    #[test]
    fn nearest_picks_the_closest_end() {
        let r = ranges(&[(1.0, 2.0), (5.0, 6.0)]);
        assert_eq!(r.nearest(3.0, 0.0), 2.0);
        assert_eq!(r.nearest(4.0, 0.0), 5.0);
    }

    #[test]
    fn nearest_breaks_ties_by_the_current_position() {
        let r = ranges(&[(1.0, 2.0), (5.0, 6.0)]);
        // Both ranges are 1.5 away from 3.5.
        assert_eq!(r.nearest(3.5, 4.5), 5.0);
        assert_eq!(r.nearest(3.5, 0.0), 2.0);
    }
}
