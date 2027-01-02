// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `Tokenizer` from `chrome/renderer/accessibility/phrase_segmentation/tokenizer.h`
//! and `tokenizer.cc`.
//!
//! The word breaks come from ICU, through [`TextServices::word_segments`], which
//! stands for `base::i18n::BreakIterator` in `BREAK_WORD` mode.

use third_party_api::icu::{TextServices, WordSegment};

/// `is_all_spaces`: whether `text` has only U+0020 characters, or is empty.
fn is_all_spaces(text: &[u16]) -> bool {
    text.iter().all(|&unit| unit == u16::from(b' '))
}

/// `base::checked_cast<int>`. Panics if the value does not fit.
fn checked_cast_int(value: usize) -> i32 {
    match i32::try_from(value) {
        Ok(value) => value,
        Err(_) => panic!("value does not fit in an int"),
    }
}

/// `Tokenizer`: splits text into word and punctuation tokens.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tokenizer;

impl Tokenizer {
    /// `Tokenize`: returns the `(start, end)` UTF-16 offsets of each token.
    ///
    /// Word breaks come from `services`. Segments that are only spaces are left
    /// out, and the word and punctuation segments are kept. If the break iterator
    /// cannot be started, the result is empty.
    pub fn tokenize(&self, text: &[u16], services: &dyn TextServices) -> Vec<(i32, i32)> {
        let mut ret = Vec::new();
        let Some(segments) = services.word_segments(text) else {
            return ret;
        };
        for WordSegment {
            start,
            end,
            is_word,
        } in segments
        {
            let piece = text.get(start..end).unwrap_or(&[]);
            // Tokenize words as well as punctuation.
            if is_word || !is_all_spaces(piece) {
                ret.push((checked_cast_int(start), checked_cast_int(end)));
            }
        }
        ret
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for the ICU word breaks. Runs of letters and digits are words,
    /// with an apostrophe allowed between two letters. A run of spaces is one
    /// segment that is not a word, and every other character is a segment of its
    /// own that is not a word. This gives the breaks that ICU gives for the
    /// texts of these tests.
    struct WordBreaks;

    fn is_apostrophe(unit: u16) -> bool {
        unit == u16::from(b'\'') || unit == 0x2019
    }

    fn char_at(text: &[u16], index: usize) -> Option<char> {
        let slice = text.get(index..)?;
        char::decode_utf16(slice.iter().copied()).next()?.ok()
    }

    impl TextServices for WordBreaks {
        fn word_segments(&self, text: &[u16]) -> Option<Vec<WordSegment>> {
            let mut segments = Vec::new();
            let mut pos = 0usize;
            while pos < text.len() {
                let c = char_at(text, pos)?;
                let start = pos;
                if c.is_alphanumeric() {
                    pos += c.len_utf16();
                    while let Some(next) = char_at(text, pos) {
                        let is_letter_apostrophe =
                            text.get(pos).is_some_and(|&unit| is_apostrophe(unit))
                                && char_at(text, pos + 1).is_some_and(|n| n.is_alphabetic())
                                && c.is_alphabetic();
                        if next.is_alphanumeric() || is_letter_apostrophe {
                            pos += next.len_utf16();
                        } else {
                            break;
                        }
                    }
                    segments.push(WordSegment {
                        start,
                        end: pos,
                        is_word: true,
                    });
                } else if c == ' ' {
                    while char_at(text, pos) == Some(' ') {
                        pos += 1;
                    }
                    segments.push(WordSegment {
                        start,
                        end: pos,
                        is_word: false,
                    });
                } else {
                    pos += c.len_utf16();
                    segments.push(WordSegment {
                        start,
                        end: pos,
                        is_word: false,
                    });
                }
            }
            Some(segments)
        }

        fn to_lower(&self, text: &[u16]) -> Vec<u16> {
            text.iter()
                .map(|&unit| match u8::try_from(unit) {
                    Ok(byte) => u16::from(byte.to_ascii_lowercase()),
                    Err(_) => unit,
                })
                .collect()
        }

        fn string_search_ignoring_case_and_accents(
            &self,
            find_this: &[u16],
            in_this: &[u16],
        ) -> Option<(usize, usize)> {
            let lower = self.to_lower(find_this);
            (0..=in_this.len().checked_sub(find_this.len())?).find_map(|index| {
                let window = in_this.get(index..index + find_this.len())?;
                (self.to_lower(window) == lower).then_some((index, find_this.len()))
            })
        }
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn tokenize(text: &str) -> Vec<(i32, i32)> {
        Tokenizer.tokenize(&utf16(text), &WordBreaks)
    }

    #[test]
    fn tokenize_sentence() {
        let input = "They were described by the neighbors as a quiet middle-aged couple.";
        let tokens = vec![
            (0, 4),
            (5, 9),
            (10, 19),
            (20, 22),
            (23, 26),
            (27, 36),
            (37, 39),
            (40, 41),
            (42, 47),
            (48, 54),
            (54, 55),
            (55, 59),
            (60, 66),
            (66, 67),
        ];
        assert_eq!(tokenize(input), tokens);
    }

    #[test]
    fn tokenize_empty() {
        let tokens: Vec<(i32, i32)> = vec![];
        assert_eq!(tokenize(""), tokens);
    }

    #[test]
    fn tokenize_irregular_space() {
        let input = "They  were   described by the neighbors as a quiet middle-aged couple.";
        let tokens = vec![
            (0, 4),
            (6, 10),
            (13, 22),
            (23, 25),
            (26, 29),
            (30, 39),
            (40, 42),
            (43, 44),
            (45, 50),
            (51, 57),
            (57, 58),
            (58, 62),
            (63, 69),
            (69, 70),
        ];
        assert_eq!(tokenize(input), tokens);
    }

    #[test]
    fn tokenize_punctuations() {
        let input = "They were described (by the neighbors) as a quiet, middle-aged couple.";
        let tokens = vec![
            (0, 4),
            (5, 9),
            (10, 19),
            (20, 21),
            (21, 23),
            (24, 27),
            (28, 37),
            (37, 38),
            (39, 41),
            (42, 43),
            (44, 49),
            (49, 50),
            (51, 57),
            (57, 58),
            (58, 62),
            (63, 69),
            (69, 70),
        ];
        assert_eq!(tokenize(input), tokens);
    }

    #[test]
    fn tokenize_apostrophes() {
        let input = "David's father can't, won't, and didn't care.";
        let tokens = vec![
            (0, 7),
            (8, 14),
            (15, 20),
            (20, 21),
            (22, 27),
            (27, 28),
            (29, 32),
            (33, 39),
            (40, 44),
            (44, 45),
        ];
        assert_eq!(tokenize(input), tokens);
    }

    #[test]
    fn tokenize_non_ascii() {
        let input = "Ce film est très intéressant : c'est un classique.";
        let tokens = vec![
            (0, 2),
            (3, 7),
            (8, 11),
            (12, 16),
            (17, 28),
            (29, 30),
            (31, 36),
            (37, 39),
            (40, 49),
            (49, 50),
        ];
        assert_eq!(tokenize(input), tokens);
    }

    #[test]
    fn tokenize_numbers() {
        let input = "2 °C is 35 °F for H2O.";
        let tokens = vec![
            (0, 1),
            (2, 3),
            (3, 4),
            (5, 7),
            (8, 10),
            (11, 12),
            (12, 13),
            (14, 17),
            (18, 21),
            (21, 22),
        ];
        assert_eq!(tokenize(input), tokens);
    }

    struct NoBreaks;

    impl TextServices for NoBreaks {
        fn word_segments(&self, _text: &[u16]) -> Option<Vec<WordSegment>> {
            None
        }

        fn to_lower(&self, text: &[u16]) -> Vec<u16> {
            text.to_vec()
        }

        fn string_search_ignoring_case_and_accents(
            &self,
            _find_this: &[u16],
            _in_this: &[u16],
        ) -> Option<(usize, usize)> {
            None
        }
    }

    #[test]
    fn tokenize_when_break_iterator_fails() {
        assert!(Tokenizer.tokenize(&utf16("abc"), &NoBreaks).is_empty());
    }
}
