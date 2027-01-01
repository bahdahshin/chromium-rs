// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/shared_highlighting/core/common/fragment_directives_constants.h`
//! and `.cc`. The names drop the `k` prefix of the C++ names.

/// Delimiter indicating the start of an anchor in a URL.
pub const ANCHOR_DELIMITER: char = '#';

/// Delimiter indicating the start of the text fragments in a URL.
pub const FRAGMENTS_URL_DELIMITER: &str = ":~:";
/// `kFragmentsUrlDelimiterLength`, the length of `FRAGMENTS_URL_DELIMITER`.
pub const FRAGMENTS_URL_DELIMITER_LENGTH: i32 = FRAGMENTS_URL_DELIMITER.len() as i32;

/// Parameter name for a single text fragment directive in a URL.
pub const TEXT_DIRECTIVE_PARAMETER_NAME: &str = "text=";
/// `kTextDirectiveParameterNameLength`.
pub const TEXT_DIRECTIVE_PARAMETER_NAME_LENGTH: usize = TEXT_DIRECTIVE_PARAMETER_NAME.len();

/// Joins the selectors of a text fragment. The name keeps the spelling of the
/// C++ constant.
pub const SELECTOR_JOIN_DELIMETER: &str = "&";
/// `kSelectorJoinDelimeterLength`.
pub const SELECTOR_JOIN_DELIMETER_LENGTH: i32 = SELECTOR_JOIN_DELIMETER.len() as i32;

/// Keys of a dictionary value that stores the values of a text fragment.
pub const FRAGMENT_PREFIX_KEY: &str = "prefix";
pub const FRAGMENT_TEXT_START_KEY: &str = "textStart";
pub const FRAGMENT_TEXT_END_KEY: &str = "textEnd";
pub const FRAGMENT_SUFFIX_KEY: &str = "suffix";

/// Default highlight color (light purple) as an ARGB number. The C++ value
/// does not fit in an `int`, so it is stored with the same bits.
pub const FRAGMENT_TEXT_BACKGROUND_COLOR_ARGB: i32 = 0xFFE9_D2FDu32 as i32;
/// Default text color (black) as an ARGB number.
pub const FRAGMENT_TEXT_FOREGROUND_COLOR_ARGB: i32 = 0xFF00_0000u32 as i32;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values() {
        assert_eq!(ANCHOR_DELIMITER, '#');
        assert_eq!(FRAGMENTS_URL_DELIMITER, ":~:");
        assert_eq!(FRAGMENTS_URL_DELIMITER_LENGTH, 3);
        assert_eq!(TEXT_DIRECTIVE_PARAMETER_NAME, "text=");
        assert_eq!(TEXT_DIRECTIVE_PARAMETER_NAME_LENGTH, 5);
        assert_eq!(SELECTOR_JOIN_DELIMETER, "&");
        assert_eq!(SELECTOR_JOIN_DELIMETER_LENGTH, 1);
        assert_eq!(FRAGMENT_PREFIX_KEY, "prefix");
        assert_eq!(FRAGMENT_TEXT_START_KEY, "textStart");
        assert_eq!(FRAGMENT_TEXT_END_KEY, "textEnd");
        assert_eq!(FRAGMENT_SUFFIX_KEY, "suffix");
    }

    #[test]
    fn colors_keep_the_bits_of_the_c_constants() {
        assert_eq!(FRAGMENT_TEXT_BACKGROUND_COLOR_ARGB as u32, 0xFFE9_D2FD);
        assert_eq!(FRAGMENT_TEXT_FOREGROUND_COLOR_ARGB as u32, 0xFF00_0000);
    }
}
