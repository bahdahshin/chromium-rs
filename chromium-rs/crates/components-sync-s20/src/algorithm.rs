// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/algorithm.h`.

/// `DiffSortedRange`: compares two sorted ranges. Calls `visit` for each item
/// of either range, in order. `visit` gets the item of the left range and the
/// item of the right range. `None` is passed for a side that does not have the
/// item. For each call at least one of the two is `Some`.
///
/// The ranges must be sorted. An item that is in both ranges is visited once,
/// with both sides `Some`.
pub fn diff_sorted_range<A, B, F>(left: &[A], right: &[B], mut visit: F)
where
    A: PartialOrd<B>,
    B: PartialOrd<A>,
    F: FnMut(Option<&A>, Option<&B>),
{
    let mut left_index = 0;
    let mut right_index = 0;
    loop {
        let left_item = left.get(left_index);
        let right_item = right.get(right_index);
        match (left_item, right_item) {
            (None, None) => break,
            (Some(l), None) => {
                visit(Some(l), None);
                left_index += 1;
            }
            (None, Some(r)) => {
                visit(None, Some(r));
                right_index += 1;
            }
            (Some(l), Some(r)) => {
                if l < r {
                    visit(Some(l), None);
                    left_index += 1;
                } else if r < l {
                    visit(None, Some(r));
                    right_index += 1;
                } else {
                    visit(Some(l), Some(r));
                    left_index += 1;
                    right_index += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Collects the visits as pairs, with -1 for a missing side.
    fn results(left: &[i32], right: &[i32]) -> Vec<(i32, i32)> {
        let mut out = Vec::new();
        diff_sorted_range(left, right, |l, r| {
            out.push((l.copied().unwrap_or(-1), r.copied().unwrap_or(-1)));
        });
        out
    }

    #[test]
    fn left_empty() {
        let left: Vec<i32> = vec![];
        let right = vec![1, 2, 3];
        assert_eq!(results(&left, &right), vec![(-1, 1), (-1, 2), (-1, 3)]);
    }

    #[test]
    fn right_empty() {
        let left = vec![1, 2, 3];
        let right: Vec<i32> = vec![];
        assert_eq!(results(&left, &right), vec![(1, -1), (2, -1), (3, -1)]);
    }

    #[test]
    fn ends_with_right() {
        let left = vec![1, 2, 4];
        let right = vec![2, 3, 4, 5];
        assert_eq!(
            results(&left, &right),
            vec![(1, -1), (2, 2), (-1, 3), (4, 4), (-1, 5)]
        );
    }

    #[test]
    fn ends_with_left() {
        let left = vec![2, 4, 5];
        let right = vec![1, 3, 4];
        assert_eq!(
            results(&left, &right),
            vec![(-1, 1), (2, -1), (-1, 3), (4, 4), (5, -1)]
        );
    }
}
