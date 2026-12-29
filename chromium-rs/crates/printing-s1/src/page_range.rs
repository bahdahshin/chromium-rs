// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/page_range.h` and `printing/page_range.cc`.

/// `printing::PageRange`: an inclusive range of page numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PageRange {
    pub from: u32,
    pub to: u32,
}

/// `printing::PageRanges`.
pub type PageRanges = Vec<PageRange>;

impl PageRange {
    /// Any value above the maximum practical page count (enforced by
    /// `PageNumber`) would work, but this one works even where page numbers are
    /// 1-based, and can be increased by one without overflow.
    pub const K_MAX_PAGE: u32 = u32::MAX - 1;

    /// `PageRange::Normalize`: sorts the ranges, and merges the ranges that
    /// overlap or touch, so that the result is in increasing order and does not
    /// overlap.
    pub fn normalize(ranges: &mut PageRanges) {
        if ranges.is_empty() {
            return;
        }
        // Derived ordering compares `from`, then `to`, as `operator<` does.
        ranges.sort();
        let mut merged: PageRanges = Vec::with_capacity(ranges.len());
        for src in ranges.drain(..) {
            match merged.last_mut() {
                // `dst->to + 1` wraps in unsigned arithmetic, as in C++.
                Some(dst) if !(dst.to.wrapping_add(1) < src.from) => {
                    dst.to = dst.to.max(src.to);
                }
                _ => merged.push(src),
            }
        }
        *ranges = merged;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_merge() {
        let mut ranges: PageRanges = vec![
            PageRange { from: 1, to: 3 },
            PageRange { from: 10, to: 12 },
            PageRange { from: 2, to: 5 },
            PageRange { from: 12, to: 13 },
            PageRange { from: 14, to: 14 },
        ];
        PageRange::normalize(&mut ranges);
        assert_eq!(
            ranges,
            vec![PageRange { from: 1, to: 5 }, PageRange { from: 10, to: 14 }]
        );
    }

    #[test]
    fn empty() {
        let mut ranges: PageRanges = Vec::new();
        PageRange::normalize(&mut ranges);
        assert!(ranges.is_empty());
    }

    #[test]
    fn single_entry() {
        let mut ranges: PageRanges = vec![PageRange { from: 1, to: 1 }];
        PageRange::normalize(&mut ranges);
        assert_eq!(ranges, vec![PageRange { from: 1, to: 1 }]);
    }
}
