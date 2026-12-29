// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/string_matching/acronym_matcher.{h,cc}`.

use ui_gfx_s1::range::Range;

use crate::icu::TextServices;
use crate::tokenized_string::TokenizedString;
use crate::util::{find, range};

/// Scores used by the acronym matcher.
pub mod acronym_matcher_constants {
    pub const IS_PREFIX_CHAR_SCORE: f64 = 1.0;
    pub const IS_FRONT_OF_TOKEN_CHAR_SCORE: f64 = 0.8;
    pub const NO_MATCH_SCORE: f64 = 0.0;
}

use acronym_matcher_constants::{
    IS_FRONT_OF_TOKEN_CHAR_SCORE, IS_PREFIX_CHAR_SCORE, NO_MATCH_SCORE,
};

/// Matches the chars of a query as acronym of tokens in a text. With the text
/// "axx bxx cxx", the queries "a", "ab", "abc", "b", "bc" and "c" all match. The
/// queries "abcd", "ab c" and "abdc" do not.
#[derive(Clone, Debug, Default)]
pub struct AcronymMatcher {
    query: Vec<u16>,
    text_acronym: Vec<u16>,
    text_mapping: Vec<Range>,
    hits: Vec<Range>,
}

impl AcronymMatcher {
    pub fn new(
        query: &TokenizedString,
        text: &TokenizedString,
        services: &dyn TextServices,
    ) -> Self {
        let query = services.to_lower(query.text());
        let text_acronym = text
            .tokens()
            .iter()
            .map(|token| token.first().copied().unwrap_or(0))
            .collect();
        Self {
            query,
            text_acronym,
            text_mapping: text.mappings().to_vec(),
            hits: Vec::new(),
        }
    }

    /// Performs the acronym match and returns its relevance. Returns
    /// `NO_MATCH_SCORE` if the query does not match.
    pub fn calculate_relevance(&mut self) -> f64 {
        let Some(found_index) = find_index(&self.text_acronym, &self.query) else {
            return NO_MATCH_SCORE;
        };

        let mut relevance = IS_FRONT_OF_TOKEN_CHAR_SCORE * self.query.len() as f64;
        if found_index == 0 {
            relevance += IS_PREFIX_CHAR_SCORE - IS_FRONT_OF_TOKEN_CHAR_SCORE;
        }

        // Update the hits if there is a match.
        for i in 0..self.query.len() {
            let Some(mapping) = self.text_mapping.get(found_index + i) else {
                continue;
            };
            let start_pos = mapping.start();
            self.hits.push(range(start_pos, start_pos + 1));
        }

        relevance
    }

    /// The hits. Not meaningful before `calculate_relevance` has run.
    pub fn hits(&self) -> &[Range] {
        &self.hits
    }
}

/// `std::u16string::find` for the acronym text. The C++ uses `npos` for not
/// found, so this returns `None` for that.
fn find_index(hay: &[u16], needle: &[u16]) -> Option<usize> {
    let index = find(hay, needle);
    (index != crate::util::NPOS).then_some(index)
}
