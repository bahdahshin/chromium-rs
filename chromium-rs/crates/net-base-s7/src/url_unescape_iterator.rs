// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/url_unescape_iterator.{h,cc}`: an iterator that decodes
//! a percent-encoded byte string in the same way as
//! `UnescapePercentEncodedUrl()`, without allocating the output.

/// The unicode replacement character U+FFFD, encoded as UTF-8. Used to replace
/// invalid UTF-8 in the input.
const REPLACEMENT_CHARACTER_IN_UTF8: [u8; 3] = [0xEF, 0xBF, 0xBD];

/// `base::IsHexDigit` for a `char`.
fn is_hex_digit(c: u8) -> bool {
    c.is_ascii_hexdigit()
}

/// `base::HexDigitToInt` for a hexadecimal digit.
fn hex_digit_to_int(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        _ => 0,
    }
}

/// `base::ReadUnicodeCharacter` applied to a lead byte followed by its
/// continuation bytes, as the C++ code calls it with `current_codepoint`.
///
/// `bytes` holds exactly the bytes that the caller expects to form one
/// character. On success returns `Ok(())`. On failure returns `Err(index)`,
/// where `index` is the index of the last byte that was consumed as part of
/// the character. This is the value that the C++ `char_index` takes.
fn read_unicode_character(bytes: &[u8]) -> Result<(), usize> {
    let byte_at = |index: usize| bytes.get(index).copied().unwrap_or(0);
    let lead = byte_at(0);
    // The number of continuation bytes, and the range of the first one.
    let (continuation_count, first_low, first_high) = match lead {
        0xC2..=0xDF => (1usize, 0x80u8, 0xBFu8),
        0xE0 => (2, 0xA0, 0xBF),
        0xE1..=0xEC | 0xEE..=0xEF => (2, 0x80, 0xBF),
        0xED => (2, 0x80, 0x9F),
        0xF0 => (3, 0x90, 0xBF),
        0xF1..=0xF3 => (3, 0x80, 0xBF),
        0xF4 => (3, 0x80, 0x8F),
        // A byte that can never start a character. Only the lead byte is
        // consumed.
        _ => return Err(0),
    };
    for index in 1..=continuation_count {
        let (low, high) = if index == 1 {
            (first_low, first_high)
        } else {
            (0x80, 0xBF)
        };
        let byte = byte_at(index);
        if byte < low || byte > high {
            // The byte at `index` is not consumed, so the last consumed byte
            // is at `index - 1`.
            return Err(index - 1);
        }
    }
    Ok(())
}

/// An iterator over the bytes of a percent-encoded string, as decoded by
/// `UrlUnescapeIterator`. Each step yields one decoded byte. Invalid UTF-8 in
/// the decoded bytes is replaced with U+FFFD.
#[derive(Clone, Copy, Debug)]
pub struct UrlUnescapeIterator<'a> {
    /// The escaped input.
    input: &'a [u8],
    /// The current position of the iterator in `input`.
    current: usize,
    /// The start of the input for the next output byte, or the off-the-end
    /// position. This is `current + 3` if the current output byte was the
    /// result of decoding a %-encoded byte.
    next: usize,
    /// The off-the-end position.
    end: usize,
    /// The value that `value()` returns. This is cached by `increment`.
    value: u8,
    /// If this is non-zero, then `increment` sets `value` to the next byte of
    /// the UTF-8 replacement character and does not advance `current`.
    replacement_character_byte: usize,
    /// If this is non-zero, then the next `remaining_checked_output_bytes`
    /// bytes of output have already been checked for UTF-8 validity and are
    /// output without further checking.
    remaining_checked_output_bytes: usize,
}

/// `UrlUnescapeIterator()`: an iterator that is not valid for use. It equals
/// other default values only.
impl Default for UrlUnescapeIterator<'_> {
    fn default() -> Self {
        UrlUnescapeIterator {
            input: &[],
            current: 0,
            next: 0,
            end: 0,
            value: 0,
            replacement_character_byte: 0,
            remaining_checked_output_bytes: 0,
        }
    }
}

impl PartialEq for UrlUnescapeIterator<'_> {
    /// There is no need to compare the other member variables.
    fn eq(&self, rhs: &Self) -> bool {
        self.current == rhs.current
            && self.replacement_character_byte == rhs.replacement_character_byte
    }
}

impl Eq for UrlUnescapeIterator<'_> {}

impl<'a> UrlUnescapeIterator<'a> {
    /// `UrlUnescapeIterator(start, end)` where `start` is the beginning of
    /// `input` and `end` is its end. It is usually better to call
    /// `make_url_unescape_range`.
    pub fn new(input: &'a [u8]) -> Self {
        let mut iterator = UrlUnescapeIterator {
            input,
            current: 0,
            next: 0,
            end: input.len(),
            value: 0,
            replacement_character_byte: 0,
            remaining_checked_output_bytes: 0,
        };
        iterator.decode_next();
        iterator
    }

    /// The off-the-end iterator of `input`.
    fn end_of(input: &'a [u8]) -> Self {
        UrlUnescapeIterator {
            input,
            current: input.len(),
            next: input.len(),
            end: input.len(),
            value: 0,
            replacement_character_byte: 0,
            remaining_checked_output_bytes: 0,
        }
    }

    /// `operator*`: the byte that this iterator points to.
    ///
    /// # Panics
    ///
    /// Panics if the iterator is at the end (`CHECK(current_ != end_)`).
    pub fn value(&self) -> u8 {
        assert!(
            self.current != self.end,
            "UrlUnescapeIterator dereferenced at end"
        );
        self.value
    }

    /// `operator++`: moves to the next decoded byte.
    ///
    /// # Panics
    ///
    /// Panics if the iterator is at the end (`CHECK(current_ != end_)`).
    pub fn increment(&mut self) {
        assert!(
            self.current != self.end,
            "UrlUnescapeIterator incremented at end"
        );
        if self.replacement_character_byte != 0 {
            self.increment_replacement_char();
            return;
        }
        self.decode_next();
    }

    /// `operator++(int)`: moves to the next decoded byte and returns the old
    /// iterator.
    ///
    /// # Panics
    ///
    /// Panics if the iterator is at the end.
    pub fn post_increment(&mut self) -> Self {
        let previous_value = *self;
        self.increment();
        previous_value
    }

    /// Advances `current` and `next` and sets `value`.
    fn decode_next(&mut self) {
        self.current = self.next;
        if self.current == self.end {
            self.value = 0;
            return;
        }
        let (value, next) = self.decode_at(self.current);
        self.value = value;
        self.next = next;
        if value & 0x80 == 0 {
            // ASCII bytes need no further checking.
            return;
        }
        if self.remaining_checked_output_bytes != 0 {
            // `value` is one of the trailing bytes of a valid UTF-8 character
            // and has already been checked.
            self.remaining_checked_output_bytes -= 1;
            return;
        }
        // `value` is the first byte of a UTF-8 character, or invalid.
        self.check_non_ascii();
    }

    /// Decodes a single byte at `place`. Returns the decoded byte and the
    /// position after the input bytes that it used.
    fn decode_at(&self, place: usize) -> (u8, usize) {
        let byte = match self.input.get(place) {
            Some(&byte) if place != self.end => byte,
            _ => panic!("UrlUnescapeIterator decoded at end"),
        };
        let next = place + 1;
        match byte {
            b'+' => (b' ', next),
            b'%' => self.decode_percent(next),
            _ => (byte, next),
        }
    }

    /// Attempts to decode a %-encoded byte whose first digit is at `next`.
    /// Returns the decoded byte and the position after it. If the escape is
    /// not valid, returns `%` and `next`.
    fn decode_percent(&self, next: usize) -> (u8, usize) {
        if next == self.end {
            return (b'%', next);
        }
        let Some(&most_sig_digit) = self.input.get(next) else {
            return (b'%', next);
        };
        if !is_hex_digit(most_sig_digit) {
            return (b'%', next);
        }
        let next2 = next + 1;
        if next2 == self.end {
            return (b'%', next);
        }
        let Some(&least_sig_digit) = self.input.get(next2) else {
            return (b'%', next);
        };
        if !is_hex_digit(least_sig_digit) {
            return (b'%', next);
        }
        let value = (hex_digit_to_int(most_sig_digit) << 4) | hex_digit_to_int(least_sig_digit);
        (value, next2 + 1)
    }

    /// Sets `value` to the `replacement_character_byte` byte of the UTF-8
    /// replacement character and advances `replacement_character_byte`. After
    /// the last byte, sets `replacement_character_byte` to 0.
    fn increment_replacement_char(&mut self) {
        self.value = REPLACEMENT_CHARACTER_IN_UTF8
            .get(self.replacement_character_byte)
            .copied()
            .unwrap_or(0);
        self.replacement_character_byte += 1;
        if self.replacement_character_byte == REPLACEMENT_CHARACTER_IN_UTF8.len() {
            self.replacement_character_byte = 0;
        }
    }

    /// Checks that `value`, `next` and zero or more following bytes are a
    /// well-formed UTF-8 code point. If they are, sets
    /// `remaining_checked_output_bytes` to the number of bytes of the code
    /// point that are left to read. If not, emits the replacement character
    /// and moves `next` to the first byte that does not form part of the
    /// invalid sequence.
    fn check_non_ascii(&mut self) {
        const MAX_UTF8_CHARACTER_LENGTH: usize = 4;
        let mut current_codepoint = [0u8; MAX_UTF8_CHARACTER_LENGTH];
        let current_codepoint_size: usize;
        if self.value & 0xE0 == 0xC0 {
            current_codepoint_size = 2;
        } else if self.value & 0xF0 == 0xE0 {
            current_codepoint_size = 3;
        } else if self.value & 0xF8 == 0xF0 {
            current_codepoint_size = 4;
        } else {
            self.emit_replacement_character();
            return;
        }
        current_codepoint[0] = self.value;

        // A byte in `current_codepoint` corresponds to one or three bytes of
        // the input. `iterators[i]` is the position after `current_codepoint[i]`.
        let mut iterators = [0usize; MAX_UTF8_CHARACTER_LENGTH];
        iterators[0] = self.next;
        for i in 1..current_codepoint_size {
            let current = iterators[i - 1];
            if current == self.end {
                // There may have been a bad byte already, so the character is
                // still checked with `read_unicode_character` below.
                break;
            }
            let (value, next) = self.decode_at(current);
            current_codepoint[i] = value;
            iterators[i] = next;
        }

        let bytes = current_codepoint
            .get(..current_codepoint_size)
            .unwrap_or(&current_codepoint[..]);
        match read_unicode_character(bytes) {
            Ok(()) => {
                self.remaining_checked_output_bytes = current_codepoint_size - 1;
            }
            Err(char_index) => {
                self.next = iterators[char_index];
                self.emit_replacement_character();
            }
        }
    }

    /// Sets `value` to the first byte of the replacement character and
    /// `replacement_character_byte` to 1.
    fn emit_replacement_character(&mut self) {
        self.value = REPLACEMENT_CHARACTER_IN_UTF8[0];
        self.replacement_character_byte = 1;
    }
}

/// Iterating gives the decoded bytes. The iterator ends where the off-the-end
/// iterator of the range would.
impl Iterator for UrlUnescapeIterator<'_> {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        if self.current == self.end {
            return None;
        }
        let value = self.value;
        self.increment();
        Some(value)
    }
}

/// A range of two `UrlUnescapeIterator` values. Iterating over it gives the
/// decoded bytes.
#[derive(Clone, Copy, Debug)]
pub struct UrlUnescapeRange<'a> {
    /// The first decoded byte.
    pub begin: UrlUnescapeIterator<'a>,
    /// The off-the-end iterator.
    pub end: UrlUnescapeIterator<'a>,
}

impl<'a> IntoIterator for UrlUnescapeRange<'a> {
    type Item = u8;
    type IntoIter = UrlUnescapeIterator<'a>;

    fn into_iter(self) -> UrlUnescapeIterator<'a> {
        self.begin
    }
}

/// `MakeUrlUnescapeRange`: a range whose iteration gives the decoded bytes of
/// `escaped_url_component`.
pub fn make_url_unescape_range(escaped_url_component: &[u8]) -> UrlUnescapeRange<'_> {
    UrlUnescapeRange {
        begin: UrlUnescapeIterator::new(escaped_url_component),
        end: UrlUnescapeIterator::end_of(escaped_url_component),
    }
}

/// `ContainsCharactersChangedByUnescaping`: true if `s` contains characters
/// whose interpretation may be changed by `UrlUnescapeIterator`. ASCII
/// characters are passed through unchanged, except for '+' and '%'.
fn contains_characters_changed_by_unescaping(s: &[u8]) -> bool {
    s.iter().any(|&c| c == b'+' || c == b'%' || (c & 0x80) != 0)
}

/// `EqualsAfterUrlDecoding`: true if `a` and `b` would be equal after decoding
/// with `UrlUnescapeIterator`. Avoids decoding in common cases.
pub fn equals_after_url_decoding(a: &[u8], b: &[u8]) -> bool {
    if a == b {
        // UrlUnescapeIterator is deterministic, so if they are the same before
        // decoding they will also be the same afterwards.
        return true;
    }
    if !contains_characters_changed_by_unescaping(a)
        && !contains_characters_changed_by_unescaping(b)
    {
        return false;
    }
    Iterator::eq(UrlUnescapeIterator::new(a), UrlUnescapeIterator::new(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::escape::{escape_all_except_unreserved, escape_non_ascii};
    use url_s2::url_util::{decode_url_escape_sequences_to_string, DecodeUrlMode};

    /// One test case. Does not own the referenced bytes.
    struct Case {
        input: &'static [u8],
        expected_output: &'static [u8],
        description: &'static str,
    }

    /// A test case that is built at runtime.
    struct OwningCase {
        input: Vec<u8>,
        expected_output: Vec<u8>,
        description: String,
    }

    impl OwningCase {
        fn new(input: &[u8], expected: &[u8], description: &str) -> Self {
            OwningCase {
                input: input.to_vec(),
                expected_output: expected.to_vec(),
                description: description.to_string(),
            }
        }
    }

    /// Convenience function used in most tests.
    fn unescape_to_bytes(input: &[u8]) -> Vec<u8> {
        make_url_unescape_range(input).into_iter().collect()
    }

    /// `UnescapePercentEncodedUrl`, over bytes: `+` becomes a space, then the
    /// percent escapes are decoded as UTF-8.
    fn unescape_percent_encoded_url(input: &[u8]) -> Vec<u8> {
        let replaced: Vec<u8> = input
            .iter()
            .map(|&c| if c == b'+' { b' ' } else { c })
            .collect();
        decode_url_escape_sequences_to_string(&replaced, DecodeUrlMode::Utf8).into_bytes()
    }

    fn test_cases(cases: &[Case]) {
        for case in cases {
            assert_eq!(
                unescape_to_bytes(case.input),
                case.expected_output,
                "{}",
                case.description
            );
        }
    }

    fn test_owning_cases(cases: &[OwningCase]) {
        for case in cases {
            assert_eq!(
                unescape_to_bytes(&case.input),
                case.expected_output,
                "{}",
                case.description
            );
        }
    }

    /// Converts the test cases to percent-encoded form by escaping all
    /// non-ASCII bytes as %xx, then runs them.
    fn encode_then_test_cases(cases: &[Case]) {
        let encoded: Vec<OwningCase> = cases
            .iter()
            .map(|c| {
                let escaped = escape_non_ascii(c.input);
                OwningCase::new(escaped.as_bytes(), c.expected_output, c.description)
            })
            .collect();
        test_owning_cases(&encoded);
    }

    #[test]
    fn default_constructor() {
        let a = UrlUnescapeIterator::default();
        let b = UrlUnescapeIterator::default();
        assert_eq!(a, b);
    }

    #[test]
    fn copy_and_assign_and_equality() {
        let UrlUnescapeRange {
            begin: a,
            end: mut b,
        } = make_url_unescape_range(b"walk");
        assert_ne!(a, b);
        b = a;
        assert_eq!(a, b);
        let c = a;
        assert_eq!(a, c);
        let d = c;
        assert_eq!(c, d);
        b = d;
        assert_eq!(b, d);
    }

    #[test]
    fn post_increment() {
        let UrlUnescapeRange { begin: mut it, end } = make_url_unescape_range(b"a");
        let old_it = it;
        let prior = it.post_increment();
        assert_eq!(old_it, prior);
        assert_ne!(old_it, it);
        assert_eq!(it, end);
    }

    #[test]
    fn good_ascii() {
        let nul: &[u8] = b"\0";
        let cases = [
            Case {
                input: b"",
                expected_output: b"",
                description: "empty",
            },
            Case {
                input: b"a",
                expected_output: b"a",
                description: "one letter",
            },
            Case {
                input: b"word",
                expected_output: b"word",
                description: "multiple letters",
            },
            Case {
                input: b"two words",
                expected_output: b"two words",
                description: "space",
            },
            Case {
                input: b"two+words",
                expected_output: b"two words",
                description: "plus",
            },
            Case {
                input: b"two%20words",
                expected_output: b"two words",
                description: "escaped space",
            },
            Case {
                input: b"%2b",
                expected_output: b"+",
                description: "escaped plus",
            },
            Case {
                input: b"%2B",
                expected_output: b"+",
                description: "escaped plus, uppercase hex",
            },
            Case {
                input: b"++",
                expected_output: b"  ",
                description: "double plus",
            },
            Case {
                input: b"+%20+",
                expected_output: b"   ",
                description: "plus, escaped space, plus",
            },
            Case {
                input: b"%61b",
                expected_output: b"ab",
                description: "escaped start",
            },
            Case {
                input: b"a%62",
                expected_output: b"ab",
                description: "escaped end",
            },
            Case {
                input: b"%00",
                expected_output: nul,
                description: "escaped nul byte",
            },
            Case {
                input: b"line%0a",
                expected_output: b"line\x0a",
                description: "escaped newline",
            },
            Case {
                input: b"l%7D",
                expected_output: b"l\x7d",
                description: "escaped del control code",
            },
        ];
        test_cases(&cases);
    }

    #[test]
    fn bad_percent_encoding() {
        let cases = [
            Case {
                input: b"%",
                expected_output: b"%",
                description: "percent at end of string",
            },
            Case {
                input: b"%2",
                expected_output: b"%2",
                description: "not followed by two characters",
            },
            Case {
                input: b"%g1",
                expected_output: b"%g1",
                description: "first character not hex",
            },
            Case {
                input: b"%1 ",
                expected_output: b"%1 ",
                description: "second character not hex",
            },
            Case {
                input: b"%+20",
                expected_output: b"% 20",
                description: "first character is plus",
            },
            Case {
                input: b"% 20",
                expected_output: b"% 20",
                description: "first character is space",
            },
            Case {
                input: b"%1%20",
                expected_output: b"%1 ",
                description: "second character is percent",
            },
            Case {
                input: b"%%34%31",
                expected_output: b"%41",
                description: "no double expansion",
            },
        ];
        test_cases(&cases);
    }

    const GOOD_UTF8: [Case; 4] = [
        Case {
            input: b"\xc2\xa5",
            expected_output: b"\xc2\xa5",
            description: "two bytes",
        },
        Case {
            input: b"\xef\xbf\xa5",
            expected_output: b"\xef\xbf\xa5",
            description: "three bytes",
        },
        Case {
            input: b"\xf0\x9f\x86\x91",
            expected_output: b"\xf0\x9f\x86\x91",
            description: "four bytes",
        },
        Case {
            input: b"\xef\xb7\x90",
            expected_output: b"\xef\xb7\x90",
            description: "non-character",
        },
    ];

    #[test]
    fn good_utf8() {
        test_cases(&GOOD_UTF8);
    }

    #[test]
    fn good_utf8_encoded() {
        encode_then_test_cases(&GOOD_UTF8);
    }

    /// Verifies that mixing encoded and unencoded bytes in a single character
    /// works.
    #[test]
    fn good_utf8_mixed_encoded() {
        let mut encoded = Vec::new();
        for case in &GOOD_UTF8 {
            for byte_to_encode in 0..case.input.len() {
                let mut encoded_input = Vec::new();
                encoded_input.extend_from_slice(&case.input[..byte_to_encode]);
                encoded_input.extend_from_slice(
                    escape_non_ascii(&case.input[byte_to_encode..byte_to_encode + 1]).as_bytes(),
                );
                encoded_input.extend_from_slice(&case.input[byte_to_encode + 1..]);
                encoded.push(OwningCase::new(
                    &encoded_input,
                    case.expected_output,
                    &format!("{}, encoded byte {}", case.description, byte_to_encode),
                ));
            }
        }
        test_owning_cases(&encoded);
    }

    const REPLACEMENT_CHAR: &[u8] = b"\xef\xbf\xbd";

    fn replacement_char_n_times(n: usize) -> Vec<u8> {
        REPLACEMENT_CHAR.repeat(n)
    }

    #[test]
    fn truncated_utf8() {
        let mut truncated = Vec::new();
        for case in &GOOD_UTF8 {
            for truncate_pos in 1..case.input.len() {
                let truncated_input = &case.input[..truncate_pos];
                // One replacement character per UTF-8 start byte, regardless of
                // length.
                truncated.push(OwningCase::new(
                    truncated_input,
                    REPLACEMENT_CHAR,
                    &format!("{}, truncated to length {}", case.description, truncate_pos),
                ));
                truncated.push(OwningCase::new(
                    escape_non_ascii(truncated_input).as_bytes(),
                    REPLACEMENT_CHAR,
                    &format!(
                        "{}, truncated to length {}, encoded",
                        case.description, truncate_pos
                    ),
                ));
            }
        }
        test_owning_cases(&truncated);
    }

    #[test]
    fn corrupted_utf8() {
        let mut corrupted = Vec::new();
        for case in &GOOD_UTF8 {
            let input = case.input;
            for corrupt_byte in 0..input.len() {
                let mut corrupted_input = Vec::new();
                corrupted_input.push(b'-');
                corrupted_input.extend_from_slice(&input[..corrupt_byte]);
                corrupted_input.push(b'X');
                corrupted_input.extend_from_slice(&input[corrupt_byte + 1..]);
                corrupted_input.push(b'-');

                // A valid initial sequence is replaced with a single replacement
                // character. Unexpected continuation bytes are replaced with one
                // replacement character each.
                let mut expected_output = Vec::new();
                expected_output.push(b'-');
                if corrupt_byte > 0 {
                    expected_output.extend_from_slice(REPLACEMENT_CHAR);
                }
                expected_output.push(b'X');
                expected_output
                    .extend_from_slice(&replacement_char_n_times(input.len() - corrupt_byte - 1));
                expected_output.push(b'-');

                let description =
                    format!("{}, with byte {} corrupted", case.description, corrupt_byte);
                corrupted.push(OwningCase::new(
                    &corrupted_input,
                    &expected_output,
                    &description,
                ));
                corrupted.push(OwningCase::new(
                    escape_non_ascii(&corrupted_input).as_bytes(),
                    &expected_output,
                    &format!("{}, encoded", description),
                ));
            }
        }
        test_owning_cases(&corrupted);
    }

    const BAD_UTF8: [Case; 17] = [
        Case {
            input: b"\xC0\x80",
            expected_output: b"\xef\xbf\xbd\xef\xbf\xbd",
            description: "Overlong encoding of U+0000 (null). 0xC0 is never a valid start.",
        },
        Case {
            input: b"\xC1\xBF",
            expected_output: b"\xef\xbf\xbd\xef\xbf\xbd",
            description: "Overlong encoding of U+007F. 0xC1 is never a valid start.",
        },
        Case {
            input: b"\xE0\x80\x80",
            expected_output: b"\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd",
            description: "Overlong encoding of U+0000 (null) as 3 bytes.",
        },
        Case {
            input: b"\xE0\x9F\xBF",
            expected_output: b"\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd",
            description: "Overlong encoding of U+07FF as 3 bytes (should be 2).",
        },
        Case {
            input: b"\xF0\x80\x80\x80",
            expected_output: b"\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd",
            description: "Overlong encoding of U+0000 (null) as 4 bytes.",
        },
        Case {
            input: b"\xF0\x8F\xBF\xBF",
            expected_output: b"\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd",
            description: "Overlong encoding of U+FFFF as 4 bytes (should be 3).",
        },
        Case {
            input: b"\xED\xA0\x80",
            expected_output: b"\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd",
            description: "Invalid surrogate half U+D800 (start of surrogate range)",
        },
        Case {
            input: b"\xED\xBF\xBF",
            expected_output: b"\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd",
            description: "Invalid surrogate half U+DFFF (end of surrogate range)",
        },
        Case {
            input: b"\xED\xA0\x81\xED\xB0\x80",
            expected_output:
                b"\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd",
            description: "Incorrectly encoded surrogate pair",
        },
        Case {
            input: b"\xF4\x90\x80\x80",
            expected_output: b"\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd",
            description: "Invalid code point U+110000 (beyond Unicode max U+10FFFF)",
        },
        Case {
            input: b"\xF5\x80\x80\x80",
            expected_output: b"\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd",
            description: "Invalid start byte 0xF5 (would encode > U+10FFFF)",
        },
        Case {
            input: b"\xF8\x80\x80\x80\x80",
            expected_output: b"\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd",
            description: "Invalid start byte 0xF8 (formerly 5-byte sequence)",
        },
        Case {
            input: b"\xFC\x80\x80\x80\x80\x80",
            expected_output:
                b"\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd",
            description: "Invalid start byte 0xFC (formerly 6-byte sequence)",
        },
        Case {
            input: b"\xFE",
            expected_output: REPLACEMENT_CHAR,
            description: "Invalid byte 0xFE (never used)",
        },
        Case {
            input: b"\xFF",
            expected_output: REPLACEMENT_CHAR,
            description: "Invalid byte 0xFF (never used)",
        },
        Case {
            input: b"\xc2\xa5\xc1\xc2\xa5",
            expected_output: b"\xc2\xa5\xef\xbf\xbd\xc2\xa5",
            description: "Valid followed by invalid followed by valid",
        },
        Case {
            input: b"\xE2\xE2",
            expected_output: b"\xef\xbf\xbd\xef\xbf\xbd",
            description: "Overshort with error",
        },
    ];

    #[test]
    fn other_bad_utf8() {
        test_cases(&BAD_UTF8);
    }

    #[test]
    fn other_bad_utf8_encoded() {
        encode_then_test_cases(&BAD_UTF8);
    }

    fn same_output_as_unescape_percent_encoded_url(input: &[u8]) {
        assert_eq!(
            unescape_to_bytes(input),
            unescape_percent_encoded_url(input)
        );
    }

    /// Exhaustively tests that the output is the same as
    /// `UnescapePercentEncodedUrl()` for all single-byte inputs.
    #[test]
    fn one_byte_same_as_unescape_percent_encoded_url() {
        for i in 0..=255u8 {
            same_output_as_unescape_percent_encoded_url(&[i]);
        }
    }

    /// The same, but %-encoded.
    #[test]
    fn one_byte_same_as_unescape_percent_encoded_url_encoded() {
        for i in 0..=255u8 {
            let input = format!("%{:02x}", i);
            same_output_as_unescape_percent_encoded_url(input.as_bytes());
        }
    }

    /// The C++ test is a fuzz test. This runs the same check on every input of
    /// three bytes taken from a set of bytes that exercise the escape and
    /// UTF-8 rules. It does not fuzz.
    #[test]
    fn same_output_as_unescape_percent_encoded_url_fixed_inputs() {
        const INTERESTING: [u8; 14] = [
            b'%', b'+', b'0', b'a', b'G', 0x00, 0x80, 0xa5, 0xbf, 0xc2, 0xe2, 0xed, 0xf0, 0xff,
        ];
        for &a in &INTERESTING {
            for &b in &INTERESTING {
                for &c in &INTERESTING {
                    same_output_as_unescape_percent_encoded_url(&[a, b, c]);
                }
            }
        }
    }

    #[test]
    fn trivial_self_equals() {
        let expect_self_equals = |cases: &[Case]| {
            for case in cases {
                assert!(
                    equals_after_url_decoding(case.input, case.input),
                    "{}",
                    case.description
                );
            }
        };
        for input in [&b""[..], b"a", b"word", b" ", b"+", b"%", b"%2", b"%20"] {
            assert!(equals_after_url_decoding(input, input));
        }
        expect_self_equals(&GOOD_UTF8);
        expect_self_equals(&BAD_UTF8);
    }

    #[test]
    fn equals_after_escaping() {
        let expect_equals_after_escaping = |cases: &[Case]| {
            for case in cases {
                let escaped = escape_all_except_unreserved(case.input);
                assert!(
                    equals_after_url_decoding(case.input, escaped.as_bytes()),
                    "{}",
                    case.description
                );
                assert!(
                    equals_after_url_decoding(escaped.as_bytes(), case.input),
                    "{}, backwards",
                    case.description
                );
            }
        };
        expect_equals_after_escaping(&GOOD_UTF8);
        expect_equals_after_escaping(&BAD_UTF8);
    }

    #[test]
    fn interestingly_equal() {
        let cases: [(&[u8], &[u8]); 8] = [
            (b" ", b"+"),
            (b"+", b"%20"),
            (b"%", b"%25"),
            (b"%2a", b"%2A"),
            (b"%c2%A5", b"%C2%a5"),
            (b"%c2\xa5", b"\xc2%a5"),
            // Both become the replacement character.
            (b"%c0", b"%c1"),
            // Both are truncated UTF-8 code points.
            (b"%c2", b"%ef%bf"),
        ];
        for (a, b) in cases {
            assert!(equals_after_url_decoding(a, b), "{:?}, {:?}", a, b);
        }
    }

    #[test]
    fn unequal() {
        let cases: [(&[u8], &[u8]); 7] = [
            (b"", b"%00"),
            (b"abc", b"ABC"),
            (b"\xc2\xa5", b"\xc2\xa6"),
            (b"%c2%a5", b"%c2%a6"),
            (b"%a", b"%A"),
            (b"%2g", b"%2G"),
            (b"%00a", b"%00A"),
        ];
        for (a, b) in cases {
            assert!(!equals_after_url_decoding(a, b), "{:?}, {:?}", a, b);
        }
    }
}
