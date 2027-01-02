// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Sentence boundaries in a UTF-16 text, for the input method.
//!
//! Port of `chrome/browser/ash/input_method/text_utils.{h,cc}`. Positions are
//! indices into UTF-16 code units, as in the C++.

use ui_gfx_s1::range::Range;

/// Returned by the `find_*` functions when nothing is found (`kUndefined`).
pub const UNDEFINED: u32 = u32::MAX;

const MAX_SEARCH_RANGE: usize = 200;
const SPECIAL_WORD_MAX_LENGTH: usize = 6;
// The index difference between a sentence end and the next sentence start.
// Setting it to 1 is sufficient for grammar check model, but 2 is better since
// according to current rules, there is always a space or '\n' or '\r' after a
// sentence end.
const GAP_BETWEEN_SENTENCE_END_AND_NEXT_START: usize = 2;

/// A sentence, with its range in the original text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sentence {
    /// The range of the sentence in the original text.
    pub original_range: Range,
    /// The text of the sentence, as UTF-16 code units.
    pub text: Vec<u16>,
}

impl Sentence {
    /// Creates a sentence from its range and text.
    pub fn new(original_range: Range, text: Vec<u16>) -> Self {
        Self {
            original_range,
            text,
        }
    }
}

/// Returns the code unit at `index`, or 0 past the end. Every caller stays
/// inside the text, so the 0 is never used.
fn at(text: &[u16], index: usize) -> u16 {
    text.get(index).copied().unwrap_or(0)
}

fn unit(c: char) -> u16 {
    // Every character of the tables is in the Basic Multilingual Plane.
    c as u16
}

fn is_sentence_end_character(c: u16) -> bool {
    matches!(
        c,
        0x002E // .
            | 0x003F // ?
            | 0x0021 // !
            | 0x3002 // 。
            | 0xFF61 // ｡
            | 0xFF0E // ．
            | 0xFF1F // ？
            | 0xFF01 // ！
            | 0x2026 // …
    )
}

fn equals_ascii(units: &[u16], word: &str) -> bool {
    units.len() == word.len()
        && units
            .iter()
            .zip(word.bytes())
            .all(|(a, b)| *a == u16::from(b))
}

fn ends_in_special_period_word(text: &[u16], pos: usize) -> bool {
    let pos_i = pos as i64;
    let mut idx = pos_i;
    while idx >= 0
        && pos_i - idx <= SPECIAL_WORD_MAX_LENGTH as i64
        && at(text, idx as usize) != unit(' ')
        && at(text, idx as usize) != unit('(')
    {
        idx -= 1;
    }
    if idx < 0 || pos_i - idx > SPECIAL_WORD_MAX_LENGTH as i64 {
        return false;
    }
    let start = idx as usize + 1;
    let Some(last_word) = text.get(start..=pos) else {
        return false;
    };
    const WORDS: [&str; 15] = [
        "c.f.", "cf.", "e.g.", "eg.", "i.e.", "ie.", "Mmes.", "Mr.", "Mrs.", "Ms.", "Mses.",
        "Mssrs.", "Prof.", "n.b.", "nb.",
    ];
    WORDS.iter().any(|word| equals_ascii(last_word, word))
}

fn is_sentence_end_section_character(c: u16) -> bool {
    matches!(
        c,
        0x0029 // )
            | 0x005D // ]
            | 0x007D // }
            | 0x0027 // '
            | 0x0022 // "
            | 0x02BA // ʺ
            | 0x02DD // ˝
            | 0x02EE // ˮ
            | 0xFF02 // ＂
            | 0x2033 // ″
            | 0x201D // ”
            | 0x00BB // »
    )
}

fn is_emoticon_eyes(c: u16) -> bool {
    c == unit(':') || c == unit(';')
}

fn is_emoticon_nose(c: u16) -> bool {
    c == unit('-') || c == unit('^') || c == unit('{') || c == unit('*')
}

fn is_emoticon_mouth(c: u16) -> bool {
    c == unit(')') || c == unit('(') || c == unit('\\') || c == unit('|') || c == unit('/')
}

fn ends_in_emoticon(text: &[u16], pos: usize) -> bool {
    (pos >= 1 && is_emoticon_eyes(at(text, pos - 1)) && is_emoticon_mouth(at(text, pos)))
        || (pos >= 2
            && is_emoticon_eyes(at(text, pos - 2))
            && is_emoticon_nose(at(text, pos - 1))
            && is_emoticon_mouth(at(text, pos)))
}

fn is_sentence_end(text: &[u16], pos: usize) -> bool {
    let len = text.len();
    if pos + 1 < len && (at(text, pos + 1) == unit('\n') || at(text, pos + 1) == unit('\r')) {
        return true;
    }

    // The character after the sentence end must be a space or the end of the
    // text.
    if pos < 2 || (pos + 1 < len && at(text, pos + 1) != unit(' ')) {
        return false;
    }

    if is_sentence_end_character(at(text, pos)) && !ends_in_special_period_word(text, pos) {
        return true;
    }

    if is_sentence_end_character(at(text, pos - 1))
        && is_sentence_end_section_character(at(text, pos))
    {
        return true;
    }

    ends_in_emoticon(text, pos)
}

/// The index of the last sentence end before `pos`, if any.
fn last_sentence_end(text: &[u16], pos: usize) -> Option<usize> {
    if pos == 0 || pos > text.len() {
        return None;
    }
    let mut i = pos - 1;
    while i > 0 && pos - i <= MAX_SEARCH_RANGE {
        if is_sentence_end(text, i) {
            return Some(i);
        }
        i -= 1;
    }
    None
}

/// The index of the first sentence end at or after `pos`, if any.
fn next_sentence_end(text: &[u16], pos: usize) -> Option<usize> {
    if pos >= text.len() {
        return None;
    }
    let mut i = pos;
    while i < text.len() && i - pos <= MAX_SEARCH_RANGE {
        if is_sentence_end(text, i) {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn to_undefined(index: Option<usize>) -> u32 {
    index
        .and_then(|i| u32::try_from(i).ok())
        .unwrap_or(UNDEFINED)
}

/// Builds the sentence `text[start..=end]`. Returns an empty sentence when the
/// range does not fit in 32 bits, where the C++ constructor would fail.
fn make_sentence(text: &[u16], start: usize, end: usize) -> Sentence {
    let Some(range) = end.checked_add(1).and_then(|e| Range::try_new(start, e)) else {
        return Sentence::default();
    };
    match text.get(start..=end) {
        Some(units) => Sentence::new(range, units.to_vec()),
        None => Sentence::default(),
    }
}

/// Finds the index of the last sentence end before `pos`, returns
/// `UNDEFINED` if not found.
pub fn find_last_sentence_end(text: &[u16], pos: u32) -> u32 {
    to_undefined(last_sentence_end(text, pos as usize))
}

/// Finds the index of the first sentence end equal or after `pos`, returns
/// `UNDEFINED` if not found.
pub fn find_next_sentence_end(text: &[u16], pos: u32) -> u32 {
    to_undefined(next_sentence_end(text, pos as usize))
}

/// Finds the last sentence before cursor position `pos`.
pub fn find_last_sentence(text: &[u16], pos: u32) -> Sentence {
    let len = text.len();
    let mut pos = pos as usize;
    if pos > len {
        return Sentence::default();
    }
    if pos > 0 && (pos == len || at(text, pos) == unit('\n') || at(text, pos) == unit('\r')) {
        pos -= 1;
    }
    let Some(end) = last_sentence_end(text, pos) else {
        return Sentence::default();
    };
    let start = match last_sentence_end(text, end) {
        None => 0,
        Some(s) => s + GAP_BETWEEN_SENTENCE_END_AND_NEXT_START,
    };
    if start >= end || end - start > MAX_SEARCH_RANGE {
        return Sentence::default();
    }
    make_sentence(text, start, end)
}

/// Finds the sentence containing the cursor position `pos`.
pub fn find_current_sentence(text: &[u16], pos: u32) -> Sentence {
    let len = text.len();
    let mut pos = pos as usize;
    if pos > len {
        return Sentence::default();
    }
    if pos > 0 && (pos == len || at(text, pos) == unit('\n') || at(text, pos) == unit('\r')) {
        pos -= 1;
    }
    let start = match last_sentence_end(text, pos) {
        None => 0,
        Some(s) => s + GAP_BETWEEN_SENTENCE_END_AND_NEXT_START,
    };
    // When the text is empty, C++ computes `length() - 1` and stores it in
    // a 32-bit integer; the wrapped value is then far outside the range check.
    let end = next_sentence_end(text, pos).unwrap_or_else(|| len.wrapping_sub(1));

    if start >= end || end - start > MAX_SEARCH_RANGE {
        return Sentence::default();
    }

    make_sentence(text, start, end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn sentence(start: usize, end: usize, text: &str) -> Sentence {
        Sentence::new(Range::try_new(start, end).unwrap(), u(text))
    }

    #[test]
    fn finds_last_sentence_end() {
        // Simple test cases.
        assert_eq!(find_last_sentence_end(&u("This is a test."), 15), 14);
        assert_eq!(find_last_sentence_end(&u("This is a test."), 14), UNDEFINED);

        // Ignores non-terminal dot.
        assert_eq!(
            find_last_sentence_end(&u("Hi! There are 1.5 million people."), 20),
            2
        );
        assert_eq!(
            find_last_sentence_end(&u("What? Mr. Smith isn't here!"), 20),
            4
        );
        assert_eq!(
            find_last_sentence_end(&u("What? (Mr. Smith isn't here!)"), 20),
            4
        );

        // Ends with section end.
        assert_eq!(
            find_last_sentence_end(&u("He said: \"You are superb!\""), 26),
            25
        );
        assert_eq!(find_last_sentence_end(&u("(This is a test.) Hi!"), 19), 16);

        // Ends with emoticon.
        assert_eq!(
            find_last_sentence_end(&u("Thank you :) Have a nice day!"), 20),
            11
        );
        assert_eq!(find_last_sentence_end(&u("I am so sorry :-("), 17), 16);

        // Multiple lines cases.
        assert_eq!(
            find_last_sentence_end(&u("This is a dog\n\nThat is a cat"), 20),
            13
        );
        assert_eq!(find_last_sentence_end(&u("This is a dog\n"), 13), 12);
    }

    #[test]
    fn finds_next_sentence_end() {
        // Simple test cases.
        assert_eq!(find_next_sentence_end(&u("This is a test."), 15), UNDEFINED);
        assert_eq!(find_next_sentence_end(&u("This is a test."), 14), 14);
        assert_eq!(find_next_sentence_end(&u("This is a test."), 0), 14);

        // Ignores non-terminal dot.
        assert_eq!(
            find_next_sentence_end(&u("Hi! There are 1.5 million people."), 8),
            32
        );
        assert_eq!(
            find_next_sentence_end(&u("What? Mr. Smith isn't here!"), 6),
            26
        );
        assert_eq!(
            find_next_sentence_end(&u("What? (Mr. Smith isn't here!)"), 6),
            28
        );

        // Ends with section end.
        assert_eq!(
            find_next_sentence_end(&u("He said: \"You are superb!\""), 0),
            25
        );
        assert_eq!(find_next_sentence_end(&u("(This is a test.) Hi!"), 10), 16);

        // Ends with emoticon.
        assert_eq!(
            find_next_sentence_end(&u("Thank you :) Have a nice day!"), 0),
            11
        );
        assert_eq!(find_next_sentence_end(&u("I am so sorry :-("), 16), 16);

        // Multiple lines cases.
        assert_eq!(
            find_next_sentence_end(&u("This is a dog\n\nThat is a cat"), 0),
            12
        );
    }

    #[test]
    fn find_last_sentence_cases() {
        assert_eq!(
            find_last_sentence(&u("This is a test."), 14),
            Sentence::default()
        );
        assert_eq!(
            find_last_sentence(&u("This is a test."), 15),
            Sentence::default()
        );
        assert_eq!(
            find_last_sentence(&u("This is a test. "), 15),
            sentence(0, 15, "This is a test.")
        );
        assert_eq!(
            find_last_sentence(&u("Hi! This is a test.  "), 19),
            sentence(4, 19, "This is a test.")
        );

        assert_eq!(
            find_last_sentence(&u("Hi! There are 1.5 million people."), 20),
            sentence(0, 3, "Hi!")
        );
        assert_eq!(
            find_last_sentence(&u("What? Mr. Smith isn't here!"), 20),
            sentence(0, 5, "What?")
        );
        assert_eq!(
            find_last_sentence(&u("What? (Mr. Smith isn't here!)"), 20),
            sentence(0, 5, "What?")
        );

        assert_eq!(
            find_last_sentence(&u("Thank you :) Have a nice day!"), 20),
            sentence(0, 12, "Thank you :)")
        );

        assert_eq!(
            find_last_sentence(&u("This is a dog\nThat is a cat"), 20),
            sentence(0, 13, "This is a dog")
        );
        assert_eq!(
            find_last_sentence(&u("This is a dog\n\nThat is a cat"), 20),
            Sentence::default()
        );
        assert_eq!(
            find_last_sentence(&u("This is a dog\n"), 13),
            Sentence::default()
        );
    }

    #[test]
    fn find_current_sentence_cases() {
        assert_eq!(
            find_current_sentence(&u("This is a test."), 14),
            sentence(0, 15, "This is a test.")
        );
        assert_eq!(
            find_current_sentence(&u("This is a test."), 15),
            sentence(0, 15, "This is a test.")
        );
        assert_eq!(
            find_current_sentence(&u("This is a test. "), 15),
            Sentence::default()
        );
        assert_eq!(
            find_current_sentence(&u("Hi! This is a test.  "), 18),
            sentence(4, 19, "This is a test.")
        );

        assert_eq!(
            find_current_sentence(&u("Hi! There are 1.5 million people."), 20),
            sentence(4, 33, "There are 1.5 million people.")
        );
        assert_eq!(
            find_current_sentence(&u("What? Mr. Smith isn't here!"), 20),
            sentence(6, 27, "Mr. Smith isn't here!")
        );
        assert_eq!(
            find_current_sentence(&u("What? (Mr. Smith isn't here!)"), 20),
            sentence(6, 29, "(Mr. Smith isn't here!)")
        );

        assert_eq!(
            find_current_sentence(&u("Thank you :) Have a nice day!"), 20),
            sentence(13, 29, "Have a nice day!")
        );

        assert_eq!(
            find_current_sentence(&u("This is a dog\nThat is a cat"), 20),
            sentence(14, 27, "That is a cat")
        );
        assert_eq!(
            find_current_sentence(&u("This is a dog\n"), 13),
            sentence(0, 13, "This is a dog")
        );
    }
}
