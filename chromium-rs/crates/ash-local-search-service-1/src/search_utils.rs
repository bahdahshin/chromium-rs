// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Scores for prefix and block matching (search_utils.h/.cc).

use crate::shared_structs::Result;

/// Score is non-zero if `query` is a prefix of `text`. No case normalization is
/// done.
pub fn exact_prefix_match_score(query: &[u16], text: &[u16]) -> f32 {
    let query_len = query.len();
    if query_len == 0 {
        return 0.0;
    }

    let text_len = text.len();
    if query_len > text_len {
        return 0.0;
    }

    if text.get(..query_len) == Some(query) {
        return query_len as f32 / text_len as f32;
    }

    0.0
}

/// If the prefix score and the block match score are both below their
/// thresholds, returns zero. Otherwise returns the higher of the two scores,
/// which is in [0,1].
///
/// `block_match` stands in for `BlockMatchScore`, which needs the sequence
/// matcher from string_matching. See [`crate::analyzer::Analyzer::block_match`].
pub fn relevance_coefficient(
    query: &[u16],
    text: &[u16],
    prefix_threshold: f32,
    block_threshold: f32,
    block_match: impl Fn(&[u16], &[u16]) -> f32,
) -> f32 {
    let prefix_score = exact_prefix_match_score(query, text);
    let block_score = block_match(query, text);
    let is_relevant = prefix_score >= prefix_threshold || block_score >= block_threshold;
    if is_relevant {
        prefix_score.max(block_score)
    } else {
        0.0
    }
}

/// Orders results by score, highest first. This is the comparator of
/// `CompareResults`, which is `r1.score > r2.score`.
pub fn compare_results(r1: &Result, r2: &Result) -> bool {
    r1.score > r2.score
}

/// Sorts results by score, highest first. The sort is stable, so results with
/// equal scores keep their order. C++ `std::sort` makes no such promise.
/// `total_cmp` gives a total order even for NaN, which `sort_by` requires to
/// avoid a panic.
pub fn sort_results(results: &mut [Result]) {
    results.sort_by(|a, b| b.score.total_cmp(&a.score));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn prefix_match() {
        // Query is a prefix of text, score is the ratio.
        assert!((exact_prefix_match_score(&utf16("musi"), &utf16("music")) - 0.8).abs() < 0.001);

        // Text is a prefix of query, score is 0.
        assert_eq!(
            exact_prefix_match_score(&utf16("music"), &utf16("musi")),
            0.0
        );

        // Case matters.
        assert_eq!(
            exact_prefix_match_score(&utf16("musi"), &utf16("Music")),
            0.0
        );

        // Query isn't a prefix.
        assert_eq!(
            exact_prefix_match_score(&utf16("wide"), &utf16("wifi")),
            0.0
        );

        // Text is empty.
        assert_eq!(exact_prefix_match_score(&utf16("music"), &utf16("")), 0.0);

        // Query is empty.
        assert_eq!(exact_prefix_match_score(&utf16(""), &utf16("abc")), 0.0);
    }
}
