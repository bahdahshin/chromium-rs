// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A test double for the ICU calls, in place of `base::i18n`.
//!
//! It is not a port of ICU, and the production callers must supply the real
//! calls. Its word breaks match UAX 29 for the inputs of the C++ unit tests,
//! with one deliberate exception, described below.
//!
//! Word breaks: a run of letters and digits is a word, and so is a run of CJK
//! ideographs. Inside a word, `.` and `,` join digits, and `'` joins letters.
//! A `.` between two letters does not join, unlike UAX 29 rule WB6. The
//! `Clash.of.clan` test needs that split; see `lib.rs`. A run of white space is
//! one segment that is not a word. Any other character is a segment of its own
//! that is not a word.

use chromeos_ash_components_string_matching_1::icu::{TextServices, WordSegment};

pub struct TestServices;

fn is_white(c: u16) -> bool {
    matches!(
        c,
        0x09..=0x0D
            | 0x20
            | 0x85
            | 0xA0
            | 0x1680
            | 0x2000..=0x200A
            | 0x2028
            | 0x2029
            | 0x202F
            | 0x205F
            | 0x3000
    )
}

fn is_han(c: char) -> bool {
    matches!(c as u32, 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF)
}

fn is_letter_or_digit(c: char) -> bool {
    c.is_alphanumeric() && !is_han(c)
}

/// The char at `i`, or none for an unpaired surrogate or the end.
fn char_at(text: &[u16], i: usize) -> Option<char> {
    text.get(i).and_then(|&u| char::from_u32(u32::from(u)))
}

impl TextServices for TestServices {
    fn word_segments(&self, text: &[u16]) -> Option<Vec<WordSegment>> {
        let n = text.len();
        let mut segments = Vec::new();
        let mut i = 0;
        while i < n {
            let start = i;
            let unit = text.get(i).copied().unwrap_or(0);
            let c = char_at(text, i);
            let is_word;
            if is_white(unit) {
                while i < n && text.get(i).is_some_and(|&u| is_white(u)) {
                    i += 1;
                }
                is_word = false;
            } else if c.is_some_and(is_han) {
                while char_at(text, i).is_some_and(is_han) {
                    i += 1;
                }
                is_word = true;
            } else if c.is_some_and(is_letter_or_digit) {
                while let Some(cur) = char_at(text, i) {
                    if is_letter_or_digit(cur) {
                        i += 1;
                        continue;
                    }
                    // Joiners between digits, or between letters.
                    let next = char_at(text, i + 1);
                    let prev = if i > 0 { char_at(text, i - 1) } else { None };
                    let digits = prev.is_some_and(|p| p.is_ascii_digit())
                        && next.is_some_and(|x| x.is_ascii_digit());
                    let letters = prev.is_some_and(char::is_alphabetic)
                        && next.is_some_and(char::is_alphabetic);
                    // "2.0" and "26.0.0.0" join digits. "abc'def" joins letters.
                    // A dot between letters does not join here, as the expected
                    // score of the C++ "Clash.of.clan" test requires.
                    let joins = ((cur == '.' || cur == ',') && digits) || (cur == '\'' && letters);
                    if joins {
                        i += 1;
                        continue;
                    }
                    break;
                }
                is_word = true;
            } else {
                i += 1;
                is_word = false;
            }
            segments.push(WordSegment {
                start,
                end: i,
                is_word,
            });
        }
        Some(segments)
    }

    fn to_lower(&self, text: &[u16]) -> Vec<u16> {
        let mut out = Vec::with_capacity(text.len());
        for decoded in char::decode_utf16(text.iter().copied()) {
            match decoded {
                Ok(c) => {
                    for lower in c.to_lowercase() {
                        let mut buf = [0u16; 2];
                        out.extend_from_slice(lower.encode_utf16(&mut buf));
                    }
                }
                Err(e) => out.push(e.unpaired_surrogate()),
            }
        }
        out
    }

    fn string_search_ignoring_case_and_accents(
        &self,
        find_this: &[u16],
        in_this: &[u16],
    ) -> Option<(usize, usize)> {
        if find_this.is_empty() || find_this.len() > in_this.len() {
            return None;
        }
        let fold = |units: &[u16]| -> Vec<u16> {
            let lowered = TestServices.to_lower(units);
            lowered.into_iter().map(strip_accent).collect()
        };
        let folded_find = fold(find_this);
        let folded_in = fold(in_this);
        folded_in
            .windows(folded_find.len())
            .position(|window| window == folded_find.as_slice())
            .map(|pos| (pos, find_this.len()))
    }
}

// Maps the accented Latin letters of the tests to their base letters. This is
// the same one-to-one mapping as the C++ diacritic table.
fn strip_accent(unit: u16) -> u16 {
    const PAIRS: &[(char, char)] = &[
        ('á', 'a'),
        ('à', 'a'),
        ('â', 'a'),
        ('ä', 'a'),
        ('ā', 'a'),
        ('å', 'a'),
        ('é', 'e'),
        ('è', 'e'),
        ('ê', 'e'),
        ('ë', 'e'),
        ('ē', 'e'),
        ('í', 'i'),
        ('ì', 'i'),
        ('î', 'i'),
        ('ï', 'i'),
        ('ī', 'i'),
        ('ó', 'o'),
        ('ò', 'o'),
        ('ô', 'o'),
        ('ö', 'o'),
        ('ō', 'o'),
        ('ø', 'o'),
        ('ú', 'u'),
        ('ù', 'u'),
        ('û', 'u'),
        ('ü', 'u'),
        ('ū', 'u'),
        ('ý', 'y'),
        ('ỳ', 'y'),
        ('ŷ', 'y'),
        ('ÿ', 'y'),
        ('ȳ', 'y'),
        ('ç', 'c'),
        ('ñ', 'n'),
    ];
    char::from_u32(u32::from(unit))
        .and_then(|c| PAIRS.iter().find(|(from, _)| *from == c).map(|(_, to)| *to))
        .map_or(unit, |to| to as u16)
}
