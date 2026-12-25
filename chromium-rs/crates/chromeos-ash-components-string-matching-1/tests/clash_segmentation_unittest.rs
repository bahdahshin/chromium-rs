// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Checks how the word segmentation of `Clash.of.clan` changes its
//! `WeightedRatio`, which the C++ `FuzzyTokenizedStringMatchTest.WeightedRatio`
//! test checks with an expected score of 0.8 +/- 0.1. The expected values
//! below are worked out by hand from the C++ `SequenceMatcher`,
//! `FuzzyTokenizedStringMatch::WeightedRatio` and `TokenizedString`. They are
//! not taken from the Rust code.

mod common;

use chromeos_ash_components_string_matching_1::fuzzy_tokenized_string_match::FuzzyTokenizedStringMatch;
use chromeos_ash_components_string_matching_1::icu::{TextServices, WordSegment};
use chromeos_ash_components_string_matching_1::tokenized_string::{Mode, TokenizedString};
use common::TestServices;

const EPS: f64 = 1e-5;

fn is_letter_unit(text: &[u16], pos: usize) -> bool {
    text.get(pos)
        .and_then(|&unit| char::from_u32(u32::from(unit)))
        .is_some_and(char::is_alphabetic)
}

/// `TestServices`, except that a `.` between two letters joins the word, as
/// UAX 29 rule WB6 does. This is the segmentation that real ICU is expected to
/// give, which has not been checked against ICU.
struct JoinLetterDots;

impl TextServices for JoinLetterDots {
    fn word_segments(&self, text: &[u16]) -> Option<Vec<WordSegment>> {
        let segments = TestServices.word_segments(text)?;
        let dot = u16::from(b'.');
        let mut out: Vec<WordSegment> = Vec::new();
        let mut i = 0;
        while let Some(&segment) = segments.get(i) {
            let is_dot = !segment.is_word
                && segment.end == segment.start + 1
                && text.get(segment.start) == Some(&dot);
            if let (Some(last), Some(next)) = (out.last_mut(), segments.get(i + 1).copied()) {
                let joins = is_dot
                    && last.is_word
                    && next.is_word
                    && last
                        .end
                        .checked_sub(1)
                        .is_some_and(|p| is_letter_unit(text, p))
                    && is_letter_unit(text, next.start);
                if joins {
                    last.end = next.end;
                    i += 2;
                    continue;
                }
            }
            out.push(segment);
            i += 1;
        }
        Some(out)
    }

    fn to_lower(&self, text: &[u16]) -> Vec<u16> {
        TestServices.to_lower(text)
    }

    fn string_search_ignoring_case_and_accents(
        &self,
        find_this: &[u16],
        in_this: &[u16],
    ) -> Option<(usize, usize)> {
        TestServices.string_search_ignoring_case_and_accents(find_this, in_this)
    }
}

/// Word breaks that cannot be initialised. The C++ hits `NOTREACHED` here.
struct NoWordBreaks;

impl TextServices for NoWordBreaks {
    fn word_segments(&self, _text: &[u16]) -> Option<Vec<WordSegment>> {
        None
    }

    fn to_lower(&self, text: &[u16]) -> Vec<u16> {
        TestServices.to_lower(text)
    }

    fn string_search_ignoring_case_and_accents(
        &self,
        find_this: &[u16],
        in_this: &[u16],
    ) -> Option<(usize, usize)> {
        TestServices.string_search_ignoring_case_and_accents(find_this, in_this)
    }
}

fn u16s(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn tokens_of(services: &dyn TextServices, text: &str) -> Vec<String> {
    let tokenized = TokenizedString::new(u16s(text), Mode::CamelCase, services);
    tokenized
        .tokens()
        .iter()
        .map(|token| String::from_utf16_lossy(token))
        .collect()
}

fn weighted_ratio(services: &dyn TextServices, query: &str, text: &str) -> f64 {
    let query = TokenizedString::new(u16s(query), Mode::CamelCase, services);
    let text = TokenizedString::new(u16s(text), Mode::CamelCase, services);
    FuzzyTokenizedStringMatch::weighted_ratio(&query, &text)
}

#[test]
fn split_at_dots_gives_three_tokens() {
    // Query tokens: "clash", "of", "clan". The dots are not word characters.
    assert_eq!(
        tokens_of(&TestServices, "Clash.of.clan"),
        ["clash", "of", "clan"]
    );
}

#[test]
fn joined_at_dots_gives_five_tokens() {
    // The dots are tokens of their own, as in the camel case break of a word.
    assert_eq!(
        tokens_of(&JoinLetterDots, "Clash.of.clan"),
        ["clash", ".", "of", ".", "clan"]
    );
}

#[test]
fn weighted_ratio_split_at_dots() {
    // Hand calculation: the query is "clash of clan" and the text is "clash of
    // titan". The text-length agnostic block ratio is 2 * 11 / 26 * e^-0.1,
    // which is 0.765632. That beats the token sort ratio (0.562963) and the
    // token set ratio (0.723810).
    let score = weighted_ratio(&TestServices, "Clash.of.clan", "ClashOfTitan");
    let expected = 2.0 * 11.0 / 26.0 * (-0.1_f64).exp();
    assert!((score - expected).abs() < EPS, "score {score}");
    assert!((score - 0.765632).abs() < 1e-5, "score {score}");
}

#[test]
fn weighted_ratio_joined_at_dots() {
    // Hand calculation: the query is "clash . of . clan" (17 units), the text is
    // "clash of titan" (14 units). The block ratio is 2 * 11 / 31 * e^-0.2 =
    // 0.581035, and the token sort ratio is 2 * 8 / 31 * 0.95 = 0.490323. The
    // token set ratio is 2 * 8 / 22 * 0.95 = 0.690909, which is the largest.
    let score = weighted_ratio(&JoinLetterDots, "Clash.of.clan", "ClashOfTitan");
    let expected = 2.0 * 8.0 / 22.0 * 0.95;
    assert!((score - expected).abs() < EPS, "score {score}");
    assert!((score - 0.690909).abs() < 1e-5, "score {score}");
}

#[test]
fn clash_expectation_needs_dot_split() {
    // The C++ test expects 0.8 +/- 0.1, that is, a score of at least 0.7.
    let split = weighted_ratio(&TestServices, "Clash.of.clan", "ClashOfTitan");
    let joined = weighted_ratio(&JoinLetterDots, "Clash.of.clan", "ClashOfTitan");
    assert!((split - 0.8).abs() < 0.1, "split {split}");
    assert!(joined < 0.7, "joined {joined}");
}

#[test]
fn no_word_breaks_gives_no_tokens() {
    let tokenized = TokenizedString::new(u16s("Clash of clan"), Mode::CamelCase, &NoWordBreaks);
    assert!(tokenized.tokens().is_empty());
    assert!(tokenized.mappings().is_empty());

    let tokenized = TokenizedString::new(u16s("Clash of clan"), Mode::Words, &NoWordBreaks);
    assert!(tokenized.tokens().is_empty());
    assert!(tokenized.mappings().is_empty());
}
