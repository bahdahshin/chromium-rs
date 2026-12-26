// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/repetition_checker.h`
//! and `.cc`.
//!
//! The text is bytes, as the C++ `std::string_view` is, so a model output that
//! is not UTF-8 is checked as it is.

/// `GetOnDeviceModelNumRepeats`.
pub const fn get_on_device_model_num_repeats() -> i32 {
    2
}

/// `GetOnDeviceModelMinRepeatChars`.
pub const fn get_on_device_model_min_repeat_chars() -> i32 {
    16
}

/// `GetOnDeviceModelRetractRepeats`.
pub const fn get_on_device_model_retract_repeats() -> bool {
    true
}

/// `substr(pos, count)` of a `string_view`. Returns `None` where the C++
/// `substr` would throw, which is a position past the end.
fn substr(text: &[u8], pos: usize, count: usize) -> Option<&[u8]> {
    let rest = text.get(pos..)?;
    Some(&rest[..count.min(rest.len())])
}

/// `HasRepeatingSuffix(int min_chars, int num_repeats, string_view text)`.
///
/// The sizes are `size_t` in C++, so the arithmetic wraps as it does there.
pub fn has_repeating_suffix_with(min_chars: i32, num_repeats: i32, text: &[u8]) -> bool {
    if num_repeats == 0 {
        return false;
    }
    let repeats = num_repeats as usize;
    let mut cur_size = min_chars as usize;
    while text.len() >= cur_size.wrapping_mul(repeats) {
        let index = text.len().wrapping_sub(cur_size);
        let mut is_repeating = true;
        for i in 1..num_repeats {
            let back = index.wrapping_sub(cur_size.wrapping_mul(i as usize));
            let last = substr(text, index, cur_size);
            let other = substr(text, back, cur_size);
            if last.is_none() || last != other {
                is_repeating = false;
                break;
            }
        }
        if is_repeating {
            return true;
        }
        cur_size = cur_size.wrapping_add(1);
    }
    false
}

/// `HasRepeatingSuffix(string_view text)`.
pub fn has_repeating_suffix(text: &[u8]) -> bool {
    let num_repeats = get_on_device_model_num_repeats();
    if num_repeats <= 1 {
        return false;
    }
    has_repeating_suffix_with(get_on_device_model_min_repeat_chars(), num_repeats, text)
}

/// `GetNumTrailingNewlines`.
pub fn get_num_trailing_newlines(text: &[u8]) -> usize {
    text.iter().rev().take_while(|&&c| c == b'\n').count()
}

/// `CheckTextContainsNonNewline`.
pub fn check_text_contains_non_newline(text: &[u8]) -> bool {
    text.iter().any(|&c| c != b'\n')
}

/// `NewlineBuffer`: holds back newlines until text that is not a newline
/// arrives.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewlineBuffer {
    num_newlines: usize,
    num_tokens: usize,
}

/// `NewlineBuffer::Chunk`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chunk {
    /// The released text.
    pub text: Vec<u8>,
    /// The number of tokens that the released text stands for.
    pub num_tokens: usize,
}

impl NewlineBuffer {
    /// `NewlineBuffer::Append`.
    pub fn append(&mut self, text: &[u8]) -> Chunk {
        let mut released_chunk = Chunk::default();
        if check_text_contains_non_newline(text) {
            released_chunk.text = vec![b'\n'; self.num_newlines];
            released_chunk.num_tokens = self.num_tokens;
            self.num_newlines = 0;
            self.num_tokens = 0;
        } else {
            self.num_tokens = self.num_tokens.wrapping_add(1);
        }
        let num_trailing_newlines = get_num_trailing_newlines(text);
        let num_non_newline_chars = text.len().saturating_sub(num_trailing_newlines);
        self.num_newlines = self.num_newlines.wrapping_add(num_trailing_newlines);
        released_chunk
            .text
            .extend_from_slice(text.get(..num_non_newline_chars).unwrap_or_default());
        released_chunk.num_tokens = released_chunk
            .num_tokens
            .wrapping_add(usize::from(num_non_newline_chars > 0));
        released_chunk
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_repeating_suffix_cases() {
        let cases: &[(i32, i32, &str, bool)] = &[
            (3, 2, "abcabc", true),
            (3, 2, "abcacc", false),
            (3, 3, "abcabc", false),
            (3, 3, "abcabcabc", true),
            (3, 3, "abcdabcabc", false),
            (3, 2, "abcdabcd", true),
            (10, 2, "abcdabcd", false),
            (
                10,
                2,
                "some text. This is repeating. This is repeating.",
                true,
            ),
            (
                10,
                3,
                "some text. This is repeating. This is repeating.",
                false,
            ),
            (
                10,
                3,
                "some text. This is repeating. This is repeating. This is repeating",
                true,
            ),
            (
                10,
                2,
                "some text. This is repeating. This is repeating. end text",
                false,
            ),
            (1, 2, "aaaaaaaaaaaaaaaaa", true),
            (1, 10, "aaaaaaaaaaaaaaaaa", true),
            (1, 10, "aaaaaaabaaaaaaaaa", false),
            (1, 10, "aaaaaaaaaaaaaaaa a", false),
            (2, 10, "a a a a a a a a a a a a a ", true),
            (2, 10, "a a a a a ", false),
            (3, 0, "abcabc", false),
        ];
        for &(min_chars, num_repeats, text, has_repeats) in cases {
            assert_eq!(
                has_repeating_suffix_with(min_chars, num_repeats, text.as_bytes()),
                has_repeats,
                "{min_chars} {num_repeats} {text}"
            );
        }
    }

    #[test]
    fn get_num_trailing_newlines_cases() {
        let cases: &[(&str, usize)] = &[
            ("hello\n", 1),
            ("hello\n\n", 2),
            ("hello\n\n\n", 3),
            ("hello", 0),
            ("hello world", 0),
            ("hello\nworld", 0),
            ("\nhello", 0),
            ("hello\nworld\nagain", 0),
            ("", 0),
            ("\n", 1),
            ("\n\n\n", 3),
            ("hello \n", 1),
            ("hello\n ", 0),
            ("hello\n\t", 0),
        ];
        for &(text, expected) in cases {
            assert_eq!(
                get_num_trailing_newlines(text.as_bytes()),
                expected,
                "{text:?}"
            );
        }
    }

    #[test]
    fn check_text_contains_non_newline_cases() {
        let cases: &[(&str, bool)] = &[
            ("hello", true),
            ("hello\nworld", true),
            ("\nhello", true),
            ("a", true),
            ("123", true),
            (" ", true),
            ("\t", true),
            (" \n", true),
            ("\n\t\n", true),
            ("", false),
            ("\n", false),
            ("\n\n", false),
            ("\n\n\n", false),
        ];
        for &(text, expected) in cases {
            assert_eq!(
                check_text_contains_non_newline(text.as_bytes()),
                expected,
                "{text:?}"
            );
        }
    }

    #[test]
    fn newline_buffer() {
        let mut buffer = NewlineBuffer::default();
        let mut append = |text: &str| {
            let chunk = buffer.append(text.as_bytes());
            (chunk.text, chunk.num_tokens)
        };
        assert_eq!(append("Hello!"), (b"Hello!".to_vec(), 1));
        assert_eq!(
            append("This has a trailing newline\n"),
            (b"This has a trailing newline".to_vec(), 1)
        );
        assert_eq!(append("\n"), (Vec::new(), 0));
        assert_eq!(append("\n\n"), (Vec::new(), 0));
        assert_eq!(append("\nThe end!\n"), (b"\n\n\n\n\nThe end!".to_vec(), 3));
        assert_eq!(append(""), (Vec::new(), 0));
        assert_eq!(append("Bye!"), (b"\nBye!".to_vec(), 2));
    }
}
