// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sequence_matcher_unittest.cc`.

use chromeos_ash_components_string_matching_1::sequence_matcher::{Match, SequenceMatcher};

fn u16s(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn match_equal(a: &Match, b: &Match) -> bool {
    a.pos_first_string == b.pos_first_string
        && a.pos_second_string == b.pos_second_string
        && a.length == b.length
}

fn sm(first: &str, second: &str, penalty: f64) -> SequenceMatcher {
    SequenceMatcher::new(&u16s(first), &u16s(second), penalty)
}

#[test]
fn test_find_longest_match() {
    let mut sequence_match = sm("miscellanious", "miscellaneous", 0.0);
    assert!(match_equal(
        &sequence_match.find_longest_match(0, 13, 0, 13),
        &Match::new(0, 0, 9)
    ));
    assert!(match_equal(
        &sequence_match.find_longest_match(7, 13, 7, 13),
        &Match::new(10, 10, 3)
    ));

    assert!(match_equal(
        &sm("", "abcd", 0.0).find_longest_match(0, 0, 0, 4),
        &Match::new(0, 0, 0)
    ));
    assert!(match_equal(
        &sm("abababbababa", "ababbaba", 0.0).find_longest_match(0, 12, 0, 8),
        &Match::new(2, 0, 8)
    ));
    assert!(match_equal(
        &sm("aaaaaa", "aaaaa", 0.0).find_longest_match(0, 6, 0, 5),
        &Match::new(0, 0, 5)
    ));
}

#[test]
fn test_get_matching_blocks() {
    let mut sequence_match = sm(
        "This is a demo sentence!!!",
        "This demo sentence is good!!!",
        0.0,
    );
    let true_matches = [
        Match::new(0, 0, 4),
        Match::new(9, 4, 14),
        Match::new(23, 26, 3),
        Match::new(26, 29, 0),
    ];
    let matches = sequence_match.get_matching_blocks();
    assert_eq!(matches.len(), 4);
    for (m, expected) in matches.iter().zip(true_matches.iter()) {
        assert!(match_equal(m, expected));
    }
}

#[test]
fn test_sequence_matcher_ratio() {
    assert_eq!(sm("abcd", "adbc", 0.0).ratio(false), 0.75);
    assert_eq!(sm("white cats", "cats white", 0.0).ratio(false), 0.5);
}

#[test]
fn test_sequence_matcher_ratio_without_penalty() {
    // Two matching blocks, total matching blocks length is 4.
    assert!((sm("word", "hello world", 0.0).ratio(false) - 0.533).abs() < 0.001);

    // One matching block, length is 4.
    assert!((sm("worl", "hello world", 0.0).ratio(false) - 0.533).abs() < 0.001);

    // No matching block at all.
    assert!((sm("abcd", "xyz", 0.0).ratio(false) - 0.0).abs() < 0.001);
}

#[test]
fn test_sequence_matcher_ratio_with_penalty() {
    // Two matching blocks, total matching blocks length is 4.
    assert!((sm("word", "hello world", 0.1).ratio(false) - 0.4825).abs() < 0.0001);
    // One matching block, length is 4.
    assert!((sm("worl", "hello world", 0.1).ratio(false) - 0.533).abs() < 0.001);

    // No matching block at all.
    assert!((sm("abcd", "xyz", 0.1).ratio(false) - 0.0).abs() < 0.001);
}

#[test]
fn test_sequence_matcher_ratio_with_text_length_agnosticism() {
    // Two matching blocks, total matching blocks length is 4.
    assert!((sm("word", "hello world", 0.0).ratio(true) - 0.615).abs() < 0.001);

    // One matching block, length is 4.
    assert!((sm("worl", "hello world", 0.0).ratio(true) - 0.615).abs() < 0.001);

    // No matching block at all.
    assert!((sm("abcd", "xyz", 0.0).ratio(false) - 0.0).abs() < 0.001);
}

#[test]
fn test_empty_strings() {
    assert_eq!(sm("", "", 0.0).ratio(false), 0.0);

    assert_eq!(sm("", "abcd", 0.0).ratio(false), 0.0);
}
