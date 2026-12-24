// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The text processing that the caller supplies.
//!
//! The C++ code uses `string_matching::TokenizedString`,
//! `FuzzyTokenizedStringMatch` and `SequenceMatcher` (chromeos/ash/components/
//! string_matching), and ICU for case folding, diacritic removal and
//! transliteration. None of these are in this slice, so they are an
//! [`Analyzer`] that the caller implements.

/// A word found by [`Analyzer::split_words`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WordSpan {
    /// The word as it appears in the text, before normalization.
    pub text: Vec<u16>,
    /// Offset of the first code unit of the word in the text.
    pub start: usize,
    /// Offset just past the last code unit of the word.
    pub end: usize,
}

pub trait Analyzer {
    /// Splits `text` into words, the way `TokenizedString` does. `camel_case`
    /// selects the camel-case mode used for non-Latin locales instead of the
    /// word mode.
    fn split_words(&self, text: &[u16], camel_case: bool) -> Vec<WordSpan>;

    /// Normalizes a word that has non-ASCII code units: case folding, removal of
    /// diacritics, and, if `remove_hyphen` is set, removal of hyphen characters.
    fn normalize_non_ascii(&self, word: &[u16], remove_hyphen: bool) -> Vec<u16>;

    /// Block matching ratio between `query` and `text`, in [0,1]. Stands in
    /// for `BlockMatchScore`.
    fn block_match(&self, query: &[u16], text: &[u16]) -> f32;

    /// Fuzzy relevance of `tag` to `query`, in [0,1]. Stands in for
    /// `FuzzyTokenizedStringMatch::Relevance` with weighted ratio enabled.
    fn fuzzy_relevance(&self, query: &[u16], tag: &[u16]) -> f64;
}
