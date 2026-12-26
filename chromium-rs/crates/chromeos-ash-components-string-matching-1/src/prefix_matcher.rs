// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/string_matching/prefix_matcher.{h,cc}`.

use std::collections::{HashMap, VecDeque};

use ui_gfx_s1::range::Range;

use crate::tokenized_string::TokenizedString;
use crate::util::{find_from, NPOS};

/// Scores used by the prefix matcher.
pub mod prefix_matcher_constants {
    pub const IS_PREFIX_CHAR_SCORE: f64 = 1.0;
    pub const IS_FRONT_OF_TOKEN_CHAR_SCORE: f64 = 0.8;
    pub const IS_WEAK_HIT_CHAR_SCORE: f64 = 0.6;
    pub const NO_MATCH_SCORE: f64 = 0.0;
}

use prefix_matcher_constants::{
    IS_FRONT_OF_TOKEN_CHAR_SCORE, IS_PREFIX_CHAR_SCORE, IS_WEAK_HIT_CHAR_SCORE, NO_MATCH_SCORE,
};

/// The state of one match attempt, as the C++ `MatchInfo`.
#[derive(Clone, Debug)]
struct MatchInfo {
    relevance: f64,
    hits: Vec<Range>,
    current_match: Range,
    // The last query position whose relevance was updated. The C++ also keeps
    // the last text position, but nothing reads it.
    last_query_pos: usize,
    // True while the prefixes of both the query and the text still match.
    is_front: bool,
}

impl Default for MatchInfo {
    fn default() -> Self {
        Self {
            relevance: NO_MATCH_SCORE,
            hits: Vec::new(),
            current_match: Range::invalid_range(),
            last_query_pos: NPOS,
            is_front: true,
        }
    }
}

/// Matches the chars of a query as prefixes of the tokens of a text. The
/// scoring is described in the C++ and in `matches` below.
pub struct PrefixMatcher<'a> {
    query: &'a TokenizedString,
    text: &'a TokenizedString,
    relevance: f64,
    hits: Vec<Range>,
}

impl<'a> PrefixMatcher<'a> {
    pub fn new(query: &'a TokenizedString, text: &'a TokenizedString) -> Self {
        Self {
            query,
            text,
            relevance: NO_MATCH_SCORE,
            hits: Vec::new(),
        }
    }

    /// Returns true if a sentence prefix match or a token prefix match is
    /// found. Otherwise returns false.
    ///
    /// Sentence prefix match: "chromeos" matches "[chrome os] flex", but
    /// "chrome os" does not match "cof" in "chrome os flex".
    ///
    /// Token prefix match: "chrome store" matches "my [chrome store]" and
    /// "[chrome] web [store]", but "chrome flex" does not match
    /// "chromeos flex".
    pub fn matches(&mut self) -> bool {
        let mut sentence_match_info = MatchInfo::default();
        self.sentence_prefix_match(&mut sentence_match_info);
        let mut token_match_info = MatchInfo::default();
        self.token_prefix_match(&mut token_match_info);

        let better_match = if sentence_match_info.relevance >= token_match_info.relevance {
            sentence_match_info
        } else {
            token_match_info
        };
        self.relevance = better_match.relevance;
        self.hits = better_match.hits;
        self.relevance > 0.0
    }

    pub fn relevance(&self) -> f64 {
        self.relevance
    }

    pub fn hits(&self) -> &[Range] {
        &self.hits
    }

    // Stops on the first full sentence prefix match and updates the relevance.
    // If there is none, the relevance stays `NO_MATCH_SCORE`.
    fn sentence_prefix_match(&self, sentence_match_info: &mut MatchInfo) {
        // The tokens are concatenated, so there is no whitespace between them.
        // Index calculations below have to account for that.
        let query_sentence: Vec<u16> = self.query.tokens().concat();
        let text_sentence: Vec<u16> = self.text.tokens().concat();

        // The starting index of each token in `text_sentence`.
        let mut text_token_indexes: VecDeque<usize> = VecDeque::new();
        let mut token_index = 0usize;
        for text_token in self.text.tokens() {
            text_token_indexes.push_back(token_index);
            token_index += text_token.len();
        }

        while let Some(&start_index) = text_token_indexes.front() {
            let matched_index = find_from(&text_sentence, &query_sentence, start_index);

            while text_token_indexes
                .front()
                .is_some_and(|&front| front < matched_index)
            {
                text_token_indexes.pop_front();
            }

            match text_token_indexes.front() {
                None => continue,
                Some(&front) if front > matched_index => continue,
                Some(_) => {}
            }

            // The match begins at the start of a token. Score it and return.
            let mut text_pos = self.text.tokens().len() - text_token_indexes.len();
            let text_sentence_end_pos = matched_index + query_sentence.len();

            sentence_match_info.relevance = 0.0;
            let first_start = self.text.mappings().get(text_pos).map_or(0, Range::start);
            sentence_match_info.current_match.set_start(first_start);

            while text_token_indexes
                .front()
                .is_some_and(|&front| front < text_sentence_end_pos)
            {
                // Prefix matching is allowed for the last token, so the match
                // can be shorter than the token.
                let token_len = self.text.tokens().get(text_pos).map_or(0, Vec::len);
                let front = text_token_indexes.front().copied().unwrap_or(0);
                let text_size = token_len.min(text_sentence_end_pos - front);
                sentence_match_info.relevance += if matched_index == 0 {
                    IS_PREFIX_CHAR_SCORE * text_size as f64
                } else {
                    IS_FRONT_OF_TOKEN_CHAR_SCORE
                        + IS_WEAK_HIT_CHAR_SCORE * text_size.wrapping_sub(1) as f64
                };
                let mapping_start = self.text.mappings().get(text_pos).map_or(0, Range::start);
                sentence_match_info
                    .current_match
                    .set_end(mapping_start + text_size);

                text_pos += 1;
                text_token_indexes.pop_front();
            }
            sentence_match_info
                .hits
                .push(sentence_match_info.current_match);
            return;
        }
    }

    // Stops on the first full token prefix match and updates the relevance.
    // If there is none, the relevance is `NO_MATCH_SCORE`.
    //
    // Each text token is compared at most twice: once against the query map
    // and once against the last query token.
    fn token_prefix_match(&self, token_match_info: &mut MatchInfo) {
        let num_query_token = self.query.tokens().len();
        let num_text_token = self.text.tokens().len();

        // No match if the query has more tokens than the text, or is empty.
        if num_query_token == 0 || num_query_token > num_text_token {
            return;
        }

        // `query_map` gives the query positions of each token, in order. The
        // last query token is not in it, because it may match a prefix.
        let mut query_map: HashMap<&[u16], VecDeque<usize>> = HashMap::new();
        for (i, token) in self
            .query
            .tokens()
            .iter()
            .take(num_query_token - 1)
            .enumerate()
        {
            query_map.entry(token.as_slice()).or_default().push_back(i);
        }
        let last_query_token = self.query.tokens().last().map_or(&[][..], Vec::as_slice);

        let mut matched_num = 0usize;
        let mut last_query_token_matched = false;
        for (text_pos, text_token) in self.text.tokens().iter().enumerate() {
            let text_token = text_token.as_slice();

            let mut matched_query_pos = None;
            if let Some(queue) = query_map.get_mut(text_token) {
                matched_query_pos = queue.pop_front();
                if queue.is_empty() {
                    query_map.remove(text_token);
                }
            }

            if let Some(query_pos) = matched_query_pos {
                self.update_info_for_token_prefix_match(query_pos, text_pos, token_match_info);
                matched_num += 1;
            } else if !last_query_token_matched
                && last_query_token.len() <= text_token.len()
                && text_token.starts_with(last_query_token)
            {
                // An incomplete last query. "Google Ch" matches "Google Chrome",
                // since the query token "ch" is a prefix of "chrome".
                self.update_info_for_token_prefix_match(
                    num_query_token - 1,
                    text_pos,
                    token_match_info,
                );
                matched_num += 1;
                last_query_token_matched = true;
            }

            if matched_num == num_query_token {
                token_match_info.hits.push(token_match_info.current_match);
                return;
            }
        }
        token_match_info.relevance = NO_MATCH_SCORE;
    }

    // Updates the relevance and hits for a matched token. Works for full and
    // partial token matches. The hit is extended while matches are continuous.
    fn update_info_for_token_prefix_match(
        &self,
        query_pos: usize,
        text_pos: usize,
        token_match_info: &mut MatchInfo,
    ) {
        let mapping_start = self.text.mappings().get(text_pos).map_or(0, Range::start);
        let query_token_len = self.query.tokens().get(query_pos).map_or(0, Vec::len);
        let hit_start_pos = mapping_start;
        let hit_end_pos = mapping_start + query_token_len;

        // Start a new hit when the match is not continuous.
        let next_pos = token_match_info.last_query_pos.wrapping_add(1);
        if query_pos != next_pos || text_pos != next_pos {
            token_match_info.is_front = false;

            if token_match_info.current_match.is_valid() {
                token_match_info.hits.push(token_match_info.current_match);
                token_match_info.current_match = Range::invalid_range();
            }
        }
        // A continuous match only moves the end. Otherwise the start moves too.
        if !token_match_info.current_match.is_valid() {
            token_match_info.current_match.set_start(hit_start_pos);
        }
        token_match_info.current_match.set_end(hit_end_pos);

        token_match_info.relevance += if token_match_info.is_front {
            IS_PREFIX_CHAR_SCORE * query_token_len as f64
        } else {
            IS_FRONT_OF_TOKEN_CHAR_SCORE
                + IS_WEAK_HIT_CHAR_SCORE * query_token_len.wrapping_sub(1) as f64
        };
        token_match_info.last_query_pos = query_pos;
    }
}
