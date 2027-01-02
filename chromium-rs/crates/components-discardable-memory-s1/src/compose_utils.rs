// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/compose/core/browser/compose_utils.{h,cc}`.
//!
//! The texts are byte strings, as the C++ `std::string` is, so they may hold
//! bytes that are not UTF-8.

/// The separators of `kWhitespace`: ` ,.\r\n\t\f\v`.
const WHITESPACE: &[u8] = b" ,.\r\n\t\x0C\x0B";

/// The text that separates the header and the element in a trimmed text.
const SEPARATOR: &[u8] = b"...\n";

/// `base::IsValidCharacter`: a code point that is not a surrogate, not above
/// U+10FFFF, and not a non-character.
fn is_valid_character(code_point: char) -> bool {
    let value = u32::from(code_point);
    (value < 0xD800)
        || (0xE000..0xFDD0).contains(&value)
        || (value > 0xFDEF && value <= 0x10FFFF && (value & 0xFFFE) != 0xFFFE)
}

/// Decodes the character that starts at `start`, if it is a valid character
/// that ends at or before `end`. Returns the index after it.
fn valid_character_at(text: &[u8], start: usize, end: usize) -> Option<usize> {
    let lead = *text.get(start)?;
    let length = match lead {
        0x00..=0x7F => 1,
        0xC2..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => return None,
    };
    let next = start.checked_add(length)?;
    if next > end {
        return None;
    }
    let bytes = text.get(start..next)?;
    let decoded = std::str::from_utf8(bytes).ok()?;
    let code_point = decoded.chars().next()?;
    if is_valid_character(code_point) {
        Some(next)
    } else {
        None
    }
}

/// `base::TruncateUTF8ToByteSize`: the first `byte_size` bytes of `input`, without
/// a final character that is cut or not valid. Returns `input` whole only when
/// it is shorter than `byte_size`; a `byte_size` equal to its length is still
/// checked, as the C++ does.
fn truncate_utf8_to_byte_size(input: &[u8], byte_size: usize) -> &[u8] {
    if byte_size > input.len() {
        return input;
    }
    let truncation_length = byte_size;
    let mut char_index = truncation_length as i64 - 1;
    while char_index >= 0 {
        let previous = char_index as usize;
        match valid_character_at(input, previous, truncation_length) {
            Some(next) => {
                char_index = next as i64;
                break;
            }
            None => char_index = previous as i64 - 1,
        }
    }
    if char_index >= 0 {
        input.get(..char_index as usize).unwrap_or(input)
    } else {
        &[]
    }
}

/// `RemoveLastCharIfInvalid`.
fn remove_last_char_if_invalid(text: &[u8]) -> Vec<u8> {
    truncate_utf8_to_byte_size(text, text.len()).to_vec()
}

/// `std::string_view::substr(pos, count)`. A negative `count` is a huge
/// `size_t` in C++, so it takes the rest of the text. A `pos` past the end
/// throws in C++, so this panics.
///
/// # Panics
///
/// Panics if `pos` is negative or past the end of `text`.
fn substr(text: &[u8], pos: i64, count: i64) -> &[u8] {
    let Some(pos) = usize::try_from(pos).ok().filter(|&pos| pos <= text.len()) else {
        panic!("substr position is past the end of the text");
    };
    let rest = text.get(pos..).unwrap_or(&[]);
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    rest.get(..count.min(rest.len())).unwrap_or(rest)
}

/// `compose::IsWordCountWithinBounds`: whether `prompt` has between `minimum`
/// and `maximum` words. Words are separated by runs of [`WHITESPACE`]
/// characters, and empty words are not counted.
pub fn is_word_count_within_bounds(prompt: &[u8], minimum: u32, maximum: u32) -> bool {
    let mut word_count: u32 = 0;
    let mut in_word = false;
    for byte in prompt {
        if WHITESPACE.contains(byte) {
            in_word = false;
        } else if !in_word {
            in_word = true;
            word_count += 1;
            if word_count > maximum {
                return false;
            }
        }
    }
    word_count >= minimum
}

/// `compose::GetTrimmedPageText`: the page text cut to about `max_length` bytes,
/// keeping the header and the text around `element_offset`, with `...\n` between
/// them.
///
/// # Panics
///
/// Panics if a position falls outside the text, where the C++ `substr` throws.
pub fn get_trimmed_page_text(
    inner_text: &[u8],
    max_length: i32,
    element_offset: i32,
    header_length: i32,
) -> Vec<u8> {
    let length = inner_text.len() as i64;
    let max_length = i64::from(max_length) - SEPARATOR.len() as i64;
    let header_length = length.min(i64::from(header_length));
    let element_offset = length.min(i64::from(element_offset));
    let header_end = header_length;
    let local_start = element_offset - (max_length - header_length);
    let mut local_end = max_length.max(element_offset);

    if local_start <= header_end {
        local_end = length.min(max_length + SEPARATOR.len() as i64);
        if local_end == length {
            return inner_text.to_vec();
        }
        return substr(inner_text, 0, local_end).to_vec();
    }

    if local_end >= length {
        local_end = length;
    }
    let header = remove_last_char_if_invalid(substr(inner_text, 0, header_end));
    let local =
        remove_last_char_if_invalid(substr(inner_text, local_start, local_end - local_start));
    let mut result = header;
    result.extend_from_slice(SEPARATOR);
    result.extend_from_slice(&local);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_count_counts_runs_of_non_separators() {
        assert!(is_word_count_within_bounds(b"one two three", 3, 3));
        assert!(!is_word_count_within_bounds(b"one two three", 4, 10));
        assert!(!is_word_count_within_bounds(b"one two three", 0, 2));
        // Commas, full stops and the other separators also separate words.
        assert!(is_word_count_within_bounds(
            b"a,b.c\td\re\nf\x0Bg\x0Ch",
            8,
            8
        ));
        // Empty words are not counted.
        assert!(is_word_count_within_bounds(b"  ,, ..  ", 0, 0));
        assert!(!is_word_count_within_bounds(b"  ,, ..  ", 1, 5));
    }

    #[test]
    fn truncate_drops_an_incomplete_last_character() {
        // "é" is two bytes, C3 A9. Cut after the first byte.
        let text = "aé".as_bytes();
        assert_eq!(truncate_utf8_to_byte_size(&text[..2], 2), b"a");
        assert_eq!(remove_last_char_if_invalid(text), "aé".as_bytes());
        assert_eq!(remove_last_char_if_invalid(&text[..2]), b"a");
    }

    #[test]
    fn truncate_drops_a_noncharacter_at_the_end() {
        // U+FFFF is EF BF BF, which is a non-character.
        let text = b"ab\xEF\xBF\xBF";
        assert_eq!(remove_last_char_if_invalid(text), b"ab");
        // A byte that is not UTF-8 at the end is dropped too.
        assert_eq!(remove_last_char_if_invalid(b"ab\xFF"), b"ab");
    }

    #[test]
    fn short_text_is_returned_whole() {
        let text = b"short text";
        assert_eq!(get_trimmed_page_text(text, 100, 0, 0), b"short text");
    }

    #[test]
    fn long_text_keeps_header_and_element() {
        let text: Vec<u8> = (0..60).map(|i| b'a' + (i % 26) as u8).collect();
        // max_length 20: the separator takes 4, leaving 16 bytes.
        // header 5 bytes, element at 30: local_start = 30 - (16 - 5) = 19 > 5.
        let trimmed = get_trimmed_page_text(&text, 20, 30, 5);
        assert_eq!(trimmed[..5], text[..5]);
        assert_eq!(&trimmed[5..9], SEPARATOR);
        assert_eq!(trimmed[9..], text[19..30]);
    }

    #[test]
    fn header_overlap_returns_a_prefix() {
        let text = b"0123456789abcdefghijklmnopqrstuvwxyz";
        // local_start = 0 - (16 - 10) = -6 <= header_end 10: take a prefix of
        // max_length + 4 = 20 bytes.
        let trimmed = get_trimmed_page_text(text, 20, 0, 10);
        assert_eq!(trimmed, b"0123456789abcdefghij");
    }
}
