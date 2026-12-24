// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Inline helpers from `url/url_parse_internal.h`.
//!
//! The declarations at the end of that header (`ParsePathInternal`,
//! `ParseNonSpecialUrlInternal`, `ParseAfterSpecialScheme` and
//! `ParseAfterNonSpecialScheme`) are defined in `url_parse.cc`, which is not
//! part of this crate. They are not ported here.

/// The code units the URL helpers work on: bytes (`char`) and UTF-16 units.
/// The C++ code uses templates over both. Only the code value matters here.
pub trait UrlUnit: Copy + Eq {
    /// The numeric value of the unit. A byte is 0..=255 and a UTF-16 unit is
    /// 0..=0xFFFF.
    fn code(self) -> u32;
}

impl UrlUnit for u8 {
    fn code(self) -> u32 {
        u32::from(self)
    }
}

impl UrlUnit for u16 {
    fn code(self) -> u32 {
        u32::from(self)
    }
}

const SLASH: u32 = '/' as u32;
const BACKSLASH: u32 = '\\' as u32;

/// True for '/' or '\'. The URL Standard treats both as path separators for
/// special URLs.
pub fn is_slash_or_backslash<T: UrlUnit>(ch: T) -> bool {
    let code = ch.code();
    code == SLASH || code == BACKSLASH
}

/// True for '/' only.
pub fn is_slash<T: UrlUnit>(ch: T) -> bool {
    ch.code() == SLASH
}

/// True for characters to trim from the ends of a URL: spaces and control
/// characters (code units up to and including U+0020).
pub fn should_trim_from_url<T: UrlUnit>(ch: T) -> bool {
    ch.code() <= u32::from(b' ')
}

/// Returns the range left after trimming leading and trailing characters.
/// The result is `(begin, end)`. Leading characters are always trimmed.
/// Trailing ones are trimmed only when `trim_path_end` is set.
///
/// An all-blank input gives `begin == end`. The `begin < end` test keeps the
/// two offsets from crossing.
pub fn trim_url<T: UrlUnit>(spec: &[T], trim_path_end: bool) -> (usize, usize) {
    let mut begin = 0;
    let mut end = spec.len();
    while begin < end && spec.get(begin).is_some_and(|&c| should_trim_from_url(c)) {
        begin += 1;
    }
    if trim_path_end {
        while begin < end && spec.get(end - 1).is_some_and(|&c| should_trim_from_url(c)) {
            end -= 1;
        }
    }
    (begin, end)
}

/// Counts consecutive '/' or '\' characters that start at `begin_offset`.
/// A mix of both kinds is counted. An offset past the end gives 0.
pub fn count_consecutive_slashes_or_backslashes<T: UrlUnit>(
    str: &[T],
    begin_offset: usize,
) -> usize {
    str.get(begin_offset..)
        .unwrap_or(&[])
        .iter()
        .take_while(|&&c| is_slash_or_backslash(c))
        .count()
}

/// Counts consecutive '/' characters that start at `begin_offset`. A
/// backslash is not counted.
pub fn count_consecutive_slashes<T: UrlUnit>(str: &[T], begin_offset: usize) -> usize {
    str.get(begin_offset..)
        .unwrap_or(&[])
        .iter()
        .take_while(|&&c| is_slash(c))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trim_removes_leading_and_trailing_controls_and_spaces() {
        let spec: &[u8] = b" \x01 abc \n";
        assert_eq!((3, 6), trim_url(spec, true));
        assert_eq!((3, 8), trim_url(spec, false));
    }

    #[test]
    fn trim_of_all_blank_input_gives_equal_offsets() {
        let spec: &[u8] = b"  \t";
        let (begin, end) = trim_url(spec, true);
        assert_eq!(begin, end);
    }

    #[test]
    fn trim_of_empty_input() {
        let spec: &[u16] = &[];
        assert_eq!((0, 0), trim_url(spec, true));
    }

    #[test]
    fn slash_counts_mix_slashes_and_backslashes() {
        let s: &[u8] = b"a///\\/b";
        assert_eq!(5, count_consecutive_slashes_or_backslashes(s, 1));
        assert_eq!(3, count_consecutive_slashes(s, 1));
        assert_eq!(0, count_consecutive_slashes_or_backslashes(s, 100));
    }

    #[test]
    fn utf16_units_are_checked_by_code_value() {
        let s: Vec<u16> = "/\\\u{ff0f}".encode_utf16().collect();
        assert!(is_slash_or_backslash(s[0]));
        assert!(is_slash_or_backslash(s[1]));
        assert!(!is_slash_or_backslash(s[2]));
    }
}
