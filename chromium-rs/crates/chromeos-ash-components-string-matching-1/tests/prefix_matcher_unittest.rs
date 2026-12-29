// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `prefix_matcher_unittest.cc`.

mod common;

use chromeos_ash_components_string_matching_1::prefix_matcher::prefix_matcher_constants::{
    IS_FRONT_OF_TOKEN_CHAR_SCORE, IS_PREFIX_CHAR_SCORE, IS_WEAK_HIT_CHAR_SCORE, NO_MATCH_SCORE,
};
use chromeos_ash_components_string_matching_1::prefix_matcher::PrefixMatcher;
use chromeos_ash_components_string_matching_1::tokenized_string::{Mode, TokenizedString};
use common::TestServices;

const ABS_ERROR: f64 = 1e-5;

fn tokenized(text: &str) -> TokenizedString {
    TokenizedString::new(
        text.encode_utf16().collect(),
        Mode::CamelCase,
        &TestServices,
    )
}

// Returns the relevance of the query against the text.
fn relevance(query: &str, text: &str) -> f64 {
    let query = tokenized(query);
    let text = tokenized(text);
    let mut pm = PrefixMatcher::new(&query, &text);
    pm.matches();
    pm.relevance()
}

#[test]
fn exact_match() {
    let expected_score = IS_PREFIX_CHAR_SCORE * 6.0;
    assert!((relevance("abc def", "abc def") - expected_score).abs() < ABS_ERROR);
}

#[test]
fn exact_prefix_match() {
    let expected_score = IS_PREFIX_CHAR_SCORE * 6.0;
    assert!((relevance("abc def", "abc defgh ijklm") - expected_score).abs() < ABS_ERROR);
}

#[test]
fn exact_prefix_match_first_token() {
    let expected_score = IS_PREFIX_CHAR_SCORE * 2.0;
    assert!((relevance("ab", "abc def") - expected_score).abs() < ABS_ERROR);
}

#[test]
fn exact_prefix_match_non_first_token() {
    let expected_score = IS_FRONT_OF_TOKEN_CHAR_SCORE + IS_WEAK_HIT_CHAR_SCORE;
    assert!((relevance("de", "abc def") - expected_score).abs() < ABS_ERROR);
}

#[test]
fn acronym_match_first_token_match_considered_non_match() {
    let expected_score = NO_MATCH_SCORE;
    assert!((relevance("abc", "axx bxx cxx dxx exx") - expected_score).abs() < ABS_ERROR);
}

#[test]
fn acronym_match_non_first_token_match_considered_non_match() {
    let expected_score = NO_MATCH_SCORE;
    assert!((relevance("bcd", "axx bxx cxx dxx exx") - expected_score).abs() < ABS_ERROR);
}

#[test]
fn acronym_match_non_consecutive_considered_non_match() {
    let expected_score = NO_MATCH_SCORE;
    assert!((relevance("acd", "axx bxx cxx dxx exx") - expected_score).abs() < ABS_ERROR);
}

#[test]
fn mixed_acronym_and_prefix_matching_considered_non_match() {
    let expected_score = NO_MATCH_SCORE;
    assert!((relevance("adefg", "abc def ghi") - expected_score).abs() < ABS_ERROR);
}

#[test]
fn final_partial_token_considered_match() {
    let expected_score = IS_PREFIX_CHAR_SCORE * 5.0;
    assert!((relevance("abc de", "abc def") - expected_score).abs() < ABS_ERROR);
}

#[test]
fn non_final_partial_token_considered_non_match() {
    let expected_score = NO_MATCH_SCORE;
    assert!((relevance("abce", "a bcd e") - expected_score).abs() < ABS_ERROR);
}

#[test]
fn exact_prefix_match_discrete() {
    let expected_score =
        IS_PREFIX_CHAR_SCORE * 3.0 + IS_FRONT_OF_TOKEN_CHAR_SCORE + IS_WEAK_HIT_CHAR_SCORE * 2.0;
    assert!((relevance("abc ghi", "abc def ghi") - expected_score).abs() < ABS_ERROR);
}

#[test]
fn exact_prefix_match_discrete_non_first_token() {
    let expected_score = IS_FRONT_OF_TOKEN_CHAR_SCORE * 2.0 + IS_WEAK_HIT_CHAR_SCORE * 4.0;
    assert!((relevance("abc ghi", "jkl abc def ghi") - expected_score).abs() < ABS_ERROR);
}

#[test]
fn exact_prefix_match_order_variation() {
    let expected_score = IS_FRONT_OF_TOKEN_CHAR_SCORE * 2.0 + IS_WEAK_HIT_CHAR_SCORE * 4.0;
    assert!((relevance("ghi abc", "abc ghi") - expected_score).abs() < ABS_ERROR);
}

#[test]
fn exact_prefix_match_order_variation_non_first_token() {
    let expected_score = IS_FRONT_OF_TOKEN_CHAR_SCORE * 2.0 + IS_WEAK_HIT_CHAR_SCORE * 4.0;
    assert!((relevance("ghi abc", "jkl abc ghi") - expected_score).abs() < ABS_ERROR);
}

#[test]
fn exact_prefix_match_order_variation_and_discrete() {
    let expected_score = IS_FRONT_OF_TOKEN_CHAR_SCORE * 2.0 + IS_WEAK_HIT_CHAR_SCORE * 4.0;
    assert!((relevance("ghi abc", "jkl abc def ghi") - expected_score).abs() < ABS_ERROR);
}

#[test]
fn sentence_prefix_match() {
    let expected_score = IS_PREFIX_CHAR_SCORE * 4.0;
    assert!((relevance("abcd", "a bcd e") - expected_score).abs() < ABS_ERROR);
}

#[test]
fn sentence_prefix_match_not_in_front() {
    let expected_score = (IS_FRONT_OF_TOKEN_CHAR_SCORE + IS_WEAK_HIT_CHAR_SCORE) * 2.0;
    assert!((relevance("abcd", "fgh a bcd e") - expected_score).abs() < ABS_ERROR);
}

#[test]
fn case_sentence_prefix_match_preferred() {
    let expected_score = IS_PREFIX_CHAR_SCORE * 6.0;
    assert!((relevance("abc def", "abcdef abc def") - expected_score).abs() < ABS_ERROR);
}

#[test]
fn case_token_prefix_match_preferred() {
    let expected_score = IS_FRONT_OF_TOKEN_CHAR_SCORE * 2.0 + IS_WEAK_HIT_CHAR_SCORE * 4.0;
    assert!((relevance("abc def", "def abc abcdef") - expected_score).abs() < ABS_ERROR);
}

#[test]
fn last_query_token_can_be_matched_at_most_once() {
    let expected_score = 0.0;
    assert!((relevance("about c", "Chrome Canvas") - expected_score).abs() < ABS_ERROR);
}
