// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/string_matching/fuzzy_tokenized_string_match.{h,cc}`.

use std::collections::BTreeSet;

use ui_gfx_s1::range::Range;

use crate::acronym_matcher::AcronymMatcher;
use crate::diacritic_utils::remove_diacritics;
use crate::icu::TextServices;
use crate::prefix_matcher::PrefixMatcher;
use crate::sequence_matcher::{
    SequenceMatcher, NUM_MATCHING_BLOCKS_PENALTY, USE_TEXT_LENGTH_AGNOSTICISM,
};
use crate::tokenized_string::{Mode, TokenizedString};
use crate::util::{
    cpp_max, cpp_max_of, cpp_min, equals_case_insensitive_ascii, join, max_element_index, range,
};

const PARTIAL_MATCH_PENALTY_RATE: f64 = 0.9;

const MIN_SCORE: f64 = 0.0;
const MAX_SCORE: f64 = 1.0;

// The maximum query size for the prefix matching scoring boost.
const MAX_BOOST_SIZE: usize = 2;

// The scale for non exact matching results.
const NON_EXACT_MATCH_SCALE_RATIO: f64 = 0.97;

/// Sorted tokens of a `TokenizedString`. Duplicates are kept.
fn process_and_sort(text: &TokenizedString) -> Vec<Vec<u16>> {
    let mut result = text.tokens().to_vec();
    result.sort();
    result
}

fn scaled_relevance(relevance: f64) -> f64 {
    1.0 - 0.5_f64.powf(relevance)
}

/// Takes two tokenized strings, a query and a text. It gives a relevance in
/// `[0, 1]` and the hits in the text. A relevance of zero means the strings do
/// not match. The ratio functions assume that the tokens are lower case.
#[derive(Clone, Debug, Default)]
pub struct FuzzyTokenizedStringMatch {
    hits: Vec<Range>,
}

impl FuzzyTokenizedStringMatch {
    /// Intersects and differences the two token sets, rewrites query and text,
    /// and returns the best ratio of the rewritten strings. Duplicate tokens
    /// are removed. The score is in `[0, 1]`.
    pub fn token_set_ratio(query: &TokenizedString, text: &TokenizedString, partial: bool) -> f64 {
        let query_token: BTreeSet<Vec<u16>> = query.tokens().iter().cloned().collect();
        let text_token: BTreeSet<Vec<u16>> = text.tokens().iter().cloned().collect();

        // Sorted, as the C++ std::set algorithms give them.
        let intersection: Vec<Vec<u16>> = query_token.intersection(&text_token).cloned().collect();
        let query_diff_text: Vec<Vec<u16>> = query_token.difference(&text_token).cloned().collect();
        let text_diff_query: Vec<Vec<u16>> = text_token.difference(&query_token).cloned().collect();

        let intersection_string = join(&intersection, &[b' ' as u16]);
        let query_rewritten = if intersection.is_empty() {
            join(&query_diff_text, &[b' ' as u16])
        } else {
            let mut s = intersection_string.clone();
            s.push(b' ' as u16);
            s.extend(join(&query_diff_text, &[b' ' as u16]));
            s
        };
        let text_rewritten = if intersection.is_empty() {
            join(&text_diff_query, &[b' ' as u16])
        } else {
            let mut s = intersection_string.clone();
            s.push(b' ' as u16);
            s.extend(join(&text_diff_query, &[b' ' as u16]));
            s
        };

        if partial {
            return cpp_max_of(&[
                Self::partial_ratio(&intersection_string, &query_rewritten),
                Self::partial_ratio(&intersection_string, &text_rewritten),
                Self::partial_ratio(&query_rewritten, &text_rewritten),
            ]);
        }

        cpp_max_of(&[
            SequenceMatcher::new(
                &intersection_string,
                &query_rewritten,
                NUM_MATCHING_BLOCKS_PENALTY,
            )
            .ratio(USE_TEXT_LENGTH_AGNOSTICISM),
            SequenceMatcher::new(
                &intersection_string,
                &text_rewritten,
                NUM_MATCHING_BLOCKS_PENALTY,
            )
            .ratio(USE_TEXT_LENGTH_AGNOSTICISM),
            SequenceMatcher::new(
                &query_rewritten,
                &text_rewritten,
                NUM_MATCHING_BLOCKS_PENALTY,
            )
            .ratio(USE_TEXT_LENGTH_AGNOSTICISM),
        ])
    }

    /// Sorts the tokens of both strings and compares the sorted strings. The
    /// score is in `[0, 1]`.
    pub fn token_sort_ratio(query: &TokenizedString, text: &TokenizedString, partial: bool) -> f64 {
        let space = [b' ' as u16];
        let query_sorted = join(&process_and_sort(query), &space);
        let text_sorted = join(&process_and_sort(text), &space);

        if partial {
            return Self::partial_ratio(&query_sorted, &text_sorted);
        }
        SequenceMatcher::new(&query_sorted, &text_sorted, NUM_MATCHING_BLOCKS_PENALTY)
            .ratio(USE_TEXT_LENGTH_AGNOSTICISM)
    }

    /// The best ratio of the shorter string against a part of the longer one.
    /// The score is in `[0, 1]`.
    pub fn partial_ratio(query: &[u16], text: &[u16]) -> f64 {
        if query.is_empty() || text.is_empty() {
            return MIN_SCORE;
        }
        let (shorter, longer) = if query.len() > text.len() {
            (text, query)
        } else {
            (query, text)
        };

        let matching_blocks = SequenceMatcher::new(shorter, longer, NUM_MATCHING_BLOCKS_PENALTY)
            .get_matching_blocks();
        let mut partial_ratio = 0.0;

        for block in &matching_blocks {
            let long_start: i32 = if block.pos_second_string > block.pos_first_string {
                block.pos_second_string - block.pos_first_string
            } else {
                0
            };

            // Penalize a match that is not close to the start of a token. Walk
            // back to the previous space.
            let mut current: i32 = long_start - 1;
            while current >= 0
                && !equals_case_insensitive_ascii(
                    longer
                        .get(current as usize..current as usize + 1)
                        .unwrap_or(&[]),
                    &[b' ' as u16],
                )
            {
                current -= 1;
            }
            let penalty = PARTIAL_MATCH_PENALTY_RATE.powf(f64::from(long_start - current - 1));

            let window_start = (long_start.max(0) as usize).min(longer.len());
            let window_end = (window_start + shorter.len()).min(longer.len());
            let window = longer.get(window_start..window_end).unwrap_or(&[]);
            partial_ratio = cpp_max(
                partial_ratio,
                SequenceMatcher::new(shorter, window, NUM_MATCHING_BLOCKS_PENALTY)
                    .ratio(USE_TEXT_LENGTH_AGNOSTICISM)
                    * penalty,
            );

            if partial_ratio > 0.995 {
                return MAX_SCORE;
            }
        }
        partial_ratio
    }

    /// Combines the scores of the other ratio functions. The score is in
    /// `[0, 1]`.
    pub fn weighted_ratio(query: &TokenizedString, text: &TokenizedString) -> f64 {
        // Token-based scores are scaled by 0.95, as in fuzzywuzzy.
        let unbase_scale = 0.95;

        // The tokens are used, because the text itself is not normalized.
        let space = [b' ' as u16];
        let query_normalized = join(query.tokens(), &space);
        let text_normalized = join(text.tokens(), &space);

        let mut weighted_ratios: Vec<f64> = Vec::new();
        weighted_ratios.push(
            SequenceMatcher::new(
                &query_normalized,
                &text_normalized,
                NUM_MATCHING_BLOCKS_PENALTY,
            )
            .ratio(true),
        );

        let longer_len = query_normalized.len().max(text_normalized.len());
        let shorter_len = query_normalized.len().min(text_normalized.len());
        let length_ratio = longer_len as f64 / shorter_len as f64;

        // Use partial when the two strings differ a lot in size.
        let use_partial = length_ratio >= 1.5;
        let mut length_ratio_scale = 1.0;

        if use_partial {
            // A much shorter string is penalized more.
            length_ratio_scale = if length_ratio > 8.0 { 0.6 } else { 0.9 };
            weighted_ratios.push(
                Self::partial_ratio(&query_normalized, &text_normalized) * length_ratio_scale,
            );
        }
        weighted_ratios.push(
            Self::token_sort_ratio(query, text, use_partial) * unbase_scale * length_ratio_scale,
        );

        // Partial is not used for the token set. The match between the
        // intersection and the rewritten strings would always be very high.
        weighted_ratios
            .push(Self::token_set_ratio(query, text, false) * unbase_scale * length_ratio_scale);

        // The maximum of the included ratios.
        weighted_ratios
            .get(max_element_index(&weighted_ratios))
            .copied()
            .unwrap_or(0.0)
    }

    /// Prefix match score in `[0, 1]`, from `PrefixMatcher`.
    pub fn prefix_match_score(query: &TokenizedString, text: &TokenizedString) -> f64 {
        let mut matcher = PrefixMatcher::new(query, text);
        matcher.matches();
        scaled_relevance(matcher.relevance())
    }

    /// Acronym match score in `[0, 1]`, from `AcronymMatcher`.
    pub fn acronym_match_score(
        query: &TokenizedString,
        text: &TokenizedString,
        services: &dyn TextServices,
    ) -> f64 {
        let mut matcher = AcronymMatcher::new(query, text, services);
        let relevance = matcher.calculate_relevance();
        scaled_relevance(relevance)
    }

    // The prefix match score, which also appends its hits to `hits_vector`.
    fn prefix_match_with_hits(
        query: &TokenizedString,
        text: &TokenizedString,
        hits_vector: &mut Vec<Vec<Range>>,
    ) -> f64 {
        let mut matcher = PrefixMatcher::new(query, text);
        matcher.matches();

        hits_vector.push(matcher.hits().to_vec());
        scaled_relevance(matcher.relevance())
    }

    // The acronym match score, which also appends its hits to `hits_vector`.
    fn acronym_match_with_hits(
        query: &TokenizedString,
        text: &TokenizedString,
        hits_vector: &mut Vec<Vec<Range>>,
        services: &dyn TextServices,
    ) -> f64 {
        let mut matcher = AcronymMatcher::new(query, text, services);
        let relevance = matcher.calculate_relevance();

        hits_vector.push(matcher.hits().to_vec());
        scaled_relevance(relevance)
    }

    /// The relevance of `query_input` to `text_input`, in `[0, 1]`. Sets the
    /// hits. With `strip_diacritics`, both strings lose their diacritics first.
    /// With `use_acronym_matcher`, the acronym match is one candidate.
    pub fn relevance(
        &mut self,
        query_input: &TokenizedString,
        text_input: &TokenizedString,
        use_weighted_ratio: bool,
        strip_diacritics: bool,
        use_acronym_matcher: bool,
        services: &dyn TextServices,
    ) -> f64 {
        // A query much longer than the text is usually not a match.
        if query_input.text().len() >= text_input.text().len().wrapping_mul(2) {
            return 0.0;
        }

        let stripped: Option<(TokenizedString, TokenizedString)> = if strip_diacritics {
            Some((
                TokenizedString::new(
                    remove_diacritics(query_input.text()),
                    Mode::CamelCase,
                    services,
                ),
                TokenizedString::new(
                    remove_diacritics(text_input.text()),
                    Mode::CamelCase,
                    services,
                ),
            ))
        } else {
            None
        };
        let (query, text) = match &stripped {
            Some((query, text)) => (query, text),
            None => (query_input, text_input),
        };

        // An exact match, ignoring ASCII case, has relevance 1.0 and one hit.
        let query_text = query.text();
        let text_text = text.text();
        let query_size = query_text.len();
        let text_size = text_text.len();
        if query_size > 0
            && query_size == text_size
            && equals_case_insensitive_ascii(query_text, text_text)
        {
            self.hits.push(range(0, query_size));
            return 1.0;
        }

        // `relevances` holds the score of each method. `hits_vector` holds the
        // hits of each method, in the same order. The best method's hits are
        // kept.
        let mut relevances: Vec<f64> = Vec::new();
        let mut hits_vector: Vec<Vec<Range>> = Vec::new();

        let mut prefix_score = Self::prefix_match_with_hits(query, text, &mut hits_vector);
        // A boost for short queries that prefix match.
        if query_size <= MAX_BOOST_SIZE && prefix_score > MIN_SCORE {
            let denominator = query_size.wrapping_mul(query_size.wrapping_add(text_size));
            prefix_score = cpp_min(1.0, prefix_score + 2.0 / denominator as f64);
        }
        relevances.push(prefix_score);

        // Hits from SequenceMatcher on the original query and text.
        let mut sequence_hits: Vec<Range> = Vec::new();
        let mut match_size: usize = 0;
        let mut sequence_matcher =
            SequenceMatcher::new(query_text, text_text, NUM_MATCHING_BLOCKS_PENALTY);
        for block in sequence_matcher.get_matching_blocks() {
            if block.length > 0 {
                match_size += block.length as usize;
                let start = block.pos_second_string as usize;
                sequence_hits.push(range(start, start + block.length as usize));
            }
        }
        hits_vector.push(sequence_hits);

        let ratio = if use_weighted_ratio {
            Self::weighted_ratio(query, text)
        } else {
            let lower_query = services.to_lower(query_text);
            let lower_text = services.to_lower(text_text);
            SequenceMatcher::new(&lower_query, &lower_text, NUM_MATCHING_BLOCKS_PENALTY).ratio(true)
        };
        relevances.push(ratio);

        if use_acronym_matcher {
            relevances.push(Self::acronym_match_with_hits(
                query,
                text,
                &mut hits_vector,
                services,
            ));
        }

        let best_match_pos = max_element_index(&relevances);
        self.hits = hits_vector.get(best_match_pos).cloned().unwrap_or_default();
        let best = relevances.get(best_match_pos).copied().unwrap_or(0.0);
        if match_size == text_size {
            best
        } else {
            best * NON_EXACT_MATCH_SCALE_RATIO
        }
    }

    pub fn hits(&self) -> &[Range] {
        &self.hits
    }
}
