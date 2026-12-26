// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/tailored_word_break_iterator.h` and
//! `.cc`.
//!
//! `TailoredWordBreakIterator` derives from `base::i18n::BreakIterator` in
//! `BREAK_WORD` mode. ICU is not a crate, so the word breaks come from the
//! [`TextServices`] that the caller passes in. The C++ `Init()` is
//! [`TailoredWordBreakIterator::init`], and the C++ base class is the private
//! struct `WordBreakBase`, which follows the semantics of
//! `base/i18n/break_iterator.cc`.
//!
//! Differences from the C++:
//! - The ICU break iterator is created in `Init()`, and the segments are
//!   computed then. The C++ asks ICU for each break as it advances. Both give
//!   the same breaks for the same text.
//! - The text services are a constructor argument, because ICU is process
//!   wide in C++.

use third_party_api::icu::{TextServices, WordSegment};

/// `base::i18n::BreakIterator::npos`.
const NPOS: usize = usize::MAX;

/// The base class `base::i18n::BreakIterator` in `BREAK_WORD` mode. It keeps
/// the segments of the word breaks and the current break.
struct WordBreakBase<'a> {
    string: &'a [u16],
    /// The breaks of `string`, computed by `init`.
    segments: Vec<WordSegment>,
    /// The index of the next break to return from `advance`.
    next_segment: usize,
    /// `prev_`: `NPOS` before the first `advance`.
    prev: usize,
    /// `pos_`: the end of the current break, or `NPOS` when done.
    pos: usize,
    /// `IsWord()` of the current break.
    is_word: bool,
}

impl<'a> WordBreakBase<'a> {
    fn new(string: &'a [u16]) -> Self {
        Self {
            string,
            segments: Vec::new(),
            next_segment: 0,
            prev: NPOS,
            pos: 0,
            is_word: false,
        }
    }

    /// `BreakIterator::Init`: `false` if the break iterator cannot be made.
    fn init(&mut self, services: &impl TextServices) -> bool {
        match services.word_segments(self.string) {
            Some(segments) => {
                self.segments = segments;
                // `ubrk_first`: the iterator starts again at the beginning.
                self.next_segment = 0;
                true
            }
            None => false,
        }
    }

    /// `BreakIterator::Advance`. Returns `false` at the end, where `pos` is
    /// `NPOS`. Before `init`, there are no breaks, so this returns `false`.
    fn advance(&mut self) -> bool {
        self.prev = self.pos;
        match self.segments.get(self.next_segment) {
            Some(segment) => {
                self.next_segment += 1;
                self.pos = segment.end;
                self.is_word = segment.is_word;
                true
            }
            None => {
                self.pos = NPOS;
                self.is_word = false;
                false
            }
        }
    }

    /// `BreakIterator::IsWord`: a word break, which is not the end.
    fn is_word(&self) -> bool {
        self.is_word && self.pos != NPOS
    }

    /// `BreakIterator::GetString`: the text of the current break.
    fn get_string(&self) -> &'a [u16] {
        debug_assert!(self.prev != NPOS, "DCHECK failed: prev_ != npos");
        debug_assert!(self.pos != NPOS, "DCHECK failed: pos_ != npos");
        self.string.get(self.prev..self.pos).unwrap_or(&[])
    }
}

/// The first index of `set` in `text` at or after `from`, as
/// `std::u16string::find_first_of`.
fn find_first_of(text: &[u16], set: &[u16], from: usize) -> Option<usize> {
    text.get(from..)?
        .iter()
        .position(|unit| set.contains(unit))
        .map(|offset| from + offset)
}

/// The first index of a char that is not in `set`, at or after `from`, as
/// `std::u16string::find_first_not_of`.
fn find_first_not_of(text: &[u16], set: &[u16], from: usize) -> Option<usize> {
    text.get(from..)?
        .iter()
        .position(|unit| !set.contains(unit))
        .map(|offset| from + offset)
}

/// `TailoredWordBreakIterator`.
pub struct TailoredWordBreakIterator<'a, T: TextServices> {
    services: &'a T,
    base: WordBreakBase<'a>,
    /// `prev_` and `pos_` are indices to `special_word_`.
    prev: usize,
    pos: usize,
    /// Set if the current word has underscores or numbers, otherwise empty.
    special_word: &'a [u16],
    /// The additional chars to break on that are not broken on by the break
    /// iterator. A subset of `all_breaks` that are words (numbers).
    word_breaks: Vec<u16>,
    /// A subset of `all_breaks` that are not words (underscore).
    non_word_breaks: Vec<u16>,
    /// `word_breaks` and `non_word_breaks` together.
    all_breaks: Vec<u16>,
}

impl<'a, T: TextServices> TailoredWordBreakIterator<'a, T> {
    /// `TailoredWordBreakIterator(std::u16string_view str)`.
    pub fn new(services: &'a T, text: &'a [u16]) -> Self {
        let word_breaks: Vec<u16> = "0123456789".encode_utf16().collect();
        let non_word_breaks: Vec<u16> = "_".encode_utf16().collect();
        let all_breaks = word_breaks
            .iter()
            .chain(&non_word_breaks)
            .copied()
            .collect();
        Self {
            services,
            base: WordBreakBase::new(text),
            prev: 0,
            pos: 0,
            special_word: &[],
            word_breaks,
            non_word_breaks,
            all_breaks,
        }
    }

    /// `BreakIterator::Init()`, which the C++ test calls before `Advance()`.
    pub fn init(&mut self) -> bool {
        self.base.init(self.services)
    }

    /// `Advance()`: moves to the next piece. Returns `false` at the end.
    pub fn advance(&mut self) -> bool {
        if self.has_special_word() && self.advance_in_special_word() {
            return true;
        }
        if !self.base.advance() {
            return false;
        }
        self.prev = 0;
        self.pos = 0;
        self.special_word = &[];
        if !self.base.is_word() {
            return true;
        }
        let word = self.base.get_string();
        if word.iter().any(|unit| self.all_breaks.contains(unit)) {
            self.special_word = word;
            self.advance_in_special_word();
        }
        true
    }

    /// `IsWord()`: whether the current piece is a word.
    pub fn is_word(&self) -> bool {
        if self.has_special_word() {
            let word = self.get_string();
            if let Some(first) = word.first() {
                return !self.non_word_breaks.contains(first);
            }
        }
        self.base.is_word()
    }

    /// `GetString()`: the characters between `prev` and `pos` of the special
    /// word, if there is one. Otherwise the text of the base break iterator.
    pub fn get_string(&self) -> &'a [u16] {
        if self.special_word.is_empty() {
            self.base.get_string()
        } else {
            self.special_word.get(self.prev..self.pos).unwrap_or(&[])
        }
    }

    /// `prev()`: the start of the current piece in the text. The sum wraps, as
    /// the C++ `size_t` sum does.
    pub fn prev(&self) -> usize {
        self.base.prev.wrapping_add(self.prev)
    }

    /// `pos()`: the end of the current piece in the text. The sum wraps, as the
    /// C++ `size_t` sum does.
    pub fn pos(&self) -> usize {
        self.base.pos.wrapping_add(self.pos)
    }

    /// `HasSpecialWord()`: whether the iterator is in a word with underscores
    /// or numbers.
    fn has_special_word(&self) -> bool {
        !self.special_word.is_empty()
    }

    /// `AdvanceInSpecialWord()`: updates `prev` and `pos` in the special word.
    /// Returns `false` if the word is exhausted, and the caller must advance the
    /// base break iterator.
    fn advance_in_special_word(&mut self) -> bool {
        debug_assert!(self.has_special_word(), "DCHECK failed: HasSpecialWord()");
        // If the special word is finished, return false and let the caller
        // advance the outer break iterator.
        if self.pos == self.special_word.len() {
            self.prev = 0;
            self.pos = 0;
            self.special_word = &[];
            return false;
        }
        self.prev = self.pos;
        let c = self.special_word.get(self.pos).copied().unwrap_or(0);
        if self.non_word_breaks.contains(&c) {
            // At a non-word break (e.g. '_'), advance 1 char. Do not advance to
            // the end of the series of breaks, to be consistent with how the
            // break iterator handles other symbols.
            self.pos += 1;
        } else if self.word_breaks.contains(&c) {
            // At a word break (e.g. numbers), advance to the end of the series.
            self.pos = find_first_not_of(self.special_word, &self.word_breaks, self.pos + 1)
                .unwrap_or(NPOS);
        } else {
            // Otherwise, at a non-word-break, advance to the next word break.
            self.pos =
                find_first_of(self.special_word, &self.all_breaks, self.pos + 1).unwrap_or(NPOS);
        }
        if self.pos == NPOS {
            self.pos = self.special_word.len();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Word segments in the way ICU makes them for these tests: runs of
    /// letters and digits are words, runs of white space are one segment, and
    /// every other char (including the underscore) is a segment of its own.
    /// This stands in for ICU, whose word rules are not in this crate.
    struct SimpleWordServices;

    fn is_word_unit(unit: u16) -> bool {
        char::from_u32(u32::from(unit)).is_some_and(|c| c.is_alphanumeric())
    }

    fn is_white_unit(unit: u16) -> bool {
        char::from_u32(u32::from(unit)).is_some_and(|c| c.is_whitespace())
    }

    impl TextServices for SimpleWordServices {
        fn word_segments(&self, text: &[u16]) -> Option<Vec<WordSegment>> {
            let mut segments = Vec::new();
            let mut start = 0;
            while start < text.len() {
                let first = text.get(start).copied().unwrap_or(0);
                let mut end = start + 1;
                let is_word = is_word_unit(first);
                if is_word || is_white_unit(first) {
                    while text.get(end).is_some_and(|&unit| {
                        is_word_unit(unit) == is_word && (is_word || is_white_unit(unit))
                    }) {
                        end += 1;
                    }
                }
                segments.push(WordSegment {
                    start,
                    end,
                    is_word,
                });
                start = end;
            }
            Some(segments)
        }

        fn to_lower(&self, text: &[u16]) -> Vec<u16> {
            String::from_utf16_lossy(text)
                .to_lowercase()
                .encode_utf16()
                .collect()
        }

        fn string_search_ignoring_case_and_accents(
            &self,
            find_this: &[u16],
            in_this: &[u16],
        ) -> Option<(usize, usize)> {
            if find_this.is_empty() || find_this.len() > in_this.len() {
                return None;
            }
            (0..=in_this.len() - find_this.len())
                .find(|&i| in_this.get(i..i + find_this.len()) == Some(find_this))
                .map(|i| (i, find_this.len()))
        }
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// Checks the pieces of `text`, as the C++ `VerifyBreaks` does.
    fn verify_breaks(text: &str, expected_pieces: &[(&str, bool)]) {
        let services = SimpleWordServices;
        let text = utf16(text);
        let mut iter = TailoredWordBreakIterator::new(&services, &text);
        assert!(iter.init());

        for (i, (expected_string, expected_is_word)) in expected_pieces.iter().enumerate() {
            assert!(
                iter.advance(),
                "expected {} pieces; found {i}",
                expected_pieces.len()
            );
            assert_eq!(iter.is_word(), *expected_is_word, "piece {i}");
            assert_eq!(
                iter.get_string(),
                utf16(expected_string).as_slice(),
                "piece {i}"
            );
        }

        iter.advance();
        assert_eq!(iter.pos(), NPOS);
        assert!(!iter.is_word());
        assert!(!iter.advance());
        assert!(!iter.is_word());
    }

    #[test]
    fn break_word() {
        verify_breaks(
            "_foo_bar!_\npouet_boom",
            &[
                ("_", false),
                ("foo", true),
                ("_", false),
                ("bar", true),
                ("!", false),
                ("_", false),
                ("\n", false),
                ("pouet", true),
                ("_", false),
                ("boom", true),
            ],
        );
    }

    #[test]
    fn trailing_underscore() {
        verify_breaks(
            "_foo_bar_",
            &[
                ("_", false),
                ("foo", true),
                ("_", false),
                ("bar", true),
                ("_", false),
            ],
        );
    }

    #[test]
    fn repeating_underscore() {
        verify_breaks(
            "Viktor...Ambartsumian",
            &[
                ("Viktor", true),
                (".", false),
                (".", false),
                (".", false),
                ("Ambartsumian", true),
            ],
        );

        verify_breaks(
            "Viktor___Ambartsumian",
            &[
                ("Viktor", true),
                ("_", false),
                ("_", false),
                ("_", false),
                ("Ambartsumian", true),
            ],
        );

        verify_breaks(
            "Viktor_..///.__Ambartsumian",
            &[
                ("Viktor", true),
                ("_", false),
                (".", false),
                (".", false),
                ("/", false),
                ("/", false),
                ("/", false),
                (".", false),
                ("_", false),
                ("_", false),
                ("Ambartsumian", true),
            ],
        );
    }

    #[test]
    fn numerics() {
        verify_breaks(
            "chr0m3 15 aw350m3",
            &[
                ("chr", true),
                ("0", true),
                ("m", true),
                ("3", true),
                (" ", false),
                ("15", true),
                (" ", false),
                ("aw", true),
                ("350", true),
                ("m", true),
                ("3", true),
            ],
        );
    }

    #[test]
    fn numerics_and_underscores() {
        verify_breaks(
            "chr0m3__15__aw350m3",
            &[
                ("chr", true),
                ("0", true),
                ("m", true),
                ("3", true),
                ("_", false),
                ("_", false),
                ("15", true),
                ("_", false),
                ("_", false),
                ("aw", true),
                ("350", true),
                ("m", true),
                ("3", true),
            ],
        );

        verify_breaks(
            "Viktor Ambartsumian_is__anAwesome99_99Astrophysicist!!",
            &[
                ("Viktor", true),
                (" ", false),
                ("Ambartsumian", true),
                ("_", false),
                ("is", true),
                ("_", false),
                ("_", false),
                ("anAwesome", true),
                ("99", true),
                ("_", false),
                ("99", true),
                ("Astrophysicist", true),
                ("!", false),
                ("!", false),
            ],
        );
    }
}
