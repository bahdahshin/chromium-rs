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

/// `base::StringToInt`: the number at the start of the string, or zero. The
/// C++ call leaves the output at zero when the text is not a number.
fn parse_count(text: &str) -> i32 {
    text.trim().parse::<i32>().unwrap_or(0)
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
}
