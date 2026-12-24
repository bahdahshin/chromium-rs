// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Turns text into tokens for the indexes (content_extraction_utils.h/.cc).
//!
//! Locales are BCP 47 strings such as "en-US". The C++ code uses
//! `base::i18n::LanguageTag`, which is not in chromium-base. Only the language
//! subtag is used here, and it is compared without canonicalization.

use std::collections::HashMap;

use crate::analyzer::Analyzer;
use crate::shared_structs::{Position, Token, U16String, WeightedPosition};

/// Returns the language subtag of a BCP 47 tag, lowercased. "zh-TW" gives "zh".
fn language_subtag(locale: &str) -> String {
    locale
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// Returns true if every code unit is ASCII. `[u16]` has no `is_ascii`.
fn is_ascii_utf16(word: &[u16]) -> bool {
    word.iter().all(|&c| c < 0x80)
}

/// Given a list of tokens, returns one token per unique content, with the
/// positions of all the input tokens that had that content.
///
/// The C++ code returns the tokens in hash-map order. This port does the same,
/// so the order of the result is not defined.
pub fn consolidate_token(tokens: &[Token]) -> Vec<Token> {
    let mut dictionary: HashMap<U16String, Vec<WeightedPosition>> =
        HashMap::with_capacity(tokens.len());
    for token in tokens {
        dictionary
            .entry(token.content.clone())
            .or_default()
            .extend(token.positions.iter().cloned());
    }

    dictionary
        .into_iter()
        .map(|(content, positions)| Token::new(content, positions))
        .collect()
}

/// Given a text, returns one token for each word that is not a stopword. The
/// word is normalized, and the position is where it is in `text`.
///
/// `locale` decides how the text is split into words, and which stopwords are
/// removed. Non-Latin locales are split in camel-case mode.
pub fn extract_content(
    content_id: &str,
    text: &[u16],
    weight: f64,
    locale: &str,
    analyzer: &dyn Analyzer,
) -> Vec<Token> {
    let words = analyzer.split_words(text, is_non_latin_locale(locale));

    let mut tokens = Vec::with_capacity(words.len());
    for word in words {
        let normalized = normalizer(&word.text, true, analyzer);
        if is_stopword(&normalized, locale) {
            continue;
        }
        // `end` is never before `start` for a word the analyzer returns. If it
        // were, the length would be zero, not a wrapped value.
        let length = word.end.saturating_sub(word.start);
        let positions = vec![WeightedPosition::new(
            weight,
            Position::new(content_id, word.start as u32, length as u32),
        )];
        tokens.push(Token::new(normalized, positions));
    }

    tokens
}

/// Returns true if the language of `locale` is written in a non-Latin script.
pub fn is_non_latin_locale(locale: &str) -> bool {
    const NON_LATIN_LOCALES: &[&str] = &[
        "am", "ar", "be", "bg", "bn", "el", "fa", "gu", "he", "hi", "hy", "ja", "ka", "kk", "km",
        "kn", "ko", "ky", "lo", "mk", "ml", "mn", "mr", "my", "pa", "ru", "sr", "ta", "te", "th",
        "uk", "zh",
    ];
    NON_LATIN_LOCALES.contains(&language_subtag(locale).as_str())
}

/// Returns true if `word` is a stopword in the language of `locale`. Only
/// English has a stopword list.
pub fn is_stopword(word: &[u16], locale: &str) -> bool {
    // A set of stopwords in English. This set is taken from the NLTK library.
    const ENGLISH_STOP_WORDS: &[&str] = &[
        "i",
        "me",
        "my",
        "myself",
        "we",
        "our",
        "ours",
        "ourselves",
        "you",
        "you're",
        "you've",
        "you'll",
        "you'd",
        "your",
        "yours",
        "yourself",
        "yourselves",
        "he",
        "him",
        "his",
        "himself",
        "she",
        "she's",
        "her",
        "hers",
        "herself",
        "it",
        "it's",
        "its",
        "itself",
        "they",
        "them",
        "their",
        "theirs",
        "themselves",
        "what",
        "which",
        "who",
        "whom",
        "this",
        "that",
        "that'll",
        "these",
        "those",
        "am",
        "is",
        "are",
        "was",
        "were",
        "be",
        "been",
        "being",
        "have",
        "has",
        "had",
        "having",
        "do",
        "does",
        "did",
        "doing",
        "a",
        "an",
        "the",
        "and",
        "but",
        "if",
        "or",
        "because",
        "as",
        "until",
        "while",
        "of",
        "at",
        "by",
        "for",
        "with",
        "about",
        "against",
        "between",
        "into",
        "through",
        "during",
        "before",
        "after",
        "above",
        "below",
        "to",
        "from",
        "up",
        "down",
        "in",
        "out",
        "on",
        "off",
        "over",
        "under",
        "again",
        "further",
        "then",
        "once",
        "here",
        "there",
        "when",
        "where",
        "why",
        "how",
        "all",
        "any",
        "both",
        "each",
        "few",
        "more",
        "most",
        "other",
        "some",
        "such",
        "no",
        "nor",
        "not",
        "only",
        "own",
        "same",
        "so",
        "than",
        "too",
        "very",
        "s",
        "t",
        "can",
        "will",
        "just",
        "don",
        "don't",
        "should",
        "should've",
        "now",
        "d",
        "ll",
        "m",
        "o",
        "re",
        "ve",
        "y",
        "ain",
        "aren",
        "aren't",
        "couldn",
        "couldn't",
        "didn",
        "didn't",
        "doesn",
        "doesn't",
        "hadn",
        "hadn't",
        "hasn",
        "hasn't",
        "haven",
        "haven't",
        "isn",
        "isn't",
        "ma",
        "mightn",
        "mightn't",
        "mustn",
        "mustn't",
        "needn",
        "needn't",
        "shan",
        "shan't",
        "shouldn",
        "shouldn't",
        "wasn",
        "wasn't",
        "weren",
        "weren't",
        "won",
        "won't",
        "wouldn",
        "wouldn't",
    ];

    if language_subtag(locale) != "en" {
        return false;
    }

    // A word with a non-ASCII code unit cannot be one of the stopwords.
    if !is_ascii_utf16(word) {
        return false;
    }
    let as_text: String = word.iter().map(|&c| char::from(c as u8)).collect();
    ENGLISH_STOP_WORDS.contains(&as_text.as_str())
}

/// Returns a normalized version of `word`. The ASCII case is handled here: the
/// letters are lowercased, and if `remove_hyphen` is set, '-' and '~' are
/// dropped. Other text goes to [`Analyzer::normalize_non_ascii`].
pub fn normalizer(word: &[u16], remove_hyphen: bool, analyzer: &dyn Analyzer) -> U16String {
    // Fast path for ASCII strings. ASCII has no combining diacritics, and the
    // only ASCII characters in the hyphen set are '-' and '~'.
    if is_ascii_utf16(word) {
        let mut result = U16String::with_capacity(word.len());
        for &c in word {
            if remove_hyphen && (c == u16::from(b'-') || c == u16::from(b'~')) {
                continue;
            }
            // The word is ASCII, so the code unit fits in a byte.
            result.push(u16::from((c as u8).to_ascii_lowercase()));
        }
        return result;
    }

    analyzer.normalize_non_ascii(word, remove_hyphen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyzer::WordSpan;

    /// Only the methods that the ported tests reach are real. Splitting is not
    /// used by those tests.
    struct FakeAnalyzer;

    impl Analyzer for FakeAnalyzer {
        fn split_words(&self, _text: &[u16], _camel_case: bool) -> Vec<WordSpan> {
            Vec::new()
        }
        fn normalize_non_ascii(&self, word: &[u16], _remove_hyphen: bool) -> Vec<u16> {
            word.to_vec()
        }
        fn block_match(&self, _query: &[u16], _text: &[u16]) -> f32 {
            0.0
        }
        fn fuzzy_relevance(&self, _query: &[u16], _tag: &[u16]) -> f64 {
            0.0
        }
    }

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    const DEFAULT_WEIGHT: f64 = 1.0;

    #[test]
    fn consolidate_token_test() {
        let sources = vec![
            Token::new(
                utf16("A"),
                vec![
                    WeightedPosition::new(DEFAULT_WEIGHT, Position::new("ID1", 1, 1)),
                    WeightedPosition::new(DEFAULT_WEIGHT, Position::new("ID1", 3, 1)),
                ],
            ),
            Token::new(
                utf16("B"),
                vec![WeightedPosition::new(
                    DEFAULT_WEIGHT,
                    Position::new("ID1", 5, 1),
                )],
            ),
            // A different weight for content "ID2".
            Token::new(
                utf16("A"),
                vec![WeightedPosition::new(
                    DEFAULT_WEIGHT / 2.0,
                    Position::new("ID2", 10, 1),
                )],
            ),
        ];
        let tokens = consolidate_token(&sources);
        assert_eq!(tokens.len(), 2);

        let mut found = false;
        for token in &tokens {
            if token.content == utf16("A") {
                found = true;
                let p = &token.positions;
                assert_eq!(p.len(), 3);
                assert_eq!(p[0].weight, DEFAULT_WEIGHT);
                assert_eq!(p[0].position.content_id, "ID1");
                assert_eq!(p[0].position.start, 1);
                assert_eq!(p[0].position.length, 1);
                assert_eq!(p[1].weight, DEFAULT_WEIGHT);
                assert_eq!(p[1].position.content_id, "ID1");
                assert_eq!(p[1].position.start, 3);
                assert_eq!(p[1].position.length, 1);
                assert_eq!(p[2].weight, DEFAULT_WEIGHT / 2.0);
                assert_eq!(p[2].position.content_id, "ID2");
                assert_eq!(p[2].position.start, 10);
                assert_eq!(p[2].position.length, 1);
            }
        }
        assert!(found);
    }

    #[test]
    fn non_latin_locale_test() {
        assert!(is_non_latin_locale("zh"));
        assert!(is_non_latin_locale("zh-TW"));
        assert!(is_non_latin_locale("he"));

        assert!(!is_non_latin_locale("en-US"));
        assert!(!is_non_latin_locale("vi"));
    }

    #[test]
    fn stopword_test() {
        // Non English.
        assert!(!is_stopword(&utf16("was"), "vi"));

        // English.
        assert!(is_stopword(&utf16("i"), "en-US"));
        assert!(is_stopword(&utf16("my"), "en"));
        assert!(!is_stopword(&utf16("stopword"), "en"));
    }

    #[test]
    fn normalizer_ascii_test() {
        let analyzer = FakeAnalyzer;

        // Hyphens removed.
        assert_eq!(normalizer(&utf16("wi-fi"), true, &analyzer), utf16("wifi"));

        // Keep hyphen.
        assert_eq!(
            normalizer(&utf16("wi-fi"), false, &analyzer),
            utf16("wi-fi")
        );

        // Case folding test.
        assert_eq!(
            normalizer(&utf16("This Is sOmE WEIRD LooKing text"), true, &analyzer),
            utf16("this is some weird looking text")
        );
    }
}
