// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Port of components/url_pattern_index/fuzzy_pattern_matching.h and .cc.
//
// The separator placeholder '^' in a subpattern matches any separator
// character. Texts and subpatterns are byte strings, as in the C++ code.

/// The separator placeholder character.
pub const SEPARATOR_PLACEHOLDER: u8 = b'^';

/// Returns whether `c` is an ASCII byte (below 0x80).
pub fn is_ascii(c: u8) -> bool {
    c < 0x80
}

/// Returns whether `c` is an ASCII letter or digit.
pub fn is_alpha_numeric_ascii(c: u8) -> bool {
    c.is_ascii_alphanumeric()
}

/// Returns whether `c` is a separator: any ASCII symbol except letters, digits
/// and the characters '_', '-', '.', '%'. The placeholder '^' is a separator.
pub fn is_separator(c: u8) -> bool {
    match c {
        b'_' | b'-' | b'.' | b'%' => false,
        SEPARATOR_PLACEHOLDER => true,
        _ => !is_alpha_numeric_ascii(c) && is_ascii(c),
    }
}

/// Compares the first bytes of `text` with `subpattern`. The caller ensures
/// that `text` is at least as long as `subpattern`.
fn starts_with_fuzzy_impl(text: &[u8], subpattern: &[u8]) -> bool {
    text.iter()
        .zip(subpattern.iter())
        .all(|(&text_char, &pattern_char)| {
            text_char == pattern_char
                || (pattern_char == SEPARATOR_PLACEHOLDER && is_separator(text_char))
        })
}

/// Returns whether `text` starts with a fuzzy occurrence of `subpattern`.
pub fn starts_with_fuzzy(text: &[u8], subpattern: &[u8]) -> bool {
    subpattern.len() <= text.len() && starts_with_fuzzy_impl(text, subpattern)
}

/// Returns whether `text` ends with a fuzzy occurrence of `subpattern`.
pub fn ends_with_fuzzy(text: &[u8], subpattern: &[u8]) -> bool {
    match text.len().checked_sub(subpattern.len()) {
        Some(start) => text
            .get(start..)
            .is_some_and(|tail| starts_with_fuzzy_impl(tail, subpattern)),
        None => false,
    }
}

/// Returns the position of the leftmost fuzzy occurrence of `subpattern` in
/// `text` that starts at or after `from`, or `None` if there is none.
///
/// Returns `None` if `from` is past the end of `text`. An empty `subpattern`
/// matches at `from`.
pub fn find_fuzzy(text: &[u8], subpattern: &[u8], from: usize) -> Option<usize> {
    if from > text.len() {
        return None;
    }
    if subpattern.is_empty() {
        return Some(from);
    }
    let haystack = text.get(from..)?;
    let last_start = haystack.len().checked_sub(subpattern.len())?;
    (0..=last_start).find_map(|start| {
        let window = haystack.get(start..start + subpattern.len())?;
        let matches = window
            .iter()
            .zip(subpattern.iter())
            .all(|(&text_char, &pattern_char)| {
                text_char == pattern_char
                    || (pattern_char == SEPARATOR_PLACEHOLDER && is_separator(text_char))
            });
        matches.then_some(from + start)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_with_fuzzy_cases() {
        let cases: &[(&str, &str, bool)] = &[
            ("abc", "", true),
            ("abc", "a", true),
            ("abc", "ab", true),
            ("abc", "abc", true),
            ("abc", "abcd", false),
            ("abc", "abc^^", false),
            ("abc", "abcd^", false),
            ("abc", "ab^", false),
            ("abc", "bc", false),
            ("abc", "bc^", false),
            ("abc", "^abc", false),
        ];
        for &(text, subpattern, expected) in cases {
            assert_eq!(
                starts_with_fuzzy(text.as_bytes(), subpattern.as_bytes()),
                expected,
                "Test: {text}; Subpattern: {subpattern}"
            );
        }
    }

    #[test]
    fn ends_with_fuzzy_cases() {
        let cases: &[(&str, &str, bool)] = &[
            ("abc", "", true),
            ("abc", "c", true),
            ("abc", "bc", true),
            ("abc", "abc", true),
            ("abc", "0abc", false),
            ("abc", "abc^^", false),
            ("abc", "abcd^", false),
            ("abc", "ab^", false),
            ("abc", "ab", false),
            ("abc", "^abc", false),
        ];
        for &(text, subpattern, expected) in cases {
            assert_eq!(
                ends_with_fuzzy(text.as_bytes(), subpattern.as_bytes()),
                expected,
                "Test: {text}; Subpattern: {subpattern}"
            );
        }
    }

    #[test]
    fn find_fuzzy_cases() {
        let cases: &[(&str, &str, &[usize])] = &[
            ("abcd", "", &[0, 1, 2, 3, 4]),
            ("abcd", "de", &[]),
            ("abcd", "ab", &[0]),
            ("abcd", "bc", &[1]),
            ("abcd", "cd", &[2]),
            ("a/bc/a/b", "", &[0, 1, 2, 3, 4, 5, 6, 7, 8]),
            ("a/bc/a/b", "de", &[]),
            ("a/bc/a/b", "a/", &[0, 5]),
            ("a/bc/a/c", "a/c", &[5]),
            ("a/bc/a/c", "a^c", &[5]),
            ("a/bc/a/c", "a?c", &[]),
            ("ab^cd", "ab/cd", &[]),
            ("ab^cd", "b/c", &[]),
            ("ab^cd", "ab^cd", &[0]),
            ("ab^cd", "b^c", &[1]),
            ("ab^b/b", "b/b", &[3]),
            ("a/a/a/a", "a/a", &[0, 2, 4]),
            ("a/a/a/a", "^a^a^a", &[1]),
            ("a/a/a/a", "^a^a?a", &[]),
            ("a/a/a/a", "?a?a?a", &[]),
        ];
        for &(text, subpattern, expected) in cases {
            let mut occurrences = Vec::new();
            let mut position = 0;
            while position <= text.len() {
                match find_fuzzy(text.as_bytes(), subpattern.as_bytes(), position) {
                    Some(found) => {
                        occurrences.push(found);
                        position = found + 1;
                    }
                    None => break,
                }
            }
            assert_eq!(
                occurrences, expected,
                "Test: {text}; Subpattern: {subpattern}"
            );
        }
    }

    #[test]
    fn find_fuzzy_past_end_is_none() {
        assert_eq!(find_fuzzy(b"abc", b"", 4), None);
        assert_eq!(find_fuzzy(b"abc", b"", 3), Some(3));
    }

    #[test]
    fn separators() {
        assert!(is_separator(b'/'));
        assert!(is_separator(b'^'));
        assert!(!is_separator(b'_'));
        assert!(!is_separator(b'a'));
        assert!(!is_separator(0xC3));
        assert!(is_ascii(0x7F));
        assert!(!is_ascii(0x80));
    }
}
