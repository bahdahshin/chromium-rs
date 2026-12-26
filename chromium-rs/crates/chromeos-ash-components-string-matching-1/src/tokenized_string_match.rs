// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/string_matching/tokenized_string_match.{h,cc}`.

use ui_gfx_s1::range::Range;

use crate::icu::TextServices;
use crate::prefix_matcher::PrefixMatcher;
use crate::tokenized_string::{Mode, TokenizedString};
use crate::util::{equals_case_insensitive_ascii, range};

// Relevance per char of a substring match, when there is no prefix match.
const IS_SUBSTRING_MULTIPLIER: f64 = 0.4;

// A relevance score that represents no match.
const NO_MATCH_SCORE: f64 = 0.0;

/// Matches a tokenized query against a tokenized text. It gives a relevance in
/// `[0, 1]` and the matched ranges of the text (the hits). A relevance of zero
/// means no match.
#[derive(Clone, Debug, Default)]
pub struct TokenizedStringMatch {
    // In `[0, 1]`: how well the query matches the text.
    relevance: f64,
    // Char index ranges in the text where matches are found.
    hits: Vec<Range>,
}

impl TokenizedStringMatch {
    /// Calculates the relevance and hits, and returns the relevance.
    pub fn calculate(
        &mut self,
        query: &TokenizedString,
        text: &TokenizedString,
        services: &dyn TextServices,
    ) -> f64 {
        self.relevance = NO_MATCH_SCORE;
        self.hits.clear();

        // An exact match, ignoring ASCII case, has relevance 1.0 and one hit
        // covering the whole text.
        let query_text = query.text();
        let text_text = text.text();
        let query_size = query_text.len();
        let text_size = text_text.len();
        if query_size > 0
            && query_size == text_size
            && equals_case_insensitive_ascii(query_text, text_text)
        {
            self.hits.push(range(0, query_size));
            self.relevance = 1.0;
            return self.relevance;
        }

        let mut matcher = PrefixMatcher::new(query, text);
        if matcher.matches() {
            self.relevance = matcher.relevance();
            self.hits = matcher.hits().to_vec();
        }

        // Fall back to a substring match.
        if self.relevance == NO_MATCH_SCORE {
            if let Some((substr_match_start, substr_match_length)) =
                services.string_search_ignoring_case_and_accents(query.text(), text.text())
            {
                self.relevance = IS_SUBSTRING_MULTIPLIER * substr_match_length as f64;
                self.hits.push(range(
                    substr_match_start,
                    substr_match_start + substr_match_length,
                ));
            }
        }

        // Temper the relevance with an exponential curve. Each point of
        // relevance is worth less than the last, so a few characters of a word
        // are enough to rank a match high.
        self.relevance = 1.0 - 0.5_f64.powf(self.relevance);

        self.relevance
    }

    /// Tokenizes both strings in camel case mode, then calls `calculate`.
    pub fn calculate_from_strings(
        &mut self,
        query: &[u16],
        text: &[u16],
        services: &dyn TextServices,
    ) -> f64 {
        let tokenized_query = TokenizedString::new(query.to_vec(), Mode::CamelCase, services);
        let tokenized_text = TokenizedString::new(text.to_vec(), Mode::CamelCase, services);
        self.calculate(&tokenized_query, &tokenized_text, services)
    }

    pub fn relevance(&self) -> f64 {
        self.relevance
    }

    pub fn hits(&self) -> &[Range] {
        &self.hits
    }
}
