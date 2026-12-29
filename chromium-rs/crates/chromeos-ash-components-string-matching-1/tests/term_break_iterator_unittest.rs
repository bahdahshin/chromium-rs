// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `term_break_iterator_unittest.cc`.

use chromeos_ash_components_string_matching_1::term_break_iterator::TermBreakIterator;

fn u16s(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn text_of(term: &[u16]) -> String {
    String::from_utf16(term).unwrap_or_default()
}

#[test]
fn empty_word() {
    let empty: Vec<u16> = Vec::new();
    let mut iter = TermBreakIterator::new(&empty);
    assert!(!iter.advance());
}

#[test]
fn simple() {
    let word = u16s("simple");
    let mut iter = TermBreakIterator::new(&word);
    assert!(iter.advance());
    assert_eq!("simple", text_of(&iter.current_term()));
    assert!(!iter.advance()); // Advancing after the end is not expected.
}

#[test]
fn camel_case() {
    let word = u16s("CamelCase");
    let mut iter = TermBreakIterator::new(&word);
    assert!(iter.advance());
    assert_eq!("Camel", text_of(&iter.current_term()));
    assert!(iter.advance());
    assert_eq!("Case", text_of(&iter.current_term()));
    assert!(!iter.advance());
}

#[test]
fn lower_to_upper() {
    let word = u16s("lowerToUpper");
    let mut iter = TermBreakIterator::new(&word);
    assert!(iter.advance());
    assert_eq!("lower", text_of(&iter.current_term()));
    assert!(iter.advance());
    assert_eq!("To", text_of(&iter.current_term()));
    assert!(iter.advance());
    assert_eq!("Upper", text_of(&iter.current_term()));
    assert!(!iter.advance());
}

#[test]
fn alpha_number() {
    let word = u16s("Chromium26.0.0.0");
    let mut iter = TermBreakIterator::new(&word);
    assert!(iter.advance());
    assert_eq!("Chromium", text_of(&iter.current_term()));
    assert!(iter.advance());
    assert_eq!("26.0.0.0", text_of(&iter.current_term()));
    assert!(!iter.advance());
}

#[test]
fn starts_with_number() {
    let word = u16s("123startWithNumber");
    let mut iter = TermBreakIterator::new(&word);
    assert!(iter.advance());
    assert_eq!("123", text_of(&iter.current_term()));
    assert!(iter.advance());
    assert_eq!("start", text_of(&iter.current_term()));
    assert!(iter.advance());
    assert_eq!("With", text_of(&iter.current_term()));
    assert!(iter.advance());
    assert_eq!("Number", text_of(&iter.current_term()));
    assert!(!iter.advance());
}

#[test]
fn case_and_no_case() {
    // "English" + two Chinese chars U+4E2D U+6587 + "Word"
    let word = u16s("English中文Word");
    let mut iter = TermBreakIterator::new(&word);
    assert!(iter.advance());
    assert_eq!("English", text_of(&iter.current_term()));
    assert!(iter.advance());
    assert_eq!("中文", text_of(&iter.current_term()));
    assert!(iter.advance());
    assert_eq!("Word", text_of(&iter.current_term()));
    assert!(!iter.advance());
}
