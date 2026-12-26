// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/browser/titled_url_match.{h,cc}`.

use crate::titled_url_node::TitledUrlNode;

/// `std::u16string::npos`: the largest `size_t`, which marks a position that is
/// not found.
const NPOS: usize = usize::MAX;

/// A `[begin, end)` range of a match within a string.
pub type MatchPosition = (usize, usize);

/// The match positions of one string.
pub type MatchPositions = Vec<MatchPosition>;

/// `bookmarks::TitledUrlMatch`: a node that matches a query, and where the
/// matching words are.
///
/// `node` is a reference, not the raw pointer of the C++ code: the node must
/// outlive the match.
#[derive(Clone)]
pub struct TitledUrlMatch<'a> {
    /// The matching node of a query. `None` is the null pointer.
    pub node: Option<&'a dyn TitledUrlNode>,

    /// Location of the matching words in the title of the node.
    pub title_match_positions: MatchPositions,

    /// Location of the matching words in the URL of the node.
    pub url_match_positions: MatchPositions,

    /// Whether there was at least one match in the titles of the ancestors of the
    /// node.
    pub has_ancestor_match: bool,
}

impl Default for TitledUrlMatch<'_> {
    /// `TitledUrlMatch()`: no node, no match positions, and no ancestor match.
    fn default() -> Self {
        Self {
            node: None,
            title_match_positions: Vec::new(),
            url_match_positions: Vec::new(),
            has_ancestor_match: false,
        }
    }
}

impl TitledUrlMatch<'_> {
    /// Extracts and returns the offsets from `match_positions`: the begin and end
    /// of each match, in order.
    pub fn offsets_from_match_positions(match_positions: &MatchPositions) -> Vec<usize> {
        let mut offsets = Vec::new();
        for &(begin, end) in match_positions {
            offsets.push(begin);
            offsets.push(end);
        }
        offsets
    }

    /// Replaces the offsets in `match_positions` with those in `offsets`, and
    /// returns the updated match positions. A match is dropped when its begin or
    /// end is `npos`.
    ///
    /// `offsets` has two values for each match in `match_positions`. The C++
    /// checks this with `DCHECK_EQ`, which is a `debug_assert` here. When there
    /// are fewer values, the loop stops at the last complete pair.
    pub fn replace_offsets_in_match_positions(
        match_positions: &MatchPositions,
        offsets: &[usize],
    ) -> MatchPositions {
        debug_assert_eq!(2 * match_positions.len(), offsets.len());
        let mut new_match_positions = Vec::new();
        for (_, pair) in match_positions.iter().zip(offsets.chunks_exact(2)) {
            if let &[begin, end] = pair {
                if begin != NPOS && end != NPOS {
                    new_match_positions.push((begin, end));
                }
            }
        }
        new_match_positions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_offsets_for_empty_match_positions() {
        let offsets = TitledUrlMatch::offsets_from_match_positions(&MatchPositions::new());
        assert!(offsets.is_empty());
    }

    #[test]
    fn offsets_from_match_positions() {
        let match_positions: MatchPositions = vec![(1, 3), (4, 5), (10, 15)];
        let expected_offsets: Vec<usize> = vec![1, 3, 4, 5, 10, 15];
        let offsets = TitledUrlMatch::offsets_from_match_positions(&match_positions);
        assert_eq!(offsets, expected_offsets);
    }

    #[test]
    fn replace_offsets_in_empty_match_positions() {
        let match_positions =
            TitledUrlMatch::replace_offsets_in_match_positions(&MatchPositions::new(), &Vec::new());
        assert!(match_positions.is_empty());
    }

    #[test]
    fn replace_offsets_in_match_positions() {
        let orig_match_positions: MatchPositions = vec![(1, 3), (4, 5), (10, 15)];
        let offsets: Vec<usize> = vec![0, 2, 3, 4, 9, 14];
        let expected_match_positions: MatchPositions = vec![(0, 2), (3, 4), (9, 14)];
        let match_positions =
            TitledUrlMatch::replace_offsets_in_match_positions(&orig_match_positions, &offsets);
        assert_eq!(match_positions, expected_match_positions);
    }

    #[test]
    fn replace_offsets_removes_items_with_npos_offsets() {
        let orig_match_positions: MatchPositions = vec![(1, 3), (4, 5), (10, 15), (17, 20)];
        let offsets: Vec<usize> = vec![0, NPOS, NPOS, 4, NPOS, NPOS, 17, 20];
        let expected_match_positions: MatchPositions = vec![(17, 20)];
        let match_positions =
            TitledUrlMatch::replace_offsets_in_match_positions(&orig_match_positions, &offsets);
        assert_eq!(match_positions, expected_match_positions);
    }
}
