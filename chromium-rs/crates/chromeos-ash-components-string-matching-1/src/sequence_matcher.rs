// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/string_matching/sequence_matcher.{h,cc}`.
//!
//! Inspired by Python's `difflib.SequenceMatcher`.

use std::collections::{HashMap, VecDeque};

/// Penalty for each matching block beyond the first one.
pub const NUM_MATCHING_BLOCKS_PENALTY: f64 = 0.1;
/// Whether text-length agnosticism is applied when no argument says otherwise.
pub const USE_TEXT_LENGTH_AGNOSTICISM: bool = false;

// The maximum recognized text size with text-length agnosticism.
const TEXT_AGNOSTICISM_SIZE: i32 = 9;

// The C++ fills `char_to_positions_` with `char`. A `char16_t` is converted
// to `char` and so keeps only its low byte. That key is kept here.
fn position_key(unit: u16) -> u8 {
    (unit & 0xFF) as u8
}

/// Orders matches by their position in the first string.
fn compare_matches(m1: &Match, m2: &Match) -> std::cmp::Ordering {
    m1.pos_first_string.cmp(&m2.pos_first_string)
}

/// A common substring of the two strings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Match {
    /// Starting position of the common substring in the first string.
    pub pos_first_string: i32,
    /// Starting position of the common substring in the second string.
    pub pos_second_string: i32,
    /// Length of the common substring.
    pub length: i32,
}

impl Match {
    pub fn new(pos_first: i32, pos_second: i32, length: i32) -> Self {
        Self {
            pos_first_string: pos_first,
            pos_second_string: pos_second,
            length,
        }
    }
}

/// Calculates the similarity of two strings. The first string is the query
/// and the second is the text.
pub struct SequenceMatcher {
    first_string: Vec<u16>,
    second_string: Vec<u16>,
    // Penalty for too many small matching blocks. Zero means no penalty.
    num_matching_blocks_penalty: f64,
    block_matching_ratio: f64,
    matching_blocks: Vec<Match>,
    // For each key, the positions in `second_string` where it occurs.
    char_to_positions: HashMap<u8, Vec<i32>>,
    // The latest row of the dynamic programming table.
    dp_common_string: Vec<i32>,
}

impl SequenceMatcher {
    pub fn new(
        first_string: &[u16],
        second_string: &[u16],
        num_matching_blocks_penalty: f64,
    ) -> Self {
        let mut block_matching_ratio = -1.0;
        if first_string.is_empty() && second_string.is_empty() {
            block_matching_ratio = 0.0;
        }

        let mut char_to_positions: HashMap<u8, Vec<i32>> = HashMap::new();
        for (i, &unit) in second_string.iter().enumerate() {
            char_to_positions
                .entry(position_key(unit))
                .or_default()
                .push(i as i32);
        }

        Self {
            first_string: first_string.to_vec(),
            second_string: second_string.to_vec(),
            num_matching_blocks_penalty,
            block_matching_ratio,
            matching_blocks: Vec::new(),
            char_to_positions,
            dp_common_string: vec![0; second_string.len() + 1],
        }
    }

    /// Finds the longest common substring of
    /// `first_string[first_start..first_end]` and
    /// `second_string[second_start..second_end]`.
    pub fn find_longest_match(
        &mut self,
        first_start: i32,
        first_end: i32,
        second_start: i32,
        second_end: i32,
    ) -> Match {
        let mut best = Match::new(first_start, second_start, 0);

        // `to_erase` holds the entries of `dp_common_string` to reset.
        // `to_affect` holds the entries to set. Only changed entries are
        // touched.
        let mut to_erase: Vec<(usize, i32)> = Vec::new();
        let mut to_affect: Vec<(usize, i32)> = Vec::new();

        let dp = &mut self.dp_common_string;
        let char_to_positions = &self.char_to_positions;
        for i in first_start..first_end {
            to_affect.clear();

            let unit = self.first_string.get(i as usize).copied().unwrap_or(0);
            let positions = char_to_positions
                .get(&position_key(unit))
                .map_or(&[][..], Vec::as_slice);
            for &j in positions {
                if j < second_start {
                    continue;
                }
                if j >= second_end {
                    break;
                }
                // dp[j + 1] is the length of the longest common substring that
                // ends at first_string[i] and second_string[j].
                let length = dp.get(j as usize).copied().unwrap_or(0) + 1;
                to_affect.push((j as usize + 1, length));

                // Store newly found longer matches.
                if length > best.length {
                    best.pos_first_string = i - length + 1;
                    best.pos_second_string = j - length + 1;
                    best.length = length;
                }
            }

            for (index, _) in &to_erase {
                if let Some(cell) = dp.get_mut(*index) {
                    *cell = 0;
                }
            }
            for (index, value) in &to_affect {
                if let Some(cell) = dp.get_mut(*index) {
                    *cell = *value;
                }
            }
            std::mem::swap(&mut to_erase, &mut to_affect);
        }

        // Reset the table for the next call.
        dp.fill(0);

        best
    }

    /// All matching blocks, sorted by their position in the first string. The
    /// last block is always `Match(first.len(), second.len(), 0)`.
    pub fn get_matching_blocks(&mut self) -> Vec<Match> {
        if !self.matching_blocks.is_empty() {
            return self.matching_blocks.clone();
        }

        // Each entry is `(first_start, first_end, second_start, second_end)`.
        let mut queue_block: VecDeque<(i32, i32, i32, i32)> = VecDeque::new();
        queue_block.push_back((
            0,
            self.first_string.len() as i32,
            0,
            self.second_string.len() as i32,
        ));

        // Find the longest block first, then recurse left and right into the
        // parts that are not matched yet.
        while let Some((first_start, first_end, second_start, second_end)) = queue_block.pop_front()
        {
            let m = self.find_longest_match(first_start, first_end, second_start, second_end);

            if m.length > 0 {
                // A block of a single space is not kept.
                let whitespace_only = m.length == 1
                    && self.first_string.get(m.pos_first_string as usize).copied()
                        == Some(u16::from(b' '));
                if !whitespace_only {
                    self.matching_blocks.push(m);
                }

                // Recurse left.
                if first_start < m.pos_first_string && second_start < m.pos_second_string {
                    queue_block.push_back((
                        first_start,
                        m.pos_first_string,
                        second_start,
                        m.pos_second_string,
                    ));
                }
                // Recurse right.
                if m.pos_first_string + m.length < first_end
                    && m.pos_second_string + m.length < second_end
                {
                    queue_block.push_back((
                        m.pos_first_string + m.length,
                        first_end,
                        m.pos_second_string + m.length,
                        second_end,
                    ));
                }
            }
        }

        // The final block is always stored, so that matching has a result even
        // when no block was found.
        self.matching_blocks.push(Match::new(
            self.first_string.len() as i32,
            self.second_string.len() as i32,
            0,
        ));
        self.matching_blocks.sort_by(compare_matches);
        self.matching_blocks.clone()
    }

    /// The similarity ratio, in `[0, 1]`. With `text_length_agnostic`, a
    /// long text is trimmed. The query length is the minimum.
    pub fn ratio(&mut self, text_length_agnostic: bool) -> f64 {
        // Block matching is used.
        if self.block_matching_ratio < 0.0 {
            let mut sum_match: i32 = 0;
            let query_size = self.first_string.len() as i32;
            let text_size = self.second_string.len() as i32;

            let mut sum_length = query_size;
            // Text-length agnosticism is ignored when the query is not shorter
            // than the text.
            if text_length_agnostic && query_size < text_size {
                let max_recognized_text_length = TEXT_AGNOSTICISM_SIZE.max(query_size);
                sum_length += text_size.min(max_recognized_text_length);
            } else {
                sum_length += text_size;
            }

            let blocks = self.get_matching_blocks();
            let num_blocks = blocks.len() as i32;
            for block in &blocks {
                sum_match += block.length;
            }
            // The last block is a placeholder, so subtract one. One block
            // comes with no penalty, so subtract one more.
            self.block_matching_ratio = 2.0 * f64::from(sum_match) / f64::from(sum_length)
                * (-(num_blocks - 2) as f64 * self.num_matching_blocks_penalty).exp();
        }
        self.block_matching_ratio
    }
}
