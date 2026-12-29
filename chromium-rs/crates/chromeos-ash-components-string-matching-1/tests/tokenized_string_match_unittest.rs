// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `tokenized_string_match_unittest.cc`.

mod common;

use chromeos_ash_components_string_matching_1::tokenized_string_match::TokenizedStringMatch;
use common::TestServices;
use ui_gfx_s1::range::Range;

// Returns the text with the hits marked with brackets, e.g. "[T]ext".
fn match_hit(text: &str, hits: &[Range]) -> String {
    let mut marked: Vec<u16> = text.encode_utf16().collect();
    for hit in hits.iter().rev() {
        marked.insert(hit.end(), u16::from(b']'));
        marked.insert(hit.start(), u16::from(b'['));
    }
    String::from_utf16(&marked).unwrap_or_default()
}

fn calc(match_: &mut TokenizedStringMatch, query: &str, text: &str) -> f64 {
    let q: Vec<u16> = query.encode_utf16().collect();
    let t: Vec<u16> = text.encode_utf16().collect();
    match_.calculate_from_strings(&q, &t, &TestServices)
}

#[test]
fn not_match() {
    let cases = [
        ("", ""),
        ("", "query"),
        ("text", ""),
        ("!", "!@#$%^&*()<<<**>>>"),
        ("abd", "abcd"),
        ("cd", "abcd"),
    ];

    let mut match_ = TokenizedStringMatch::default();
    for (i, (text, query)) in cases.iter().enumerate() {
        // EXPECT_FALSE on a double: the score must be zero.
        let score = calc(&mut match_, query, text);
        assert!(score == 0.0, "Test case {i} : text={text}, query={query}");
    }
}

#[test]
fn matches() {
    let cases = [
        ("ScratchPad", "pad", "Scratch[Pad]"),
        ("Chess2", "che", "[Che]ss2"),
        ("John Doe", "john d", "[John D]oe"),
        ("Cut the rope", "cut ro", "[Cut] the [ro]pe"),
        ("Secure Shell", "she", "Secure [She]ll"),
        ("Netflix", "flix", "Net[flix]"),
        ("John Doe", "johnd", "[John D]oe"),
        ("John Doe", "doe john", "[John] [Doe]"),
        ("John Doe", "doe joh", "[Joh]n [Doe]"),
    ];

    let mut match_ = TokenizedStringMatch::default();
    for (text, query, expect) in cases {
        assert!(calc(&mut match_, query, text) != 0.0);
        assert_eq!(expect, match_hit(text, match_.hits()));
    }
}

#[test]
fn acronym_match_not_allowed() {
    let cases = [
        ("ScratchPad", "sp", "ScratchPad"),
        ("Chess2", "c2", "Chess2"),
        ("John Doe", "jdoe", "John Doe"),
        ("hello John Doe", "jdoe", "hello John Doe"),
    ];

    let mut match_ = TokenizedStringMatch::default();
    for (text, query, expect) in cases {
        assert!(calc(&mut match_, query, text) == 0.0);
        assert_eq!(expect, match_hit(text, match_.hits()));
    }
}

#[test]
fn relevance() {
    let cases = [
        // More matched chars are better.
        ("Google Chrome", "g", "go"),
        ("Google Chrome", "go", "goo"),
        ("Google Chrome", "goo", "goog"),
        ("Google Chrome", "c", "ch"),
        ("Google Chrome", "ch", "chr"),
        // Prefix match is better than middle match.
        ("Google Chrome", "ch", "go"),
        // Substring match has the lowest score.
        ("Google Chrome", "oo", "go"),
        ("Google Chrome", "oo", "ch"),
    ];

    let mut match_low = TokenizedStringMatch::default();
    let mut match_high = TokenizedStringMatch::default();
    for (i, (text, query_low, query_high)) in cases.iter().enumerate() {
        assert!(calc(&mut match_low, query_low, text) != 0.0);
        assert!(calc(&mut match_high, query_high, text) != 0.0);
        assert!(
            match_low.relevance() < match_high.relevance(),
            "Test case {i} : text={text}, query_low={query_low}, query_high={query_high}"
        );
    }
}

// More specialized tests of the absolute relevance scores.
#[test]
fn absolute_relevance() {
    let epsilon = 0.006;
    let cases = [
        ("Google Chrome", "g", 0.5),
        ("Google Chrome", "go", 0.75),
        ("Google Chrome", "goo", 0.88),
        ("Google Chrome", "goog", 0.94),
    ];

    let mut match_ = TokenizedStringMatch::default();
    for (i, (text, query, expected_score)) in cases.iter().enumerate() {
        assert!(calc(&mut match_, query, text) != 0.0);
        assert!(
            (match_.relevance() - expected_score).abs() < epsilon,
            "Test case {i} : text={text}, query={query}, expected_score={expected_score}"
        );
    }
}
