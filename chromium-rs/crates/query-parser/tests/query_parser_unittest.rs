// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/query_parser/query_parser_unittest.cc`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use query_parser::{
    does_query_match_text, does_query_match_words, extract_query_words, parse_query,
    parse_query_nodes, parse_query_words, MatchingAlgorithm,
};

fn u16s(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn to_string(units: &[u16]) -> String {
    String::from_utf16(units).expect("valid UTF-16")
}

// Test helper: converts a user query to a SQLite query string.
fn query_to_string(query: &str) -> String {
    let (sqlite_query, _) = parse_query(&u16s(query), MatchingAlgorithm::Default);
    to_string(&sqlite_query)
}

// Basic multi-word queries, including prefix matching.
#[test]
fn simple_queries() {
    assert_eq!("", query_to_string(" "));
    assert_eq!("singleword*", query_to_string("singleword"));
    assert_eq!("spacedout*", query_to_string("  spacedout "));
    assert_eq!("foo* bar*", query_to_string("foo bar"));
    // Short words aren't prefix matches. For Korean Hangul
    // the minimum is 2 while for other scripts, it's 3.
    assert_eq!("f b", query_to_string(" f b"));
    // KA JANG
    assert_eq!("\u{AC00} \u{C7A5}", query_to_string(" \u{AC00} \u{C7A5}"));
    assert_eq!("foo* bar*", query_to_string(" foo   bar "));
    // KA-JANG BICH-GO
    assert_eq!(
        "\u{AC00}\u{C7A5}* \u{BE5B}\u{ACE0}*",
        query_to_string("\u{AC00}\u{C7A5} \u{BE5B}\u{ACE0}")
    );
}

// Quoted substring parsing.
#[test]
fn quoted() {
    // ASCII quotes
    assert_eq!("\"Quoted\"", query_to_string("\"Quoted\""));
    // Missing end quotes
    assert_eq!("\"miss end\"", query_to_string("\"miss end"));
    // Missing begin quotes
    assert_eq!("miss* beg*", query_to_string("miss beg\""));
    // Weird formatting
    assert_eq!(
        "\"Many\" \"quotes\"",
        query_to_string("\"Many   \"\"quotes")
    );
}

// Apostrophes within words should be preserved, but otherwise stripped.
#[test]
fn apostrophes() {
    assert_eq!("foo* bar's*", query_to_string("foo bar's"));
    assert_eq!("l'foo*", query_to_string("l'foo"));
    assert_eq!("foo*", query_to_string("'foo"));
}

// Special characters.
#[test]
fn special_chars() {
    assert_eq!(
        "foo* the* bar*",
        query_to_string("!#:/*foo#$*;'* the!#:/*bar")
    );
}

#[test]
fn num_words() {
    let data: [(&str, usize); 4] = [
        ("blah", 1),
        ("foo \"bar baz\"", 3),
        ("foo \"baz\"", 2),
        ("foo \"bar baz\"  blah", 4),
    ];
    for (input, expected_word_count) in data {
        let (_, count) = parse_query(&u16s(input), MatchingAlgorithm::Default);
        assert_eq!(expected_word_count, count, "input: {input}");
    }
}

#[test]
fn parse_query_nodes_and_match() {
    // (query, text, matches, m1_start, m1_end, m2_start, m2_end)
    let data: [(&str, &str, bool, usize, usize, usize, usize); 16] = [
        ("foo", "fooey foo", true, 0, 3, 6, 9),
        ("foo foo", "foo", true, 0, 3, 0, 0),
        ("foo fooey", "fooey", true, 0, 5, 0, 0),
        ("fooey foo", "fooey", true, 0, 5, 0, 0),
        ("foo fooey bar", "bar fooey", true, 0, 3, 4, 9),
        ("blah", "blah", true, 0, 4, 0, 0),
        ("blah", "foo", false, 0, 0, 0, 0),
        ("blah", "blahblah", true, 0, 4, 0, 0),
        ("blah", "foo blah", true, 4, 8, 0, 0),
        ("foo blah", "blah", false, 0, 0, 0, 0),
        ("foo blah", "blahx foobar", true, 0, 4, 6, 9),
        ("\"foo blah\"", "foo blah", true, 0, 8, 0, 0),
        ("\"foo blah\"", "foox blahx", false, 0, 0, 0, 0),
        ("\"foo blah\"", "foo blah", true, 0, 8, 0, 0),
        ("\"foo blah\"", "\"foo blah\"", true, 1, 9, 0, 0),
        ("foo blah", "\"foo bar blah\"", true, 1, 4, 9, 13),
    ];
    for (query, text, matches, m1_start, m1_end, m2_start, m2_end) in data {
        let query_nodes = parse_query_nodes(&u16s(query), MatchingAlgorithm::Default);
        let result = does_query_match_text(&u16s(text), &query_nodes);
        assert_eq!(matches, result.is_some(), "query={query} text={text}");
        let match_positions = result.unwrap_or_default();
        let mut offset = 0;
        if m1_start != 0 || m1_end != 0 {
            assert!(!match_positions.is_empty());
            assert_eq!(m1_start, match_positions[0].0, "query={query}");
            assert_eq!(m1_end, match_positions[0].1, "query={query}");
            offset += 1;
        }
        if m2_start != 0 || m2_end != 0 {
            assert_eq!(1 + offset, match_positions.len(), "query={query}");
            assert_eq!(m2_start, match_positions[offset].0, "query={query}");
            assert_eq!(m2_end, match_positions[offset].1, "query={query}");
        }
    }
}

#[test]
fn parse_query_words_test() {
    // (text, word_count, w1, w2, w3)
    let data: [(&str, usize, &str, &str, &str); 4] = [
        ("foo", 1, "foo", "", ""),
        ("foo bar", 2, "foo", "bar", ""),
        ("\"foo bar\"", 2, "foo", "bar", ""),
        ("\"foo bar\" a", 3, "foo", "bar", "a"),
    ];
    for (text, word_count, w1, w2, w3) in data {
        let results = parse_query_words(&u16s(text), MatchingAlgorithm::Default);
        assert_eq!(word_count, results.len(), "text={text}");
        assert_eq!(w1, to_string(&results[0]));
        if results.len() == 2 {
            assert_eq!(w2, to_string(&results[1]));
        }
        if results.len() == 3 {
            assert_eq!(w3, to_string(&results[2]));
        }
    }
}

#[test]
fn parse_query_nodes_and_match_exact() {
    // (query, find_in_text, matches)
    let data: [(&str, &str, bool); 15] = [
        // Trivial cases.
        ("blah", "blah", true),
        ("blah", "foo", false),
        ("blah", "blahblah", false),
        ("blah", "foo blah", true),
        ("foo blah", "blah", false),
        ("foo blah", "blahx foobar", false),
        // Verify some prefix-match edge cases.
        ("foo", "fooey foo", true),
        ("foo foo", "foo", true),
        // Query contains a term that doesn't have an exact match in the text.
        ("foo fooey", "fooey", false),
        ("fooey foo", "fooey", false),
        ("foo fooey bar", "bar fooey", false),
        // Verify that quotes still work correctly.
        ("\"foo blah\"", "foo blah", true),
        ("\"foo blah\"", "foox blahx", false),
        ("\"foo blah\"", "\"foo blah\"", true),
        ("foo blah", "\"foo bar blah\"", true),
    ];
    for (query, find_in_text, matches) in data {
        let find_in_words = extract_query_words(&u16s(find_in_text));
        let query_nodes = parse_query_nodes(&u16s(query), MatchingAlgorithm::Default);
        assert_eq!(
            matches,
            does_query_match_words(&find_in_words, &query_nodes, true),
            "query={query} find_in_text={find_in_text}"
        );
    }
}
