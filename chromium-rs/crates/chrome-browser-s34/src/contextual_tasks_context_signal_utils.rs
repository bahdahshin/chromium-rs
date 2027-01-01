// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/contextual_tasks/contextual_tasks_context_signal_utils.h`
//! and `contextual_tasks_context_signal_utils.cc`.
//!
//! The text is kept as bytes, as the C++ `std::string` is. ASCII case folding
//! and the C-locale `std::ispunct` only touch ASCII bytes.

use std::collections::BTreeSet;

/// `kStopWords`: words that do not count as matches.
const STOP_WORDS: &[&[u8]] = &[
    b"a", b"an", b"the", b"and", b"but", b"or", b"is", b"are", b"was", b"were", b"be", b"been",
    b"being", b"in", b"on", b"at", b"of", b"for", b"with", b"it", b"its", b"if", b"that", b"this",
    b"those", b"these", b"i", b"me", b"my", b"he", b"she", b"we", b"you", b"from", b"by", b"not",
    b"no", b"will", b"wasn", b"weren", b"hasn", b"haven", b"hadn", b"don", b"doesn", b"didn",
    b"can", b"could", b"should", b"would", b"s", b"t",
];

/// `base::TRIM_WHITESPACE` on bytes: trims the six ASCII whitespace characters
/// from both ends.
fn trim_ascii_whitespace_bytes(bytes: &[u8]) -> &[u8] {
    let is_whitespace = |byte: &u8| matches!(*byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0B | 0x0C);
    let start = bytes
        .iter()
        .position(|byte| !is_whitespace(byte))
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|byte| !is_whitespace(byte))
        .map_or(start, |last| last + 1);
    bytes.get(start..end).unwrap_or(&[])
}

/// `GetNormalizedString`: the text in lowercase ASCII, with every ASCII
/// punctuation character replaced by a space (`std::ispunct` in the C locale).
fn get_normalized_string(text: &[u8]) -> Vec<u8> {
    text.iter()
        .map(|&byte| {
            let lower = byte.to_ascii_lowercase();
            if lower.is_ascii_punctuation() {
                b' '
            } else {
                lower
            }
        })
        .collect()
}

/// The words of `normalized`: the pieces between spaces, each trimmed of the six
/// ASCII whitespace characters, without the empty ones (`TRIM_WHITESPACE`,
/// `SPLIT_WANT_NONEMPTY`).
fn split_words(normalized: &[u8]) -> Vec<&[u8]> {
    normalized
        .split(|&byte| byte == b' ')
        .map(trim_ascii_whitespace_bytes)
        .filter(|word| !word.is_empty())
        .collect()
}

/// `NormalizeAndTokenize`: the distinct normalized words of `text`.
fn normalize_and_tokenize(text: &[u8]) -> BTreeSet<Vec<u8>> {
    let normalized = get_normalized_string(text);
    split_words(&normalized)
        .into_iter()
        .map(<[u8]>::to_vec)
        .collect()
}

/// `GetMatchingWordsCount`: the number of words of `query` that are not stop
/// words and that also occur in `candidate`, each distinct query word counted
/// once. The texts are normalized first.
pub fn get_matching_words_count(query: &[u8], candidate: &[u8]) -> i32 {
    let query_words = normalize_and_tokenize(query);
    let candidate_words = normalize_and_tokenize(candidate);
    let mut num_matching_words: i32 = 0;
    for word in &query_words {
        if !STOP_WORDS.contains(&word.as_slice()) && candidate_words.contains(word) {
            num_matching_words += 1;
        }
    }
    num_matching_words
}

/// `GetWordCount`: the number of words in `text` after normalization. Repeated
/// words are counted each time.
pub fn get_word_count(text: &[u8]) -> i32 {
    let normalized = get_normalized_string(text);
    // The C++ casts the size to `int`, which wraps for a very large count.
    split_words(&normalized).len() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matching(query: &str, candidate: &str) -> i32 {
        get_matching_words_count(query.as_bytes(), candidate.as_bytes())
    }

    fn words(text: &str) -> i32 {
        get_word_count(text.as_bytes())
    }

    #[test]
    fn matching_words_query_or_candidate_empty() {
        assert_eq!(matching("", "Page Title"), 0);
        assert_eq!(matching("Query", ""), 0);
        assert_eq!(matching("", ""), 0);
    }

    #[test]
    fn matching_words_query_or_candidate_have_punctuations() {
        assert_eq!(matching("?! ,", "  ...  "), 0);
        assert_eq!(matching("Query", "  ...  "), 0);
        assert_eq!(matching("?! ,", "Title"), 0);
        assert_eq!(matching("test, query!", "This is a test query..."), 2);
        assert_eq!(matching("test-query", "This is a test query"), 2);
    }

    #[test]
    fn matching_words_query_and_candidate_have_no_match() {
        assert_eq!(matching("no match", "This is a test query"), 0);
    }

    #[test]
    fn matching_words_query_has_only_stop_words() {
        assert_eq!(matching("this is a", "This is a test query"), 0);
    }

    #[test]
    fn matching_words_query_and_candidates_have_matches() {
        assert_eq!(matching("what's the weather", "Weather forecast"), 1);
        assert_eq!(matching("test query", "This is a test query"), 2);
        assert_eq!(matching("this is a test query", "Test query"), 2);
        assert_eq!(matching("test query example", "This is a test query"), 2);
    }

    #[test]
    fn matching_words_query_has_duplicate_matching_words() {
        assert_eq!(matching("test test query", "This is a test query"), 2);
    }

    #[test]
    fn matching_words_normalized_text_considered() {
        assert_eq!(matching("TEST QuErY", "tHis IS a TeSt qUeRy"), 2);
        assert_eq!(matching("  test   query  ", "  This is a test query  "), 2);
    }

    #[test]
    fn word_count_empty_text() {
        assert_eq!(words(""), 0);
        assert_eq!(words("   "), 0);
    }

    #[test]
    fn word_count_text_with_only_punctuations() {
        assert_eq!(words("!?, ."), 0);
    }

    #[test]
    fn word_count_normal_text() {
        assert_eq!(words("This is a test query"), 5);
    }

    #[test]
    fn word_count_text_with_punctuations() {
        assert_eq!(words("Hello, world!"), 2);
        assert_eq!(words("test-query"), 2);
        assert_eq!(words("test.query"), 2);
    }

    #[test]
    fn word_count_text_with_extra_spaces() {
        assert_eq!(words("  This   is  a test   query  "), 5);
    }

    #[test]
    fn word_count_text_with_duplicates() {
        assert_eq!(words("test test query"), 3);
    }

    #[test]
    fn non_utf8_bytes_are_kept_as_bytes() {
        // Bytes that are not UTF-8 are not punctuation, so they stay in the word.
        assert_eq!(get_word_count(b"\xff\xfe test"), 2);
        assert_eq!(get_matching_words_count(b"\xff test", b"\xff test"), 2);
    }
}
