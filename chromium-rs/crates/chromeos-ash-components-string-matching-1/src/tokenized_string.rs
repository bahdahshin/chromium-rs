// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/string_matching/tokenized_string.{h,cc}`.

use ui_gfx_s1::range::Range;

use crate::icu::TextServices;
use crate::term_break_iterator::TermBreakIterator;
use crate::util::{contains_only_whitespace, range};

/// How the text is broken into tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Break words into tokens at camel case, alpha/num and white space
    /// boundaries.
    CamelCase,
    /// Break words into tokens at white space.
    Words,
}

/// Takes a string and breaks it into tokens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenizedString {
    text: Vec<u16>,
    tokens: Vec<Vec<u16>>,
    // The index range in `text` of each token.
    mappings: Vec<Range>,
}

impl TokenizedString {
    /// Tokenizes `text`. The word breaks and lower-casing come from
    /// `services`. If the word break cannot be initialised the C++ hits
    /// `NOTREACHED`, and this port gives no tokens.
    pub fn new(text: Vec<u16>, mode: Mode, services: &dyn TextServices) -> Self {
        let mut tokenized = Self {
            text,
            tokens: Vec::new(),
            mappings: Vec::new(),
        };
        match mode {
            Mode::CamelCase => tokenized.tokenize(services),
            Mode::Words => tokenized.tokenize_words(services),
        }
        tokenized
    }

    pub fn text(&self) -> &[u16] {
        &self.text
    }

    pub fn tokens(&self) -> &[Vec<u16>] {
        &self.tokens
    }

    pub fn mappings(&self) -> &[Range] {
        &self.mappings
    }

    fn slice(&self, start: usize, end: usize) -> &[u16] {
        self.text.get(start..end).unwrap_or(&[])
    }

    fn tokenize(&mut self, services: &dyn TextServices) {
        let Some(segments) = services.word_segments(&self.text) else {
            return;
        };
        for segment in segments {
            if !segment.is_word {
                continue;
            }
            let word = self.slice(segment.start, segment.end).to_vec();
            let word_start = segment.start;
            let mut term_iter = TermBreakIterator::new(&word);
            while term_iter.advance() {
                self.tokens
                    .push(services.to_lower(&term_iter.current_term()));
                self.mappings.push(range(
                    word_start + term_iter.prev(),
                    word_start + term_iter.pos(),
                ));
            }
        }
    }

    fn tokenize_words(&mut self, services: &dyn TextServices) {
        let Some(segments) = services.word_segments(&self.text) else {
            return;
        };

        // The token to be generated is `text[start, end)`.
        let mut start = 0usize;
        let mut end = 0usize;
        for segment in segments {
            if segment.is_word {
                // Do not make a token yet. The next segment may be a
                // non-whitespace char that belongs to the same token.
                end = segment.end;
                continue;
            }

            // A segment of whitespace only ends the token. Any other
            // punctuation is part of the token, so do nothing.
            let word = self.slice(segment.start, segment.end);
            if contains_only_whitespace(word) {
                if end.wrapping_sub(start) > 1 {
                    let token = services.to_lower(self.slice(start, end));
                    self.tokens.push(token);
                    self.mappings.push(range(start, end));
                }
                start = segment.end;
                end = start;
            }
        }

        // The last token.
        if end.wrapping_sub(start) >= 1 {
            let token = services.to_lower(self.slice(start, end));
            self.tokens.push(token);
            self.mappings.push(range(start, end));
        }
    }
}
