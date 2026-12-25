// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/string_matching/term_break_iterator.{h,cc}`.

use crate::util::NPOS;

// Each state is one of these. The order matches the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Start = 0,
    Number = 1,
    Upper = 2,
    Lower = 3,
    Char = 4,
}

// Row is the current state, column is the new state. A true cell is a term
// boundary.
const BOUNDARY: [[bool; 5]; 5] = [
    // START  NUMBER UPPER  LOWER  CHAR
    [false, false, false, false, false], // START
    [false, false, true, true, true],    // NUMBER
    [false, true, false, false, true],   // UPPER
    [false, true, true, false, true],    // LOWER
    [false, true, true, true, false],    // CHAR
];

/// The part of `base::i18n::UTF16CharIterator` that the term iterator uses.
/// It walks code points, and `array_pos` is the start of the current one.
/// The position after the last code point is reached by one extra `advance`,
/// as in the C++.
struct Utf16CharIterator<'a> {
    text: &'a [u16],
    array_pos: usize,
    next_pos: usize,
}

impl<'a> Utf16CharIterator<'a> {
    fn new(text: &'a [u16]) -> Self {
        let next_pos = if text.is_empty() {
            0
        } else {
            code_point_width(text, 0)
        };
        Self {
            text,
            array_pos: 0,
            next_pos,
        }
    }

    fn array_pos(&self) -> usize {
        self.array_pos
    }

    fn end(&self) -> bool {
        self.array_pos == self.text.len()
    }

    fn advance(&mut self) -> bool {
        if self.array_pos >= self.text.len() {
            return false;
        }
        self.array_pos = self.next_pos;
        if self.next_pos < self.text.len() {
            self.next_pos += code_point_width(self.text, self.next_pos);
        }
        true
    }
}

/// Number of code units of the code point at `pos`. A valid surrogate pair
/// takes two units, and anything else takes one.
fn code_point_width(text: &[u16], pos: usize) -> usize {
    let lead = text.get(pos).copied().unwrap_or(0);
    let trail = text.get(pos + 1).copied().unwrap_or(0);
    if (0xD800..=0xDBFF).contains(&lead)
        && (0xDC00..=0xDFFF).contains(&trail)
        && pos + 1 < text.len()
    {
        2
    } else {
        1
    }
}

/// Breaks terms out of a word. Terms break at camel case boundaries and at
/// alpha/number boundaries. Numbers are made of `[0-9.,]`.
///
/// `CamelCase` -> `Camel`, `Case`. `Python2.7` -> `Python`, `2.7`.
pub struct TermBreakIterator<'a> {
    word: &'a [u16],
    prev: usize,
    pos: usize,
    iter: Utf16CharIterator<'a>,
    state: State,
}

impl<'a> TermBreakIterator<'a> {
    /// `word` must outlive the iterator.
    pub fn new(word: &'a [u16]) -> Self {
        Self {
            word,
            prev: NPOS,
            pos: 0,
            iter: Utf16CharIterator::new(word),
            state: State::Start,
        }
    }

    /// Advances to the next term. Returns false at the end of the word.
    pub fn advance(&mut self) -> bool {
        while self.iter.advance() {
            // At the end of the word the C++ reads the NUL terminator, which
            // is a CHAR state.
            let ch = self.word.get(self.iter.array_pos()).copied().unwrap_or(0);
            let new_state = get_new_state(ch);
            let is_boundary = BOUNDARY
                .get(self.state as usize)
                .and_then(|row| row.get(new_state as usize))
                .copied()
                .unwrap_or(false);
            self.state = new_state;
            if is_boundary {
                break;
            }
        }

        self.prev = self.pos;
        self.pos = self.iter.array_pos();

        self.prev != self.pos || !self.iter.end()
    }

    /// The current term, which is `word[prev, pos)`. Empty if there is no
    /// current term yet.
    pub fn current_term(&self) -> Vec<u16> {
        self.word
            .get(self.prev..self.pos)
            .map(<[u16]>::to_vec)
            .unwrap_or_default()
    }

    pub fn prev(&self) -> usize {
        self.prev
    }

    pub fn pos(&self) -> usize {
        self.pos
    }
}

fn get_new_state(ch: u16) -> State {
    if (b'0' as u16..=b'9' as u16).contains(&ch) || ch == b'.' as u16 || ch == b',' as u16 {
        return State::Number;
    }
    // The C++ uses u_isUUppercase and u_isULowercase. Surrogates are neither.
    let c = char::from_u32(u32::from(ch));
    if c.is_some_and(char::is_uppercase) {
        return State::Upper;
    }
    if c.is_some_and(char::is_lowercase) {
        return State::Lower;
    }
    State::Char
}
