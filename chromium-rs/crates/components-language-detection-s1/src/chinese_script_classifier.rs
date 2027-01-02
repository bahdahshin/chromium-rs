// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/language_detection/core/chinese_script_classifier.{h,cc}`.
//!
//! The C++ builds two `icu::UnicodeSet`s from patterns when it is constructed.
//! Here the same codepoints are sorted static tables (see
//! `chinese_script_classifier_tables`), so [`ChineseScriptClassifier::is_initialized`]
//! is always true. The ICU parse cannot fail for these tables, and the tests
//! check their size and order.
//!
//! The `LanguageTag` type is in no crate yet. [`LanguageTag`] keeps the tag
//! text, as `components-speech-s1` does.

use crate::chinese_script_classifier_tables::{HANS_CODEPOINTS, HANT_CODEPOINTS};

/// `base::i18n::LanguageTag`: a language tag such as `zh-Hans`. Only the text
/// of the tag is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LanguageTag(&'static str);

impl LanguageTag {
    /// `base::i18n::GetKnownLanguageTag`: the tag with the given text.
    pub const fn known(tag: &'static str) -> Self {
        Self(tag)
    }

    /// The text of the tag.
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

/// BCP 47 language tag representing Chinese in Han Simplified script.
const CHINESE_SIMPLIFIED_TAG: LanguageTag = LanguageTag::known("zh-Hans");

/// BCP 47 language tag representing Chinese in Han Traditional script.
const CHINESE_TRADITIONAL_TAG: LanguageTag = LanguageTag::known("zh-Hant");

/// `base::IsAsciiWhitespace`: space, tab, LF, VT, FF and CR.
fn is_ascii_whitespace(unit: u32) -> bool {
    matches!(unit, 0x09..=0x0d | 0x20)
}

/// `base::IsValidCharacter` in `utf_string_conversion_utils.h`: a code point
/// that is not a surrogate, a noncharacter, or above U+10FFFF.
fn is_valid_character(code_point: u32) -> bool {
    (code_point < 0xD800)
        || (0xE000..0xFDD0).contains(&code_point)
        || (code_point > 0xFDEF && code_point <= 0x10FFFF && (code_point & 0xFFFE) != 0xFFFE)
}

/// Returns the end of the complete, valid UTF-8 character that starts at
/// `start` and ends at or before `limit`. `None` if there is none.
fn complete_char_end(input: &[u8], start: usize, limit: usize) -> Option<usize> {
    let lead = *input.get(start)?;
    let length = match lead {
        0x00..=0x7F => 1,
        0xC2..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => return None,
    };
    let end = start.checked_add(length)?;
    if end > limit {
        return None;
    }
    let text = std::str::from_utf8(input.get(start..end)?).ok()?;
    let code_point = text.chars().next()?;
    is_valid_character(u32::from(code_point)).then_some(end)
}

/// `base::TruncateUTF8ToByteSize`: the longest prefix of at most `byte_size`
/// bytes that ends at a complete, valid character. Bytes that are not UTF-8 are
/// skipped from the end.
fn truncate_utf8_to_byte_size(input: &[u8], byte_size: usize) -> &[u8] {
    if byte_size > input.len() {
        return input;
    }
    let mut start = byte_size.checked_sub(1);
    while let Some(index) = start {
        if let Some(end) = complete_char_end(input, index, byte_size) {
            return input.get(..end).unwrap_or_default();
        }
        start = index.checked_sub(1);
    }
    &[]
}

/// Returns true if `codepoint` is in the sorted table `set`.
fn contains(set: &[u32], codepoint: u32) -> bool {
    set.binary_search(&codepoint).is_ok()
}

/// `language_detection::ChineseScriptClassifier`: tells zh-Hans and zh-Hant
/// text apart by the characters that only one of the scripts uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChineseScriptClassifier;

impl ChineseScriptClassifier {
    /// Initializes both codepoint sets used by [`Self::classify`].
    pub const fn new() -> Self {
        Self
    }

    /// Returns true if the codepoint sets are usable. They are static tables
    /// here, so this is always true.
    pub const fn is_initialized(&self) -> bool {
        true
    }

    /// Given Chinese text as UTF-8 bytes, returns either zh-Hant or zh-Hans.
    ///
    /// Only the first 500 bytes are used, and ASCII whitespace is removed
    /// first. Bytes that are not UTF-8 are read as U+FFFD, which is in neither
    /// set. Ties, and text with no characters of either set, give zh-Hans.
    pub fn classify(&self, input: &[u8]) -> LanguageTag {
        // Operate only on first 500 bytes.
        let subset = truncate_utf8_to_byte_size(input, 500);
        // Remove whitespace since transliterators may not preserve it.
        let kept: Vec<u8> = subset
            .iter()
            .copied()
            .filter(|&byte| !is_ascii_whitespace(u32::from(byte)))
            .collect();
        let text = String::from_utf8_lossy(&kept);
        let units: Vec<u16> = text.encode_utf16().collect();
        self.classify_code_units(&units)
    }

    /// Given Chinese text as UTF-16 code units, returns either zh-Hant or
    /// zh-Hans, as [`Self::classify`] does.
    ///
    /// Only the first 250 code units are used.
    pub fn classify_utf16(&self, input: &[u16]) -> LanguageTag {
        // Operate only on first 250 characters (roughly equivalent to 500 bytes
        // of UTF-8 for Chinese).
        // Remove whitespace.
        let units: Vec<u16> = input
            .iter()
            .take(250)
            .copied()
            .filter(|&unit| !is_ascii_whitespace(u32::from(unit)))
            .collect();
        self.classify_code_units(&units)
    }

    /// Counts the code units that are in each set, and picks the script with
    /// more of them.
    fn classify_code_units(&self, units: &[u16]) -> LanguageTag {
        // Count matches between the original input chars and the Hant and Hans
        // versions of the input.
        let mut hant_count = 0_usize;
        let mut hans_count = 0_usize;
        for &unit in units {
            let codepoint = u32::from(unit);
            if contains(&HANS_CODEPOINTS, codepoint) {
                hans_count += 1;
            }
            if contains(&HANT_CODEPOINTS, codepoint) {
                hant_count += 1;
            }
        }
        if hant_count > hans_count {
            CHINESE_TRADITIONAL_TAG
        } else {
            // Either hans_count > hant_count, or they are equal. All characters
            // are the same in both scripts in that case, and the result is
            // zh-Hans.
            CHINESE_SIMPLIFIED_TAG
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(text: &'static str) -> LanguageTag {
        LanguageTag::known(text)
    }

    #[test]
    fn simplified() {
        // ChineseScriptClassifier returns zh-Hans in this case.
        let classifier = ChineseScriptClassifier::new();
        for text in [
            "正体字/繁体字",
            "台湾",
            "中国",
            "简化字",
            "经举发后仍不办理而行驶",
        ] {
            assert_eq!(tag("zh-Hans"), classifier.classify(text.as_bytes()));
        }
    }

    #[test]
    fn traditional() {
        // ChineseScriptClassifier returns zh-Hant in this case.
        let classifier = ChineseScriptClassifier::new();
        for text in [
            "正體字/繁體字",
            "臺灣",
            "美國",
            "簡化字",
            "經舉發後仍不辦理而行駛",
        ] {
            assert_eq!(tag("zh-Hant"), classifier.classify(text.as_bytes()));
        }
    }

    #[test]
    fn ambiguous_with_only_chars_valid_for_both_scripts() {
        // ChineseScriptClassifier returns zh-Hans in this case.
        let classifier = ChineseScriptClassifier::new();
        for text in ["我看到你", "你好", "我有很多工作要做"] {
            assert_eq!(
                tag("zh-Hans"),
                classifier.classify(text.as_bytes()),
                "{text}"
            );
        }

        // ChineseScriptClassifier should not be used for non-Chinese text, but
        // will return zh-Hans in this case.
        for text in ["", " ", "This is English text."] {
            assert_eq!(
                tag("zh-Hans"),
                classifier.classify(text.as_bytes()),
                "{text}"
            );
        }
    }

    #[test]
    fn ambiguous_with_mixed_simplified_only_and_traditional_only() {
        // ChineseScriptClassifier returns zh-Hans in this case.
        let classifier = ChineseScriptClassifier::new();
        // 4 zh-Hant chars and 1 zh-Hans char.
        assert_eq!(tag("zh-Hant"), classifier.classify("國國國國国".as_bytes()));
        // 1 zh-Hant char and 4 zh-Hans chars.
        assert_eq!(tag("zh-Hans"), classifier.classify("國国国国国".as_bytes()));
    }

    #[test]
    fn utf16_matches_utf8() {
        let classifier = ChineseScriptClassifier::new();
        for text in [
            "正體字/繁體字",
            "台湾",
            "我看到你",
            "國國國國国",
            "國国国国国",
            "",
        ] {
            let units: Vec<u16> = text.encode_utf16().collect();
            assert_eq!(
                classifier.classify(text.as_bytes()),
                classifier.classify_utf16(&units),
                "{text}"
            );
        }
    }

    #[test]
    fn utf16_uses_only_first_250_units() {
        let classifier = ChineseScriptClassifier::new();
        // 250 simplified-only characters, then traditional-only characters
        // that must not be counted.
        let mut units: Vec<u16> = "国".repeat(250).encode_utf16().collect();
        units.extend("國".repeat(300).encode_utf16());
        assert_eq!(tag("zh-Hans"), classifier.classify_utf16(&units));
    }

    #[test]
    fn utf16_whitespace_is_removed() {
        let classifier = ChineseScriptClassifier::new();
        // Vertical tab and form feed are whitespace too: they are removed, and
        // they match no set in any case.
        let units: Vec<u16> = " \t\n\u{b}\u{c}\r國國國".encode_utf16().collect();
        assert_eq!(tag("zh-Hant"), classifier.classify_utf16(&units));
    }

    #[test]
    fn bytes_only_first_500_are_used() {
        let classifier = ChineseScriptClassifier::new();
        // 166 characters of 3 bytes is 498 bytes. One more simplified-only
        // character fits in 500 bytes only if it is complete.
        let traditional = "國".repeat(166); // 498 bytes
        let simplified_tail = "国国国"; // 9 bytes, beyond the limit
        let text = format!("{traditional}{simplified_tail}");
        assert_eq!(tag("zh-Hant"), classifier.classify(text.as_bytes()));
    }

    #[test]
    fn truncate_keeps_only_complete_valid_characters() {
        // 3-byte characters: 166 fit in 498 bytes, the 167th would need 501.
        let text = "国".repeat(167);
        let bytes = text.as_bytes();
        let kept = truncate_utf8_to_byte_size(bytes, 500);
        assert_eq!(498, kept.len());
        assert_eq!(&bytes[..498], kept);
        // Whole input when it is short enough.
        assert_eq!(bytes, truncate_utf8_to_byte_size(bytes, bytes.len()));
        assert_eq!(bytes, truncate_utf8_to_byte_size(bytes, bytes.len() + 10));
        // Nothing fits in zero bytes.
        assert!(truncate_utf8_to_byte_size(bytes, 0).is_empty());
        // Two bytes of a 3-byte character do not fit: nothing is kept.
        assert!(truncate_utf8_to_byte_size("国".as_bytes(), 2).is_empty());
    }

    #[test]
    fn truncate_skips_invalid_bytes_from_the_end() {
        // A lone continuation byte at the cut point is dropped, and the valid
        // character before it is kept.
        let bytes = [b'a', b'b', 0x80, 0xFF];
        assert_eq!(b"ab", truncate_utf8_to_byte_size(&bytes, 3));
        // A noncharacter is not a valid character, so it is dropped too.
        let noncharacter = "a\u{FFFE}".as_bytes();
        assert_eq!(
            b"a",
            truncate_utf8_to_byte_size(noncharacter, noncharacter.len())
        );
    }

    #[test]
    fn invalid_utf8_is_read_as_replacement_characters() {
        // Invalid bytes become U+FFFD, which is in neither set, so they do not
        // change the result.
        let classifier = ChineseScriptClassifier::new();
        let mut bytes = "國國國".as_bytes().to_vec();
        bytes.extend_from_slice(&[0xFF, 0xFE, 0x80]);
        assert_eq!(tag("zh-Hant"), classifier.classify(&bytes));
    }

    #[test]
    fn tables_are_sorted_sets_of_the_expected_size() {
        assert_eq!(2544, HANS_CODEPOINTS.len());
        assert_eq!(2849, HANT_CODEPOINTS.len());
        assert!(HANS_CODEPOINTS.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(HANT_CODEPOINTS.windows(2).all(|pair| pair[0] < pair[1]));
        // First and last entries of the C++ patterns.
        assert_eq!(0x4e07, HANS_CODEPOINTS[0]);
        assert_eq!(0x9f9f, HANS_CODEPOINTS[HANS_CODEPOINTS.len() - 1]);
        assert_eq!(0x3b, HANT_CODEPOINTS[0]);
        assert_eq!(0x9f9c, HANT_CODEPOINTS[HANT_CODEPOINTS.len() - 1]);
        // A few in the middle: 国 is zh-Hans, 國 is zh-Hant.
        assert!(contains(&HANS_CODEPOINTS, 0x56fd));
        assert!(contains(&HANT_CODEPOINTS, 0x570b));
        assert!(!contains(&HANS_CODEPOINTS, 0x570b));
    }

    #[test]
    fn is_initialized_is_true() {
        assert!(ChineseScriptClassifier::new().is_initialized());
    }
}
