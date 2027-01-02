// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::l10n_font_util`: window sizes that come from localized strings.

use ui_base_s1::localized_strings::StringResources;
use ui_gfx_s2::font_list::FontList;

/// `GetLocalizedContentsWidthForFontList(col_resource_id, font_list)`: the
/// width of the contents, for the number of columns that the string
/// `col_resource_id` holds. A string that is not a number counts as zero
/// columns, which makes the width zero and fails the check below.
///
/// # Panics
///
/// Panics when the width is not positive. This is the C++ `CHECK_GT`.
pub fn get_localized_contents_width_for_font_list(
    resources: &impl StringResources,
    col_resource_id: i32,
    font_list: &impl FontList,
) -> i32 {
    let chars = parse_count(&resources.get_string_utf8(col_resource_id));
    let width = font_list.get_expected_text_width(chars);
    assert!(width > 0, "the localized contents width must be positive");
    width
}

/// `GetLocalizedContentsHeightForFontList(row_resource_id, font_list)`: the
/// height of the contents, for the number of rows that the string
/// `row_resource_id` holds. A string that is not a number counts as zero rows.
///
/// # Panics
///
/// Panics when the height is not positive. This is the C++ `CHECK_GT`.
pub fn get_localized_contents_height_for_font_list(
    resources: &impl StringResources,
    row_resource_id: i32,
    font_list: &impl FontList,
) -> i32 {
    let lines = parse_count(&resources.get_string_utf8(row_resource_id));
    let height = font_list.get_height() * lines;
    assert!(height > 0, "the localized contents height must be positive");
    height
}

/// `base::StringToInt(text, &count)` with `count` set to zero first. The C++
/// result is ignored, so the value that the parser wrote is used even when the
/// text is not a whole number. The parser skips leading ASCII whitespace, reads
/// an optional sign, reads digits up to the first other character, and
/// saturates at the limits of `int`.
fn parse_count(text: &str) -> i32 {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() && is_ascii_whitespace(bytes[index]) {
        index += 1;
    }
    let negative = bytes.get(index) == Some(&b'-');
    if matches!(bytes.get(index), Some(&b'-') | Some(&b'+')) {
        index += 1;
    }
    let mut value: i32 = 0;
    for &byte in &bytes[index..] {
        if !byte.is_ascii_digit() {
            break;
        }
        let digit = i32::from(byte - b'0');
        value = if negative {
            value
                .checked_mul(10)
                .and_then(|scaled| scaled.checked_sub(digit))
                .unwrap_or(i32::MIN)
        } else {
            value
                .checked_mul(10)
                .and_then(|scaled| scaled.checked_add(digit))
                .unwrap_or(i32::MAX)
        };
    }
    value
}

/// `IsAsciiWhitespace`: space, tab, newline, vertical tab, form feed and
/// carriage return.
fn is_ascii_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_string_parses_to_its_number() {
        assert_eq!(parse_count("40"), 40);
        assert_eq!(parse_count(" 12 "), 12);
    }

    #[test]
    fn a_string_that_is_not_a_number_counts_as_zero() {
        assert_eq!(parse_count("forty"), 0);
        assert_eq!(parse_count(""), 0);
    }

    #[test]
    fn the_digits_before_other_text_are_used() {
        assert_eq!(parse_count("12abc"), 12);
        assert_eq!(parse_count("7 columns"), 7);
    }

    #[test]
    fn a_sign_is_read_and_leading_whitespace_is_skipped() {
        assert_eq!(parse_count("+7"), 7);
        assert_eq!(parse_count("-3"), -3);
        assert_eq!(parse_count("\t\r\n 5"), 5);
        assert_eq!(parse_count("-"), 0);
    }

    #[test]
    fn large_numbers_saturate_at_the_limits_of_int() {
        assert_eq!(parse_count("2147483647"), i32::MAX);
        assert_eq!(parse_count("2147483648"), i32::MAX);
        assert_eq!(parse_count("99999999999999"), i32::MAX);
        assert_eq!(parse_count("-2147483648"), i32::MIN);
        assert_eq!(parse_count("-2147483649"), i32::MIN);
    }
}
