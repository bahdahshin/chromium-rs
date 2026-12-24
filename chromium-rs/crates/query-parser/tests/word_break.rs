// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Checks for the word splitter in `src/word_break.rs`. The expected values
//! follow the ICU word rules that the C++ `BREAK_WORD` iterator uses, as
//! described in UAX #29.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use query_parser::{parse_query, parse_query_words, MatchingAlgorithm};

fn u16s(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn words(text: &str) -> Vec<String> {
    parse_query_words(&u16s(text), MatchingAlgorithm::Default)
        .iter()
        .map(|w| String::from_utf16(w).expect("valid UTF-16"))
        .collect()
}

// WB13a and WB13b: ExtendNumLet (for example `_`) joins letters and numbers.
#[test]
fn underscore_joins_letters_and_numbers() {
    assert_eq!(vec!["foo_bar"], words("foo_bar"));
    assert_eq!(vec!["a_1"], words("a_1"));
    assert_eq!(vec!["_foo"], words("_foo"));
    assert_eq!(vec!["foo_"], words("foo_"));
}

// ICU gives a lone underscore no word status, but a longer run is a word.
// Found by comparing with the C++.
#[test]
fn only_runs_of_underscores_are_words() {
    assert!(words("_").is_empty());
    assert_eq!(vec!["__"], words("__"));
    assert_eq!(vec!["foo", "__", "bar"], words("foo __ bar"));
    assert_eq!(vec!["foo", "bar"], words("foo _ bar"));
}

// WB4: combining marks and format characters stay with the letter before them.
// Found by comparing with the C++.
#[test]
fn marks_and_format_characters_attach() {
    assert_eq!(vec!["e\u{301}t"], words("e\u{301}t"));
    assert_eq!(vec!["co\u{AD}op"], words("co\u{AD}op"));
    // Not after a line break or at the start of the text.
    assert_eq!(vec!["a"], words("\u{301}a"));
    assert_eq!(vec!["b", "a"], words("b\n\u{301}a"));
}

#[test]
fn underscore_word_gets_prefix_star() {
    let (sqlite, count) = parse_query(&u16s("_foo"), MatchingAlgorithm::Default);
    assert_eq!("_foo*", String::from_utf16(&sqlite).expect("valid UTF-16"));
    assert_eq!(1, count);
}

// WB13: Katakana joins Katakana, and does not join Latin letters (WB5 covers
// only ALetter pairs).
#[test]
fn katakana_run_is_one_word() {
    assert_eq!(
        vec!["\u{30AB}\u{30BF}\u{30AB}\u{30CA}"],
        words("\u{30AB}\u{30BF}\u{30AB}\u{30CA}")
    );
}

#[test]
fn katakana_and_latin_letters_split() {
    assert_eq!(vec!["\u{30A2}", "bc"], words("\u{30A2}bc"));
    assert_eq!(vec!["abc", "\u{30A2}"], words("abc\u{30A2}"));
}

#[test]
fn katakana_joins_underscore() {
    assert_eq!(vec!["\u{30A2}_\u{30A4}"], words("\u{30A2}_\u{30A4}"));
}

// U+216B ROMAN NUMERAL TWELVE is a letter number (Nl). It is alphabetic, so it
// is a letter, and MidNum joins only numbers. The two numerals do not join.
#[test]
fn letter_number_is_a_letter() {
    assert_eq!(vec!["\u{216B}", "\u{216B}"], words("\u{216B},\u{216B}"));
}
