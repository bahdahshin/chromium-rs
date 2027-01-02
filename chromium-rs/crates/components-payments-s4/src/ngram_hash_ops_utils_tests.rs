// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `ngram_hash_ops_utils`.

use super::*;

/// `ReconstructStringFromTokens`.
fn reconstruct_string_from_tokens(output: &TokenizedOutput) -> String {
    let mut reconstructed = String::new();
    for &(start, len) in &output.tokens {
        reconstructed.push_str(&output.str[start..start + len]);
    }
    reconstructed
}

#[test]
fn tokenize_includes_non_alphanumeric_characters() {
    let output = tokenize(b"hi!", 100, false, false);
    assert_eq!(output.str, "^hi!$");
    assert_eq!(reconstruct_string_from_tokens(&output), "^hi!$");
}

#[test]
fn tokenize_excludes_non_alphanumeric_characters() {
    let output = tokenize(b"hi!", 100, true, false);
    assert_eq!(output.str, "^hi $");
    assert_eq!(reconstruct_string_from_tokens(&output), "^hi $");
}

#[test]
fn tokenize_with_max_tokens() {
    let output = tokenize(b"hi!", 3, true, false);
    assert_eq!(output.str, "^h$");
    assert_eq!(reconstruct_string_from_tokens(&output), "^h$");
}

#[test]
fn tokenize_non_latin_characters() {
    let output = tokenize("ありがと".as_bytes(), 100, true, false);
    assert_eq!(output.str, "^ありがと$");
    assert_eq!(reconstruct_string_from_tokens(&output), "^ありがと$");
}

#[test]
fn tokenize_incomplete_unicode_character() {
    let output = tokenize(b"a\x80", 100, true, false);
    assert_eq!(output.str, "^a$");
    assert_eq!(reconstruct_string_from_tokens(&output), "^a$");
}

#[test]
fn tokenize_lower_case_latin_characters() {
    let output = tokenize(b"HI!", 100, false, true);
    assert_eq!(output.str, "^hi!$");
    assert_eq!(reconstruct_string_from_tokens(&output), "^hi!$");
}

#[test]
fn tokenize_lower_case_non_latin_characters() {
    let output = tokenize("ありがと".as_bytes(), 100, false, true);
    assert_eq!(output.str, "^ありがと$");
    assert_eq!(reconstruct_string_from_tokens(&output), "^ありがと$");
}

#[test]
fn tokenize_lower_case_characters_with_fewer_bytes_in_lower_case() {
    // U+1E9E has three bytes in UTF-8, its lower case U+00DF has two.
    let output = tokenize("ẞẞẞẞẞẞ".as_bytes(), 100, false, true);
    assert_eq!(output.str, "^ßßßßßß$");
    assert_eq!(reconstruct_string_from_tokens(&output), "^ßßßßßß$");
}

#[test]
fn tokenize_empty_input() {
    let output = tokenize(b"", 10, true, false);
    // Tokenize should early return and contain only the prefix and suffix tokens.
    assert_eq!(output.str, "^$");
}

#[test]
fn lowercase_unicode() {
    // A string that is already lower case is unchanged.
    assert_eq!(lowercase_unicode_str(b"hello"), "hello");
    assert_eq!(lowercase_unicode_str(b"hElLo"), "hello");
    // Cyrillic has the concept of cases, so it changes.
    assert_eq!(lowercase_unicode_str("БЙп".as_bytes()), "бйп");
    // Japanese does not have cases, so it does not change.
    assert_eq!(lowercase_unicode_str("ありがと".as_bytes()), "ありがと");
}
