// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Approximation of ICU's word break iterator (`BREAK_WORD`) over UTF-16 text.
//!
//! Segments are either words or non-word spans. The rules are a subset of the
//! UAX #29 word boundary rules:
//!
//! - Letters (`char::is_alphabetic`), numbers (`char::is_numeric`) and
//!   Katakana join with each other as WB5, WB9, WB10 and WB13 allow. Katakana
//!   does not join letters or numbers.
//! - ExtendNumLet (for example `_`) joins letters, numbers and Katakana on
//!   either side (WB13a and WB13b). As in ICU, a run of only ExtendNumLet is a
//!   word if it has at least two characters.
//! - Combining marks and format characters attach to the character before them,
//!   unless that is a line break (WB4). `attaches` lists the ones covered.
//! - A MidLetter (for example `:`) joins two letters. A MidNum (for example `,`)
//!   joins two numbers. A MidNumLet (`.`, `'`, U+2018, U+2019) joins two letters
//!   or two numbers. The `classify` function lists the code points used.
//! - Each CJK ideograph and each hiragana character is its own word.
//! - Every other character is its own non-word segment. ICU groups runs of
//!   whitespace, but that does not change the query parser's output.
//!
//! This is not ICU. See the crate documentation for the full list of differences.

use crate::grapheme::is_extend;

/// A half-open range of UTF-16 code units that is either a word or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Segment {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) is_word: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    Letter,
    Numeric,
    Katakana,
    ExtendNumLet,
    Ideograph,
    MidLetter,
    MidNum,
    MidNumLet,
    Other,
}

#[derive(Clone, Copy, Debug)]
struct Item {
    start: usize,
    end: usize,
    class: Class,
}

/// Returns true for CJK ideographs and hiragana, which ICU emits one at a time.
fn is_ideograph(c: char) -> bool {
    matches!(
        u32::from(c),
        0x3006
            | 0x3007
            | 0x3041..=0x3096
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xF900..=0xFAFF
            | 0x20000..=0x2FFFF
    )
}

/// Returns true for katakana letters. This is an approximation of the ICU
/// Katakana word-break class. The middle dot U+30FB is not included.
fn is_katakana(c: char) -> bool {
    matches!(
        u32::from(c),
        0x30A1..=0x30FA | 0x30FC..=0x30FE | 0x31F0..=0x31FF | 0xFF66..=0xFF6F | 0xFF71..=0xFF9D
    )
}

/// Returns the word-break class of a scalar value. `None` stands for an
/// unpaired surrogate, which is never part of a word.
fn classify(c: Option<char>) -> Class {
    let Some(c) = c else {
        return Class::Other;
    };
    match c {
        // MidLetter: joins letters, e.g. "a:b".
        ':' | '\u{00B7}' | '\u{0387}' | '\u{2027}' | '\u{FE13}' | '\u{FE55}' | '\u{FF1A}' => {
            Class::MidLetter
        }
        // MidNum: joins numbers, e.g. "1,000".
        ',' | ';' | '\u{037E}' | '\u{0589}' | '\u{060C}' | '\u{060D}' | '\u{FE10}' | '\u{FE14}'
        | '\u{FE50}' | '\u{FE54}' | '\u{FF0C}' | '\u{FF1B}' => Class::MidNum,
        // MidNumLet: joins letters or numbers, e.g. "bar's" and "3.14".
        '.' | '\'' | '\u{2018}' | '\u{2019}' | '\u{2024}' | '\u{FE52}' | '\u{FF07}'
        | '\u{FF0E}' => Class::MidNumLet,
        // ExtendNumLet: connector punctuation, e.g. "foo_bar".
        '_' | '\u{203F}' | '\u{2040}' | '\u{2054}' | '\u{FE33}' | '\u{FE34}' | '\u{FE4D}'
        | '\u{FE4E}' | '\u{FE4F}' | '\u{FF3F}' => Class::ExtendNumLet,
        _ if is_ideograph(c) => Class::Ideograph,
        _ if is_katakana(c) => Class::Katakana,
        // Letters are checked before numbers. Letter numbers such as U+216B are
        // alphabetic, so they become letters. Digits are numeric. Other
        // numeric characters, such as superscript digits, also become numeric
        // here. ICU does not treat them as numbers.
        _ if c.is_alphabetic() => Class::Letter,
        _ if c.is_numeric() => Class::Numeric,
        _ => Class::Other,
    }
}

/// Returns true if two adjacent items with no MidLetter, MidNum or MidNumLet in
/// between belong to the same word. These are WB5, WB9, WB10, WB13, WB13a and
/// WB13b.
fn joins_adjacent(left: Class, right: Class) -> bool {
    use Class::{ExtendNumLet, Katakana, Letter, Numeric};
    matches!(
        (left, right),
        (Letter | Numeric, Letter | Numeric)
            | (Katakana, Katakana)
            | (Letter | Numeric | Katakana | ExtendNumLet, ExtendNumLet)
            | (ExtendNumLet, Letter | Numeric | Katakana)
    )
}

/// Returns true if the middle character `mid` between `before` and `after`
/// joins the two sides into one word.
fn joins(mid: Class, before: Class, after: Class) -> bool {
    let letters = before == Class::Letter && after == Class::Letter;
    let numbers = before == Class::Numeric && after == Class::Numeric;
    match mid {
        Class::MidLetter => letters,
        Class::MidNum => numbers,
        Class::MidNumLet => letters || numbers,
        _ => false,
    }
}

/// Splits `text` into alternating word and non-word segments, covering the
/// whole input in order.
pub(crate) fn word_segments(text: &[u16]) -> Vec<Segment> {
    let items = classify_items(text);
    let mut segments = Vec::new();
    let mut i = 0usize;
    while let Some(item) = items.get(i) {
        match item.class {
            Class::Ideograph => {
                segments.push(Segment {
                    start: item.start,
                    end: item.end,
                    is_word: true,
                });
                i += 1;
            }
            Class::Letter | Class::Numeric | Class::Katakana | Class::ExtendNumLet => {
                // `last` is the index of the final item in this run.
                let mut last = i;
                while let (Some(current), Some(next)) = (items.get(last), items.get(last + 1)) {
                    let step = match next.class {
                        Class::MidLetter | Class::MidNum | Class::MidNumLet => {
                            match items.get(last + 2) {
                                Some(after) if joins(next.class, current.class, after.class) => 2,
                                _ => 0,
                            }
                        }
                        _ if joins_adjacent(current.class, next.class) => 1,
                        _ => 0,
                    };
                    if step == 0 {
                        break;
                    }
                    last += step;
                }
                let run = items.get(i..=last).unwrap_or(&[]);
                if let (Some(first), Some(end)) = (run.first(), run.last()) {
                    segments.push(Segment {
                        start: first.start,
                        end: end.end,
                        // ICU gives a lone ExtendNumLet no word status.
                        is_word: run.len() > 1 || first.class != Class::ExtendNumLet,
                    });
                }
                i = last + 1;
            }
            Class::Other | Class::MidLetter | Class::MidNum | Class::MidNumLet => {
                segments.push(Segment {
                    start: item.start,
                    end: item.end,
                    is_word: false,
                });
                i += 1;
            }
        }
    }
    segments
}

/// Returns true for the Extend, Format and ZWJ characters of WB4.
fn attaches(c: char) -> bool {
    is_extend(c)
        || matches!(
            u32::from(c),
            0x00AD
                | 0x061C
                | 0x200E..=0x200F
                | 0x202A..=0x202E
                | 0x2060..=0x2064
                | 0x2066..=0x206F
                | 0xFEFF
        )
}

/// Decodes `text` into one item per scalar value or unpaired surrogate, with
/// the combining marks and format characters that follow it.
fn classify_items(text: &[u16]) -> Vec<Item> {
    let mut items = Vec::with_capacity(text.len());
    let mut pos = 0usize;
    // Whether the next combining mark attaches to the last item.
    let mut can_attach = false;
    for decoded in char::decode_utf16(text.iter().copied()) {
        let (ch, width) = match decoded {
            Ok(c) => (Some(c), c.len_utf16()),
            Err(_) => (None, 1),
        };
        let end = pos.saturating_add(width);
        match items.last_mut() {
            Some(Item { end: last_end, .. }) if can_attach && ch.is_some_and(attaches) => {
                *last_end = end;
            }
            _ => {
                items.push(Item {
                    start: pos,
                    end,
                    class: if ch.is_some_and(attaches) {
                        Class::Other
                    } else {
                        classify(ch)
                    },
                });
                can_attach = !matches!(
                    ch,
                    Some('\n' | '\u{B}' | '\u{C}' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
                );
            }
        }
        pos = end;
    }
    items
}
