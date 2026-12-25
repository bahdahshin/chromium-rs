// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `fuzzy_tokenized_string_match_unittest.cc`.
//!
//! The C++ `VLOG(1)` lines that print each score are not ported. They do not
//! check anything, so the scores they print are computed but not shown.

mod common;

use chromeos_ash_components_string_matching_1::fuzzy_tokenized_string_match::FuzzyTokenizedStringMatch;
use chromeos_ash_components_string_matching_1::tokenized_string::{Mode, TokenizedString};
use common::TestServices;
use ui_gfx_s1::range::Range;

const EPS: f64 = 1e-5;
const COMPLETE_MATCH_SCORE: f64 = 1.0;
const COMPLETE_MISMATCH_SCORE: f64 = 0.0;

// Default parameters.
const USE_WEIGHTED_RATIO: bool = false;
const STRIP_DIACRITICS: bool = false;
const USE_ACRONYM_MATCHER: bool = false;

fn u16s(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn tokenized(text: &str) -> TokenizedString {
    TokenizedString::new(u16s(text), Mode::CamelCase, &TestServices)
}

fn expect_all_nearly_equal_to(scores: &[f64], target_score: f64, abs_error: f64) {
    for &score in scores {
        assert!(
            (target_score - score).abs() < abs_error,
            "expected {target_score}, got {score}"
        );
    }
}

fn expect_all_nearly_equal(scores: &[f64], abs_error: f64) {
    let target = scores.first().copied().unwrap_or(0.0);
    expect_all_nearly_equal_to(scores, target, abs_error);
}

// Checks that each score is below the next one, with `epsilon` of slack.
fn expect_increasing(scores: &[f64], epsilon: f64) {
    for (i, pair) in scores.windows(2).enumerate() {
        let (Some(a), Some(b)) = (pair.first(), pair.get(1)) else {
            continue;
        };
        assert!(
            *a < *b + epsilon,
            "scores[{i}]={a} is not below scores[{}]={b}",
            i + 1
        );
    }
}

fn expect_mostly_increasing(scores: &[f64], epsilon: f64) {
    expect_increasing(scores, epsilon);
}

fn expect_strictly_increasing(scores: &[f64]) {
    expect_increasing(scores, 0.0);
}

fn calculate_relevance(query: &str, text: &str) -> f64 {
    let mut match_ = FuzzyTokenizedStringMatch::default();
    match_.relevance(
        &tokenized(query),
        &tokenized(text),
        USE_WEIGHTED_RATIO,
        STRIP_DIACRITICS,
        USE_ACRONYM_MATCHER,
        &TestServices,
    )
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

// Benchmarking section 1: abstract test cases.

#[test]
fn benchmark_case_insensitivity() {
    let text = "abcde";
    let queries = ["abcde", "Abcde", "aBcDe", "ABCDE"];
    let scores: Vec<f64> = queries
        .iter()
        .map(|q| calculate_relevance(q, text))
        .collect();
    expect_all_nearly_equal(&scores, EPS);
}

#[test]
fn benchmark_numerals() {
    // A placeholder for numerals. The score is computed but not checked.
    let _relevance = calculate_relevance("abc 123", "abc123");
}

#[test]
fn benchmark_punctuation() {
    // The scores are computed but not checked, as in the C++.
    let text = "abcde'fg";
    for query in ["abcde'fg", "abcdefg"] {
        let _relevance = calculate_relevance(query, text);
    }
}

#[test]
fn benchmark_camel_case() {
    let text = "AbcdeFghIj";
    let queries = ["AbcdeFghIj", "abcde fgh ij", "abcdefghij", "abcde fghij"];
    let scores: Vec<f64> = queries
        .iter()
        .map(|q| calculate_relevance(q, text))
        .collect();
    expect_all_nearly_equal(&scores, 0.05);
}

#[test]
fn benchmark_complete_match_single_token() {
    // A complete match scores very well. Pairs of identical strings of
    // various lengths.
    let full_string = "abcdefgh";
    for i in 1..full_string.len() {
        // The substring is compared to itself, not to `full_string`.
        let substring = &full_string[..i];
        let relevance = calculate_relevance(substring, substring);
        assert!((relevance - COMPLETE_MATCH_SCORE).abs() < EPS);
    }
}

#[test]
fn benchmark_complete_match_multi_token() {
    let full_string = "ab cdefgh ijk";
    for i in 1..full_string.len() {
        let substring = &full_string[..i];
        let relevance = calculate_relevance(substring, substring);
        assert!((relevance - COMPLETE_MATCH_SCORE).abs() < EPS);
    }
}

#[test]
fn benchmark_complete_non_match_single_token() {
    let full_text = "abcdefgh";
    let full_query = "stuvwxyz";
    assert_eq!(full_text.len(), full_query.len());

    for i in 1..full_text.len() {
        let text = &full_text[..i];
        let query = &full_query[..i];
        let relevance = calculate_relevance(query, text);
        assert!((relevance - COMPLETE_MISMATCH_SCORE).abs() < EPS);
    }
}

#[test]
fn benchmark_complete_non_match_multi_token() {
    let full_text = "ab cdefgh ijk";
    let full_query = "pqrstu vw xyz";
    assert_eq!(full_text.len(), full_query.len());

    for i in 1..full_text.len() {
        let text = &full_text[..i];
        let query = &full_query[..i];
        let relevance = calculate_relevance(query, text);
        assert!((relevance - COMPLETE_MISMATCH_SCORE).abs() < EPS);
    }
}

#[test]
fn benchmark_varied_length_unmatched_text_single_token() {
    let full_text = "abcdefghijklmnop";
    let shortest_text_length = 9;
    let longest_text_length = full_text.len();

    let queries = ["abc", "bcd", "cde", "def"];

    for query in queries {
        // For a fixed query that fully matches some part of the text, the score
        // does not depend on the unmatched remainder of the text.
        let mut scores = Vec::new();
        for i in shortest_text_length..longest_text_length {
            let text = &full_text[..i];
            scores.push(calculate_relevance(query, text));
        }
        expect_all_nearly_equal(&scores, EPS);
    }
}

#[test]
fn benchmark_varied_length_unmatched_text_multi_token() {
    let texts = [
        "ab cdefgh",
        "ab cdefgh ijk",
        "ab cdefgh ijk lmno",
        "ab cdefgh ijk lmno pqrst",
    ];

    let queries = [
        "ab c", // strict prefix of text
        "cdef", // token prefix of text
        "defg", // token in-fix of text
        "efgh", // token suffix of text
    ];

    for query in queries {
        // As above, the score does not depend on the unmatched remainder.
        let scores: Vec<f64> = texts
            .iter()
            .map(|text| calculate_relevance(query, text))
            .collect();
        expect_all_nearly_equal(&scores, EPS);
    }
}

#[test]
fn benchmark_varied_length_unmatched_query_single_token() {
    // The same strings as the single token text test, with text and query
    // swapped.
    let texts = ["abc", "bcd", "cde", "def"];

    let full_query = "abcdefghijklmnop";
    let shortest_query_length = 6;
    let longest_query_length = full_query.len();

    for text in texts {
        // A fixed text against queries of differing lengths. The scores are
        // computed but not checked, as in the C++.
        for i in shortest_query_length..longest_query_length {
            let query = &full_query[..i];
            let _relevance = calculate_relevance(query, text);
        }
    }
}

#[test]
fn benchmark_varied_length_unmatched_query_multi_token() {
    // The same strings as the multi token text test, with text and query
    // swapped.
    let texts = ["ab c", "cdef", "defg", "efgh"];

    let queries = [
        "ab cdefgh",
        "ab cdefgh ijk",
        "ab cdefgh ijk lmno",
        "ab cdefgh ijk lmno pqrst",
    ];

    for text in texts {
        for query in queries {
            let _relevance = calculate_relevance(query, text);
        }
    }
}

#[test]
fn benchmark_token_order_variation() {
    // Two words.
    let text_two_words = "abc def";
    let queries_two_words = ["abc def", "def abc"];
    let scores_query_two_words: Vec<f64> = queries_two_words
        .iter()
        .map(|q| calculate_relevance(q, text_two_words))
        .collect();
    expect_all_nearly_equal(&scores_query_two_words, 0.1);

    // Three words.
    let text_three_words = "abc def ghi";
    let queries_three_words = [
        "abc def ghi",
        "abc ghi def",
        "def abc ghi",
        "def ghi abc",
        "ghi abc def",
        "ghi def abc",
    ];
    let scores_query_three_words: Vec<f64> = queries_three_words
        .iter()
        .map(|q| calculate_relevance(q, text_three_words))
        .collect();
    expect_all_nearly_equal(&scores_query_three_words, 0.05);
}

#[test]
fn benchmark_tokens_present_in_text_but_not_query() {
    let text = "abc def ghi";

    // Case: multi-token text, single-token query.
    let queries_single_token = ["abc", "def", "ghi"];
    let mut scores_query_single_token: Vec<f64> = queries_single_token
        .iter()
        .map(|q| calculate_relevance(q, text))
        .collect();
    // A prefix match gets a score boost when the matched token is the first
    // token of both text and query.
    scores_query_single_token[0] -= 0.125;
    expect_all_nearly_equal(&scores_query_single_token, 0.01);

    // Case: multi-token text, two-token query.
    let queries_two_tokens = ["abc def", "abc ghi", "def ghi"];
    let scores_query_two_tokens: Vec<f64> = queries_two_tokens
        .iter()
        .map(|q| calculate_relevance(q, text))
        .collect();
    expect_all_nearly_equal(&scores_query_two_tokens, 0.1);
}

#[test]
fn benchmark_tokens_present_in_query_but_not_text() {
    // The same texts and queries as the test above, with text and query swapped.
    // The desired behavior is quite different.
    let query = "abc def ghi";

    // Case: single-token text.
    let text_single_token = ["abc", "def", "ghi"];
    let scores_text_single_token: Vec<f64> = text_single_token
        .iter()
        .map(|text| calculate_relevance(query, text))
        .collect();
    expect_all_nearly_equal(&scores_text_single_token, EPS);

    // Case: two-token text.
    let text_two_tokens = ["abc def", "abc ghi", "def ghi"];
    let scores_text_two_tokens: Vec<f64> = text_two_tokens
        .iter()
        .map(|text| calculate_relevance(query, text))
        .collect();
    expect_all_nearly_equal(&scores_text_two_tokens, 0.1);
}

#[test]
fn benchmark_multiple_query_tokens_map_to_one_text_token() {
    // The same strings as the text-side test below, with text and query swapped.

    // Case 1: single-token text.
    let text1 = "abcdef";

    // A query with extra whitespace that is otherwise a good match should score
    // highly. A small amount of extra whitespace counts as a spelling mistake.
    let queries1_ordered = ["ab cdef", "abc def"];
    let scores1_ordered: Vec<f64> = queries1_ordered
        .iter()
        .map(|query| calculate_relevance(query, text1))
        .collect();
    expect_all_nearly_equal_to(&scores1_ordered, 0.9, 0.1);

    // Token merging is only considered for consecutive tokens.
    let queries1_shuffled = ["cdef ab", "def abc"];
    let scores1_shuffled: Vec<f64> = queries1_shuffled
        .iter()
        .map(|query| calculate_relevance(query, text1))
        .collect();
    expect_all_nearly_equal_to(&scores1_shuffled, 0.54, 0.1);

    // Case 2: multi-token text.
    let text2 = "abcdef ghi";

    let queries2_ordered = ["ab cdef ghi", "abc def ghi", "ghi ab cdef", "ghi abc def"];
    let scores2_ordered: Vec<f64> = queries2_ordered
        .iter()
        .map(|query| calculate_relevance(query, text2))
        .collect();
    assert!(scores2_ordered[0] > 0.9);
    assert!(scores2_ordered[1] > 0.9);
    // Token-order flexibility is not supported yet, so the other two are not
    // checked, as in the C++.

    let queries2_shuffled = ["cdef ab ghi", "cdef ghi ab", "def abc ghi", "ghi def abc"];
    let scores2_shuffled: Vec<f64> = queries2_shuffled
        .iter()
        .map(|query| calculate_relevance(query, text2))
        .collect();
    expect_all_nearly_equal_to(&scores2_shuffled, 0.6, 0.25);
}

#[test]
fn benchmark_multiple_text_tokens_map_to_one_query_token() {
    // The same strings as the test above, with text and query swapped.

    // Case 1: single-token query.
    let query1 = "abcdef";

    // A text with extra whitespace that is otherwise a good match should score
    // highly.
    let texts1_ordered = ["ab cdef", "abc def"];
    let scores1_ordered: Vec<f64> = texts1_ordered
        .iter()
        .map(|text| calculate_relevance(query1, text))
        .collect();
    expect_all_nearly_equal_to(&scores1_ordered, 0.9, 0.1);

    // Token merging is only considered for consecutive tokens.
    let texts1_shuffled = ["cdef ab", "def abc"];
    let scores1_shuffled: Vec<f64> = texts1_shuffled
        .iter()
        .map(|text| calculate_relevance(query1, text))
        .collect();
    expect_all_nearly_equal_to(&scores1_shuffled, 0.6, 0.2);

    // Case 2: multi-token query.
    let query2 = "abcdef ghi";

    let texts2_ordered = ["ab cdef ghi", "abc def ghi", "ghi ab cdef", "ghi abc def"];
    let scores2_ordered: Vec<f64> = texts2_ordered
        .iter()
        .map(|text| calculate_relevance(query2, text))
        .collect();
    assert!(scores2_ordered[0] > 0.9);
    assert!(scores2_ordered[1] > 0.9);
    // Token-order flexibility is not supported yet, so the other two are not
    // checked, as in the C++.

    let texts2_shuffled = ["cdef ab ghi", "cdef ghi ab", "def abc ghi", "ghi def abc"];
    let scores2_shuffled: Vec<f64> = texts2_shuffled
        .iter()
        .map(|text| calculate_relevance(query2, text))
        .collect();
    expect_all_nearly_equal_to(&scores2_shuffled, 0.6, 0.25);
}

#[test]
fn benchmark_partial_match_partial_mismatch() {
    let text = "abcdef";

    let query_full = "abcdef";
    let query_prefix = "abc";

    let query_suffix_mismatch = "abcxyz";
    let query_prefix_mismatch = "xyzdef";

    let query_suffix_is_text_prefix = "xyzabc";
    let query_prefix_is_text_suffix = "defxyz";

    let relevance_query_full = calculate_relevance(query_full, text);
    let relevance_query_prefix = calculate_relevance(query_prefix, text);
    let relevance_query_suffix_mismatch = calculate_relevance(query_suffix_mismatch, text);
    let relevance_query_prefix_mismatch = calculate_relevance(query_prefix_mismatch, text);
    let relevance_query_suffix_is_text_prefix =
        calculate_relevance(query_suffix_is_text_prefix, text);
    let relevance_query_prefix_is_text_suffix =
        calculate_relevance(query_prefix_is_text_suffix, text);

    assert!(relevance_query_full > relevance_query_prefix);

    assert!(relevance_query_prefix > relevance_query_suffix_mismatch);
    assert!(relevance_query_prefix > relevance_query_prefix_mismatch);
    assert!(relevance_query_prefix > relevance_query_suffix_is_text_prefix);
    assert!(relevance_query_prefix > relevance_query_prefix_is_text_suffix);
}

#[test]
fn benchmark_prefix_of_varying_length_single_token() {
    let text = "abcdefg";

    let mut scores = Vec::new();
    for i in 1..text.len() {
        let query = &text[..i];
        scores.push(calculate_relevance(query, text));
    }

    // For a fixed text, a longer prefix match should give a higher score.
    expect_strictly_increasing(&scores);
}

#[test]
fn benchmark_prefix_of_varying_length_multi_token() {
    let text = "ghijkl abcdef";
    let queries = ["a", "ab", "abc", "abcd", "abcde", "abcdef"];

    let scores: Vec<f64> = queries
        .iter()
        .map(|query| calculate_relevance(query, text))
        .collect();

    // For a fixed text, a longer prefix match should give a higher score.
    expect_strictly_increasing(&scores);
}

#[test]
fn benchmark_prefix_vs_non_prefix_single_token() {
    let text = "abcdefg";
    let queries = ["ab", "bc", "cd", "de", "ef", "fg"];

    let scores: Vec<f64> = queries
        .iter()
        .map(|query| calculate_relevance(query, text))
        .collect();

    // Only the query "ab" gets a prefix boost, and the boost is fairly high.
    let prefix_score_boost = 0.3;

    assert!(scores[0] > scores[1] + prefix_score_boost);
    assert!(scores[0] > scores[2] + prefix_score_boost);
    assert!(scores[0] > scores[3] + prefix_score_boost);
    assert!(scores[0] > scores[4] + prefix_score_boost);
    assert!(scores[0] > scores[5] + prefix_score_boost);
}

#[test]
fn benchmark_prefix_vs_non_prefix_for_text_and_query_single_token() {
    let text = "abcdefgh";

    // For a fixed length of matched portion, the cases are:
    let queries = [
        "abcd",  // case 0: a text prefix, and query prefix.
        "cdef",  // case 1: a text non-prefix, and query prefix.
        "xabcd", // case 2: a text prefix, and query non-prefix.
        "xcdef", // case 3: a text non-prefix, and query non-prefix.
    ];

    let relevance0 = calculate_relevance(queries[0], text);
    let relevance1 = calculate_relevance(queries[1], text);
    let relevance2 = calculate_relevance(queries[2], text);
    let relevance3 = calculate_relevance(queries[3], text);

    // Only case 0 gets a prefix boost, and the boost is fairly high.
    let prefix_score_boost = 0.25;

    assert!(relevance0 > relevance1 + prefix_score_boost);
    assert!(relevance0 > relevance2 + prefix_score_boost);
    assert!(relevance0 > relevance3 + prefix_score_boost);
}

#[test]
fn benchmark_prefix_vs_contiguous_block_single_token() {
    // Prefix matching and the longest contiguous block both apply here. The C++
    // only computes the score and does not check it.
    let text = "ababc";
    let query = "abc";

    let _relevance = calculate_relevance(query, text);
}

#[test]
fn benchmark_prefix_vs_contiguous_block_multi_token() {
    // See the single token test above. The score is computed but not checked.
    let text = "abxyz wabc";
    let query = "abc";

    let _relevance = calculate_relevance(query, text);
}

struct HitCase {
    text: &'static str,
    query: &'static str,
    expect: &'static str,
    use_acronym_matcher: bool,
}

#[test]
fn benchmark_hits_match_highest_matching_algorithm() {
    let mut match_ = FuzzyTokenizedStringMatch::default();

    let test_cases = [
        // Prefix Matcher is favored over Sequence Matcher.
        HitCase {
            text: "xyzabc abcdef",
            query: "abc",
            expect: "xyzabc [abc]def",
            use_acronym_matcher: true,
        },
        HitCase {
            text: "xyzabc abcdef",
            query: "abc",
            expect: "xyzabc [abc]def",
            use_acronym_matcher: false,
        },
        // Acronym Matcher is favored over Sequence Matcher.
        HitCase {
            text: "dabc axyz bxyz cxzy",
            query: "abc",
            expect: "dabc [a]xyz [b]xyz [c]xzy",
            use_acronym_matcher: true,
        },
        HitCase {
            text: "dabc axyz bxyz cxzy",
            query: "abc",
            expect: "d[abc] axyz bxyz cxzy",
            use_acronym_matcher: false,
        },
        // Prefix Matcher at first token is favored over Acronym Matcher.
        HitCase {
            text: "abcxyz bxyz cxzy",
            query: "abc",
            expect: "[abc]xyz bxyz cxzy",
            use_acronym_matcher: true,
        },
        HitCase {
            text: "abcxyz bxyz cxzy",
            query: "abc",
            expect: "[abc]xyz bxyz cxzy",
            use_acronym_matcher: false,
        },
        // Acronym Matcher is favored over Prefix Matcher at non-first token.
        HitCase {
            text: "def abcxyz bxyz cxzy",
            query: "abc",
            expect: "def [a]bcxyz [b]xyz [c]xzy",
            use_acronym_matcher: true,
        },
        HitCase {
            text: "def abcxyz bxyz cxzy",
            query: "abc",
            expect: "def [abc]xyz bxyz cxzy",
            use_acronym_matcher: false,
        },
    ];

    for test_case in &test_cases {
        let query = tokenized(test_case.query);
        let text = tokenized(test_case.text);

        match_.relevance(
            &query,
            &text,
            USE_WEIGHTED_RATIO,
            STRIP_DIACRITICS,
            test_case.use_acronym_matcher,
            &TestServices,
        );

        assert_eq!(test_case.expect, match_hit(test_case.text, match_.hits()));
    }
}

#[test]
fn benchmark_prefix_varied_word_order_multi_token() {
    let text = "abcd efgh ijkl";
    let queries = [
        "abcd ef", "abcd ij", "efgh ab", "efgh ij", "ijkl ab", "ijkl ef",
    ];
    let mut scores: Vec<f64> = queries
        .iter()
        .map(|query| calculate_relevance(query, text))
        .collect();
    // A prefix match gets a score boost when the matched token is the first
    // token of both text and query.
    scores[0] -= 0.04;
    scores[1] -= 0.04;
    expect_all_nearly_equal(&scores, 0.01);
}

#[test]
fn benchmark_prefix_multiple_same_length_matches_multi_token() {
    let mut match_ = FuzzyTokenizedStringMatch::default();
    let text = "abcde abfgh abijk";
    let query = "ab";

    match_.relevance(
        &tokenized(query),
        &tokenized(text),
        USE_WEIGHTED_RATIO,
        false,
        false,
        &TestServices,
    );

    // Where several same-length prefix matches are possible, the earliest wins.
    assert_eq!(match_.hits().len(), 1);
    assert_eq!(match_.hits().first().map(Range::start), Some(0));
    assert_eq!(match_.hits().first().map(Range::end), Some(2));
}

#[test]
fn benchmark_prefix_multiple_possible_varied_length_matches_multi_token() {
    let mut match_ = FuzzyTokenizedStringMatch::default();
    let text = "abxyz abcwv abcdt";
    let query = "abcde";

    match_.relevance(
        &tokenized(query),
        &tokenized(text),
        USE_WEIGHTED_RATIO,
        false,
        false,
        &TestServices,
    );

    // Expect a single hit, for the "abcd" of "abcdt".
    assert_eq!(match_.hits().len(), 1);
    assert_eq!(match_.hits().first().map(Range::start), Some(12));
    assert_eq!(match_.hits().first().map(Range::end), Some(16));
}

// The longest a relevance calculation may take.
const CALCULATION_TIME_UPPER_BOUND: std::time::Duration = std::time::Duration::from_millis(20);

#[test]
fn benchmark_stress_test_long_text() {
    // The same as the long query test below, with text and query reversed.
    let text = "a".repeat(300);

    let query_high_match = "a".repeat(25);
    let query_low_match = "bbbbbcccccbbbbbaaaaabbbbbcccccbbbbb";
    let query_no_match = "b".repeat(25);
    let queries = [
        query_high_match,
        query_low_match.to_string(),
        query_no_match,
    ];

    for query in &queries {
        let start_time = std::time::Instant::now();
        let _relevance = calculate_relevance(query, &text);
        let elapsed_time = start_time.elapsed();

        assert!(elapsed_time < CALCULATION_TIME_UPPER_BOUND);
    }
}

#[test]
fn benchmark_stress_test_long_query() {
    // The same as the long text test above, with text and query reversed.
    let query = "a".repeat(300);

    let text_high_match = "a".repeat(25);
    let text_low_match = "bbbbbcccccbbbbbaaaaabbbbbcccccbbbbb";
    let text_no_match = "b".repeat(25);
    let texts = [text_high_match, text_low_match.to_string(), text_no_match];

    for text in &texts {
        let start_time = std::time::Instant::now();
        let _relevance = calculate_relevance(&query, text);
        let elapsed_time = start_time.elapsed();

        assert!(elapsed_time < CALCULATION_TIME_UPPER_BOUND);
    }
}

#[test]
fn benchmark_stress_test_long_text_long_query() {
    let text = "a".repeat(300);

    let query_high_match = "a".repeat(300);
    let query_low_match = format!("{}{}{}", "b".repeat(140), "a".repeat(20), "b".repeat(140));
    let query_no_match = "b".repeat(300);
    let queries = [query_high_match, query_low_match, query_no_match];

    for query in &queries {
        let start_time = std::time::Instant::now();
        let _relevance = calculate_relevance(query, &text);
        let elapsed_time = start_time.elapsed();

        assert!(elapsed_time < CALCULATION_TIME_UPPER_BOUND);
    }
}

#[test]
fn benchmark_stress_test_many_tokens() {
    let text = "aaa bbb ccc ddd eee fff ggg hhh iii jjj kkk lll mmm nnn ooo ppp qqq \
                rrr sss ttt uuu vvv www xxx yyy zzz";
    let query = "zzz yyy xxx www vvv uuu ttt sss rrr qqq ppp ooo nnn mmm lll kkk jjj \
                 iii hhh ggg fff eee ddd ccc bbb aaa";

    let start_time = std::time::Instant::now();
    let _relevance = calculate_relevance(query, text);
    let elapsed_time = start_time.elapsed();

    assert!(elapsed_time < CALCULATION_TIME_UPPER_BOUND);
}

// Benchmarking section 2: non-abstract test cases. The C++ prints the scores of
// most of these with VLOG and does not check them. They are computed here.

#[test]
fn benchmark_apps_short_names_multi_block() {
    let query1 = "chat";
    let texts1 = ["Chat", "Caret", "Calendar", "Camera", "Chrome"];
    for text in texts1 {
        let _relevance = calculate_relevance(query1, text);
    }

    let query2 = "ses";
    let texts2 = ["Sheets", "Slides"];
    for text in texts2 {
        let _relevance = calculate_relevance(query2, text);
    }
}

#[test]
fn benchmark_assistant_and_games_weather() {
    let query = "weather";
    let texts = ["weather", "War Thunder", "Man Eater"];
    for text in texts {
        let _relevance = calculate_relevance(query, text);
    }
}

#[test]
fn benchmark_chrome_multi_block() {
    let text = "Chrome";
    // "c", "ch" and "chr" are not multiblock matches, but are included for
    // comparison.
    let queries = [
        "c", "ch", "chr", "co", "com", "cho", "che", "cr", "cro", "cre", "ho", "hom", "hoe", "roe",
    ];
    for query in queries {
        let _relevance = calculate_relevance(query, text);
    }
}

#[test]
fn benchmark_chrome_prefix() {
    let texts = ["Chrome", "Google Chrome"];
    let queries = ["c", "ch", "chr", "chro", "chrom", "chrome"];
    for text in texts {
        let scores: Vec<f64> = queries
            .iter()
            .map(|query| calculate_relevance(query, text))
            .collect();
        expect_mostly_increasing(&scores, 0.001);
    }
}

#[test]
fn benchmark_chrome_transposition() {
    let text = "Chrome";
    // Single character-pair transpositions.
    let queries = ["chrome", "hcrome", "crhome", "chorme", "chroem"];
    for query in queries {
        let _relevance = calculate_relevance(query, text);
    }
}

#[test]
fn benchmark_games_ark() {
    let query = "ark";
    // Guidelines: favor full token matches over partial ones, favor prefix
    // matches over non-prefix ones, and do not penalize unmatched text length.
    let texts = ["Pixark", "LOST ARK", "ARK: Survival Evolved"];
    let scores: Vec<f64> = texts
        .iter()
        .map(|text| calculate_relevance(query, text))
        .collect();
    expect_strictly_increasing(&scores);
}

#[test]
fn benchmark_games_assassins_creed() {
    let text = "Assassin's Creed";
    // Variations on punctuation and spelling.
    let queries = [
        "assassin",
        "assassin'",
        "assassin's",
        "assassins",
        "assasin",
        "assasin's",
        "assasins",
    ];
    for query in queries {
        let _relevance = calculate_relevance(query, text);
    }
}

#[test]
fn benchmark_keyboard_shortcuts_screenshot() {
    let query = "screenshot";
    let texts = [
        "Take fullscreen screenshot",
        "Take partial screenshot/recording",
        "Take screenshot/recording",
    ];
    for text in texts {
        let _relevance = calculate_relevance(query, text);
    }
}

#[test]
fn benchmark_keyboard_shortcuts_desk() {
    let text = "Create a new desk";
    let queries_strict_prefix = [
        "crea",
        "creat",
        "create",
        "create ",
        "create a",
        "create a ",
        "create a n",
        "create a ne",
        "create a new",
        "create a new ",
        "create a new d",
        "create a new de",
        "create a new des",
        "create a new desk",
    ];
    let queries_missing_words = [
        "new ",
        "desk",
        "new d",
        "new de",
        "new des",
        "new desk",
        "create d",
        "create n",
        "create de",
        "create ne",
        "create a d",
        "create a de",
        "create new",
        "create des",
        "create new ",
        "create desk",
        "create a des",
        "create new d",
        "create a desk",
        "create new de",
        "create new des",
        "create new desk",
    ];

    let scores: Vec<f64> = queries_strict_prefix
        .iter()
        .map(|query| calculate_relevance(query, text))
        .collect();
    // A flexible, rather than strict, increase is allowed.
    expect_mostly_increasing(&scores, 0.005);

    let scores: Vec<f64> = queries_missing_words
        .iter()
        .map(|query| calculate_relevance(query, text))
        .collect();
    // With word order flexibility, the scores should increase with the query
    // length. A flexible, rather than strict, increase is allowed.
    expect_mostly_increasing(&scores, 0.005);
}

#[test]
fn benchmark_keyboard_shortcuts_emoji_picker() {
    let text = "Open Emoji picker";
    let queries = ["emoj", "emoji", "emoji ", "emoji p", "emoji pi"];
    let scores: Vec<f64> = queries
        .iter()
        .map(|query| calculate_relevance(query, text))
        .collect();
    expect_mostly_increasing(&scores, 0.001);
    expect_all_nearly_equal_to(&scores, 0.9, 0.1);
}

#[test]
fn benchmark_keyboard_shortcuts_incognito_window() {
    let text = "Open a new window in incognito mode";
    let queries = ["new window incognito", "new incognito window"];
    let scores: Vec<f64> = queries
        .iter()
        .map(|query| calculate_relevance(query, text))
        .collect();
    expect_all_nearly_equal(&scores, EPS);
}

#[test]
fn benchmark_settings_preferences() {
    let query = "preferences";
    let texts = [
        "Android preferences",
        "Caption preferences",
        "System preferences",
        "External storage preferences",
    ];
    let scores: Vec<f64> = texts
        .iter()
        .map(|text| calculate_relevance(query, text))
        .collect();
    expect_all_nearly_equal(&scores, EPS);
}

// Per-method tests. These check the individual methods, not the scores above.

fn partial_ratio(query: &str, text: &str) -> f64 {
    FuzzyTokenizedStringMatch::partial_ratio(&u16s(query), &u16s(text))
}

fn token_set_ratio(query: &str, text: &str, partial: bool) -> f64 {
    FuzzyTokenizedStringMatch::token_set_ratio(&tokenized(query), &tokenized(text), partial)
}

fn token_sort_ratio(query: &str, text: &str, partial: bool) -> f64 {
    FuzzyTokenizedStringMatch::token_sort_ratio(&tokenized(query), &tokenized(text), partial)
}

fn weighted_ratio(query: &str, text: &str) -> f64 {
    FuzzyTokenizedStringMatch::weighted_ratio(&tokenized(query), &tokenized(text))
}

fn prefix_matcher_score(query: &str, text: &str) -> f64 {
    FuzzyTokenizedStringMatch::prefix_match_score(&tokenized(query), &tokenized(text))
}

#[test]
fn partial_ratio_test() {
    assert!((partial_ratio("abcde", "ababcXXXbcdeY") - 0.6).abs() < 0.1);
    assert!((partial_ratio("big string", "strength") - 0.7).abs() < 0.1);
    assert_eq!(partial_ratio("abc", ""), 0.0);
    assert!((partial_ratio("different in order", "order text") - 0.6).abs() < 0.1);
}

#[test]
fn token_set_ratio_test() {
    {
        let query = "order different in";
        let text = "text order";
        assert_eq!(token_set_ratio(query, text, true), 1.0);
        assert!((token_set_ratio(query, text, false) - 0.6).abs() < 0.1);
    }
    {
        let query = "short text";
        let text = "this text is really really really long";
        assert_eq!(token_set_ratio(query, text, true), 1.0);
        assert!((token_set_ratio(query, text, false) - 0.5).abs() < 0.1);
    }
    {
        let query = "common string";
        let text = "nothing is shared";
        assert!((token_set_ratio(query, text, true) - 0.3).abs() < 0.1);
        assert!((token_set_ratio(query, text, false) - 0.3).abs() < 0.1);
    }
    {
        let query = "token shared token same shared same";
        let text = "token shared token text text long";
        assert_eq!(token_set_ratio(query, text, true), 1.0);
        assert!((token_set_ratio(query, text, false) - 0.8).abs() < 0.1);
    }
}

#[test]
fn token_sort_ratio_test() {
    {
        let query = "order different in";
        let text = "text order";
        assert!((token_sort_ratio(query, text, true) - 0.6).abs() < 0.1);
        assert!((token_sort_ratio(query, text, false) - 0.3).abs() < 0.1);
    }
    {
        let query = "short text";
        let text = "this text is really really really long";
        assert_eq!(token_sort_ratio(query, text, true), 0.5 * 0.9_f64.powf(1.0));
        assert!((token_sort_ratio(query, text, false) - 0.3).abs() < 0.1);
    }
    {
        let query = "common string";
        let text = "nothing is shared";
        assert!((token_sort_ratio(query, text, true) - 0.3).abs() < 0.1);
        assert!((token_sort_ratio(query, text, false) - 0.3).abs() < 0.1);
    }
}

#[test]
fn weighted_ratio_test() {
    assert!((weighted_ratio("anonymous", "famous") - 0.6).abs() < 0.1);
    assert!((weighted_ratio("Clash.of.clan", "ClashOfTitan") - 0.8).abs() < 0.1);
    assert!((weighted_ratio("final fantasy", "finalfantasy") - 0.9).abs() < 0.1);
    assert!(
        (weighted_ratio(
            "short text!!!",
            "this sentence is much much much much much longer than the text before"
        ) - 0.6)
            .abs()
            < 0.1
    );
}

#[test]
fn prefix_matcher_test() {
    assert!((prefix_matcher_score("clas", "Clash of Clan") - 0.94).abs() < 0.01);
    assert!((prefix_matcher_score("clash clan", "Clash of Clan") - 0.99).abs() < 0.01);
    assert!((prefix_matcher_score("clan clash", "Clash of Clan") - 0.98).abs() < 0.01);
    assert!((prefix_matcher_score("clashofclan", "Clash of Clan") - 1.0).abs() < 0.01);
    assert_eq!(prefix_matcher_score("coc", "Clash of Clan"), 0.0);
    assert_eq!(prefix_matcher_score("c o c", "Clash of Clan"), 0.0);
    assert!((prefix_matcher_score("wifi", "wi-fi") - 0.94).abs() < 0.01);
    assert_eq!(prefix_matcher_score("clam", "Clash of Clan"), 0.0);
    assert_eq!(prefix_matcher_score("rp", "Remove Google Play Store"), 0.0);
    assert!((prefix_matcher_score("remove play", "Remove Google Play Store") - 1.0).abs() < 0.01);
    assert!((prefix_matcher_score("google play", "Remove Google Play Store") - 0.99).abs() < 0.01);
}

fn acronym_match_score(query: &str, text: &str) -> f64 {
    FuzzyTokenizedStringMatch::acronym_match_score(
        &tokenized(query),
        &tokenized(text),
        &TestServices,
    )
}

#[test]
fn acronym_match_test() {
    assert!((acronym_match_score("coc", "Clash of Clan") - 0.84).abs() < 0.01);
    // Spaces in the query are not allowed for acronym matching. The open
    // question is noted in the C++.
    assert_eq!(acronym_match_score("c o c", "Clash of Clan"), 0.0);
    assert_eq!(acronym_match_score("cloc", "Clash of Clan"), 0.0);
}

#[test]
fn param_threshold_test() {
    let mut match_ = FuzzyTokenizedStringMatch::default();
    let mut relevance = |query: &str, text: &str| {
        match_.relevance(
            &tokenized(query),
            &tokenized(text),
            true,
            false,
            false,
            &TestServices,
        )
    };
    assert!(relevance("anonymous", "famous") < 0.64);
    assert!(relevance("CC", "Clash Of Clan") < 0.5);
    assert!(relevance("Clash.of.clan", "ClashOfTitan") < 0.77);
}

#[test]
fn exact_text_match_test() {
    let mut match_ = FuzzyTokenizedStringMatch::default();
    let query = "yat";
    let text = "YaT";
    let relevance = match_.relevance(
        &tokenized(query),
        &tokenized(text),
        false,
        false,
        false,
        &TestServices,
    );
    assert!(relevance > 0.35);
    assert_eq!(relevance, 1.0);
    assert_eq!(match_.hits().len(), 1);
    assert_eq!(match_.hits().first().map(Range::start), Some(0));
    assert_eq!(match_.hits().first().map(Range::end), Some(3));
}

#[test]
fn diacritics_strip_test() {
    let mut match_ = FuzzyTokenizedStringMatch::default();
    let text = "áêïôu";
    let queries = ["aeiou", "ÀēíÔù", "aÉiøÚ", "ÅĒÎÓÙ"];
    let scores: Vec<f64> = queries
        .iter()
        .map(|query| {
            match_.relevance(
                &tokenized(query),
                &tokenized(text),
                USE_WEIGHTED_RATIO,
                true,
                USE_ACRONYM_MATCHER,
                &TestServices,
            )
        })
        .collect();
    expect_all_nearly_equal(&scores, EPS);
}
