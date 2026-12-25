// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `acronym_matcher_unittest.cc`.

mod common;

use chromeos_ash_components_string_matching_1::acronym_matcher::acronym_matcher_constants::{
    IS_FRONT_OF_TOKEN_CHAR_SCORE, IS_PREFIX_CHAR_SCORE, NO_MATCH_SCORE,
};
use chromeos_ash_components_string_matching_1::acronym_matcher::AcronymMatcher;
use chromeos_ash_components_string_matching_1::tokenized_string::{Mode, TokenizedString};
use common::TestServices;
use ui_gfx_s1::range::Range;

const ABS_ERROR: f64 = 1e-5;

fn u16s(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn tokenized(text: &str) -> TokenizedString {
    TokenizedString::new(u16s(text), Mode::CamelCase, &TestServices)
}

// Returns the text with the hits marked with brackets, e.g. "[T]ext".
fn match_hit(text: &str, hits: &[Range]) -> String {
    let mut marked = u16s(text);
    for hit in hits.iter().rev() {
        marked.insert(hit.end(), u16::from(b']'));
        marked.insert(hit.start(), u16::from(b'['));
    }
    String::from_utf16(&marked).unwrap_or_default()
}

#[test]
fn consecutive_tokens_with_first_token_match() {
    let query = tokenized("abc");
    let text = tokenized("axx bxx cxx dxx exx");

    let mut am = AcronymMatcher::new(&query, &text, &TestServices);
    let expected_score = IS_PREFIX_CHAR_SCORE + (IS_FRONT_OF_TOKEN_CHAR_SCORE * 2.0);
    assert!((am.calculate_relevance() - expected_score).abs() < ABS_ERROR);
}

#[test]
fn consecutive_tokens_with_non_first_token_match() {
    let query = tokenized("bcd");
    let text = tokenized("axx bxx cxx dxx exx");

    let mut am = AcronymMatcher::new(&query, &text, &TestServices);
    let expected_score = IS_FRONT_OF_TOKEN_CHAR_SCORE * 3.0;
    assert!((am.calculate_relevance() - expected_score).abs() < ABS_ERROR);
}

#[test]
fn case_insensitive() {
    let query = tokenized("bCd");
    let text = tokenized("axx Bxx cxx Dxx exx");

    let mut am = AcronymMatcher::new(&query, &text, &TestServices);
    let expected_score = IS_FRONT_OF_TOKEN_CHAR_SCORE * 3.0;
    assert!((am.calculate_relevance() - expected_score).abs() < ABS_ERROR);
}

// PrefixMatcher matches the chars of a given query as prefix of tokens in
// a given text. E.g, query "abc" is a prefix matching of both text "abc dxx"
// and "zxx abcx".
#[test]
fn prefix_matching_not_allowed() {
    let query = tokenized("abc def");
    let text = tokenized("abc def ghi");

    let mut am = AcronymMatcher::new(&query, &text, &TestServices);
    let expected_score = NO_MATCH_SCORE;
    assert!((am.calculate_relevance() - expected_score).abs() < ABS_ERROR);
}

#[test]
fn mixed_acronym_and_prefix_matching_not_allowed() {
    let query = tokenized("adefg");
    let text = tokenized("abc def ghi");

    let mut am = AcronymMatcher::new(&query, &text, &TestServices);
    let expected_score = NO_MATCH_SCORE;
    assert!((am.calculate_relevance() - expected_score).abs() < ABS_ERROR);
}

#[test]
fn match_hit_marks_hits() {
    let cases = [
        ("Crash of Crowns", "coc", "[C]rash [o]f [C]rowns"),
        ("Crash of Crowns", "cra", "Crash of Crowns"),
        ("abcxxx bxxx cxxx", "abc", "[a]bcxxx [b]xxx [c]xxx"),
        ("xxx abcxxx bxxx cxxx", "abc", "xxx [a]bcxxx [b]xxx [c]xxx"),
    ];

    for (text, query_text, expect) in cases {
        let query = tokenized(query_text);
        let text_tokens = tokenized(text);

        let mut am = AcronymMatcher::new(&query, &text_tokens, &TestServices);
        am.calculate_relevance();
        assert_eq!(expect, match_hit(text, am.hits()));
    }
}
